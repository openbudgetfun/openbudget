//! Emailed codes for registration and password reset, kept in the database
//! so every server sees the same state and a restart keeps them.
//!
//! A code is stored only as a keyed hash bound to its request and kind, and
//! compared in constant time. Each guess is checked in one transaction that
//! holds the request's row lock, so concurrent guesses on any number of
//! servers take turns: at most [`MAX_ATTEMPTS`] are compared, and a
//! matching code yields one finish token. The finish token removes the row
//! when it is used.

use chrono::Duration;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use openbudget_db::AuthEmailCode;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Id;
use openbudget_db::NewAuthEmailCode;
use openbudget_db::Statement;
use openbudget_db::Tx;
use sha2::Sha256;
use uuid::Uuid;

use crate::api::agent_oauth::constant_time_eq;
use crate::api::agent_oauth::random_token;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

/// How long a code and its finish token last.
pub(crate) const TTL_MINUTES: i64 = 15;
/// Guesses checked per request, right or wrong.
pub(crate) const MAX_ATTEMPTS: i32 = 5;

/// What checking a code found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Checked {
	/// The code matched; the token finishes the flow once.
	Matched(String),
	/// No request with this ID and kind.
	Unknown,
	/// The request expired and is removed.
	Expired,
	/// The code already matched once.
	Used,
	/// Wrong code; more guesses are allowed.
	Wrong,
	/// Wrong code and no guesses left; the request is removed.
	Exhausted,
}

fn code_key(server_key: &[u8]) -> Hmac<Sha256> {
	let mut derive = Hmac::<Sha256>::new_from_slice(server_key).expect("HMAC accepts any key");
	derive.update(b"openbudget-email-code-v1");
	let key = derive.finalize().into_bytes();
	Hmac::<Sha256>::new_from_slice(&key).expect("HMAC accepts any key")
}

/// The stored hash of `code` for request `id` of `kind`.
pub(crate) fn code_hash(server_key: &[u8], id: Uuid, kind: &str, code: &str) -> String {
	let mut mac = code_key(server_key);
	mac.update(id.as_bytes());
	mac.update(kind.as_bytes());
	mac.update(&[0]);
	mac.update(code.as_bytes());
	let mut out = String::with_capacity(64);
	for byte in mac.finalize().into_bytes() {
		use std::fmt::Write;
		let _ = write!(&mut out, "{byte:02x}");
	}
	out
}

fn token_hash(token: &str) -> String {
	BackendState::sha256_hex(token.as_bytes())
}

/// Stores a code that was just sent, removing expired requests, and
/// returns the request ID.
pub(crate) async fn store(
	state: &BackendState,
	kind: &str,
	email: &str,
	code: &str,
) -> Result<Uuid, ApiError> {
	let now = Utc::now();
	AuthEmailCode::query()
		.filter(|row| row.expires_at.lte(now))
		.delete(&state.db)
		.await?;
	// The hash binds the row's ID, which the insert assigns: store a
	// placeholder that matches no code, then set the real hash.
	let row = NewAuthEmailCode {
		kind: kind.to_owned(),
		email: email.to_owned(),
		code_hash: String::new(),
		attempts: 0,
		finish_hash: None,
		expires_at: now + Duration::minutes(TTL_MINUTES),
	}
	.insert(&state.db)
	.await?;
	let id = row.id.uuid();
	AuthEmailCode::update()
		.filter(|r| r.id.eq(row.id))
		.set(|r| r.code_hash, code_hash(&state.signing_key[..], id, kind, code))
		.run(&state.db)
		.await?;
	Ok(id)
}

/// Checks `code` against request `id` of `kind`, counting the guess.
pub(crate) async fn check(
	state: &BackendState,
	id: Uuid,
	kind: &str,
	code: &str,
) -> Result<Checked, ApiError> {
	let key: Id<AuthEmailCode> = Id::from_uuid(id);
	let tx = state.db.begin().await?;
	lock_request(&tx, key).await?;
	let Some(row) = AuthEmailCode::query()
		.filter(|r| r.id.eq(key) & r.kind.eq(kind.to_owned()))
		.first(&tx)
		.await?
	else {
		return Ok(Checked::Unknown);
	};
	let checked = if Utc::now() > row.expires_at {
		remove(&tx, key).await?;
		Checked::Expired
	} else if row.finish_hash.is_some() {
		Checked::Used
	} else if row.attempts >= MAX_ATTEMPTS {
		remove(&tx, key).await?;
		Checked::Exhausted
	} else {
		let expected = code_hash(&state.signing_key[..], id, kind, code);
		let matched =
			!row.code_hash.is_empty() && constant_time_eq(expected.as_bytes(), row.code_hash.as_bytes());
		if matched {
			let token = random_token(32);
			AuthEmailCode::update()
				.filter(|r| r.id.eq(key))
				.set(|r| r.attempts, row.attempts + 1)
				.set(|r| r.finish_hash, Some(token_hash(&token)))
				.set(|r| r.code_hash, String::new())
				.run(&tx)
				.await?;
			Checked::Matched(token)
		} else if row.attempts + 1 >= MAX_ATTEMPTS {
			remove(&tx, key).await?;
			Checked::Exhausted
		} else {
			AuthEmailCode::update()
				.filter(|r| r.id.eq(key))
				.set(|r| r.attempts, row.attempts + 1)
				.run(&tx)
				.await?;
			Checked::Wrong
		}
	};
	tx.commit().await?;
	Ok(checked)
}

/// Makes guesses on one request take turns. PostgreSQL locks the request's
/// row; SQLite serialises writers, so its write lock is reserved.
async fn lock_request(tx: &Tx, key: Id<AuthEmailCode>) -> Result<(), ApiError> {
	let statement = if tx.dialect() == Dialect::Postgres {
		Statement {
			sql: "SELECT id FROM \"auth_email_code\" WHERE id = $1 FOR UPDATE".into(),
			args: vec![openbudget_db::Value::Uuid(key.uuid())],
		}
	} else {
		Statement {
			sql: "UPDATE \"auth_email_code\" SET id = id WHERE 0".into(),
			args: vec![],
		}
	};
	tx.execute(statement).await?;
	Ok(())
}

/// Uses a finish token of `kind` once and returns the address it proved.
pub(crate) async fn finish(
	state: &BackendState,
	kind: &str,
	token: &str,
) -> Result<Option<String>, ApiError> {
	let hash = token_hash(token);
	let Some(row) = AuthEmailCode::query()
		.filter(|r| r.finish_hash.eq(Some(hash.clone())) & r.kind.eq(kind.to_owned()))
		.first(&state.db)
		.await?
	else {
		return Ok(None);
	};
	let stored = row.finish_hash.as_deref().unwrap_or_default();
	if !constant_time_eq(stored.as_bytes(), hash.as_bytes()) {
		return Ok(None);
	}
	let removed = AuthEmailCode::query()
		.filter(|r| r.id.eq(row.id) & r.finish_hash.eq(Some(hash)))
		.delete(&state.db)
		.await?;
	if removed == 0 || Utc::now() > row.expires_at {
		return Ok(None);
	}
	Ok(Some(row.email))
}

async fn remove(tx: &Tx, key: Id<AuthEmailCode>) -> Result<(), ApiError> {
	AuthEmailCode::query()
		.filter(|r| r.id.eq(key))
		.delete(tx)
		.await?;
	Ok(())
}

/// A six-digit code from the operating system's random source, without
/// modulo bias.
pub(crate) fn six_digit_code() -> String {
	use aes_gcm::aead::rand_core::RngCore;
	loop {
		let value = aes_gcm::aead::OsRng.next_u32();
		// The largest multiple of a million that fits in a u32.
		if value < 4_294_000_000 {
			return format!("{:06}", value % 1_000_000);
		}
	}
}
