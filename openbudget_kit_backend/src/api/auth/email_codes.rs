//! Emailed codes for registration and password reset, kept in the database
//! so every server sees the same state and a restart keeps them.
//!
//! A code is stored only as a keyed hash bound to its request and kind, and
//! compared in constant time. Each guess is checked in one transaction that
//! holds the request's row lock, so concurrent guesses on any number of
//! servers take turns: at most [`MAX_ATTEMPTS`] are compared, and a
//! matching code yields one finish token. The finish token removes the row
//! when it is used.
//!
//! The address is stored only as a keyed hash, to find its codes, and
//! encrypted, to finish the flow. A new code for an address cancels its
//! earlier unmatched codes of the same kind, and wrong guesses across all of
//! them share one budget of [`GUESS_BUDGET`] per [`GUESS_WINDOW_HOURS`]:
//! enough for ordinary mistyping over several codes, while keeping the
//! chance of guessing a six-digit code within a window to 1 in 50,000.

use chrono::Duration;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use openbudget_db::AuthEmailCode;
use openbudget_db::AuthEmailGuess;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Id;
use openbudget_db::NewAuthEmailCode;
use openbudget_db::NewAuthEmailGuess;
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
/// Wrong guesses allowed per address and kind within one window.
pub(crate) const GUESS_BUDGET: i32 = 20;
/// How long a window of wrong guesses lasts from its first wrong guess.
pub(crate) const GUESS_WINDOW_HOURS: i64 = 24;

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
	/// The address has no wrong guesses left in this window: nothing was
	/// compared.
	Limited,
}

fn derived(server_key: &[u8], purpose: &[u8]) -> Hmac<Sha256> {
	let mut derive = Hmac::<Sha256>::new_from_slice(server_key).expect("HMAC accepts any key");
	derive.update(purpose);
	let key = derive.finalize().into_bytes();
	Hmac::<Sha256>::new_from_slice(&key).expect("HMAC accepts any key")
}

fn hex(mac: Hmac<Sha256>) -> String {
	let mut out = String::with_capacity(64);
	for byte in mac.finalize().into_bytes() {
		use std::fmt::Write;
		let _ = write!(&mut out, "{byte:02x}");
	}
	out
}

/// The stored hash of `code` for request `id` of `kind`.
pub(crate) fn code_hash(server_key: &[u8], id: Uuid, kind: &str, code: &str) -> String {
	let mut mac = derived(server_key, b"openbudget-email-code-v1");
	mac.update(id.as_bytes());
	mac.update(kind.as_bytes());
	mac.update(&[0]);
	mac.update(code.as_bytes());
	hex(mac)
}

/// The stored keyed hash of the normalised address `email`.
pub(crate) fn address_hash(server_key: &[u8], email: &str) -> String {
	let mut mac = derived(server_key, b"openbudget-email-address-v1");
	mac.update(email.as_bytes());
	hex(mac)
}

/// The key that seals stored addresses, as `secret_box` takes it.
fn address_key(server_key: &[u8]) -> String {
	let mac = derived(server_key, b"openbudget-email-address-seal-v1");
	STANDARD.encode(mac.finalize().into_bytes())
}

fn token_hash(token: &str) -> String {
	BackendState::sha256_hex(token.as_bytes())
}

/// Whether the address has no wrong guesses left for `kind` in the current
/// window, so a new code could not be checked.
pub(crate) async fn guesses_spent(state: &BackendState, kind: &str, email: &str) -> Result<bool, ApiError> {
	let email_hash = address_hash(&state.signing_key[..], email);
	let now = Utc::now();
	Ok(AuthEmailGuess::query()
		.filter(|g| g.email_hash.eq(email_hash) & g.kind.eq(kind.to_owned()))
		.first(&state.db)
		.await?
		.is_some_and(|g| g.failures >= GUESS_BUDGET && g.window_ends_at > now))
}

/// Stores a code that was just sent, cancelling the address's earlier
/// unmatched codes of `kind` and removing expired requests, and returns the
/// request ID.
pub(crate) async fn store(
	state: &BackendState,
	kind: &str,
	email: &str,
	code: &str,
) -> Result<Uuid, ApiError> {
	let now = Utc::now();
	let expires_at = now + Duration::minutes(TTL_MINUTES);
	let email_hash = address_hash(&state.signing_key[..], email);
	AuthEmailCode::query()
		.filter(|row| row.expires_at.lte(now))
		.delete(&state.db)
		.await?;
	AuthEmailGuess::query()
		.filter(|g| g.window_ends_at.lte(now))
		.delete(&state.db)
		.await?;
	AuthEmailCode::query()
		.filter(|row| {
			row.email_hash.eq(email_hash.clone()) & row.kind.eq(kind.to_owned()) & row.finish_hash.is_null()
		})
		.delete(&state.db)
		.await?;
	let sealed = crate::secret_box::seal(email, &address_key(&state.signing_key[..]))
		.map_err(|_| ApiError::internal("Could not store the code."))?;
	// The hash binds the row's ID, which the insert assigns: store a
	// placeholder that matches no code, then set the real hash.
	let row = NewAuthEmailCode {
		kind: kind.to_owned(),
		email_hash: email_hash.clone(),
		email_sealed: format!("{}:{}", sealed.ciphertext, sealed.nonce),
		code_hash: String::new(),
		attempts: 0,
		finish_hash: None,
		expires_at,
	}
	.insert(&state.db)
	.await?;
	let id = row.id.uuid();
	AuthEmailCode::update()
		.filter(|r| r.id.eq(row.id))
		.set(|r| r.code_hash, code_hash(&state.signing_key[..], id, kind, code))
		.run(&state.db)
		.await?;
	// The address's guess count, so a check finds it to lock. Another
	// request may have made it first; the check makes one if it is gone.
	let _ = NewAuthEmailGuess {
		kind: kind.to_owned(),
		email_hash,
		failures: 0,
		window_ends_at: expires_at,
	}
	.insert(&state.db)
	.await;
	Ok(id)
}

/// Checks `code` against request `id` of `kind`, counting the guess against
/// the request and, when wrong, against its address.
pub(crate) async fn check(
	state: &BackendState,
	id: Uuid,
	kind: &str,
	code: &str,
) -> Result<Checked, ApiError> {
	let key: Id<AuthEmailCode> = Id::from_uuid(id);
	let now = Utc::now();
	let tx = state.db.begin().await?;
	lock_request(&tx, key).await?;
	let Some(row) = AuthEmailCode::query()
		.filter(|r| r.id.eq(key) & r.kind.eq(kind.to_owned()))
		.first(&tx)
		.await?
	else {
		return Ok(Checked::Unknown);
	};
	let checked = if now > row.expires_at {
		remove(&tx, key).await?;
		Checked::Expired
	} else if row.finish_hash.is_some() {
		Checked::Used
	} else if row.attempts >= MAX_ATTEMPTS {
		remove(&tx, key).await?;
		Checked::Exhausted
	} else {
		let guess = lock_guesses(&tx, &row.email_hash, kind, row.expires_at).await?;
		let window_open = guess.window_ends_at > now && guess.failures > 0;
		if window_open && guess.failures >= GUESS_BUDGET {
			Checked::Limited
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
			} else {
				let (failures, window_ends_at) = if window_open {
					(guess.failures + 1, guess.window_ends_at)
				} else {
					(1, now + Duration::hours(GUESS_WINDOW_HOURS))
				};
				AuthEmailGuess::update()
					.filter(|g| g.id.eq(guess.id))
					.set(|g| g.failures, failures)
					.set(|g| g.window_ends_at, window_ends_at)
					.run(&tx)
					.await?;
				if row.attempts + 1 >= MAX_ATTEMPTS {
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
			}
		}
	};
	tx.commit().await?;
	Ok(checked)
}

/// Locks the guess count of an address and kind, after the request's lock,
/// making it if it is gone.
async fn lock_guesses(
	tx: &Tx,
	email_hash: &str,
	kind: &str,
	code_expires_at: chrono::DateTime<Utc>,
) -> Result<AuthEmailGuess, ApiError> {
	if tx.dialect() == Dialect::Postgres {
		tx.execute(Statement {
			sql: "SELECT id FROM \"email_code_guess\" WHERE email_hash = $1 AND kind = $2 FOR UPDATE".into(),
			args: vec![
				openbudget_db::Value::Text(email_hash.to_owned()),
				openbudget_db::Value::Text(kind.to_owned()),
			],
		})
		.await?;
	}
	let found = AuthEmailGuess::query()
		.filter(|g| g.email_hash.eq(email_hash.to_owned()) & g.kind.eq(kind.to_owned()))
		.first(tx)
		.await?;
	if let Some(found) = found {
		return Ok(found);
	}
	// A concurrent check that made it first fails this one's insert, and
	// the guess is not compared.
	Ok(NewAuthEmailGuess {
		kind: kind.to_owned(),
		email_hash: email_hash.to_owned(),
		failures: 0,
		window_ends_at: code_expires_at,
	}
	.insert(tx)
	.await?)
}

/// Makes guesses on one request take turns. PostgreSQL locks the request's
/// row; SQLite serialises writers, so its write lock is reserved.
async fn lock_request(tx: &Tx, key: Id<AuthEmailCode>) -> Result<(), ApiError> {
	let statement = if tx.dialect() == Dialect::Postgres {
		Statement {
			sql: "SELECT id FROM \"email_code\" WHERE id = $1 FOR UPDATE".into(),
			args: vec![openbudget_db::Value::Uuid(key.uuid())],
		}
	} else {
		Statement {
			sql: "UPDATE \"email_code\" SET id = id WHERE 0".into(),
			args: vec![],
		}
	};
	tx.execute(statement).await?;
	Ok(())
}

/// An address a finish token proved, with the used token's row.
pub(crate) struct Proof {
	pub(crate) email: String,
	row: AuthEmailCode,
}

impl Proof {
	/// Lets the same token finish the flow again until it expires: the
	/// password was refused, so nothing came of it.
	pub(crate) async fn give_back(self, state: &BackendState) -> Result<(), ApiError> {
		NewAuthEmailCode {
			kind: self.row.kind,
			email_hash: self.row.email_hash,
			email_sealed: self.row.email_sealed,
			code_hash: self.row.code_hash,
			attempts: self.row.attempts,
			finish_hash: self.row.finish_hash,
			expires_at: self.row.expires_at,
		}
		.insert(&state.db)
		.await?;
		Ok(())
	}
}

/// Uses a finish token of `kind` once and returns the address it proved.
pub(crate) async fn finish(
	state: &BackendState,
	kind: &str,
	token: &str,
) -> Result<Option<Proof>, ApiError> {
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
	let (ciphertext, nonce) = row
		.email_sealed
		.split_once(':')
		.ok_or_else(|| ApiError::internal("Could not read the stored address."))?;
	let email = crate::secret_box::open(ciphertext, nonce, &address_key(&state.signing_key[..]))
		.map_err(|_| ApiError::internal("Could not read the stored address."))?;
	Ok(Some(Proof { email, row }))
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
