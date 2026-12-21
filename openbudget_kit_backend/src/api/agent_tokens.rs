//! Personal access tokens (`obk_`) for MCP clients that cannot sign in.
//!
//! A token is a bearer secret for one person. Only its SHA-256 hash is
//! stored, so a created token is shown once and can never be recovered.
//! Every MCP request reads the token row, so a revoked token stops at once.

use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentAccessToken;
use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::Dialect;
use openbudget_db::Id;
use openbudget_db::NewAgentAccessToken;
use openbudget_db::Statement;
use serde_json::Value;
use serde_json::json;

use crate::api::agent_oauth::Level;
use crate::api::agent_oauth::constant_time_eq;
use crate::api::agent_oauth::hash;
use crate::api::agent_oauth::random_token;
use crate::api::codec::ApiError;

/// The prefix every OpenBudget access token carries.
pub const TOKEN_SCHEME: &str = "obk_";
/// The most unrevoked tokens one person may hold at once.
pub const MAX_ACTIVE_TOKENS: u64 = 10;
/// The longest token name, in characters.
pub const MAX_NAME_CHARS: usize = 60;
const TOKEN_BYTES: usize = 32;
const DISPLAY_PREFIX_CHARS: usize = 12;

/// A new token: `obk_` and 32 random bytes in unpadded base64url (47
/// characters in all).
#[must_use]
pub fn generate_token() -> String {
	format!("{TOKEN_SCHEME}{}", random_token(TOKEN_BYTES))
}

/// Whether `token` looks like a personal access token.
#[must_use]
pub fn is_token(token: &str) -> bool {
	token.starts_with(TOKEN_SCHEME)
}

/// The access a stored token carries.
#[must_use]
pub fn level_of(token: &AgentAccessToken) -> Level {
	if token.can_write {
		Level::Write
	} else if token.can_propose {
		Level::Propose
	} else {
		Level::Read
	}
}

/// The public view of a token: never its hash or secret.
#[must_use]
pub fn view(token: &AgentAccessToken) -> Value {
	json!({
		"id": token.id.to_string(),
		"name": token.name,
		"tokenPrefix": token.token_prefix,
		"canPropose": token.can_propose,
		"canWrite": token.can_write,
		"createdAt": token.created_at.to_rfc3339(),
		"lastUsedAt": token.last_used_at.map(|d| d.to_rfc3339()),
		"revokedAt": token.revoked_at.map(|d| d.to_rfc3339()),
	})
}

/// A created token and its secret, which is returned only here.
pub struct Created {
	pub token: String,
	pub row: AgentAccessToken,
}

/// Creates a token for `user`.
///
/// The name is trimmed and must be 1 to 60 characters. At most ten
/// unrevoked tokens may exist per person: the count and the insert run in
/// one transaction that holds a per-person lock, so concurrent creations
/// cannot pass the cap together.
pub async fn create(
	db: &Db,
	user: Id<AuthAccount>,
	name: &str,
	can_propose: bool,
	can_write: bool,
) -> Result<Created, ApiError> {
	let trimmed = name.trim();
	let length = trimmed.chars().count();
	if length == 0 || length > MAX_NAME_CHARS {
		return Err(ApiError::validation(format!(
			"name must be between 1 and {MAX_NAME_CHARS} characters."
		)));
	}
	let tx = db.begin().await?;
	lock_person(&tx, user).await?;
	let active = AgentAccessToken::query()
		.filter(|t| t.user_id.eq(user) & t.revoked_at.is_null())
		.count(&tx)
		.await?;
	if active >= MAX_ACTIVE_TOKENS {
		return Err(ApiError::validation(format!(
			"A user can have at most {MAX_ACTIVE_TOKENS} unrevoked access tokens."
		)));
	}
	let secret = generate_token();
	let row = NewAgentAccessToken {
		user_id: user,
		name: trimmed.to_owned(),
		token_hash: hash(&secret),
		token_prefix: secret.chars().take(DISPLAY_PREFIX_CHARS).collect(),
		can_propose: can_propose || can_write,
		can_write,
		last_used_at: None,
		revoked_at: None,
	}
	.insert(&tx)
	.await?;
	tx.commit().await?;
	Ok(Created { token: secret, row })
}

/// Serialises token creation for one person. PostgreSQL locks the person's
/// account row; SQLite serialises writers, so its write lock is reserved.
async fn lock_person(tx: &openbudget_db::Tx, user: Id<AuthAccount>) -> Result<(), ApiError> {
	let sql = if tx.dialect() == Dialect::Postgres {
		Statement {
			sql: "SELECT id FROM \"auth\".\"accounts\" WHERE id = $1 FOR UPDATE".into(),
			args: vec![openbudget_db::Value::Uuid(user.uuid())],
		}
	} else {
		Statement {
			sql: "UPDATE \"agent_access_token\" SET id = id WHERE 0".into(),
			args: vec![],
		}
	};
	tx.execute(sql).await?;
	Ok(())
}

/// Every token `user` owns, newest first, without secrets.
pub async fn list(db: &Db, user: Id<AuthAccount>) -> Result<Vec<AgentAccessToken>, ApiError> {
	let mut rows = AgentAccessToken::query()
		.filter(|t| t.user_id.eq(user))
		.all(db)
		.await?;
	rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
	Ok(rows)
}

/// Revokes one of `user`'s tokens. Someone else's or a missing token is
/// "not found"; revoking twice keeps the first revocation time.
pub async fn revoke(
	db: &Db,
	user: Id<AuthAccount>,
	id: Id<AgentAccessToken>,
	now: DateTime<Utc>,
) -> Result<AgentAccessToken, ApiError> {
	let not_found = || ApiError::not_found("Access token not found");
	let token = AgentAccessToken::query()
		.filter(|t| t.id.eq(id) & t.user_id.eq(user))
		.first(db)
		.await?
		.ok_or_else(not_found)?;
	if token.revoked_at.is_some() {
		return Ok(token);
	}
	AgentAccessToken::update()
		.filter(|t| t.id.eq(id) & t.revoked_at.is_null())
		.set(|t| t.revoked_at, Some(now))
		.run(db)
		.await?;
	AgentAccessToken::query()
		.filter(|t| t.id.eq(id))
		.first(db)
		.await?
		.ok_or_else(not_found)
}

/// The unrevoked token whose secret is `secret`, of a person who can still
/// sign in, or `None`.
///
/// The row is read on every call, so a revocation applies to the next
/// request on every server. The stored hash is compared in constant time,
/// and the last use is recorded at most once a minute.
pub async fn authenticate(
	db: &Db,
	secret: &str,
	now: DateTime<Utc>,
) -> Result<Option<AgentAccessToken>, ApiError> {
	if !is_token(secret) {
		return Ok(None);
	}
	let digest = hash(secret);
	let Some(mut token) = AgentAccessToken::query()
		.filter(|t| t.token_hash.eq(digest.clone()))
		.first(db)
		.await?
	else {
		return Ok(None);
	};
	if !constant_time_eq(token.token_hash.as_bytes(), digest.as_bytes())
		|| token.revoked_at.is_some()
	{
		return Ok(None);
	}
	// A token speaks for its person only while they can sign in.
	let user = token.user_id;
	let active = leptoskit_auth::Account::query()
		.filter(|a| a.id.eq(user) & a.disabled_at.is_null())
		.count(&db.system("openbudget-agent-tokens"))
		.await?;
	if active == 0 {
		return Ok(None);
	}
	if token
		.last_used_at
		.is_none_or(|last| now - last >= Duration::minutes(1))
	{
		AgentAccessToken::update()
			.filter(|t| t.id.eq(token.id))
			.set(|t| t.last_used_at, Some(now))
			.run(db)
			.await?;
		token.last_used_at = Some(now);
	}
	Ok(Some(token))
}

#[cfg(test)]
mod tests;
