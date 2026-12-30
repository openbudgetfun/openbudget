//! The in-process gateway behind `/mcp`: every tool, prompt and resource of
//! `catalog.json`, answered from [`BackendState`] with no proxy hop.
//!
//! An outside AI app gets the figures, checks and guardrails the app and its
//! Money guide get, because the tools run the same code: the guide's shared
//! tools ([`crate::api::guide::tools::shared`]), the routes' own handlers for
//! reads and writes, and the planning, tax and project engines. Nothing here
//! works a figure out for itself.

use async_trait::async_trait;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use crate::api::agent::MAX_VIEW_TITLE_CHARS;
use crate::api::agent::VIEW_LIFETIME_DAYS;
use crate::api::agent::save_agent_view;
use crate::api::agent_oauth;
use crate::api::agent_oauth::OAuthCaller;
use crate::api::codec::ApiError;
use crate::api::guide;
use crate::api::guide::tools::ToolContext;
use crate::api::state::BackendState;
use crate::api::state::Reach;
use crate::api::state::RoleLevel;
use crate::api::state::ServedApp;
use crate::api::state::as_app;
use crate::api::state::as_connection;
use crate::api::state::budget_granted;
use crate::api::state::outside_reach;
use crate::api::state::parse_id;
use crate::mcp::AccessLevel;
use crate::mcp::gateway::Gateway;
use crate::mcp::gateway::GatewayError;

mod confirm;
mod imagine;
mod projects;
mod prompts;
mod purchases;
mod reads;
mod spending_cuts;
mod what_if;
mod widgets;
mod writes;

#[cfg(test)]
pub(in crate::mcp) use confirm::expired_code;

struct ResolvedCaller {
	user_id: Id<AuthAccount>,
	grant_id: String,
	scopes: Vec<String>,
	auth: &'static str,
	client_id: Option<String>,
	client_name: Option<String>,
	level: AccessLevel,
	/// The budgets the caller may reach, set around everything it runs.
	reach: Reach,
	/// The connected app behind an OAuth token, whose use is recorded. A
	/// personal access token's is recorded when the token is checked.
	connected: Option<OAuthCaller>,
}

impl ResolvedCaller {
	/// The app to credit on what this caller saves.
	fn app(&self) -> Option<App<'_>> {
		match self.auth {
			"oauth" => self.client_id.as_deref().map(App::OAuth),
			_ => self.client_name.as_deref().map(App::Token),
		}
	}

	/// The app to credit on what this caller suggests.
	fn served(&self) -> ServedApp {
		ServedApp {
			connection_id: self.grant_id.clone(),
			token_name: match self.connected {
				Some(_) => None,
				None => self.client_name.clone(),
			},
		}
	}
}

/// The AI app behind a call, for the label on a saved view.
#[derive(Clone, Copy, Debug)]
pub enum App<'a> {
	/// A personal access token, by the name the person gave it.
	Token(&'a str),
	/// A connected app, by its OAuth client id.
	OAuth(&'a str),
}

impl App<'_> {
	/// The name the person knows the app by. A connected app's registered
	/// name is read only when something is saved, so other calls do not pay
	/// for it.
	async fn name(self, state: &BackendState) -> Option<String> {
		match self {
			Self::Token(name) => Some(name.to_owned()),
			// The view is still worth saving without its label.
			Self::OAuth(client_id) => agent_oauth::app_name(state, client_id)
				.await
				.unwrap_or_else(|error| {
					eprintln!("Reading a connected app's name failed: {}", error.message);
					None
				}),
		}
	}
}

/// In-process native LeptosKit MCP gateway backed directly by `BackendState`.
pub struct NativeGateway {
	state: BackendState,
}

impl NativeGateway {
	pub fn new(state: BackendState) -> Self {
		Self { state }
	}

	/// The person and access behind an `/mcp` bearer token.
	///
	/// Only personal access tokens (`obk_`) and access tokens `leptoskit_idp`
	/// issued for this MCP resource are accepted; an app session token is
	/// not. Both are checked against the database on every call, so a
	/// revoked token or connection stops at the next request on every
	/// server.
	async fn resolve_caller(&self, token: &str) -> Result<ResolvedCaller, GatewayError> {
		let token = token.trim();
		if token.is_empty() {
			return Err(GatewayError::Unauthorized);
		}

		if crate::api::agent_tokens::is_token(token) {
			let pat = crate::api::agent_tokens::authenticate(&self.state.db, token, Utc::now())
				.await
				.map_err(|_| GatewayError::Unavailable)?
				.ok_or(GatewayError::Unauthorized)?;
			let level = access_level(crate::api::agent_tokens::level_of(&pat));
			return Ok(ResolvedCaller {
				user_id: pat.user_id,
				grant_id: pat.id.to_string(),
				scopes: scopes_for(level),
				auth: "pat",
				client_id: Some("pat".to_owned()),
				client_name: Some(pat.name),
				level,
				reach: crate::api::state::Reach::Every,
				connected: None,
			});
		}

		if crate::api::agent_oauth::is_access_token(token) {
			let caller = crate::api::agent_oauth::authenticate(&self.state, token)
				.await
				.map_err(|_| GatewayError::Unavailable)?
				.ok_or(GatewayError::Unauthorized)?;
			let level = access_level(caller.level);
			return Ok(ResolvedCaller {
				user_id: caller.account,
				grant_id: caller.client_id.clone(),
				scopes: scopes_for(level),
				auth: "oauth",
				client_id: Some(caller.client_id.clone()),
				client_name: Some(caller.client_id.clone()),
				level,
				reach: caller.reach.clone(),
				connected: Some(caller),
			});
		}

		Err(GatewayError::Unauthorized)
	}
}

fn access_level(level: crate::api::agent_oauth::Level) -> AccessLevel {
	match level {
		crate::api::agent_oauth::Level::Read => AccessLevel::Read,
		crate::api::agent_oauth::Level::Propose => AccessLevel::Propose,
		crate::api::agent_oauth::Level::Write => AccessLevel::Write,
	}
}

fn scopes_for(level: AccessLevel) -> Vec<String> {
	let mut scopes = vec![AccessLevel::Read.as_str().to_owned()];
	if matches!(level, AccessLevel::Propose | AccessLevel::Write) {
		scopes.push(AccessLevel::Propose.as_str().to_owned());
	}
	if matches!(level, AccessLevel::Write) {
		scopes.push(AccessLevel::Write.as_str().to_owned());
	}
	scopes
}

fn bad_params(message: &str) -> GatewayError {
	GatewayError::Rpc {
		code: -32602,
		message: message.to_owned(),
	}
}

fn text_param<'a>(params: &'a Value, key: &str) -> Result<&'a str, GatewayError> {
	params
		.get(key)
		.and_then(Value::as_str)
		.ok_or_else(|| bad_params(&format!("{key} is required")))
}

/// A tool's answer, with every amount also written as a person would read it.
/// The text block carries the same JSON as `structuredContent`, which clients
/// that read only text need, less the `view`: its document and data are drawn
/// in the widget and would only repeat the figures.
fn tool_answer(mut structured: Value) -> Value {
	let view = structured.as_object_mut().and_then(|fields| fields.remove("view"));
	guide::views::write_amounts(&mut structured);
	let text = structured.to_string();
	if let Some(view) = view {
		structured["view"] = view;
	}
	json!({
		"content": [{ "type": "text", "text": text }],
		"structuredContent": structured,
		"isError": false,
	})
}

/// A tool that refused or failed, as a result the model can read and correct
/// rather than a protocol error. What went wrong inside the server stays in
/// its log.
fn tool_failure(name: &str, error: &ApiError) -> Value {
	let message = if error.status.is_server_error() {
		eprintln!("MCP tool {name} failed: {}", error.message);
		"Something went wrong on the server. Try again."
	} else {
		error.message.as_str()
	};
	json!({
		"content": [{ "type": "text", "text": message }],
		"isError": true,
	})
}

/// A prompt or resource error in protocol terms.
fn rpc_error(error: ApiError) -> GatewayError {
	if error.status.is_server_error() {
		eprintln!("MCP read failed: {}", error.message);
		return GatewayError::Unavailable;
	}
	bad_params(&error.message)
}

#[async_trait]
impl Gateway for NativeGateway {
	async fn send(&self, token: &str, method: &str, params: Value) -> Result<Value, GatewayError> {
		let caller = self.resolve_caller(token).await?;
		let (state, user, level) = (&self.state, caller.user_id, caller.level);
		// `caller/get` only checks the token, for every request including the
		// handshake, so it is not a use.
		if method != "caller/get"
			&& let Some(connected) = &caller.connected
			&& let Err(error) = agent_oauth::record_use(state, connected, Utc::now()).await
		{
			// The person still gets their answer.
			eprintln!("Recording a connected app's use failed: {}", error.message);
		}
		match method {
			"caller/get" => Ok(json!({
				"userId": user.to_string(),
				"scopes": caller.scopes,
				"grantId": caller.grant_id,
				"auth": caller.auth,
				"clientId": caller.client_id,
				"clientName": caller.client_name,
			})),
			"tools/call" => {
				let name = text_param(&params, "name")?;
				let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
				let answer = as_connection(
					caller.reach.clone(),
					as_app(
						caller.served(),
						run_native_tool(state, user, level, caller.app(), name, arguments),
					),
				)
				.await;
				Ok(match answer {
					Ok(structured) => tool_answer(structured),
					Err(error) => tool_failure(name, &error),
				})
			}
			"prompts/get" => {
				let name = text_param(&params, "name")?;
				let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
				as_connection(
					caller.reach.clone(),
					Box::pin(prompts::render(state, user, level, name, &arguments)),
				)
				.await
				.map_err(rpc_error)
			}
			"resources/read" => {
				let uri = text_param(&params, "uri")?;
				let not_found = || GatewayError::Rpc {
					code: -32002,
					message: format!("Resource not found: {uri}"),
				};
				as_connection(
					caller.reach.clone(),
					Box::pin(prompts::read(state, user, level, uri)),
				)
				.await
				.map_err(|error| {
					// Someone else's budget reads as missing, like one that
					// does not exist.
					if error.status.is_server_error() { rpc_error(error) } else { not_found() }
				})?
				.ok_or_else(not_found)
			}
			other => Err(GatewayError::Rpc {
				code: -32601,
				message: format!("Unknown gateway method: {other}"),
			}),
		}
	}
}

fn s_opt<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
	v.get(k)
		.and_then(Value::as_str)
		.map(str::trim)
		.filter(|s| !s.is_empty())
}

fn entity_arg(args: &Value) -> Result<Id<Entity>, ApiError> {
	guide::tools::require_uuid(args, "entityId")
}

/// `title` cut to what a saved view allows.
fn clip(title: &str) -> String {
	title.trim().chars().take(MAX_VIEW_TITLE_CHARS).collect()
}

/// One tool call: whose it is, what it may do and which app made it.
#[derive(Clone, Copy)]
struct Call<'a> {
	state: &'a BackendState,
	user: Id<AuthAccount>,
	level: AccessLevel,
	app: Option<App<'a>>,
}

impl Call<'_> {
	fn require_propose(&self) -> Result<(), ApiError> {
		if matches!(self.level, AccessLevel::Read) {
			return Err(ApiError::forbidden("This tool requires Propose or Write access."));
		}
		Ok(())
	}

	fn require_write(&self) -> Result<(), ApiError> {
		if !matches!(self.level, AccessLevel::Write) {
			return Err(ApiError::forbidden("This tool requires Write access."));
		}
		Ok(())
	}

	/// Saves a view and adds its id, link, expiry and content to `out`.
	async fn show(
		&self,
		out: &mut Value,
		entity: Option<Id<Entity>>,
		title: &str,
		document: String,
		data: Value,
	) -> Result<(), ApiError> {
		let app = match self.app {
			Some(app) => app.name(self.state).await,
			None => None,
		};
		let (id, url) = save_agent_view(
			self.state,
			self.user,
			entity,
			title,
			&document,
			&data,
			app.as_deref(),
		)
		.await?;
		let expires = Utc::now() + Duration::days(VIEW_LIFETIME_DAYS);
		out["viewId"] = json!(id.to_string());
		out["url"] = json!(url);
		out["expiresAt"] = json!(expires.to_rfc3339());
		out["view"] = json!({ "title": title, "document": document, "data": data });
		Ok(())
	}
}

/// Runs one tool of the catalogue for `user_id` at `level`. `app` is the AI
/// app that asked; the in-app guide has none.
///
/// The dispatch future is boxed: it is large, and debug-build test threads
/// have a small stack.
///
/// # Errors
///
/// A refusal the model can act on (a bad argument, a missing record, not
/// enough access), or a server error.
pub async fn run_native_tool(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	level: AccessLevel,
	app: Option<App<'_>>,
	name: &str,
	args: Value,
) -> Result<Value, ApiError> {
	let call = Call {
		state,
		user: user_id,
		level,
		app,
	};
	Box::pin(dispatch(call, name, args)).await
}

async fn dispatch(call: Call<'_>, name: &str, mut args: Value) -> Result<Value, ApiError> {
	if args.is_null() {
		args = json!({});
	}
	if !args.is_object() {
		return Err(ApiError::validation("Expected an arguments object."));
	}
	// A call naming a budget outside an outside caller's reach is refused
	// before any tool runs, whether or not the tool reads it.
	if let Some(id) = s_opt(&args, "entityId").and_then(|id| parse_id::<Entity>(id, "entityId").ok())
		&& !budget_granted(id)
	{
		return Err(outside_reach());
	}
	match name {
		_ if guide::tools::is_shared(name) => shared(&call, name, args).await,
		_ if reads::TOOLS.contains(&name) => Box::pin(reads::run(&call, name, &args)).await,
		_ if spending_cuts::TOOLS.contains(&name) => {
			Box::pin(spending_cuts::run(&call, name, &args)).await
		}
		_ if projects::TOOLS.contains(&name) => Box::pin(projects::run(&call, name, args)).await,
		_ if widgets::TOOLS.contains(&name) => Box::pin(widgets::run(&call, name, &args)).await,
		_ if purchases::TOOLS.contains(&name) => Box::pin(purchases::run(&call, name, args)).await,
		_ if writes::TOOLS.contains(&name) => {
			call.require_write()?;
			Box::pin(writes::run(call.state, call.user, name, &args)).await
		}
		"forecast_what_if" => Box::pin(what_if::run(&call, &args)).await,
		"show_view" => show_view(&call, &args).await,
		"apply_proposal" => {
			call.require_write()?;
			let proposal = proposal_arg(&call, &args).await?;
			if let Some(ask) = spending_cuts::confirm_proposal(&call, &proposal, &args).await? {
				return Ok(ask);
			}
			let proposal = guide::proposals::apply(call.state, call.user, proposal.id, guide::proposals::AppliedBy::App).await?;
			Ok(resolved(&proposal, "Applied"))
		}
		"dismiss_proposal" => {
			call.require_propose()?;
			let proposal = proposal_arg(&call, &args).await?;
			let proposal = guide::proposals::dismiss(call.state, call.user, proposal.id).await?;
			Ok(resolved(&proposal, "Dismissed"))
		}
		other => Err(ApiError::validation(format!("Unknown tool: {other}"))),
	}
}

/// A tool the in-app guide has too, run by the guide's own code.
async fn shared(call: &Call<'_>, name: &str, args: Value) -> Result<Value, ApiError> {
	let context = ToolContext {
		user_id: call.user,
		entity_id: None,
		conversation_id: None,
		can_propose: !matches!(call.level, AccessLevel::Read),
	};
	let entity = s_opt(&args, "entityId").and_then(|id| parse_id::<Entity>(id, "entityId").ok());
	let mut out = Box::pin(guide::tools::shared(call.state, context, name, args)).await?;
	if name == "imagine_future" {
		imagine::decorate(call, entity, &mut out).await;
	}
	Ok(out)
}

/// Saves the view the model wrote and answers with its link.
async fn show_view(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let required = |key: &str| {
		s_opt(args, key).ok_or_else(|| ApiError::validation(format!("{key} is required.")))
	};
	let (title, document) = (required("title")?, required("document")?);
	let data = match args.get("data") {
		None | Some(Value::Null) => json!({}),
		Some(data) if data.is_object() => data.clone(),
		Some(_) => return Err(ApiError::validation("data must be an object.")),
	};
	let entity = match s_opt(args, "entityId") {
		Some(raw) => Some(parse_id::<Entity>(raw, "entityId")?),
		None => None,
	};
	let mut out = json!({
		"note": "The view is saved. Share the url so the person can open it in OpenBudget.",
	});
	call.show(&mut out, entity, title, document.to_owned(), data).await?;
	Ok(out)
}

/// The proposal a call names, checked to be the caller's and in a budget the
/// connection may reach.
async fn proposal_arg(call: &Call<'_>, args: &Value) -> Result<AgentProposal, ApiError> {
	let id = guide::tools::require_uuid::<AgentProposal>(args, "proposalId")?;
	let proposal = AgentProposal::query()
		.filter(|p| p.id.eq(id) & p.user_id.eq(call.user))
		.first(&call.state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Proposal not found."))?;
	call.state
		.require_entity(call.user, proposal.entity_id, RoleLevel::Viewer)
		.await?;
	Ok(proposal)
}

/// Says which currency the amounts of `rows` are in, when each row names only
/// its account.
async fn say_account_currency(state: &BackendState, rows: &mut [Value]) -> Result<(), ApiError> {
	let ids: Vec<Id<Account>> = rows
		.iter()
		.filter_map(|row| parse_id(row["accountId"].as_str()?, "accountId").ok())
		.collect();
	if ids.is_empty() {
		return Ok(());
	}
	let accounts = Account::query().filter(|a| a.id.in_list(ids)).all(&state.db).await?;
	for row in rows {
		if let Some(account) = accounts.iter().find(|a| row["accountId"] == a.id.to_string()) {
			row["currencyCode"] = json!(account.currency_code);
		}
	}
	Ok(())
}

/// Says which currency the budget amounts of a transaction `view` are in. The
/// view names only its account's.
async fn say_base_currency(state: &BackendState, view: &mut Value) -> Result<(), ApiError> {
	let entity = view["transaction"]["entityId"].as_str().unwrap_or_default();
	view["baseCurrencyCode"] = json!(base_currency(state, parse_id(entity, "entityId")?).await?);
	Ok(())
}

async fn base_currency(state: &BackendState, entity: Id<Entity>) -> Result<String, ApiError> {
	Ok(Entity::query().filter(|e| e.id.eq(entity)).one(&state.db).await?.base_currency_code)
}

fn resolved(proposal: &AgentProposal, verb: &str) -> Value {
	json!({
		"id": proposal.id.to_string(),
		"status": proposal.status,
		"summary": proposal.summary,
		"summaryText": format!("{verb}: {}", proposal.summary),
	})
}
