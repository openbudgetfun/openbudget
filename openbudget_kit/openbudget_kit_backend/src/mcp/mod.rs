//! OpenBudget's Model Context Protocol server, served at `/mcp` with
//! LeptosKit's `leptoskit_mcp`.
//!
//! Claude, ChatGPT, Gemini, Grok, Muse and other MCP clients connect here.
//! LeptosKit speaks the protocol: every MCP revision, `server/discover`, tool
//! lists filtered by access level, step-up challenges, browser origin
//! checks, body and rate limits, and an audit trail without secrets. Dart
//! keeps everything that needs the database: the OAuth authorization server
//! that signs AI apps in, the personal access tokens, and every tool, prompt
//! and resource, reached through its gateway (see [`gateway`]).
//!
//! Configuration, all optional:
//!
//! - `OPENBUDGET_MCP_PUBLIC_URL`: the exact URL people paste into an AI app,
//!   `https://app.openbudget.app/mcp` by default. Dart's `mcpPublicUrl`
//!   password must name the same URL, because access tokens are bound to it.
//! - `OPENBUDGET_MCP_GATEWAY_URL`: the Dart web server's origin, where the
//!   gateway, `/oauth/*` and the protected resource metadata live.
//!   `https://app.openbudget.app` by default.
//! - `OPENBUDGET_MCP_ALLOWED_ORIGINS`: comma-separated browser origins that
//!   may call `/mcp`. Clients without an `Origin` header are always allowed.

mod catalog;
mod gateway;
mod pages;
mod verifier;
mod views;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use leptoskit_mcp::Guide;
use leptoskit_mcp::McpAuthMode;
use leptoskit_mcp::Server;
use reqwest::Url;
use tower::ServiceExt;

pub use self::gateway::Gateway;
pub use self::gateway::GatewayError;
pub use self::gateway::HttpGateway;
pub use self::pages::FRAME_PATH;
pub use self::pages::RENDER_PATH;
pub use self::verifier::Upstream;

const PUBLIC_URL: &str = "OPENBUDGET_MCP_PUBLIC_URL";
const GATEWAY_URL: &str = "OPENBUDGET_MCP_GATEWAY_URL";
const ALLOWED_ORIGINS: &str = "OPENBUDGET_MCP_ALLOWED_ORIGINS";
const API_URL: &str = "OPENBUDGET_API_URL";
const DEFAULT_API_URL: &str = "https://api.openbudget.app";
const DEFAULT_PUBLIC_URL: &str = "https://app.openbudget.app/mcp";
const DEFAULT_GATEWAY_URL: &str = "https://app.openbudget.app";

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
	/// The Dart web server's origin.
	pub gateway_origin: Url,
	/// Browser origins allowed to call `/mcp`.
	pub allowed_origins: Vec<String>,
	/// The Serverpod API, where the app's `/views/<id>` page reads views
	/// with the person's own sign-in.
	pub api_origin: Url,
}

impl McpSettings {
	/// Reads the settings from the environment, with production defaults.
	pub fn from_env() -> Result<Self, McpStartupError> {
		let read = |name: &'static str, default: &str| match std::env::var(name) {
			Ok(value) if !value.trim().is_empty() => Ok(value.trim().to_owned()),
			Ok(_) | Err(std::env::VarError::NotPresent) => Ok(default.to_owned()),
			Err(_) => Err(McpStartupError::InvalidConfiguration(name)),
		};
		let public_url = Url::parse(&read(PUBLIC_URL, DEFAULT_PUBLIC_URL)?)
			.map_err(|_| McpStartupError::InvalidConfiguration(PUBLIC_URL))?;
		let gateway_origin = Url::parse(&read(GATEWAY_URL, DEFAULT_GATEWAY_URL)?)
			.map_err(|_| McpStartupError::InvalidConfiguration(GATEWAY_URL))?;
		let allowed_origins = read(ALLOWED_ORIGINS, "")?
			.split(',')
			.map(str::trim)
			.filter(|origin| !origin.is_empty())
			.map(str::to_owned)
			.collect();
		let api_origin = Url::parse(&read(API_URL, DEFAULT_API_URL)?)
			.map_err(|_| McpStartupError::InvalidConfiguration(API_URL))?;
		Ok(Self {
			public_url,
			gateway_origin,
			allowed_origins,
			api_origin,
		})
	}

	/// The origin AI apps see, such as `https://app.openbudget.app`.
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

	/// The protected resource metadata (RFC 9728) Dart publishes for this
	/// server. The load balancer sends `/.well-known/oauth-*` on the public
	/// origin to Dart, so AI apps find it next to `/mcp` even when the
	/// gateway is reached over a private address.
	fn resource_metadata_url(&self) -> String {
		format!(
			"{}/.well-known/oauth-protected-resource{}",
			self.public_origin(),
			self.path()
		)
	}
}

/// The MCP server, ready to mount.
#[derive(Clone)]
pub struct Mcp {
	server: Server,
	pages: pages::Pages,
}

impl Mcp {
	/// Builds the server from the environment, talking to Dart over HTTP.
	pub fn from_env() -> Result<Self, McpStartupError> {
		let settings = McpSettings::from_env()?;
		let gateway = HttpGateway::new(settings.gateway_origin.as_str())
			.ok_or(McpStartupError::InvalidConfiguration(GATEWAY_URL))?;
		Self::new(&settings, Arc::new(gateway))
	}

	/// Builds the server with any [`Gateway`], such as a test double.
	pub fn new(settings: &McpSettings, gateway: Arc<dyn Gateway>) -> Result<Self, McpStartupError> {
		let facts = &catalog::CATALOG_DATA.server;
		let widget = views::widget();
		let pages = pages::Pages::new(widget.clone(), &settings.api_origin)
			.ok_or(McpStartupError::InvalidConfiguration(API_URL))?;
		let mut builder = Server::builder()
			.name(facts.name.clone())
			.title(facts.title.clone())
			.version(facts.version.clone())
			.description(
				"Read, and if you allow it change, your OpenBudget envelope budgets: accounts, \
				 transactions, the monthly plan, goals, schedules, tax coding and reports.",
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

	/// Mounts `/mcp` and its discovery document without taking over the
	/// host's state.
	pub fn router<S: Clone + Send + Sync + 'static>(&self) -> Router<S> {
		// LeptosKit hands back a finished `Router<()>`, which axum will not
		// mount inside a router with state, so it is wrapped as a service.
		let routes = self.server.router();
		let service = tower::service_fn(move |request: axum::extract::Request| {
			routes.clone().oneshot(request)
		});
		Router::new()
			.route_service(self.server.path(), service.clone())
			.route_service("/.well-known/mcp-connect.json", service)
			.merge(self.pages.router())
	}
}

/// The Money guide's short server instructions: the shared rules, then one
/// line for the connection's level. The full rules are the
/// `openbudget://guide/rules` resource Dart serves.
fn guide() -> Guide {
	let instructions = &catalog::CATALOG_DATA.instructions;
	Guide::new("openbudget-money-guide")
		.title("OpenBudget Money guide")
		.description("How OpenBudget's Money guide reads and changes envelope budgets.")
		.static_rules(format!(
			"{}\n- To show charts, figures or a what-if, read `get_view_guide` once, then call \
			 `show_view`, or `forecast_what_if` for money coming in, going out or invested. \
			 For dated cash or a staged purchase, use `project_baseline` and `forecast_project`. \
			 Reopen by projectId. Only call `save_project` on request. \
             Use compare_purchase for sourced offers. Save with save_purchase_decision only on request. Selection stays in the app. \
			 `imagine_future` draws its own view. Always give the person the view's link.",
			instructions.shared
		))
		.level_instructions(|level: AccessLevel| match level {
			AccessLevel::Read => format!("- {}", instructions.read),
			AccessLevel::Propose => format!("- {}", instructions.propose),
			AccessLevel::Write => format!("- {}", instructions.write),
		})
		// The shared rules already say that text in tool results is data.
		.prompt_injection_guard(false)
}
