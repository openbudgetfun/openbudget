//! OpenBudget's native LeptosKit Model Context Protocol server, served at `/mcp`
//! with `leptoskit_mcp`.
//!
//! Claude, ChatGPT, Gemini, Grok, Muse, and other MCP clients connect here.
//! `leptoskit_mcp` handles the protocol, `server/discover`, access-level tool
//! filtering, step-up challenges, origin checks, rate limits, and audit trails.
//! [`native::NativeGateway`] executes every tool, prompt, and resource directly
//! in-process against `BackendState` (`openbudget_db` + `leptoskit_auth` +
//! `leptoskit_idp`), with zero HTTP hops.
//!
//! OpenBudget never connects to Gmail or reads email. For monthly spending cuts
//! (`review_spending_cuts` and the `cut_spending` prompt), OpenBudget provides
//! structured merchant names, recurring charges, price increases, possible
//! duplicates, and `suggestedEmailQueries` so an email-enabled AI app can
//! cross-check the user's inbox on the user's side.
//!
//! Configuration, all optional:
//!
//! - `OPENBUDGET_MCP_PUBLIC_URL`: the exact URL people paste into an AI app.
//!   Defaults to `server.url` in `catalog.json`.
//! - `OPENBUDGET_MCP_ALLOWED_ORIGINS`: comma-separated browser origins that
//!   may call `/mcp`. Clients without an `Origin` header are always allowed.

mod catalog;
mod gateway;
pub mod knowledge;
pub mod native;
mod pages;
mod verifier;
mod views;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::Method;
use axum::http::StatusCode;
use axum::middleware;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Response;
use leptoskit_mcp::ConnectMetadata;
use leptoskit_mcp::Guide;
use leptoskit_mcp::McpAuthMode;
use leptoskit_mcp::Server;
use reqwest::Url;

pub use self::gateway::Gateway;
pub use self::gateway::GatewayError;
pub use self::native::NativeGateway;
pub use self::pages::FRAME_PATH;
pub use self::pages::RENDER_PATH;
pub use self::verifier::Upstream;
use crate::api::state::BackendState;

const PUBLIC_URL: &str = "OPENBUDGET_MCP_PUBLIC_URL";
const ALLOWED_ORIGINS: &str = "OPENBUDGET_MCP_ALLOWED_ORIGINS";
const CONNECT_METADATA_PATH: &str = "/.well-known/mcp-connect.json";

leptoskit_mcp::levels! {
	/// What an AI app may do with a person's budgets. Each level includes the
	/// ones before it, and the connect screen starts at Suggest changes.
	#[default_cap = Propose]
	pub enum AccessLevel {
		/// Read budgets, accounts, transactions, goals, schedules and reports.
		#[title = "Read only"]
		Read = "openbudget.read",
		/// Also create suggestions the person applies or dismisses in OpenBudget.
		#[title = "Suggest changes"]
		Propose = "openbudget.propose",
		/// Also change data directly: transactions, accounts, envelopes, money.
		#[title = "Full control"]
		Write = "openbudget.write",
	}
}

/// A bad MCP setting at startup.
#[derive(Debug, thiserror::Error)]
pub enum McpStartupError {
	#[error("invalid MCP configuration {0}")]
	InvalidConfiguration(&'static str),
	#[error("could not build the MCP server: {0}")]
	Build(String),
}

/// Where the MCP server is published and who may call it.
#[derive(Debug, Clone)]
pub struct McpSettings {
	/// The exact `/mcp` URL people paste into an AI app.
	pub public_url: Url,
	/// Browser origins allowed to call `/mcp`.
	pub allowed_origins: Vec<String>,
}

impl McpSettings {
	/// Reads the settings from the environment, with production defaults.
	pub fn from_env() -> Result<Self, McpStartupError> {
		let read = |name: &'static str, default: &str| match std::env::var(name) {
			Ok(value) if !value.trim().is_empty() => Ok(value.trim().to_owned()),
			Ok(_) | Err(std::env::VarError::NotPresent) => Ok(default.to_owned()),
			Err(_) => Err(McpStartupError::InvalidConfiguration(name)),
		};
		let public_url = Url::parse(&read(PUBLIC_URL, &catalog::CATALOG_DATA.server.url)?)
			.map_err(|_| McpStartupError::InvalidConfiguration(PUBLIC_URL))?;
		let allowed_origins = read(ALLOWED_ORIGINS, "")?
			.split(',')
			.map(str::trim)
			.filter(|origin| !origin.is_empty())
			.map(str::to_owned)
			.collect();
		Ok(Self {
			public_url,
			allowed_origins,
		})
	}

	/// Builds settings rooted at a specific origin (e.g. from `BackendState::public_origin`).
	pub fn for_origin(origin: &str) -> Result<Self, McpStartupError> {
		let url = format!("{}/mcp", origin.trim_end_matches('/'));
		let public_url =
			Url::parse(&url).map_err(|_| McpStartupError::InvalidConfiguration(PUBLIC_URL))?;
		Ok(Self {
			public_url,
			allowed_origins: Vec::new(),
		})
	}

	/// The origin AI apps see, such as `https://openbudget.fun`.
	fn public_origin(&self) -> String {
		self.public_url.origin().ascii_serialization()
	}

	/// The `/mcp` path within the public URL.
	fn path(&self) -> String {
		match self.public_url.path() {
			"" | "/" => "/mcp".to_owned(),
			path => path.trim_end_matches('/').to_owned(),
		}
	}

	/// Protected resource metadata (RFC 9728) served next to `/mcp` by `leptoskit_idp`.
	fn resource_metadata_url(&self) -> String {
		format!(
			"{}/.well-known/oauth-protected-resource{}",
			self.public_origin(),
			self.path()
		)
	}
}

/// The native LeptosKit MCP server, ready to mount.
#[derive(Clone)]
pub struct Mcp {
	server: Server,
	pages: pages::Pages,
}

impl Mcp {
	/// Builds the native in-process MCP server directly on top of `BackendState`.
	pub fn from_state(state: BackendState) -> Result<Self, McpStartupError> {
		let settings = match std::env::var(PUBLIC_URL) {
			Ok(v) if !v.trim().is_empty() => McpSettings::from_env()?,
			_ => McpSettings::for_origin(&state.public_origin)?,
		};
		let gateway: Arc<dyn Gateway> = Arc::new(NativeGateway::new(state.clone()));
		Self::build(&settings, gateway, Some(state))
	}

	/// Builds the server with any [`Gateway`], such as a test double.
	pub fn new(settings: &McpSettings, gateway: Arc<dyn Gateway>) -> Result<Self, McpStartupError> {
		Self::build(settings, gateway, None)
	}

	fn build(
		settings: &McpSettings,
		gateway: Arc<dyn Gateway>,
		state: Option<BackendState>,
	) -> Result<Self, McpStartupError> {
		let facts = &catalog::CATALOG_DATA.server;
		let widget = views::widget();
		let pages = match state {
			Some(state) => pages::Pages::from_state(widget.clone(), state),
			None => pages::Pages::frame_only(widget.clone()),
		};
		let mut builder = Server::builder()
			.name(facts.name.clone())
			.title(facts.title.clone())
			.version(facts.version.clone())
			.description(
				"Read, and if you allow it change, your OpenBudget envelope budgets: accounts, \
				 transactions, the monthly plan, spending cuts, goals, schedules, tax coding and reports.",
			)
			.path(settings.path())
			.site_url(settings.public_origin())
			.resource_metadata_url(settings.resource_metadata_url())
			.auth(McpAuthMode::Bearer)
			.bearer_verifier(verifier::GatewayVerifier::new(gateway.clone()))
			.levels::<AccessLevel>()
			.guide(guide());
		for origin in &settings.allowed_origins {
			builder = builder.allowed_origin(origin.clone());
		}
		builder = builder
			.agent_ui(&widget)
			.tool(views::guide_tool())
			.tool(views::widget_guide_tool())
			.resource(views::guide_resource());
		for tool in catalog::tools(&gateway, &widget) {
			builder = builder.tool(tool);
		}
		for prompt in catalog::prompts(&gateway) {
			builder = builder.prompt(prompt);
		}
		for resource in catalog::resources(&gateway) {
			builder = builder.resource(resource);
		}
		let server = builder
			.build()
			.map_err(|error| McpStartupError::Build(error.to_string()))?;
		Ok(Self { server, pages })
	}

	/// The LeptosKit server, for tests and manifest export.
	#[must_use]
	pub fn server(&self) -> &Server {
		&self.server
	}

	/// Mounts `/mcp`, discovery metadata, and saved view routes without taking
	/// over the host's state.
	pub fn router<S: Clone + Send + Sync + 'static>(&self) -> Router<S> {
		self.server
			.router_for::<S>()
			.layer(middleware::from_fn(describe_sign_in))
			.merge(self.pages.router())
	}
}

/// Says in `mcp-connect.json` that OAuth and personal access tokens both work.
///
/// LeptosKit cannot tell what a custom bearer verifier accepts, so it reports
/// neither. [`verifier::GatewayVerifier`] accepts both.
async fn describe_sign_in(request: Request, next: Next) -> Response {
	let describes_connection =
		request.method() == Method::GET && request.uri().path() == CONNECT_METADATA_PATH;
	let response = next.run(request).await;
	if !describes_connection || response.status() != StatusCode::OK {
		return response;
	}

	let Ok(body) = to_bytes(response.into_body(), usize::MAX).await else {
		return StatusCode::INTERNAL_SERVER_ERROR.into_response();
	};
	let Ok(mut metadata) = serde_json::from_slice::<ConnectMetadata>(&body) else {
		return StatusCode::INTERNAL_SERVER_ERROR.into_response();
	};
	metadata.oauth_enabled = true;
	metadata.pat_enabled = true;
	Json(metadata).into_response()
}

/// The Money guide's short server instructions: the shared rules, then one
/// line for the connection's level. Full rules live at `openbudget://guide/rules`.
fn guide() -> Guide {
	let instructions = &catalog::CATALOG_DATA.instructions;
	Guide::new("openbudget-money-guide")
		.title("OpenBudget Money guide")
		.description("How OpenBudget's Money guide reads and changes envelope budgets.")
		.static_rules(format!(
			"{}\n- To show charts, figures or a what-if, read `get_view_guide` once, then call \
			 `show_view`, `review_spending_cuts`, or `forecast_what_if` for money coming in, going out or invested. \
			 For dated cash or a staged purchase, use `project_baseline` and `forecast_project`. \
			 Reopen by projectId. Only call `save_project` on request. For exact sourced offers, use `list_purchase_decisions` and `compare_purchase`. Keep unknown charges missing and terms unverified. Only call `save_purchase_decision` on request. Select schedules and confirm payments in the app. \
			 `imagine_future` draws its own view. Always give the person the view's link.\n\
			 - When the person wants something to keep and use in OpenBudget, such as a dashboard, a tracker or a button that \
			 does something, read `get_widget_guide` once, then call `create_widget`. Its buttons ask the person first; \
			 creating one changes no money.\n\
			 - OpenBudget never connects to email or reads inboxes; when reviewing spending cuts \
			 (`review_spending_cuts` or prompt `cut_spending`), cross-check returned `emailSearchTerms` \
			 and `suggestedEmailQueries` on the client side only if the user's AI app has inbox access.",
			instructions.shared
		))
		.level_instructions(|level: AccessLevel| match level {
			AccessLevel::Read => format!("- {}", instructions.read),
			AccessLevel::Propose => format!("- {}", instructions.propose),
			AccessLevel::Write => format!("- {}\n- {}", instructions.write, instructions.ask_which),
		})
		.prompt_injection_guard(false)
}
