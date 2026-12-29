//! Ports of the earlier server's household tests, on in-memory SQLite.
//!
//! [`Book`] mirrors the old `BudgetTestBook`: one signed-in owner and one
//! GBP individual book in `Europe/London`, plus helpers that insert rows
//! directly the way the old fixtures did. RPCs go through
//! [`super::dispatch`], so each test exercises the same access checks,
//! validation and wire shapes a client sees.
//!
//! In-memory SQLite runs one transaction at a time, so tests that start two
//! writers together prove the outcome for either order, and are named so.
//! The races that guard money or a unique row run for real on PostgreSQL in
//! [`postgres`], under the `history-rehearsal` feature.

mod accounts;
mod boundaries;
mod followup;
mod budget;
mod catalogue;
mod changes;
mod country;
mod entities;
mod members;
#[cfg(feature = "history-rehearsal")]
mod postgres;
mod recurring;
mod review;
mod settings;
mod tax_countries;
mod tenancy;

use axum::body::Bytes;
use axum::body::to_bytes;
use axum::http::HeaderMap;
use chrono::Duration;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::BudgetTemplate;
use openbudget_db::BudgetTemplateLine;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::FxRate;
use openbudget_db::Id;
use openbudget_db::LedgerAccount;
use openbudget_db::LedgerPeriodLock;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewAccount;
use openbudget_db::NewBudgetTemplate;
use openbudget_db::NewBudgetTemplateLine;
use openbudget_db::NewCategory;
use openbudget_db::NewEntity;
use openbudget_db::NewEnvelope;
use openbudget_db::NewEnvelopeGoal;
use openbudget_db::NewFxRate;
use openbudget_db::NewLedgerAccount;
use openbudget_db::NewLedgerPeriodLock;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::NewPayee;
use openbudget_db::NewRecurringTransaction;
use openbudget_db::NewTransactionRule;
use openbudget_db::NewTransfer;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::TransactionRule;
use openbudget_db::Transfer;
use serde_json::Value;
use serde_json::json;

use super::clock;
use super::writer;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::state::BackendState;

/// A fresh state over a fresh in-memory database, with no mailer.
pub(super) async fn new_state() -> BackendState {
	let db = openbudget_db::open_in_memory().await.expect("in-memory db");
	BackendState::new(db, "https://app.openbudget.test", b"household-test-key", None).expect("state")
}

/// A new signed-up person with a verified `address`.
pub(super) async fn new_user_with_email(state: &BackendState, address: &str) -> Id<AuthAccount> {
	let email = leptoskit_db::Email::parse(address).expect("email");
	leptoskit_auth::ensure_verified_email_account(&state.db.system("household-test"), &email)
		.await
		.expect("user")
}

/// A person who signed up with a password, and their session token.
pub(super) async fn signed_up(state: &BackendState) -> (Id<AuthAccount>, String) {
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
	(user, auth.token)
}

/// A new signed-up person with a unique address.
pub(super) async fn new_user(state: &BackendState) -> Id<AuthAccount> {
	let address = format!("person-{}@openbudget.test", uuid::Uuid::new_v4().simple());
	new_user_with_email(state, &address).await
}

/// Calls one RPC as `user` and decodes the JSON answer.
pub(super) async fn call(
	state: &BackendState,
	user: Id<AuthAccount>,
	endpoint: &str,
	method: &str,
	args: Value,
) -> Result<Value, ApiError> {
	let response = super::dispatch(state, user, endpoint, method, WireFormat::Json, &args)
		.await?
		.unwrap_or_else(|| panic!("/{endpoint}/{method} is not routed"));
	let bytes = to_bytes(response.into_body(), usize::MAX).await.expect("body");
	Ok(serde_json::from_slice(&bytes).expect("json"))
}

/// Asserts `result` failed with the earlier server's exception class.
#[track_caller]
pub(super) fn expect_code<T: std::fmt::Debug>(result: Result<T, ApiError>, code: &str) -> ApiError {
	match result {
		Ok(value) => panic!("expected {code}, got {value:?}"),
		Err(error) => {
			assert_eq!(error.code, code, "{}", error.message);
			error
		}
	}
}

/// Calls one RPC through the HTTP-facing dispatcher with no credentials,
/// the stand-in for the old `server.anonymousSession()`.
pub(super) async fn anonymous(state: &BackendState, endpoint: &str, method: &str, args: Value) -> Result<(), ApiError> {
	let body = Bytes::from(serde_json::to_vec(&args).expect("args"));
	crate::api::budget::dispatch(state, endpoint, method, &HeaderMap::new(), &body)
		.await
		.map(|_| ())
}

/// Calls one RPC through the HTTP-facing dispatcher with a bearer token,
/// for methods another workstream routes outside the household module.
pub(super) async fn call_signed_in(state: &BackendState, token: &str, endpoint: &str, method: &str, args: Value) -> Result<Value, ApiError> {
	let body = Bytes::from(serde_json::to_vec(&args).expect("args"));
	let mut headers = HeaderMap::new();
	headers.insert(axum::http::header::AUTHORIZATION, format!("Bearer {token}").parse().expect("header"));
	let routed = if endpoint == "tax" {
		crate::api::planning::dispatch(state, endpoint, method, &headers, &body).await?
	} else {
		crate::api::budget::dispatch(state, endpoint, method, &headers, &body).await?
	};
	let response = routed.unwrap_or_else(|| panic!("/{endpoint}/{method} is not routed"));
	let bytes = to_bytes(response.into_body(), usize::MAX).await.expect("body");
	Ok(serde_json::from_slice(&bytes).expect("json"))
}

pub(super) const AUTH_REQUIRED: &str = "AuthenticationRequiredException";
pub(super) const VALIDATION: &str = "ValidationException";
pub(super) const FORBIDDEN: &str = "ForbiddenException";
pub(super) const NOT_FOUND: &str = "NotFoundException";
pub(super) const FX_UNAVAILABLE: &str = "FxRateUnavailableException";

/// UTC midnight of a calendar date.
pub(super) fn date(y: i32, m: u32, d: u32) -> Timestamp {
	clock::midnight(chrono::NaiveDate::from_ymd_opt(y, m, d).expect("date"))
}

/// The wire form of a civil date.
pub(super) fn iso(at: Timestamp) -> String {
	clock::iso(at)
}

/// Reads a string field.
#[track_caller]
pub(super) fn s(value: &Value, key: &str) -> String {
	value[key].as_str().unwrap_or_else(|| panic!("{key} in {value}")).to_owned()
}

/// Reads an integer field.
#[track_caller]
pub(super) fn n(value: &Value, key: &str) -> i64 {
	value[key].as_i64().unwrap_or_else(|| panic!("{key} in {value}"))
}

/// Reads an RFC 3339 instant, whichever offset spelling the wire uses.
#[track_caller]
pub(super) fn at(value: &Value, key: &str) -> Timestamp {
	chrono::DateTime::parse_from_rfc3339(&s(value, key)).expect("instant").to_utc()
}

/// Ids of a JSON list of rows.
pub(super) fn ids(list: &Value) -> Vec<String> {
	list.as_array().expect("list").iter().map(|row| s(row, "id")).collect()
}

/// One owner and one GBP individual book, like the old `BudgetTestBook`.
pub(super) struct Book {
	pub(super) state: BackendState,
	pub(super) user: Id<AuthAccount>,
	pub(super) entity: Entity,
}

/// The defaults of a directly inserted entity.
pub(super) fn entity_row(owner: Id<AuthAccount>) -> NewEntity {
	NewEntity {
		owner_id: owner,
		name: "Test book".into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
}

/// The defaults of a directly inserted account.
pub(super) fn account_row(entity: &Entity) -> NewAccount {
	NewAccount {
		entity_id: entity.id,
		name: "Checking".into(),
		kind: "checking".into(),
		currency_code: entity.base_currency_code.clone(),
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
}

impl Book {
	pub(super) async fn new() -> Self {
		Self::with(|_| {}).await
	}

	/// A book whose owner signed up with a password, and that owner's
	/// session token, for calls that need the full router.
	pub(super) async fn signed_in() -> (Self, String) {
		let state = new_state().await;
		let (user, token) = signed_up(&state).await;
		let entity = entity_row(user).insert(&state.db).await.expect("entity");
		(Self { state, user, entity }, token)
	}

	/// A book whose entity row is adjusted by `edit` before insert.
	pub(super) async fn with(edit: impl FnOnce(&mut NewEntity)) -> Self {
		let state = new_state().await;
		let user = new_user(&state).await;
		let mut row = entity_row(user);
		edit(&mut row);
		let entity = row.insert(&state.db).await.expect("entity");
		Self { state, user, entity }
	}

	/// Another entity of the same owner.
	pub(super) async fn add_entity(&self, edit: impl FnOnce(&mut NewEntity)) -> Entity {
		let mut row = entity_row(self.user);
		row.name = "Second book".into();
		edit(&mut row);
		row.insert(&self.state.db).await.expect("entity")
	}

	pub(super) async fn stranger(&self) -> Id<AuthAccount> {
		new_user(&self.state).await
	}

	/// Another person's book on the same database, like a second
	/// `BudgetTestBook.create` in the old tests.
	pub(super) async fn sibling(&self) -> Self {
		let user = self.stranger().await;
		let entity = entity_row(user).insert(&self.state.db).await.expect("entity");
		Self {
			state: self.state.clone(),
			user,
			entity,
		}
	}

	/// Calls as the owner.
	pub(super) async fn call(&self, endpoint: &str, method: &str, args: Value) -> Result<Value, ApiError> {
		call(&self.state, self.user, endpoint, method, args).await
	}

	/// Calls as the owner and expects success.
	pub(super) async fn ok(&self, endpoint: &str, method: &str, args: Value) -> Value {
		match self.call(endpoint, method, args).await {
			Ok(value) => value,
			Err(error) => panic!("/{endpoint}/{method}: {} {}", error.code, error.message),
		}
	}

	pub(super) async fn add_account(&self, edit: impl FnOnce(&mut NewAccount)) -> Account {
		let mut row = account_row(&self.entity);
		edit(&mut row);
		row.insert(&self.state.db).await.expect("account")
	}

	/// A category and one envelope in it, as the old `addEnvelope`.
	pub(super) async fn add_envelope_in(&self, entity: &Entity, name: &str) -> Envelope {
		let category = NewCategory {
			entity_id: entity.id,
			name: format!("{name} category"),
			sort_order: 0,
			is_hidden: false,
		}
		.insert(&self.state.db)
		.await
		.expect("category");
		NewEnvelope {
			entity_id: entity.id,
			category_id: category.id,
			name: name.into(),
			sort_order: 0,
			note: None,
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden: false,
		}
		.insert(&self.state.db)
		.await
		.expect("envelope")
	}

	pub(super) async fn add_envelope(&self, name: &str) -> Envelope {
		self.add_envelope_in(&self.entity.clone(), name).await
	}

	pub(super) async fn add_category(&self, name: &str, sort_order: i32) -> Category {
		self.add_category_to(&self.entity.clone(), name, sort_order, false).await
	}

	/// The old `addCategory(name, sortOrder, isHidden, entity)`.
	pub(super) async fn add_category_to(&self, entity: &Entity, name: &str, sort_order: i32, is_hidden: bool) -> Category {
		NewCategory {
			entity_id: entity.id,
			name: name.into(),
			sort_order,
			is_hidden,
		}
		.insert(&self.state.db)
		.await
		.expect("category")
	}

	/// The old `addEnvelopeIn(category, name, sortOrder, isHidden)`.
	pub(super) async fn add_envelope_to(&self, category: &Category, name: &str, sort_order: i32, is_hidden: bool) -> Envelope {
		NewEnvelope {
			entity_id: category.entity_id,
			category_id: category.id,
			name: name.into(),
			sort_order,
			note: None,
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden,
		}
		.insert(&self.state.db)
		.await
		.expect("envelope")
	}

	pub(super) async fn add_allocation(&self, envelope: &Envelope, month: i32, allocated_minor: i64) -> MonthlyAllocation {
		NewMonthlyAllocation {
			entity_id: envelope.entity_id,
			envelope_id: envelope.id,
			month,
			allocated_minor,
		}
		.insert(&self.state.db)
		.await
		.expect("allocation")
	}

	pub(super) async fn add_goal(&self, envelope: &Envelope, kind: &str, amount_minor: i64) -> EnvelopeGoal {
		NewEnvelopeGoal {
			entity_id: envelope.entity_id,
			envelope_id: envelope.id,
			kind: kind.into(),
			amount_minor,
			target_date: None,
		}
		.insert(&self.state.db)
		.await
		.expect("goal")
	}

	pub(super) async fn add_template(&self, name: &str) -> BudgetTemplate {
		NewBudgetTemplate {
			entity_id: self.entity.id,
			name: name.into(),
		}
		.insert(&self.state.db)
		.await
		.expect("template")
	}

	pub(super) async fn add_template_line(&self, template: &BudgetTemplate, envelope: &Envelope, allocated_minor: i64) -> BudgetTemplateLine {
		NewBudgetTemplateLine {
			template_id: template.id,
			envelope_id: envelope.id,
			allocated_minor,
		}
		.insert(&self.state.db)
		.await
		.expect("template line")
	}

	/// A monthly schedule, due today, spending 1000 from `envelope`.
	pub(super) async fn add_recurring(&self, account: &Account, envelope: Option<&Envelope>, edit: impl FnOnce(&mut NewRecurringTransaction)) -> RecurringTransaction {
		let mut row = NewRecurringTransaction {
			entity_id: account.entity_id,
			account_id: account.id,
			payee_id: None,
			envelope_id: envelope.map(|e| e.id),
			description: "Rent".into(),
			memo: None,
			amount_minor: -1000,
			frequency: "monthly".into(),
			next_date: self.day(0),
			end_date: None,
			is_active: true,
		};
		edit(&mut row);
		row.insert(&self.state.db).await.expect("recurring")
	}

	/// A ledger account in `entity`, an expense one unless edited.
	pub(super) async fn add_ledger_account(&self, entity: &Entity, edit: impl FnOnce(&mut NewLedgerAccount)) -> LedgerAccount {
		let mut row = NewLedgerAccount {
			entity_id: entity.id,
			code: "6100".into(),
			name: "Office costs".into(),
			kind: "expense".into(),
			system_role: None,
			currency_code: None,
			tax_category_code: None,
			archived_at: None,
		};
		edit(&mut row);
		row.insert(&self.state.db).await.expect("ledger account")
	}

	pub(super) async fn add_payee(&self, name: &str) -> Payee {
		NewPayee {
			entity_id: self.entity.id,
			name: name.into(),
		}
		.insert(&self.state.db)
		.await
		.expect("payee")
	}

	pub(super) async fn add_rule(&self, payee: &Payee, envelope: &Envelope, enabled: bool) -> TransactionRule {
		NewTransactionRule {
			entity_id: self.entity.id,
			payee_id: payee.id,
			envelope_id: envelope.id,
			enabled,
		}
		.insert(&self.state.db)
		.await
		.expect("rule")
	}

	pub(super) async fn add_period_lock(&self, lock_date: Timestamp) -> LedgerPeriodLock {
		NewLedgerPeriodLock {
			entity_id: self.entity.id,
			lock_date,
			set_by: self.user,
		}
		.insert(&self.state.db)
		.await
		.expect("lock")
	}

	/// Stores a units-per-USD rate, replacing one for the same day.
	pub(super) async fn seed_rate(&self, code: &str, rate_date: Timestamp, rate: &str) {
		FxRate::query()
			.filter(|f| f.currency_code.eq(code.to_owned()) & f.rate_date.eq(rate_date))
			.delete(&self.state.db)
			.await
			.expect("clear rate");
		NewFxRate {
			rate_date,
			currency_code: code.into(),
			rate: rate.into(),
			provider: "currencyapi".into(),
			fetched_at: rate_date + Duration::hours(2),
		}
		.insert(&self.state.db)
		.await
		.expect("rate");
	}

	/// Seeds USD and both sides of a pair on one day.
	pub(super) async fn seed_market_rate(&self, from: &str, to: &str, on: Timestamp, from_per_usd: &str, to_per_usd: &str) {
		self.seed_rate("USD", on, "1").await;
		if from != "USD" {
			self.seed_rate(from, on, from_per_usd).await;
		}
		if to != "USD" {
			self.seed_rate(to, on, to_per_usd).await;
		}
	}

	/// The entity's today plus `offset` days.
	pub(super) fn day(&self, offset: i64) -> Timestamp {
		clock::today(&self.entity).expect("today") + Duration::days(offset)
	}

	/// Writes a transaction through the household writer, the stand-in for
	/// the old `TransactionWriter.create` in fixtures.
	pub(super) async fn write(&self, account: &Account, on: Timestamp, amount: i64, lines: &[(i64, Option<&Envelope>)]) -> Transaction {
		self.write_kind(account, on, amount, "standard", lines).await
	}

	/// [`Self::write`] with an explicit transaction kind.
	pub(super) async fn write_kind(
		&self,
		account: &Account,
		on: Timestamp,
		amount: i64,
		kind: &'static str,
		lines: &[(i64, Option<&Envelope>)],
	) -> Transaction {
		let entity = Entity::query().filter(|e| e.id.eq(account.entity_id)).one(&self.state.db).await.expect("entity");
		let account = Account::query().filter(|a| a.id.eq(account.id)).one(&self.state.db).await.expect("account");
		let lines: Vec<writer::DraftLine> = lines
			.iter()
			.map(|(amount_minor, envelope)| writer::DraftLine {
				amount_minor: *amount_minor,
				envelope_id: envelope.map(|e| e.id),
			})
			.collect();
		self.state
			.db
			.transaction(async |tx| {
				writer::insert(
					tx,
					&entity,
					&account,
					writer::Draft {
						date: on,
						amount_minor: amount,
						kind,
						payee_id: None,
						description: String::new(),
						memo: None,
						external_id: None,
						recurring_id: None,
						lines,
					},
				)
				.await
			})
			.await
			.expect("transaction")
	}

	/// Links two legs as a transfer.
	pub(super) async fn link_transfer(&self, from: &Transaction, to: &Transaction) -> Transfer {
		NewTransfer {
			from_transaction_id: from.id,
			to_transaction_id: to.id,
		}
		.insert(&self.state.db)
		.await
		.expect("transfer")
	}

	pub(super) async fn reload(&self, id: Id<Account>) -> Account {
		Account::query().filter(|a| a.id.eq(id)).one(&self.state.db).await.expect("account")
	}

	/// The old `expectBalancesConsistent` tear-down: every transactions
	/// account's cached balance equals the sum of its transactions.
	pub(super) async fn expect_balances_consistent(&self) {
		let accounts = Account::query()
			.filter(|a| a.balance_source.eq("transactions".to_owned()))
			.all(&self.state.db)
			.await
			.expect("accounts");
		for account in accounts {
			let sum = super::accounts::sum_of(&self.state.db, account.id).await;
			assert_eq!(account.balance_minor, sum, "cached balance of {}", account.name);
		}
	}

	pub(super) fn eid(&self) -> String {
		self.entity.id.to_string()
	}
}

#[tokio::test]
async fn the_harness_routes_and_decodes_void_methods_as_null() {
	let book = Book::new().await;
	let category = book.ok("category", "create", json!({"entityId": book.eid(), "name": "Bills"})).await;
	let deleted = book.ok("category", "delete", json!({"categoryId": s(&category, "id")})).await;
	assert_eq!(deleted, Value::Null);
}
