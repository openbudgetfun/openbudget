use chrono::Duration;
use openbudget_db::*;
use serde_json::Value;
use uuid::Uuid;

use super::*;

mod builder;
mod crypto_tests;
mod fx_tests;
mod history;
mod periods;
mod plan_tests;
mod worth_tests;

fn day(s: &str) -> Day {
	s.parse().unwrap()
}
fn now() -> Time {
	"2026-06-15T12:00:00Z".parse().unwrap()
}
fn values(rows: &Value, key: &str) -> Value {
	Value::Array(
		rows.as_array()
			.unwrap()
			.iter()
			.map(|r| r[key].clone())
			.collect(),
	)
}

async fn state(key: bool) -> BackendState {
	BackendState::new_with_providers(
		open_in_memory().await.unwrap(),
		"https://app.openbudget.test",
		b"synthetic-reports-test-signing-key",
		None,
		move |name| {
			match name {
				"CURRENCY_API_KEY" if key => Some("key".into()),
				"CURRENCY_API_BASE_URL" => Some("https://example.test/v3/".into()),
				_ => None,
			}
		},
	)
	.unwrap()
}

async fn user(db: &Db) -> User {
	let uuid = Uuid::new_v4();
	db.execute(Statement {
		sql: "INSERT INTO auth_accounts(id,created_at) VALUES (?1,?2)".into(),
		args: vec![
			openbudget_db::Value::Uuid(uuid),
			openbudget_db::Value::Timestamp(now()),
		],
	})
	.await
	.unwrap();
	Id::from_uuid(uuid)
}
async fn entity(db: &Db, owner_id: User, n: i32) -> Entity {
	NewEntity {
		owner_id,
		name: format!("Book {n}"),
		kind: "individual".into(),
		base_currency_code: "USD".into(),
		country_code: "US".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: n,
		archived_at: None,
	}
	.insert(db)
	.await
	.unwrap()
}

struct Book {
	state: BackendState,
	user: User,
	e: Entity,
}
impl Book {
	async fn new() -> Self {
		let state = state(false).await;
		let user = user(&state.db).await;
		let e = entity(&state.db, user, 0).await;
		Self { state, user, e }
	}

	fn db(&self) -> &Db {
		&self.state.db
	}

	async fn foreign(&self) -> Entity {
		entity(self.db(), user(self.db()).await, 9).await
	}

	async fn account(&self, e: &Entity, kind: &str, code: &str, n: i64) -> Account {
		let valuation = matches!(kind, "crypto" | "property");
		NewAccount {
			entity_id: e.id,
			name: format!("{code} {kind}"),
			kind: kind.into(),
			currency_code: code.into(),
			balance_source: if valuation {
				"valuations"
			} else {
				"transactions"
			}
			.into(),
			balance_minor: n,
			on_budget: !valuation,
			institution_id: None,
			plaid_connection_id: None,
			plaid_account_id: None,
			reported_balance_minor: None,
			reported_balance_at: None,
			ledger_account_id: None,
			reconciled_through_date: None,
			note: None,
			sort_order: 0,
			closed_at: None,
		}
		.insert(self.db())
		.await
		.unwrap()
	}

	async fn cash(&self, code: &str, n: i64) -> Account {
		self.account(&self.e, "checking", code, n).await
	}

	async fn value(&self, a: &Account, d: &str, n: i64) -> AccountValuation {
		NewAccountValuation {
			account_id: a.id,
			valuation_date: midnight(day(d)),
			value_minor: n,
			source: "manual".into(),
			note: None,
		}
		.insert(self.db())
		.await
		.unwrap()
	}

	async fn movement(&self, a: &Account, d: &str, n: i64) -> Transaction {
		let date = midnight(day(d));
		NewTransaction {
			entity_id: a.entity_id,
			account_id: a.id,
			date,
			amount_minor: n,
			base_amount_minor: n,
			fx_rate: "1".into(),
			fx_rate_date: date,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "cleared".into(),
			flag: None,
			payee_id: None,
			description: "Seed".into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(self.db())
		.await
		.unwrap()
	}

	async fn rates(&self, d: &str, extra: &[(&str, &str)]) {
		seed(
			self.db(),
			d,
			"USD",
			"1",
			midnight(day(d)) + Duration::hours(2),
		)
		.await;
		for &(c, r) in extra {
			seed(self.db(), d, c, r, midnight(day(d)) + Duration::hours(2)).await
		}
	}

	async fn rpc(&self, method: &str, mut args: Value) -> Result<Value> {
		if args["entityId"].is_null() {
			args["entityId"] = json!(self.e.id.to_string());
		}
		let response = Box::pin(call(
			&self.state,
			self.user,
			"report",
			method,
			WireFormat::Json,
			&args,
			now(),
		))
		.await?
		.unwrap();
		let body = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		Ok(serde_json::from_slice(&body).unwrap())
	}

	async fn read(&self, method: &str, args: Value) -> Value {
		self.rpc(method, args).await.unwrap()
	}

	async fn current(&self) -> Value {
		self.read("netWorth", json!({"currencyCode":"USD"})).await
	}

	async fn settings(&self, code: &str) {
		NewUserSettings {
			user_id: self.user,
			reporting_currency_code: code.into(),
			private_guide: false,
		}
		.insert(self.db())
		.await
		.unwrap();
	}
}
async fn seed(db: &Db, d: &str, c: &str, r: &str, fetched_at: Time) {
	NewFxRate {
		rate_date: midnight(day(d)),
		currency_code: c.into(),
		rate: r.into(),
		provider: "currencyapi".into(),
		fetched_at,
	}
	.insert(db)
	.await
	.unwrap();
}

// The unified router builds a large dispatcher future in debug builds.
// Keep that stack allocation local to the full HTTP integration tests.
async fn request(app: axum::Router, req: axum::http::Request<axum::body::Body>) -> Response {
	use tower::ServiceExt;

	let runtime = tokio::runtime::Handle::current();
	let (send, receive) = tokio::sync::oneshot::channel();
	let thread = std::thread::Builder::new()
		.stack_size(8 * 1024 * 1024)
		.spawn(move || {
			let response = runtime.block_on(app.oneshot(req)).unwrap();
			send.send(response).unwrap();
		})
		.unwrap();
	let response = receive.await.unwrap();
	thread.join().unwrap();
	response
}

async fn anonymous(endpoint: &str, method: &str) {
	let app = crate::api::router::<()>(state(false).await);
	let req = axum::http::Request::post(format!("/{endpoint}/{method}"))
		.body(axum::body::Body::empty())
		.unwrap();
	let response = request(app, req).await;
	assert_eq!(response.status(), axum::http::StatusCode::UNAUTHORIZED);
	let body = axum::body::to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(
		serde_json::from_slice::<Value>(&body).unwrap()["code"],
		"AuthenticationRequiredException"
	);
}

#[tokio::test]
async fn authenticated_wire_round_trip() {
	use crate::api::codec::encode_lkw_bytes;
	let state = state(false).await;
	let auth = crate::api::auth::register_email_password(
		&state,
		"reports@example.test",
		"SyntheticPassphrase1!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	let owner = parse_id(&auth.auth_user_id, "owner").unwrap();
	let e = entity(&state.db, owner, 0).await;
	let id = e.id.to_string();
	let app = crate::api::router::<()>(state);
	for (path, args) in [
		(
			"/report/netWorth",
			json!({"entityIds":[id],"currencyCode":"USD"}),
		),
		(
			"/report/netWorthHistory",
			json!({"entityIds":[id],"fromDate":"2024-02-01T00:00:00.000Z","toDate":"2024-03-03T00:00:00.000Z","granularity":"month"}),
		),
		("/report/ageOfMoney", json!({"entityId":id})),
		(
			"/report/cryptoBreakdown",
			json!({"entityId":id,"grouping":"byAsset"}),
		),
		(
			"/report/spending",
			json!({"entityId":id,"fromMonth":202403,"toMonth":202404,"grouping":"category","byMonth":true}),
		),
		(
			"/report/monthSummaries",
			json!({"entityId":id,"fromMonth":202403,"toMonth":202404}),
		),
		(
			"/fxRate/quote",
			json!({"fromCurrencyCode":"USD","toCurrencyCode":"USD","date":"2024-01-01T00:00:00.000Z"}),
		),
		("/fxRate/latest", json!({})),
		("/fxRate/getRate", json!({"currencyCode":"USD"})),
		("/fxRate/list", json!({"currencyCode":"USD"})),
	] {
		let req = axum::http::Request::post(path)
			.header("Authorization", format!("Bearer {}", auth.token))
			.header("Content-Type", leptoskit_wire::CONTENT_TYPE)
			.body(axum::body::Body::from(encode_lkw_bytes(&args).unwrap()))
			.unwrap();
		let response = request(app.clone(), req).await;
		assert_eq!(response.status(), 200, "{path}");
		let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		let value = leptoskit_wire::to_json_value(&bytes).unwrap();
		match path {
			"/report/netWorth" => {
				serde_json::from_value::<openbudget_api::NetWorthView>(value).unwrap();
			}
			"/report/netWorthHistory" => {
				serde_json::from_value::<openbudget_api::NetWorthHistory>(value).unwrap();
			}
			"/report/ageOfMoney" => assert!(value.is_null()),
			"/report/cryptoBreakdown" => {
				serde_json::from_value::<openbudget_api::CryptoBreakdownView>(value).unwrap();
			}
			"/report/spending" => assert_eq!(value, json!([])),
			"/report/monthSummaries" => {
				assert_eq!(
					serde_json::from_value::<Vec<openbudget_api::BudgetSummary>>(value)
						.unwrap()
						.len(),
					2
				)
			}
			"/fxRate/quote" => {
				serde_json::from_value::<openbudget_api::FxQuoteView>(value).unwrap();
			}
			"/fxRate/latest" => {
				serde_json::from_value::<openbudget_api::FxLatestSnapshot>(value).unwrap();
			}
			_ => assert_eq!(value["rate"], "1"),
		}
	}
}

tokio::task_local! {
	static READS: std::cell::RefCell<Vec<&'static str>>;
	static WRITER: std::sync::Arc<tokio::sync::Notify>;
}
pub(super) fn record(label: &'static str) {
	let _ = READS.try_with(|r| r.borrow_mut().push(label));
}
async fn measured(future: impl Future<Output = Value>, expected: &[&str]) -> Value {
	READS
		.scope(Default::default(), async {
			let v = future.await;
			READS.with(|r| assert_eq!(r.borrow().as_slice(), expected));
			v
		})
		.await
}
pub(super) async fn competing_write() {
	if let Ok(signal) = WRITER.try_with(Clone::clone) {
		signal.notify_one();
		tokio::task::yield_now().await;
	}
}
