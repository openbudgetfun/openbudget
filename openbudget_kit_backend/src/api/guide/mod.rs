//! The Money guide: chat turns, their history, the included usage
//! allowance, the person's own provider, and the proposals a turn makes.
//!
//! The guide gives guidance, never regulated financial or tax advice. A
//! turn sends the model only the budget brief, the conversation and the tool
//! results it asked for; nothing in a request names the person.

pub mod citations;
pub mod clock;
pub mod completions;
pub mod context;
pub mod egress;
pub mod errors;
pub mod guidance;
pub mod jurisdiction;
pub mod knowledge;
pub mod pricing;
pub mod prompt;
pub mod proposals;
pub mod provider;
pub mod search;
pub mod spending;
pub mod tax;
#[cfg(test)]
pub mod testing;
pub mod tools;
pub mod transport;
pub mod turn;
pub mod usage;
pub mod views;

#[cfg(test)]
// Shared with the MCP tenancy tests, which run guide turns too.
pub(crate) mod tests;

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::parse_id;

/// The `agent/*` methods this module answers.
pub const METHODS: [&str; 12] = [
	"chat",
	"chatComplete",
	"listConversations",
	"getMessages",
	"deleteConversation",
	"getUsage",
	"saveProviderSettings",
	"getProviderSettings",
	"clearProviderSettings",
	"listProposals",
	"applyProposal",
	"dismissProposal",
];

/// Whether `method` belongs to the guide.
#[must_use]
pub fn handles(method: &str) -> bool {
	METHODS.contains(&method)
}

fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
	args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn id_arg<T>(args: &Value, key: &str) -> Result<Id<T>, ApiError> {
	parse_id(text(args, key).unwrap_or_default(), key)
}

fn optional_id<T>(args: &Value, key: &str) -> Result<Option<Id<T>>, ApiError> {
	text(args, key).map(|raw| parse_id(raw, key)).transpose()
}

/// Answers one authenticated guide method.
///
/// # Errors
///
/// The method's own errors; each keeps the earlier server's class name.
pub async fn dispatch(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	method: &str,
	args: &Value,
) -> Result<Value, ApiError> {
	match method {
		"chat" => {
			let message = args.get("message").and_then(Value::as_str).unwrap_or_default();
			let events = turn::chat(
				state,
				user_id,
				id_arg(args, "entityId")?,
				optional_id(args, "conversationId")?,
				message,
			)
			.await?;
			Ok(Value::Array(events))
		}
		"chatComplete" => {
			let message = args.get("message").and_then(Value::as_str).unwrap_or_default();
			let id = turn::chat_complete(
				state,
				user_id,
				id_arg(args, "entityId")?,
				optional_id(args, "conversationId")?,
				message,
			)
			.await?;
			Ok(Value::String(id))
		}
		"listConversations" => Ok(Value::Array(
			turn::list_conversations(state, user_id, id_arg(args, "entityId")?).await?,
		)),
		"getMessages" => Ok(Value::Array(
			turn::get_messages(state, user_id, id_arg(args, "conversationId")?).await?,
		)),
		"deleteConversation" => {
			turn::delete_conversation(state, user_id, id_arg(args, "conversationId")?).await?;
			Ok(Value::Null)
		}
		"getUsage" => usage::view(&state.db, user_id, Utc::now()).await,
		"saveProviderSettings" => {
			let field = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
			provider::save_settings(state, user_id, field("baseUrl"), field("model"), field("apiKey")).await
		}
		"getProviderSettings" => provider::view_settings(state, user_id).await,
		"clearProviderSettings" => {
			provider::clear_settings(state, user_id).await?;
			Ok(Value::Null)
		}
		"listProposals" => {
			let pending_only = args.get("pendingOnly").and_then(Value::as_bool).unwrap_or(true);
			let rows = proposals::list(state, user_id, id_arg(args, "entityId")?, pending_only).await?;
			Ok(Value::Array(rows.iter().map(proposals::json).collect()))
		}
		"applyProposal" => {
			let row = proposals::apply(state, user_id, id_arg(args, "proposalId")?).await?;
			Ok(proposals::json(&row))
		}
		"dismissProposal" => {
			let row = proposals::dismiss(state, user_id, id_arg(args, "proposalId")?).await?;
			Ok(proposals::json(&row))
		}
		other => Err(ApiError::not_found(format!("Unknown method agent/{other}"))),
	}
}

/// Prunes finished usage holds; the hourly background job calls it.
///
/// # Errors
///
/// When the database cannot be written.
/// How often stale usage holds are released.
const PRUNE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Releases stale usage holds every hour. Only the application server calls
/// this, through `background::spawn`; tests call [`prune`] directly.
pub fn spawn_background(state: &BackendState) {
	let state = state.clone();
	tokio::spawn(async move {
		let mut ticks = tokio::time::interval(PRUNE_INTERVAL);
		loop {
			ticks.tick().await;
			if let Err(error) = prune(&state).await {
				eprintln!("guide: usage prune stopped: {}", error.code);
			}
		}
	});
}

pub async fn prune(state: &BackendState) -> Result<Value, ApiError> {
	let pruned = usage::prune_reservations(&state.db, Utc::now()).await?;
	Ok(json!({"pruned": pruned}))
}
