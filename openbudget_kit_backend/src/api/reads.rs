//! Kept answers to reads of a budget, and other shared parts of the read
//! path.
//!
//! People, their other devices and AI apps ask for the same screens again
//! and again while the budget has not changed. A read listed in [`scope`] is
//! answered from memory when the budget's change counters
//! (`openbudget_db::changes`) are still the ones it was built from. One
//! statement reads those counters and the caller's role from the database
//! for every request, so an answer is never older than the last committed
//! write, on any server, and someone removed from a budget gets nothing.
//!
//! The counters cover the budget's own rows, and the same statement reads the
//! one setting of the caller's that reports go by, their currency. A handler
//! that also reads something else, such as exchange rates or a budget the
//! request does not name, calls [`reads_elsewhere`], and that answer is not
//! kept.
//!
//! Some answers depend on today's date in the budget's time zone. Every time
//! zone's midnight falls on a quarter hour of UTC, so no answer is kept past
//! the quarter hour it was built in.

use std::cell::Cell;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::time::Instant;

use axum::body::Body;
use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::Response;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Dialect;
use openbudget_db::Id;
use openbudget_db::Tx;
use serde_json::Value;
use sha2::Digest;
use sha2::Sha256;
use uuid::Uuid;

use crate::api::budget::BudgetVersion;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::state::BackendState;
use crate::api::state::parse_id;
use crate::api::state::serves_connection;

/// Most bytes of answers kept at once.
const MOST_BYTES: usize = 32 * 1024 * 1024;

/// A larger answer is not kept, so one cannot push out all the others.
const LARGEST: usize = 2 * 1024 * 1024;

/// What an entry costs beside its body.
const ENTRY: usize = 256;

/// Ends a transaction that only read. PostgreSQL has nothing left to say
/// about it, so the reply does not wait for that round trip: the connection
/// goes back to the pool when the commit answers. Dropping the transaction
/// instead would close its connection.
pub(super) async fn finish(tx: Tx) -> Result<(), ApiError> {
	if tx.dialect() == Dialect::Postgres {
		tokio::spawn(tx.commit());
	} else {
		tx.commit().await?;
	}
	Ok(())
}

/// Which budgets' counters an answer depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
	/// The one the request names in `entityId`.
	Named,
	/// Every budget the caller can open.
	Every,
}

/// The reads whose answers may be kept: everything they read is covered by
/// the counters, or they say otherwise through [`reads_elsewhere`].
fn scope(endpoint: &str, method: &str) -> Option<Scope> {
	match (endpoint, method) {
		("entity", "listSummaries") | ("report", "netWorth" | "netWorthHistory") => Some(Scope::Every),
		(
			"account" | "category" | "envelope" | "envelopeGoal" | "payee" | "transaction" | "transactionRule",
			"list",
		)
		| ("transactionRule", "suggest")
		| ("payee", "stats")
		| ("budget", "getMonth" | "open" | "listTemplates")
		| ("report", "spending" | "monthSummaries" | "ageOfMoney")
		| ("ledger", "listAccounts" | "listJournals" | "trialBalance") => Some(Scope::Named),
		_ => None,
	}
}

/// Whether a method's answers may be kept, which only a read's may.
pub(super) fn keeps(endpoint: &str, method: &str) -> bool {
	scope(endpoint, method).is_some()
}

tokio::task_local! {
	static ELSEWHERE: Cell<bool>;
}

/// Says that the answer being built depends on something outside its
/// budget's change counters, so it must not be kept.
pub(super) fn reads_elsewhere() {
	let _ = ELSEWHERE.try_with(|elsewhere| elsewhere.set(true));
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
	user: Uuid,
	endpoint: &'static str,
	method: String,
	lkw: bool,
	request: [u8; 32],
}

#[derive(Clone)]
struct Kept {
	/// The budgets, the caller's role on each and their counters.
	version: Vec<BudgetVersion>,
	/// The quarter hour the answer was built in.
	quarter: i64,
	kind: HeaderValue,
	body: Bytes,
	used: Instant,
}

#[derive(Default)]
struct Shelf {
	answers: HashMap<Key, Kept>,
	bytes: usize,
	#[cfg(test)]
	hits: usize,
}

impl Shelf {
	fn remove(&mut self, key: &Key) {
		if let Some(kept) = self.answers.remove(key) {
			self.bytes -= kept.body.len() + ENTRY;
		}
	}

	/// Makes room by forgetting the least recently used, a quarter of the
	/// shelf at a time so a full one is not sorted for every new answer.
	fn make_room(&mut self, bytes: usize) {
		if self.bytes + bytes <= MOST_BYTES {
			return;
		}
		let mut by_use: Vec<(Instant, Key)> = self.answers.iter().map(|(key, kept)| (kept.used, key.clone())).collect();
		by_use.sort_unstable_by_key(|(used, _)| *used);
		for (_, key) in by_use {
			if self.bytes + bytes <= MOST_BYTES / 4 * 3 {
				break;
			}
			self.remove(&key);
		}
	}
}

/// The kept answers, shared by every request.
#[derive(Clone, Default)]
pub(super) struct KeptAnswers(Arc<Mutex<Shelf>>);

impl KeptAnswers {
	fn shelf(&self) -> MutexGuard<'_, Shelf> {
		self.0.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// Forgets everything kept for a deleted account.
	pub(super) fn forget(&self, user: Id<AuthAccount>) {
		let mut shelf = self.shelf();
		let theirs: Vec<Key> = shelf.answers.keys().filter(|key| key.user == user.uuid()).cloned().collect();
		for key in theirs {
			shelf.remove(&key);
		}
	}

	fn find(&self, key: &Key, version: &[BudgetVersion], quarter: i64) -> Option<Kept> {
		let mut shelf = self.shelf();
		let kept = shelf.answers.get_mut(key)?;
		if kept.version != version || kept.quarter != quarter {
			shelf.remove(key);
			return None;
		}
		kept.used = Instant::now();
		let kept = kept.clone();
		#[cfg(test)]
		{
			shelf.hits += 1;
		}
		Some(kept)
	}

	fn keep(&self, key: Key, kept: Kept) {
		let bytes = kept.body.len() + ENTRY;
		let mut shelf = self.shelf();
		shelf.remove(&key);
		shelf.make_room(bytes);
		shelf.bytes += bytes;
		shelf.answers.insert(key, kept);
	}

	#[cfg(test)]
	pub(super) fn hits(&self) -> usize {
		self.shelf().hits
	}
}

fn quarter_hour() -> i64 {
	chrono::Utc::now().timestamp().div_euclid(15 * 60)
}

/// Answers one RPC from memory if it may be, and otherwise through `work`,
/// keeping the answer when it may be kept.
pub(super) async fn answer(
	state: &BackendState,
	endpoint: &'static str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
	work: impl Future<Output = Result<Response, ApiError>>,
) -> Result<Response, ApiError> {
	let Some(scope) = scope(endpoint, method).filter(|_| !serves_connection()) else {
		return work.await;
	};
	// Any refusal is the handler's to word, so what fails here goes on to it.
	let Ok(user) = state.authenticate(headers).await else {
		return work.await;
	};
	let named = match scope {
		Scope::Every => None,
		Scope::Named => {
			let args: Value = decode_body(headers, body).unwrap_or_default();
			let id = args.get("query").unwrap_or(&args)["entityId"].as_str().unwrap_or_default().to_owned();
			let Ok(id) = parse_id(&id, "entityId") else {
				return work.await;
			};
			Some(id)
		}
	};
	// Read before the handler takes its snapshot. A write between the two
	// leaves the answer under counters that no longer stand, never the
	// reverse.
	let quarter = quarter_hour();
	// Someone without a role now gets whatever the handler says, and it is
	// not kept: its own check may still go by a role a few seconds old.
	let version = match super::budget::versions(state, user, named).await {
		Ok(version) if !version.is_empty() && version.iter().all(BudgetVersion::readable) => version,
		_ => return work.await,
	};
	let mut request = Sha256::new();
	request.update(headers.get(header::CONTENT_TYPE).map(HeaderValue::as_bytes).unwrap_or_default());
	request.update([0]);
	request.update(body);
	let key = Key {
		user: user.uuid(),
		endpoint,
		method: method.to_owned(),
		lkw: WireFormat::negotiate(headers) == WireFormat::Lkw,
		request: request.finalize().into(),
	};
	if let Some(kept) = state.kept_answers.find(&key, &version, quarter) {
		return Ok(reply(kept.kind, kept.body));
	}

	let (answer, elsewhere) = ELSEWHERE
		.scope(Cell::new(false), async {
			let answer = work.await;
			(answer, ELSEWHERE.with(Cell::get))
		})
		.await;
	let answer = answer?;
	let kind = answer.headers().get(header::CONTENT_TYPE).cloned();
	let (StatusCode::OK, Some(kind), false) = (answer.status(), kind, elsewhere) else {
		return Ok(answer);
	};
	let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
		.await
		.map_err(|error| ApiError::internal(error.to_string()))?;
	if body.len() <= LARGEST {
		state.kept_answers.keep(key, Kept {
			version,
			quarter,
			kind: kind.clone(),
			body: body.clone(),
			used: Instant::now(),
		});
	}
	Ok(reply(kind, body))
}

/// The headers `codec::encode_response` gives.
fn reply(kind: HeaderValue, body: Bytes) -> Response {
	let mut response = Response::new(Body::from(body));
	response.headers_mut().insert(header::CONTENT_TYPE, kind);
	response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	response
}

#[cfg(test)]
mod tests;
