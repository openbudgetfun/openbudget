//! Money Guide conversations, messages, proposals, MCP access tokens,
//! interactive views, provider settings, and AI usage metering tables.
//!
//! OAuth 2.1 clients, grants, authorization codes, and refresh tokens are
//! owned natively by `leptoskit_idp`'s schema pack (`packs!(leptoskit_idp)`).

use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Id;
use leptoskit_db::Json;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

use crate::budgeting::Entity;

/// OpenBudget personal access token (`obk_...`) for MCP clients alongside
/// `leptoskit_idp` OAuth 2.1 tokens and `leptoskit_mcp` PATs.
#[table(
	name = "agent_access_token",
	index(user_id, created_at)
)]
#[derive(Clone)]
pub struct AgentAccessToken {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub name: String,
	#[db(unique)]
	pub token_hash: String,
	pub token_prefix: String,
	pub can_propose: bool,
	#[db(default = false)]
	pub can_write: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	pub last_used_at: Option<Timestamp>,
	pub revoked_at: Option<Timestamp>,
}

/// In-app Money Guide conversation thread.
#[table(
	name = "agent_conversation",
	index(entity_id, updated_at),
	index(user_id)
)]
#[derive(Clone)]
pub struct AgentConversation {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub title: String,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Message turn in a Money Guide conversation.
#[table(
	name = "agent_message",
	index(conversation_id, created_at)
)]
#[derive(Clone)]
pub struct AgentMessage {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub conversation_id: Id<AgentConversation>,
	pub role: String,
	pub content: String,
	pub tool_calls_json: Option<String>,
	pub tool_call_id: Option<String>,
	pub citations_json: Option<String>,
	#[db(default = false)]
	pub touches_tax_or_investment: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Pending, applied, or dismissed change proposal created by the Money Guide
/// or an MCP client (`Propose` access level).
#[table(
	name = "agent_proposal",
	index(entity_id, status),
	index(user_id, created_at)
)]
#[derive(Clone)]
pub struct AgentProposal {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(no_foreign_key)]
	pub conversation_id: Option<Id<AgentConversation>>,
	pub kind: String,
	pub payload_json: String,
	pub summary: String,
	#[db(default = "pending")]
	pub status: String,
	pub rules_version: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	pub resolved_at: Option<Timestamp>,
	/// The outside AI app that made it: an OAuth `client_id` or an access
	/// token's id. Empty for OpenBudget's own Money guide.
	pub connection_id: Option<String>,
	/// That app's name when it made the suggestion. The app chose it.
	pub app_name: Option<String>,
}

/// Encrypted BYOK LLM provider settings per user.
#[table(name = "agent_provider_settings", on_account_merge = custom)]
#[derive(Clone)]
pub struct AgentProviderSettings {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub base_url: String,
	pub model: String,
	#[db(secret)]
	pub encrypted_api_key: String,
	pub nonce: String,
	pub key_hint: String,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Metered AI token & micro-USD cost record.
#[table(
	name = "agent_usage_record",
	index(user_id, created_at),
	index(conversation_id),
	index(user_id, allowance_period_end)
)]
#[derive(Clone)]
pub struct AgentUsageRecord {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(no_foreign_key)]
	pub conversation_id: Option<Id<AgentConversation>>,
	pub provider: String,
	pub model: String,
	pub prompt_tokens: i64,
	pub cached_tokens: i64,
	pub completion_tokens: i64,
	pub cost_micro_usd: i64,
	#[db(created_at)]
	pub created_at: Timestamp,
	pub allowance_period_start: Option<Timestamp>,
	pub allowance_period_end: Option<Timestamp>,
}

/// Pre-flight micro-USD allowance reservation for reader & Private AI metering.
#[table(
	name = "agent_usage_reservation",
	index(user_id, state, expires_at),
	index(expires_at),
	unique(usage_record_id)
)]
#[derive(Clone)]
pub struct AgentUsageReservation {
	pub id: Id<Self>,
	#[db(unique)]
	pub attempt_id: uuid::Uuid,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub purpose: String,
	pub period_start: Timestamp,
	pub period_end: Timestamp,
	pub reserved_micro_usd: i64,
	pub state: String,
	pub reserved_at: Timestamp,
	pub expires_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
	#[db(no_foreign_key)]
	pub usage_record_id: Option<Id<AgentUsageRecord>>,
}

/// Interactive `leptoskit_agent_ui` view rendered for a user and accessible at
/// `/views/<id>` or inside MCP Apps hosts.
#[table(
	name = "agent_view",
	index(user_id, created_at),
	index(expires_at)
)]
#[derive(Clone)]
pub struct AgentView {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(no_foreign_key)]
	pub entity_id: Option<Id<Entity>>,
	pub title: String,
	pub source: String,
	pub data_json: String,
	pub app_name: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	pub expires_at: Timestamp,
}

/// The budgets an outside AI app may reach for one person, chosen when the
/// person approved it. `leptoskit_idp` keeps the grant and its scopes; this
/// narrows it to budgets. Written before the grant is decided; with no row,
/// the app reaches no budget. Removed when the app is disconnected.
// An account merge neither moves a budget choice to another person nor drops
// it, which would widen the app's reach: the operator reconciles it.
#[table(
	name = "agent_connection_budget",
	unique(user_id, client_id),
	on_account_merge = custom
)]
#[derive(Clone)]
pub struct AgentConnectionBudget {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// The app's OAuth `client_id`.
	pub client_id: String,
	/// Whether the app reaches every budget the person can read, rather than
	/// only `entity_ids`.
	pub all_budgets: bool,
	/// The budgets chosen on the connect screen; empty with `all_budgets`.
	pub entity_ids: Json<Vec<Id<Entity>>>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
	/// When the app last used a tool, prompt or resource, to the minute.
	/// Signing in and listing the tools do not count.
	pub last_used_at: Option<Timestamp>,
}

/// A connect-screen request that a signed-in person opened: the hash of the
/// handle in the connect URL, and the `leptoskit_idp` consent request it
/// started for that person, encrypted. Lets approving or denying reuse the
/// one consent request. Expires with it.
#[table(
	name = "agent_connect_handoff",
	unique(handle_hash, user_id),
	index(expires_at),
	on_account_merge = custom
)]
#[derive(Clone)]
pub struct AgentConnectHandoff {
	pub id: Id<Self>,
	/// SHA-256 of the handle in the connect URL.
	pub handle_hash: String,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// The consent request's handle, sealed with a server key.
	pub consent: String,
	#[db(created_at)]
	pub created_at: Timestamp,
	pub expires_at: Timestamp,
}
