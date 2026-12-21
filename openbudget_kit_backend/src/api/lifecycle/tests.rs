//! Account deletion and export, through the real HTTP router.
//!
//! [`deletion`] ports the earlier server's `account_deletion_test` and adds
//! the native guarantees (one transaction, retries, shared budgets, files).
//! [`export`] covers the signed link and the streamed document. The races
//! run for real on PostgreSQL in [`postgres`], under `history-rehearsal`;
//! in-memory SQLite runs one writer at a time, so the SQLite tests here
//! prove sequential outcomes and are named so.

mod budget;
mod deletion;
mod export;
mod export_contents;
mod guards;
mod self_serve;
#[cfg(feature = "history-rehearsal")]
mod postgres;

use std::sync::Arc;
use std::sync::Mutex;

use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Db;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewPlaidConnection;
use openbudget_db::PlaidConnection;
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

/// A state over `db` whose provider settings come from `settings`, with
/// self-serve deletion on unless `settings` names it.
pub(super) fn state_in(
	db: Db,
	settings: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
) -> BackendState {
	BackendState::new_with_providers(
		db,
		"https://app.openbudget.test",
		b"account-lifecycle-test-key",
		None,
		with_self_serve(settings),
	)
	.expect("state")
}

/// `settings`, with [`super::SELF_SERVE_ACCOUNT_DELETION`] `true` unless it
/// says otherwise.
pub(super) fn with_self_serve(
	settings: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
) -> impl Fn(&str) -> Option<String> + Send + Sync + 'static {
	move |name| {
		settings(name).or_else(|| (name == super::SELF_SERVE_ACCOUNT_DELETION).then(|| "true".to_owned()))
	}
}

/// A person who signed up with a password, with a session.
#[derive(Clone)]
pub(super) struct Person {
	pub user: Id<AuthAccount>,
	pub token: String,
	pub email: String,
}

pub(super) async fn sign_up(state: &BackendState) -> Person {
	let address = format!("person-{}@openbudget.test", uuid::Uuid::new_v4().simple());
	let auth = crate::api::auth::register_email_password(
		state,
		&address,
		PASSWORD,
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.expect("register");
	let user = state.resolve_user_token(&auth.token).await.expect("token");
	Person {
		user,
		token: auth.token,
		email: address,
	}
}

/// The password every [`sign_up`] person uses.
pub(super) const PASSWORD: &str = "SyntheticPassphrase1!";

/// `person`'s session as the library resolves it, with when it signed in.
pub(super) async fn signed_in(state: &BackendState, person: &Person) -> leptoskit_auth::SignedIn {
	state
		.auth
		.resolve(&leptoskit_auth::SessionToken::new(person.token.as_str()))
		.await
		.expect("resolve")
		.expect("signed in")
}

/// Moves every session of `person`'s sign-in `minutes` into the past. The
/// library keeps its session table's writes to itself, so this is SQL.
pub(super) async fn signed_in_minutes_ago(state: &BackendState, person: &Person, minutes: i64) {
	use openbudget_db::Connection;
	use openbudget_db::Read;
	use openbudget_db::Statement;
	use openbudget_db::Value as Sql;

	let system = &state.db;
	let table = if state.db.dialect() == openbudget_db::Dialect::Postgres {
		"\"auth\".\"sessions\"".to_owned()
	} else {
		let rows = system
			.fetch(Statement {
				sql: "SELECT name FROM sqlite_master WHERE type='table' AND name LIKE '%sessions' \
				      AND name LIKE '%auth%'"
					.into(),
				args: vec![],
			})
			.await
			.expect("session table");
		let [row] = rows.as_slice() else {
			panic!("one session table: {rows:?}");
		};
		let Sql::Text(name) = &row[0] else {
			panic!("a table name: {row:?}");
		};
		format!("\"{name}\"")
	};
	system
		.execute(Statement {
			sql: format!("UPDATE {table} SET \"authenticated_at\" = $1 WHERE \"account_id\" = $2"),
			args: vec![
				Sql::Timestamp(chrono::Utc::now() - chrono::Duration::minutes(minutes)),
				Sql::Uuid(person.user.uuid()),
			],
		})
		.await
		.expect("age the sign-in");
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

/// A local Plaid stand-in that records the body of each `/item/remove`.
pub(super) async fn plaid_server() -> (String, Arc<Mutex<Vec<String>>>) {
	let removals = Arc::new(Mutex::new(Vec::new()));
	let seen = removals.clone();
	let app = axum::Router::new().route(
		"/item/remove",
		axum::routing::post(move |body: String| {
			let seen = seen.clone();
			async move {
				seen.lock().unwrap().push(body);
				axum::Json(json!({}))
			}
		}),
	);
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let address = listener.local_addr().unwrap();
	tokio::spawn(async move {
		axum::serve(listener, app).await.unwrap();
	});
	(format!("http://{address}"), removals)
}

/// A state over in-memory SQLite whose Plaid settings point at `base`.
pub(super) async fn plaid_state(base: String) -> BackendState {
	plaid_state_in(openbudget_db::open_in_memory().await.unwrap(), base)
}

/// A state over `db` whose Plaid settings point at `base`.
pub(super) fn plaid_state_in(db: Db, base: String) -> BackendState {
	state_in(db, move |name| match name {
		"PLAID_CLIENT_ID" => Some("test-client".into()),
		"PLAID_SECRET" => Some("test-secret".into()),
		"PLAID_BASE_URL" => Some(base.clone()),
		"PLAID_TOKEN_ENCRYPTION_KEY" => Some(PLAID_KEY.into()),
		_ => None,
	})
}

/// A second Plaid item whose token the server can actually open.
pub(super) async fn add_linked_item(state: &BackendState, entity: Id<Entity>, token: &str) -> PlaidConnection {
	let sealed = crate::secret_box::seal(token, PLAID_KEY).unwrap();
	NewPlaidConnection {
		entity_id: entity,
		plaid_item_id: format!("item-linked-{}", uuid::Uuid::new_v4()),
		access_token_ciphertext: Some(sealed.ciphertext),
		access_token_nonce: Some(sealed.nonce),
		plaid_institution_id: None,
		institution_name: None,
		transactions_cursor: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.unwrap()
}

