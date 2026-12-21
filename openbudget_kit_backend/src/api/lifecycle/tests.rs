//! Account deletion and export, through the real HTTP router.
//!
//! [`deletion`] ports the earlier server's `account_deletion_test` and adds
//! the native guarantees (one transaction, retries, shared budgets, files).
//! [`export`] covers the signed link and the streamed document. The races
//! run for real on PostgreSQL in [`postgres`], under `history-rehearsal`;
//! in-memory SQLite runs one writer at a time, so the SQLite tests here
//! prove sequential outcomes and are named so.

mod deletion;
mod export;
#[cfg(feature = "history-rehearsal")]
mod postgres;

use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Db;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;
use tower::ServiceExt;

use crate::api::state::BackendState;

pub(super) const AUTH_REQUIRED: &str = "AuthenticationRequiredException";
pub(super) const VALIDATION: &str = "ValidationException";
/// Base64 of 32 bytes, the earlier test's Plaid sealing key.
pub(super) const PLAID_KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

/// A refused RPC: its status, exception class and message.
#[derive(Debug)]
pub(super) struct Refusal {
	pub status: StatusCode,
	pub code: String,
	pub message: String,
}

pub(super) async fn new_state() -> BackendState {
	state_in(openbudget_db::open_in_memory().await.expect("in-memory db"), |_| None)
}

/// A state over `db` whose provider settings come from `settings`.
pub(super) fn state_in(
	db: Db,
	settings: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
) -> BackendState {
	BackendState::new_with_providers(
		db,
		"https://app.openbudget.test",
		b"account-lifecycle-test-key",
		None,
		settings,
	)
	.expect("state")
}

/// A person who signed up with a password, with a session.
#[derive(Clone)]
pub(super) struct Person {
	pub user: Id<AuthAccount>,
	pub token: String,
}

pub(super) async fn sign_up(state: &BackendState) -> Person {
	let address = format!("person-{}@openbudget.test", uuid::Uuid::new_v4().simple());
	let auth = crate::api::auth::register_email_password(
		state,
		&address,
		"SyntheticPassphrase1!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.expect("register");
	let user = state.resolve_user_token(&auth.token).await.expect("token");
	Person {
		user,
		token: auth.token,
	}
}

/// One RPC through the router, as `token` (or signed out).
pub(super) async fn rpc(
	state: &BackendState,
	token: Option<&str>,
	endpoint: &str,
	method: &str,
	args: Value,
) -> Result<Value, Refusal> {
	let mut request = Request::post(format!("/{endpoint}/{method}"))
		.header(header::CONTENT_TYPE, "application/json")
		.header(header::ACCEPT, "application/json");
	if let Some(token) = token {
		request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
	}
	let response = crate::api::router::<()>(state.clone())
		.oneshot(request.body(Body::from(args.to_string())).expect("request"))
		.await
		.expect("response");
	let status = response.status();
	let bytes = to_bytes(response.into_body(), usize::MAX)
		.await
		.expect("body");
	let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
	if status == StatusCode::OK {
		Ok(body)
	} else {
		Err(Refusal {
			status,
			code: body["code"].as_str().unwrap_or_default().to_owned(),
			message: body["message"].as_str().unwrap_or_default().to_owned(),
		})
	}
}

/// Asserts a successful RPC and answers its body.
#[track_caller]
pub(super) fn ok(result: Result<Value, Refusal>) -> Value {
	match result {
		Ok(value) => value,
		Err(refusal) => panic!("refused: {refusal:?}"),
	}
}

/// A GET through the router: status, headers and the whole body.
pub(super) async fn get(state: &BackendState, path: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
	let response = crate::api::router::<()>(state.clone())
		.oneshot(Request::get(path).body(Body::empty()).expect("request"))
		.await
		.expect("response");
	let status = response.status();
	let headers = response.headers().clone();
	let bytes = to_bytes(response.into_body(), usize::MAX)
		.await
		.expect("body");
	(status, headers, bytes.to_vec())
}

/// A budget created through the RPCs, like the earlier test's `createBook`:
/// a checking account with an opening balance, a category and an envelope.
pub(super) async fn create_book(state: &BackendState, person: &Person, name: &str, kind: &str) -> Value {
	let entity = ok(rpc(
		state,
		Some(&person.token),
		"entity",
		"create",
		json!({
			"name": name,
			"kind": kind,
			"countryCode": "GB",
			"baseCurrencyCode": "GBP",
			"timeZone": "Europe/London",
		}),
	)
	.await);
	let entity_id = entity["id"].as_str().expect("entity id").to_owned();
	ok(rpc(
		state,
		Some(&person.token),
		"account",
		"create",
		json!({
			"entityId": entity_id,
			"name": "Checking",
			"kind": "checking",
			"currencyCode": "GBP",
			"onBudget": true,
			"openingBalanceMinor": 100_000,
		}),
	)
	.await);
	let category = ok(rpc(
		state,
		Some(&person.token),
		"category",
		"create",
		json!({"entityId": entity_id, "name": "Everyday"}),
	)
	.await);
	ok(rpc(
		state,
		Some(&person.token),
		"envelope",
		"create",
		json!({"categoryId": category["id"], "name": "Groceries"}),
	)
	.await);
	entity
}

/// The id of a JSON row as a typed id.
#[track_caller]
pub(super) fn id_of<T>(row: &Value) -> Id<T> {
	let raw = row["id"].as_str().unwrap_or_else(|| panic!("id in {row}"));
	Id::from_uuid(uuid::Uuid::parse_str(raw).expect("uuid"))
}

/// Whether the sign-in account still exists.
pub(super) async fn account_exists(state: &BackendState, user: Id<AuthAccount>) -> bool {
	AuthAccount::query()
		.filter(|a| a.id.eq(user))
		.count(&state.db.system("account-lifecycle-test"))
		.await
		.expect("count")
		> 0
}
