//! PlaidEndpoint parity plus the provider and account-deletion boundaries.
use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;
use axum::body::to_bytes;
use openbudget_db::AccountValuation;
use openbudget_db::NewEntity;
use openbudget_db::Transaction;
use uuid::Uuid;

use super::*;

#[cfg(feature = "history-rehearsal")]
mod postgres;

const KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

#[derive(Default)]
struct Fake {
	calls: Mutex<Vec<(String, Value)>>,
	replies: Mutex<VecDeque<(&'static str, Value)>>,
}
impl Fake {
	fn queue(&self, path: &'static str, response: Value) {
		self.replies.lock().unwrap().push_back((path, response))
	}

	fn exchange(&self) {
		self.queue(
			"/item/public_token/exchange",
			json!({"item_id":"item","access_token":"access-sandbox-linked"}),
		);
	}

	fn accounts(&self) {
		self.queue("/accounts/get",json!({"item":{"institution_id":"bank"},"accounts":[
 {"account_id":"a","name":"Everyday","type":"depository","balances":{"current":"91.23","iso_currency_code":"GBP"}},
 {"account_id":"b","name":"Card","type":"credit","balances":{"current":10}},
 {"account_id":"c","name":"Fund","type":"investment","balances":{"current":"20.01"}}]}));
	}
}
#[async_trait]
impl Provider for Fake {
	async fn post(&self, path: &str, body: Value) -> Result<Vec<u8>, ApiError> {
		self.calls.lock().unwrap().push((path.into(), body));
		let (expected, value) = self
			.replies
			.lock()
			.unwrap()
			.pop_front()
			.expect("unexpected provider request");
		assert_eq!(expected, path);
		if value.is_null() {
			return Err(invalid("Provider unavailable."));
		}
		Ok(value.to_string().into_bytes())
	}
}

struct Book {
	state: BackendState,
	user: Id<AuthAccount>,
	id: Id<Entity>,
	fake: Fake,
}

async fn owner(state: &BackendState) -> Id<AuthAccount> {
	let email = leptoskit_db::Email::parse(&format!("{}@openbudget.test", Uuid::new_v4())).unwrap();
	leptoskit_auth::ensure_verified_email_account(&state.db.system("plaid-test"), &email)
		.await
		.unwrap()
}

async fn budget(state: &BackendState, user: Id<AuthAccount>) -> Id<Entity> {
	NewEntity {
		owner_id: user,
		name: "Plaid Entity".into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 12,
		fiscal_year_end_day: 31,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&state.db)
	.await
	.unwrap()
	.id
}

impl Book {
	async fn new(env: &'static str) -> Self {
		Self::in_db(openbudget_db::open_in_memory().await.unwrap(), env).await
	}

	async fn in_db(db: openbudget_db::Db, env: &'static str) -> Self {
		Self::with_countries(db, env, None).await
	}

	/// A book whose server lists `countries` in `PLAID_COUNTRY_CODES`, or
	/// leaves it unset for `None`.
	async fn with_countries(
		db: openbudget_db::Db,
		env: &'static str,
		countries: Option<&'static str>,
	) -> Self {
		let state = BackendState::new_with_providers(
			db,
			"https://app.openbudget.test",
			b"synthetic-plaid-test-signing-key",
			None,
			move |name| {
				Some(
					match name {
						"PLAID_CLIENT_ID" => "test-client",
						"PLAID_SECRET" => "test-secret",
						"PLAID_TOKEN_ENCRYPTION_KEY" if !env.is_empty() => KEY,
						"PLAID_ENV" => env,
						"PLAID_COUNTRY_CODES" => countries?,
						_ => return None,
					}
					.into(),
				)
			},
		)
		.unwrap();
		let user = owner(&state).await;
		let id = budget(&state, user).await;
		Self {
			state,
			user,
			id,
			fake: Fake::default(),
		}
	}

	async fn seed(&self, entity_id: Id<Entity>, item: &str) -> PlaidConnection {
		NewPlaidConnection {
			entity_id,
			plaid_item_id: item.into(),
			institution_name: None,
			plaid_institution_id: None,
			access_token_ciphertext: Some("not-a-real-ciphertext".into()),
			access_token_nonce: Some("not-a-real-nonce".into()),
			transactions_cursor: Some("cursor-1".into()),
			sync_status: "pending".into(),
			last_synced_at: None,
			last_sync_error: None,
		}
		.insert(&self.state.db)
		.await
		.unwrap()
	}

	async fn call(&self, method: &str, mut args: Value) -> Result<Value, ApiError> {
		if args.get("entityId").is_none() {
			args["entityId"] = json!(self.id.to_string())
		}
		self.send(method, args).await
	}

	/// `args` exactly as given, without the budget `call` fills in.
	async fn send(&self, method: &str, args: Value) -> Result<Value, ApiError> {
		let response = handle(
			&self.state,
			self.user,
			method,
			WireFormat::Json,
			args,
			Some(&self.fake),
		)
		.await?;
		assert!(response.status().is_success());
		Ok(
			serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
				.unwrap(),
		)
	}

	async fn rows(&self) -> Vec<PlaidConnection> {
		PlaidConnection::query()
			.filter(|r| r.entity_id.eq(self.id))
			.all(&self.state.db)
			.await
			.unwrap()
	}
}

#[tokio::test]
async fn exchanging_a_blank_public_token_throws_validation_exception() {
	let b = Book::new("").await;
	let err = b
		.call("exchangePublicToken", json!({"publicToken":"   "}))
		.await
		.unwrap_err();
	assert_eq!(err.code, "ValidationException");
	assert_eq!(err.message, "Plaid public token is required.");
}

#[tokio::test]
async fn syncing_unknown_connection_throws_not_found() {
	let b = Book::new("").await;
	assert_eq!(
		b.call(
			"syncConnection",
			json!({"connectionId":"20000000-0000-4000-a000-000000000001"})
		)
		.await
		.unwrap_err()
		.code,
		"NotFoundException"
	);
}

#[tokio::test]
async fn removing_unknown_connection_throws_not_found() {
	let b = Book::new("").await;
	assert_eq!(
		b.call(
			"removeConnection",
			json!({"connectionId":"20000000-0000-4000-a000-000000000002"})
		)
		.await
		.unwrap_err()
		.code,
		"NotFoundException"
	);
}

#[tokio::test]
async fn syncing_or_removing_another_owners_connection_is_refused() {
	let mut b = Book::new("sandbox").await;
	let row = b.seed(b.id, "item-port-test-1").await;
	b.user = owner(&b.state).await;
	for method in ["syncConnection", "removeConnection"] {
		assert_eq!(
			b.call(method, json!({"connectionId":row.id.to_string()}))
				.await
				.unwrap_err()
				.code,
			"ForbiddenException"
		);
	}
	assert_eq!(b.rows().await.len(), 1);
}

#[tokio::test]
async fn creating_a_link_token_for_another_users_entity_is_forbidden() {
	let mut b = Book::new("sandbox").await;
	b.user = owner(&b.state).await;
	for method in [
		"createLinkToken",
		"completeLink",
		"exchangePublicToken",
		"listConnections",
		"importSandboxAccounts",
		"configured",
	] {
		assert_eq!(
			b.call(method, json!({})).await.unwrap_err().code,
			"ForbiddenException"
		);
	}
}

#[tokio::test]
async fn listing_connections_returns_only_the_entity_rows() {
	let b = Book::new("").await;
	let mine = b.seed(b.id, "item-port-list-1").await;
	b.seed(budget(&b.state, b.user).await, "item-port-list-2")
		.await;
	let rows = b.call("listConnections", json!({})).await.unwrap();
	assert_eq!(rows.as_array().unwrap().len(), 1);
	assert_eq!(rows[0]["id"], mine.id.to_string());
	assert_eq!(rows[0]["plaidItemId"], "item-port-list-1");
}

#[tokio::test]
async fn connection_payload_without_sealed_fields_decodes() {
	let b = Book::new("").await;
	let row = b.seed(b.id, "item-port-secrecy-1").await;
	assert_eq!(
		row.access_token_ciphertext.as_deref(),
		Some("not-a-real-ciphertext")
	);
	assert_eq!(row.access_token_nonce.as_deref(), Some("not-a-real-nonce"));
	assert_eq!(row.transactions_cursor.as_deref(), Some("cursor-1"));
	let rows = b.call("listConnections", json!({})).await.unwrap();
	for key in [
		"accessTokenCiphertext",
		"accessTokenNonce",
		"transactionsCursor",
	] {
		assert!(rows[0].get(key).is_none())
	}
	let decoded: Wire = serde_json::from_value(rows[0].clone()).unwrap();
	assert_eq!(decoded.plaid_item_id, "item-port-secrecy-1");
	let response = handle(
		&b.state,
		b.user,
		"listConnections",
		WireFormat::Lkw,
		json!({"entityId":b.id.to_string()}),
		None,
	)
	.await
	.unwrap();
	let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
	let result: Vec<Wire> =
		leptoskit_wire::from_bytes_with(&bytes, None, &leptoskit_wire::Limits::default(), true)
			.unwrap();
	assert_eq!(result, vec![decoded]);
}

#[tokio::test]
async fn missing_key_and_production_sandbox_fail_before_contacting_plaid() {
	for env in ["", "production", "development", "invalid"] {
		let b = Book::new(env).await;
		assert_eq!(
			b.call("importSandboxAccounts", json!({}))
				.await
				.unwrap_err()
				.code,
			"ValidationException"
		);
		assert!(b.rows().await.is_empty());
	}
}

#[tokio::test]
async fn hosted_return_is_bound_to_user_and_budget_and_exchanges_the_result() {
	let b = Book::new("sandbox").await;
	b.fake.queue(
		"/link/token/create",
		json!({"link_token":"private-link","hosted_link_url":"https://secure.plaid.com/link/test"}),
	);
	let link = b.call("createLinkToken", json!({})).await.unwrap();
	assert!(!link.to_string().contains("private-link"));
	let args = json!({"continuation":link["continuation"]});
	let other = budget(&b.state, b.user).await;
	assert!(
		b.call(
			"completeLink",
			json!({"continuation":link["continuation"],"entityId":other.to_string()})
		)
		.await
		.is_err()
	);
	b.fake.queue(
		"/link/token/get",
		json!({"link_sessions":[{"results":{"item_add_results":[{"public_token":"public-result"}]}}]}),
	);
	b.fake.exchange();
	b.fake.queue("/accounts/get", json!({"accounts":[]}));
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[],"has_more":false,"next_cursor":"cursor"}),
	);
	let linked = b.call("completeLink", args).await.unwrap();
	assert_eq!(linked["syncStatus"], "synced");
	let calls = b.fake.calls.lock().unwrap();
	assert_eq!(
		calls[0].1["hosted_link"]["completion_redirect_uri"],
		format!(
			"https://app.openbudget.test/budgets/{}/accounts?sheet=bank-return",
			b.id
		)
	);
	assert_eq!(calls[1].1["link_token"], "private-link");
	assert_eq!(calls[2].1["public_token"], "public-result");
}

/// The address `createLinkToken` asked Plaid to return to, given `args`.
async fn redirect_for(b: &Book, args: Value) -> String {
	b.fake.queue(
		"/link/token/create",
		json!({"link_token":"private-link","hosted_link_url":"https://secure.plaid.com/link/test"}),
	);
	b.call("createLinkToken", args).await.unwrap();
	let calls = b.fake.calls.lock().unwrap();
	calls.last().unwrap().1["hosted_link"]["completion_redirect_uri"]
		.as_str()
		.unwrap()
		.to_owned()
}

#[tokio::test]
async fn hosted_link_returns_to_accounts_unless_setup_asks() {
	let b = Book::new("sandbox").await;
	let accounts = format!(
		"https://app.openbudget.test/budgets/{}/accounts?sheet=bank-return",
		b.id
	);
	for args in [
		json!({}),
		json!({"returnTo":null}),
		json!({"returnTo":"accounts"}),
	] {
		assert_eq!(redirect_for(&b, args.clone()).await, accounts, "{args}");
	}
	assert_eq!(
		redirect_for(&b, json!({"returnTo":"setup"})).await,
		"https://app.openbudget.test/entities/create?step=money&bank=return"
	);
}

#[tokio::test]
async fn hosted_link_refuses_any_other_return_before_plaid() {
	let b = Book::new("sandbox").await;
	for back in [
		json!("Setup"),
		json!("budgets"),
		json!(""),
		json!(" setup"),
		json!("https://evil.example/steal"),
		json!("/entities/create?step=money"),
		json!(1),
		json!(true),
		json!({"to":"setup"}),
		json!(["setup"]),
	] {
		let err = b
			.call("createLinkToken", json!({"returnTo":back}))
			.await
			.unwrap_err();
		assert_eq!(err.code, "ValidationException", "{back}");
		assert_eq!(err.message, "returnTo must be accounts or setup.");
	}
	assert!(b.fake.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn configured_answers_without_a_budget_and_by_country() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let b = Book::with_countries(db, "sandbox", Some("US, gb")).await;
	for args in [
		json!({}),
		json!({"entityId":null,"countryCode":null}),
	] {
		assert_eq!(b.send("configured", args).await.unwrap(), json!(true));
	}
	for (code, offered) in [
		("GB", true),
		("gb", true),
		("US", true),
		("NG", false),
		("DE", false),
	] {
		assert_eq!(
			b.send("configured", json!({"countryCode":code}))
				.await
				.unwrap(),
			json!(offered),
			"{code}"
		);
	}
	for code in [json!("GBR"), json!("G"), json!("G1"), json!(""), json!(44)] {
		assert_eq!(
			b.send("configured", json!({"countryCode":code}))
				.await
				.unwrap_err()
				.code,
			"ValidationException",
			"{code}"
		);
	}

	// The country list defaults to the United States.
	let unlisted = Book::new("sandbox").await;
	for (code, offered) in [("US", true), ("GB", false)] {
		assert_eq!(
			unlisted
				.send("configured", json!({"countryCode":code}))
				.await
				.unwrap(),
			json!(offered),
			"{code}"
		);
	}

	// Without the settings linking needs, no country is offered.
	let off = Book::new("").await;
	for args in [json!({}), json!({"countryCode":"US"})] {
		assert_eq!(off.send("configured", args).await.unwrap(), json!(false));
	}
	assert!(b.fake.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn configured_for_a_budget_keeps_its_access_check() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let mut b = Book::with_countries(db, "sandbox", Some("US")).await;
	assert_eq!(b.call("configured", json!({})).await.unwrap(), json!(true));
	assert_eq!(
		b.call("configured", json!({"countryCode":"GB"}))
			.await
			.unwrap(),
		json!(false)
	);
	for id in ["", "not-a-budget"] {
		assert_eq!(
			b.send("configured", json!({"entityId":id}))
				.await
				.unwrap_err()
				.code,
			"ValidationException",
			"{id:?}"
		);
	}

	// Someone else cannot ask about this budget, with or without a country.
	b.user = owner(&b.state).await;
	for args in [json!({}), json!({"countryCode":"US"})] {
		assert_eq!(
			b.call("configured", args).await.unwrap_err().code,
			"ForbiddenException"
		);
	}
	assert_eq!(
		b.send("configured", json!({"countryCode":"US"}))
			.await
			.unwrap(),
		json!(true)
	);

	// Nobody signed in is refused before the arguments are read.
	for body in [&br#"{"countryCode":"US"}"#[..], b"{}"] {
		let err = dispatch(
			&b.state,
			"configured",
			&HeaderMap::new(),
			&Bytes::copy_from_slice(body),
		)
		.await
		.unwrap_err();
		assert_eq!(err.code, "AuthenticationRequiredException");
	}
}

fn movement(id: &str, amount: &str) -> Value {
	json!({"account_id":"a","transaction_id":id,"date":"2025-01-05","amount":amount,"iso_currency_code":"GBP","merchant_name":" Shop ","name":"Groceries"})
}

#[tokio::test]
async fn sandbox_sync_and_disconnect_preserve_history_and_cursor_boundaries() {
	let b = Book::new("sandbox").await;
	let db = &b.state.db;
	b.fake.queue(
		"/sandbox/public_token/create",
		json!({"public_token":"sandbox-public"}),
	);
	b.fake.exchange();
	b.fake.accounts();
	b.fake.queue(
		"/institutions/get_by_id",
		json!({"institution":{"name":"Example Bank"}}),
	);
	let mut pending = movement("pending", "10");
	pending["pending"] = json!(true);
	let posted = movement("posted", "1.23");
	let mut card = posted.clone();
	card["account_id"] = json!("b");
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[pending,posted,card],"has_more":true,"next_cursor":"first"}),
	);
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[posted],"has_more":false,"next_cursor":"second"}),
	);
	let link = b.call("importSandboxAccounts", json!({})).await.unwrap();
	assert_eq!(link["institutionName"], "Example Bank");
	assert!(!link.to_string().contains("access-sandbox"));
	let args = json!({"connectionId":link["id"]});
	let row = b.rows().await.pop().unwrap();
	assert_eq!(open(&row, KEY).unwrap(), "access-sandbox-linked");
	assert_eq!(row.transactions_cursor.as_deref(), Some("second"));
	assert_eq!(
		b.fake.calls.lock().unwrap()[0].1["institution_id"],
		"ins_109508"
	);
	assert_eq!(b.fake.calls.lock().unwrap()[5].1["cursor"], "first");
	assert_eq!(Transaction::query().all(db).await.unwrap().len(), 4);
	let account =
		|id: &str| Account::query().filter(|a| a.plaid_account_id.eq(Some(id.to_owned())));
	// Both are from long before the link, so what the bank says is held
	// already includes them.
	assert_eq!(account("a").one(db).await.unwrap().balance_minor, 9123);
	assert_eq!(account("b").one(db).await.unwrap().balance_minor, -1000);
	assert_eq!(
		Transaction::query()
			.filter(|t| t.kind.eq(openbudget_db::HISTORY.to_owned()))
			.count(db)
			.await
			.unwrap(),
		2
	);
	b.fake.accounts();
	b.fake.queue("/transactions/sync", Value::Null);
	assert!(b.call("syncConnection", args.clone()).await.is_err());
	let row = b.rows().await.pop().unwrap();
	assert_eq!(row.sync_status, "failed");
	assert!(row.last_sync_error.is_some());
	assert_eq!(row.transactions_cursor.as_deref(), Some("second"));
	let a = account("a").one(db).await.unwrap();
	let mut edited = Transaction::query()
		.filter(|t| t.account_id.eq(a.id) & t.external_id.eq(Some("posted".to_owned())))
		.one(db)
		.await
		.unwrap();
	edited.description = "User label".into();
	edited.payee_id = None;
	edited.save(db).await.unwrap();
	b.fake.accounts();
	b.fake.queue("/transactions/sync",json!({"added":[movement("inflow","-2")],"modified":[movement("posted","2.23")],"has_more":false,"next_cursor":"third"}));
	let synced = b.call("syncConnection", args.clone()).await.unwrap();
	assert!(synced["lastSyncError"].is_null());
	assert_eq!(
		b.fake.calls.lock().unwrap().last().unwrap().1["cursor"],
		"second"
	);
	let a = account("a").one(db).await.unwrap();
	assert_eq!(a.reported_balance_minor, Some(9123));
	assert_eq!(a.balance_minor, 9123);
	// The bank's new amount reaches the row; the person's label stays.
	let posted = || {
		Transaction::query()
			.filter(|t| t.account_id.eq(a.id) & t.external_id.eq(Some("posted".to_owned())))
	};
	let changed = posted().one(db).await.unwrap();
	assert_eq!(changed.id, edited.id);
	assert_eq!(changed.amount_minor, -223);
	assert_eq!(changed.revision, 0);
	assert_eq!(changed.description, "User label");
	assert!(changed.payee_id.is_none());
	let valuations = AccountValuation::query().all(db).await.unwrap();
	assert_eq!(valuations.len(), 1);
	assert_eq!(valuations[0].value_minor, 2001);
	assert_eq!(valuations[0].source, "plaid");
	b.fake.accounts();
	b.fake.queue("/transactions/sync",json!({"added":[],"removed":[{"transaction_id":"posted"}],"has_more":false,"next_cursor":"fourth"}));
	b.call("syncConnection", args.clone()).await.unwrap();
	assert_eq!(posted().one(db).await.unwrap().amount_minor, 0);
	b.fake.queue("/item/remove", Value::Null);
	b.call("removeConnection", args).await.unwrap();
	assert_eq!(
		b.fake.calls.lock().unwrap().last().unwrap().1["access_token"],
		"access-sandbox-linked"
	);
	assert!(b.rows().await.is_empty());
	assert_eq!(Transaction::query().all(db).await.unwrap().len(), 5);
	assert!(
		account("a")
			.one(db)
			.await
			.unwrap()
			.plaid_connection_id
			.is_none()
	);
}

/// Linking for an account the person already has: the bank account that
/// suits it updates it, and the others wait for the person.
#[tokio::test]
async fn a_link_can_update_an_account_the_person_already_has() {
	let b = Book::new("sandbox").await;
	let db = &b.state.db;
	let mut typed = openbudget_db::NewAccount {
		entity_id: b.id,
		name: "Mine".into(),
		kind: "checking".into(),
		currency_code: "GBP".into(),
		balance_source: "transactions".into(),
		balance_minor: 0,
		on_budget: true,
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
	.insert(db)
	.await
	.unwrap();
	let elsewhere = budget(&b.state, b.user).await;
	let args = json!({"publicToken": "public", "accountId": typed.id.to_string()});
	let wrong = json!({"publicToken": "public", "accountId": typed.id.to_string(), "entityId": elsewhere.to_string()});
	assert_eq!(
		b.call("exchangePublicToken", wrong).await.unwrap_err().code,
		"NotFoundException"
	);
	assert!(
		b.fake.calls.lock().unwrap().is_empty(),
		"Plaid is not asked"
	);
	b.fake.exchange();
	b.fake.accounts();
	b.fake.queue(
		"/institutions/get_by_id",
		json!({"institution":{"name":"Example Bank"}}),
	);
	let mut categorised = movement("posted", "1.23");
	categorised["personal_finance_category"] =
		json!({"primary": "FOOD_AND_DRINK", "detailed": "x"});
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[categorised],"has_more":false,"next_cursor":"first"}),
	);
	b.call("exchangePublicToken", args).await.unwrap();
	assert_eq!(
		Account::query().count(db).await.unwrap(),
		1,
		"no account is made"
	);
	typed = Account::query().one(db).await.unwrap();
	assert_eq!(typed.plaid_account_id.as_deref(), Some("a"));
	assert_eq!(typed.balance_minor, 9123);
	assert_eq!(typed.name, "Mine");
	let feeds = openbudget_db::BankFeed::query()
		.order_by(|f| f.external_id.asc())
		.all(db)
		.await
		.unwrap();
	let states: Vec<_> = feeds
		.iter()
		.map(|f| (f.external_id.as_str(), f.state.as_str()))
		.collect();
	assert_eq!(states, [("a", "linked"), ("b", "choose"), ("c", "choose")]);
	let entry = openbudget_db::BankEntry::query().one(db).await.unwrap();
	assert_eq!(entry.category.as_deref(), Some("FOOD_AND_DRINK"));

	// Ending the link keeps the account and lets the rest go.
	b.fake.queue("/item/remove", json!({}));
	let id = b.rows().await[0].id.to_string();
	b.call("removeConnection", json!({"connectionId": id}))
		.await
		.unwrap();
	let feeds = openbudget_db::BankFeed::query().all(db).await.unwrap();
	assert_eq!(feeds.len(), 1);
	assert_eq!(
		(feeds[0].connection_id, feeds[0].account_id),
		(None, Some(typed.id))
	);
	assert_eq!(Account::query().one(db).await.unwrap().balance_minor, 9123);
}

/// Accounts linked before bank feeds were kept carry on: nothing is added
/// twice, and later changes reach the rows the old link made.
#[tokio::test]
async fn an_account_linked_before_bank_feeds_carries_on() {
	let b = Book::new("sandbox").await;
	let db = &b.state.db;
	b.fake.exchange();
	let accounts = json!({"accounts":[{"account_id":"a","name":"Everyday","type":"depository"}]});
	b.fake.queue("/accounts/get", accounts.clone());
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[movement("posted","1.23")],"has_more":false,"next_cursor":"first"}),
	);
	let link = b
		.call("exchangePublicToken", json!({"publicToken":"public"}))
		.await
		.unwrap();
	// As the earlier release left it.
	openbudget_db::BankFeed::query().delete(db).await.unwrap();
	assert_eq!(
		openbudget_db::BankEntry::query().count(db).await.unwrap(),
		0
	);
	b.fake.queue("/accounts/get", accounts);
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[movement("posted","1.23"),movement("next","2")],"modified":[movement("posted","1.50")],"has_more":false,"next_cursor":"second"}),
	);
	b.call("syncConnection", json!({"connectionId":link["id"]}))
		.await
		.unwrap();
	let account = Account::query().one(db).await.unwrap();
	assert_eq!(account.balance_minor, -350);
	assert_eq!(Transaction::query().count(db).await.unwrap(), 2);
}

async fn linked_book() -> Book {
	let b = Book::new("sandbox").await;
	b.seed(b.id, "broken").await;
	b.fake.exchange();
	b.fake.queue("/accounts/get", json!({"accounts":[]}));
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[],"has_more":false,"next_cursor":"c"}),
	);
	b.call("exchangePublicToken", json!({"publicToken":"test"}))
		.await
		.unwrap();
	b
}

#[tokio::test]
async fn deleting_an_owned_budget_cascades_its_connections() {
	let b = linked_book().await;
	Entity::query()
		.filter(|e| e.owner_id.eq(b.user))
		.delete(&b.state.db)
		.await
		.unwrap();
	assert!(b.rows().await.is_empty());
}

#[tokio::test]
async fn plaid_item_is_removed_after_account_is_gone() {
	let b = linked_book().await;
	let other = budget(&b.state, owner(&b.state).await).await;
	b.seed(other, "theirs").await;
	let tx = b.state.db.begin().await.unwrap();
	let rows = items_for_deletion(&tx, b.user).await.unwrap();
	assert_eq!(rows.len(), 2);
	assert!(rows.iter().all(|r| r.entity_id == b.id));
	Entity::query()
		.filter(|e| e.owner_id.eq(b.user))
		.delete(&tx)
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert!(b.rows().await.is_empty());
	b.fake.queue("/item/remove", json!({}));
	revoke::after_commit(&b.state.db, &b.fake, KEY, &rows).await;
	assert_eq!(
		openbudget_db::ObjectBlob::query()
			.all(&b.state.db)
			.await
			.unwrap()
			.len(),
		1,
		"damaged credentials stay recorded"
	);
	let calls = b.fake.calls.lock().unwrap();
	let removals: Vec<_> = calls.iter().filter(|(p, _)| p == "/item/remove").collect();
	assert_eq!(removals.len(), 1);
	assert_eq!(removals[0].1["access_token"], "access-sandbox-linked");
}

#[tokio::test]
async fn refused_deletion_preserves_both_items_without_revocation() {
	let b = linked_book().await;
	let tx = b.state.db.begin().await.unwrap();
	items_for_deletion(&tx, b.user).await.unwrap();
	Entity::query()
		.filter(|e| e.owner_id.eq(b.user))
		.delete(&tx)
		.await
		.unwrap();
	tx.rollback().await.unwrap();
	assert!(
		openbudget_db::ObjectBlob::query()
			.all(&b.state.db)
			.await
			.unwrap()
			.is_empty()
	);
	assert_eq!(b.rows().await.len(), 2);
	assert!(
		!b.fake
			.calls
			.lock()
			.unwrap()
			.iter()
			.any(|(p, _)| p == "/item/remove")
	);
}

#[tokio::test]
async fn viewers_can_list_but_cannot_mutate_connections() {
	let mut b = Book::new("sandbox").await;
	let row = b.seed(b.id, "read-only").await;
	let viewer = owner(&b.state).await;
	openbudget_db::NewEntityMember {
		entity_id: b.id,
		user_id: viewer,
		role: "viewer".into(),
		invited_by_id: Some(b.user),
	}
	.insert(&b.state.db)
	.await
	.unwrap();
	b.user = viewer;
	assert_eq!(
		b.call("listConnections", json!({})).await.unwrap()[0]["id"],
		row.id.to_string()
	);
	for method in [
		"syncConnection",
		"removeConnection",
		"exchangePublicToken",
		"createLinkToken",
		"importSandboxAccounts",
		"completeLink",
	] {
		assert_eq!(
			b.call(method, json!({"connectionId":row.id.to_string()}))
				.await
				.unwrap_err()
				.code,
			"ForbiddenException"
		);
	}
}

#[tokio::test]
async fn relinking_an_item_cannot_move_it_to_a_different_budget() {
	let b = linked_book().await;
	let other = budget(&b.state, b.user).await;
	b.fake.exchange();
	let err = b
		.call(
			"exchangePublicToken",
			json!({"entityId":other.to_string(),"publicToken":"test"}),
		)
		.await
		.unwrap_err();
	assert_eq!(err.code, "ForbiddenException");
	assert_eq!(b.rows().await.len(), 2);
}

#[tokio::test]
async fn a_ten_page_sync_resumes_at_the_saved_boundary() {
	let b = Book::new("sandbox").await;
	b.fake.exchange();
	b.fake.queue("/accounts/get", json!({"accounts":[]}));
	for page in 1..=10 {
		b.fake.queue(
			"/transactions/sync",
			json!({"added":[],"has_more":true,"next_cursor":page.to_string()}),
		);
	}
	let row = b
		.call("exchangePublicToken", json!({"publicToken":"test"}))
		.await
		.unwrap();
	assert_eq!(b.rows().await[0].transactions_cursor.as_deref(), Some("10"));
	b.fake.queue("/accounts/get", json!({"accounts":[]}));
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[],"has_more":false,"next_cursor":"11"}),
	);
	b.call("syncConnection", json!({"connectionId":row["id"]}))
		.await
		.unwrap();
	assert_eq!(
		b.fake.calls.lock().unwrap().last().unwrap().1["cursor"],
		"10"
	);
}

#[tokio::test]
async fn missing_fx_skips_one_row_and_advances_then_a_daily_quote_converts() {
	let b = Book::new("sandbox").await;
	let accounts = json!({"accounts":[{"account_id":"a","name":"Dollar account","type":"depository","balances":{"current":null,"iso_currency_code":"USD"}}]});
	let mut movement = movement("posted", "1.23");
	movement["iso_currency_code"] = json!("USD");
	let page = json!({"added":[movement],"has_more":false,"next_cursor":"first"});
	b.fake.exchange();
	b.fake.queue("/accounts/get", accounts.clone());
	b.fake.queue("/transactions/sync", page.clone());
	let result = b
		.call("exchangePublicToken", json!({"publicToken":"public"}))
		.await
		.unwrap();
	assert_eq!(result["skippedRows"], 1);
	let row = b.rows().await.pop().unwrap();
	assert_eq!(row.sync_status, "synced");
	assert_eq!(row.transactions_cursor.as_deref(), Some("first"));
	assert_eq!(
		Account::query()
			.one(&b.state.db)
			.await
			.unwrap()
			.balance_minor,
		0
	);
	assert!(
		Transaction::query()
			.all(&b.state.db)
			.await
			.unwrap()
			.is_empty()
	);
	for (code, rate) in [("USD", "1"), ("GBP", "0.8")] {
		openbudget_db::NewFxRate {
			currency_code: code.into(),
			rate: rate.into(),
			rate_date: crate::api::budget::parse_timestamp("2025-01-04").unwrap(),
			provider: "test".into(),
			fetched_at: leptoskit_db::now(),
		}
		.insert(&b.state.db)
		.await
		.unwrap();
	}
	b.fake.queue("/accounts/get", accounts);
	b.fake.queue("/transactions/sync", page);
	b.call("syncConnection", json!({"connectionId":row.id.to_string()}))
		.await
		.unwrap();
	let t = Transaction::query().one(&b.state.db).await.unwrap();
	assert_eq!(t.amount_minor, -123);
	assert_eq!(t.base_amount_minor, -98);
	assert_eq!(t.fx_rate, "0.8");
	assert_eq!(t.fx_rate_source, "market");
}

#[tokio::test]
async fn every_plaid_method_authenticates_before_decoding_arguments() {
	let b = Book::new("sandbox").await;
	for method in [
		"createLinkToken",
		"exchangePublicToken",
		"syncConnection",
		"listConnections",
		"removeConnection",
		"importSandboxAccounts",
		"completeLink",
		"configured",
	] {
		let err = dispatch(
			&b.state,
			method,
			&HeaderMap::new(),
			&Bytes::from_static(b"invalid"),
		)
		.await
		.unwrap_err();
		assert_eq!(err.code, "AuthenticationRequiredException");
	}
}

#[tokio::test]
async fn locked_missing_fx_and_mismatched_rows_do_not_block_good_rows_but_closed_accounts_abort() {
	let b = Book::new("sandbox").await;
	let db = &b.state.db;
	openbudget_db::NewLedgerPeriodLock {
		entity_id: b.id,
		set_by: b.user,
		lock_date: crate::api::budget::parse_timestamp("2025-01-04").unwrap(),
	}
	.insert(db)
	.await
	.unwrap();
	let accounts = json!({"accounts":[{"account_id":"a","name":"Everyday","type":"depository"},{"account_id":"b","name":"Dollars","type":"depository","iso_currency_code":"USD"}]});
	let mut locked = movement("locked", "2");
	locked["date"] = json!("2025-01-04");
	let mut mismatch = movement("mismatch", "3");
	mismatch["iso_currency_code"] = json!("USD");
	let mut foreign = mismatch.clone();
	foreign["account_id"] = json!("b");
	b.fake.exchange();
	b.fake.queue("/accounts/get", accounts.clone());
	b.fake.queue("/transactions/sync",json!({"added":[locked,foreign,mismatch,movement("valid","1")],"has_more":false,"next_cursor":"after"}));
	let link = b
		.call("exchangePublicToken", json!({"publicToken":"test"}))
		.await
		.unwrap();
	assert_eq!(link["skippedRows"], 3);
	assert_eq!(
		b.rows().await[0].transactions_cursor.as_deref(),
		Some("after")
	);
	let rows = Transaction::query().all(db).await.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].external_id.as_deref(), Some("valid"));
	let mut account = Account::query()
		.filter(|a| a.id.eq(rows[0].account_id))
		.one(db)
		.await
		.unwrap();
	assert_eq!(account.balance_minor, -100);
	account.closed_at = Some(leptoskit_db::now());
	account.save(db).await.unwrap();
	b.fake.queue("/accounts/get", accounts);
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[movement("closed","1")],"has_more":false,"next_cursor":"later"}),
	);
	let error = b
		.call("syncConnection", json!({"connectionId":link["id"]}))
		.await
		.unwrap_err();
	assert_eq!(
		error.message,
		"A closed account rejects imported transactions"
	);
	assert_eq!(
		b.rows().await[0].transactions_cursor.as_deref(),
		Some("after")
	);
	assert_eq!(Transaction::query().all(db).await.unwrap().len(), 1);
}

#[tokio::test]
async fn locked_opening_balance_is_counted_and_cursor_advances() {
	let b = Book::new("sandbox").await;
	openbudget_db::NewLedgerPeriodLock {
		entity_id: b.id,
		set_by: b.user,
		lock_date: leptoskit_db::now() + chrono::Duration::days(2),
	}
	.insert(&b.state.db)
	.await
	.unwrap();
	b.fake.exchange();
	b.fake.queue("/accounts/get",json!({"accounts":[{"account_id":"a","name":"Everyday","type":"depository","balances":{"current":50}}]}));
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[],"has_more":false,"next_cursor":"after"}),
	);
	let link = b
		.call("exchangePublicToken", json!({"publicToken":"test"}))
		.await
		.unwrap();
	assert_eq!(link["skippedRows"], 1);
	assert_eq!(
		b.rows().await[0].transactions_cursor.as_deref(),
		Some("after")
	);
	assert_eq!(
		Account::query()
			.one(&b.state.db)
			.await
			.unwrap()
			.balance_minor,
		0
	);
	assert!(
		Transaction::query()
			.all(&b.state.db)
			.await
			.unwrap()
			.is_empty()
	);
}

#[tokio::test]
async fn failed_removal_keeps_only_sealed_credentials_until_successful_retry() {
	let b = linked_book().await;
	let db = &b.state.db;
	let row = b
		.rows()
		.await
		.into_iter()
		.find(|r| r.plaid_item_id == "item")
		.unwrap();
	b.fake.queue("/item/remove", Value::Null);
	b.call(
		"removeConnection",
		json!({"connectionId":row.id.to_string()}),
	)
	.await
	.unwrap();
	let pending = openbudget_db::ObjectBlob::query().all(db).await.unwrap();
	assert_eq!(pending.len(), 1);
	let data = std::str::from_utf8(&pending[0].bytes).unwrap();
	assert!(!data.contains("access-sandbox-linked"));
	assert!(data.contains(row.access_token_ciphertext.as_deref().unwrap()));
	b.fake.queue("/item/remove", json!({}));
	revoke::retry(db, &b.fake, KEY).await.unwrap();
	assert!(
		openbudget_db::ObjectBlob::query()
			.all(db)
			.await
			.unwrap()
			.is_empty()
	);
	revoke::retry(db, &b.fake, KEY).await.unwrap();
	assert_eq!(
		b.fake
			.calls
			.lock()
			.unwrap()
			.iter()
			.filter(|(path, _)| path == "/item/remove")
			.count(),
		2
	);
}
