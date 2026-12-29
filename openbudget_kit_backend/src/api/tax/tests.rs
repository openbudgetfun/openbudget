//! Tax RPC scenarios, ported from the earlier server's tax tests.
//!
//! Every scenario runs against an in-memory SQLite database with a fixed
//! clock and opens no socket. The MCP agreement tests set that clock to now,
//! because the tools use the production clock. The `postgres` races run only
//! under `recovery/rehearse.py`, behind the `history-rehearsal` feature.
//! Books are written straight through the ORM: these tests pin the tax
//! handlers, not the register's transaction writer.

mod coding;
mod countries;
mod deadlines;
mod export;
mod fake_pack;
mod mcp;
#[cfg(feature = "history-rehearsal")]
mod postgres;
mod profile;
mod reference;
mod report;
mod summary;
mod units;
mod universal;

use std::sync::Arc;
use std::sync::Mutex;

use chrono::DateTime;
use chrono::NaiveDate;
use chrono::TimeZone;
use chrono::Utc;
use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::pack::TaxRulePack;
use openbudget_core::tax::profile::TaxProfile;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::FxRate;
use openbudget_db::Id;
use openbudget_db::NewAccount;
use openbudget_db::NewCategory;
use openbudget_db::NewEntity;
use openbudget_db::NewEnvelope;
use openbudget_db::NewFxRate;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::NewTransfer;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use super::Result;
use super::TaxEnv;
use super::User;
use super::handle;
use crate::api::state::BackendState;

/// The earlier tests' frozen clock: 11 November 2026, midnight UTC.
pub(super) fn frozen() -> DateTime<Utc> {
	at(2026, 11, 11)
}

pub(super) fn at(year: i32, month: u32, day: u32) -> DateTime<Utc> {
	Utc.with_ymd_and_hms(year, month, day, 0, 0, 0).unwrap()
}

pub(super) fn date(year: i32, month: u32, day: u32) -> NaiveDate {
	NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

/// The ISO midnight the views print for a civil date.
pub(super) fn day(year: i32, month: u32, day: u32) -> String {
	at(year, month, day).to_rfc3339()
}

/// The error code of a refused call.
pub(super) fn code(result: Result<Value>) -> &'static str {
	match result {
		Ok(value) => panic!("expected a refusal, got {value}"),
		Err(error) => error.code,
	}
}

pub(super) fn message(result: Result<Value>) -> String {
	match result {
		Ok(value) => panic!("expected a refusal, got {value}"),
		Err(error) => error.message,
	}
}

/// The report line with `code`, if any.
pub(super) fn line_with<'a>(report: &'a Value, code: &str) -> Option<&'a Value> {
	report["lines"]
		.as_array()
		.unwrap()
		.iter()
		.find(|line| line["code"] == code)
}

pub(super) fn line_labelled<'a>(report: &'a Value, label: &str) -> &'a Value {
	report["lines"]
		.as_array()
		.unwrap()
		.iter()
		.find(|line| line["label"] == label)
		.unwrap_or_else(|| panic!("no line labelled {label}"))
}

/// What a new entity looks like; the default is the earlier tests' GB
/// individual in London with a 5 April year end.
#[derive(Clone)]
pub(super) struct Spec {
	pub name: &'static str,
	pub kind: EntityKind,
	pub country: &'static str,
	pub currency: &'static str,
	pub time_zone: &'static str,
	pub year_end: (i32, i32),
	pub ledger: bool,
	pub linked: Option<Id<Entity>>,
}

impl Default for Spec {
	fn default() -> Self {
		Self {
			name: "Test book",
			kind: EntityKind::Individual,
			country: "GB",
			currency: "GBP",
			time_zone: "Europe/London",
			year_end: (4, 5),
			ledger: false,
			linked: None,
		}
	}
}

impl Spec {
	pub fn kind(kind: EntityKind) -> Self {
		Self {
			kind,
			..Self::default()
		}
	}

	/// Kenya: no rule pack, calendar year.
	pub fn kenya() -> Self {
		Self {
			name: "Nairobi books",
			country: "KE",
			currency: "KES",
			time_zone: "Africa/Nairobi",
			year_end: (12, 31),
			..Self::default()
		}
	}

	pub fn us() -> Self {
		Self {
			name: "US family",
			country: "US",
			currency: "USD",
			time_zone: "America/New_York",
			year_end: (12, 31),
			..Self::default()
		}
	}
}

/// One line of a seeded transaction.
#[derive(Clone, Default)]
pub(super) struct Line {
	pub amount: i64,
	pub code: Option<&'static str>,
	pub envelope: Option<Id<Envelope>>,
	pub business: Option<i32>,
	pub sales: Option<i64>,
	pub memo: Option<&'static str>,
}

pub(super) fn line(amount: i64) -> Line {
	Line {
		amount,
		..Line::default()
	}
}

impl Line {
	pub fn code(mut self, code: &'static str) -> Self {
		self.code = Some(code);
		self
	}

	pub fn envelope(mut self, envelope: &Envelope) -> Self {
		self.envelope = Some(envelope.id);
		self
	}

	pub fn business(mut self, percent: i32) -> Self {
		self.business = Some(percent);
		self
	}

	pub fn sales(mut self, minor: i64) -> Self {
		self.sales = Some(minor);
		self
	}

	pub fn memo(mut self, memo: &'static str) -> Self {
		self.memo = Some(memo);
		self
	}
}

type PackOverride = Arc<Mutex<Option<Arc<dyn TaxRulePack>>>>;

/// One signed-in owner with one entity, a settable clock and an optional
/// fake rule pack.
pub(super) struct Book {
	pub state: BackendState,
	pub env: TaxEnv,
	pub user: User,
	pub entity: Entity,
	clock: Arc<Mutex<DateTime<Utc>>>,
	pack: PackOverride,
}

impl Book {
	pub async fn new() -> Self {
		Self::with(Spec::default()).await
	}

	pub async fn with(spec: Spec) -> Self {
		let state = state_on(openbudget_db::open_in_memory().await.unwrap());
		let user = new_user(&state).await;
		Self::build(state, user, spec).await
	}

	/// A book on `db` whose owner signed up through the auth service, with
	/// the bearer token the other routers accept.
	#[cfg_attr(not(feature = "history-rehearsal"), allow(dead_code))]
	pub async fn signed_in(db: openbudget_db::Db, spec: Spec) -> (Self, String) {
		let state = state_on(db);
		let login = Box::pin(crate::api::auth::register_email_password(
			&state,
			&format!("tax-{}@customer.example", Uuid::new_v4()),
			"Example-password-ForTests-47!",
			&Default::default(),
		))
		.await
		.unwrap();
		let user = crate::api::state::parse_id(&login.auth_user_id, "userId").unwrap();
		(Self::build(state, user, spec).await, login.token)
	}

	async fn build(state: BackendState, user: User, spec: Spec) -> Self {
		let clock = Arc::new(Mutex::new(frozen()));
		let pack: PackOverride = Arc::new(Mutex::new(None));
		let env = {
			let clock = clock.clone();
			let pack = pack.clone();
			TaxEnv::with(
				move |jurisdiction| {
					pack.lock()
						.unwrap()
						.clone()
						.unwrap_or_else(|| openbudget_core::tax::rules::pack_for(jurisdiction))
				},
				move || *clock.lock().unwrap(),
			)
		};
		let entity = insert_entity(&state, user, &spec).await;
		Self {
			state,
			env,
			user,
			entity,
			clock,
			pack,
		}
	}

	pub fn set_clock(&self, now: DateTime<Utc>) {
		*self.clock.lock().unwrap() = now;
	}

	pub fn use_pack(&self, pack: impl TaxRulePack + 'static) {
		*self.pack.lock().unwrap() = Some(Arc::new(pack));
	}

	/// Another owner in the same database, with an entity of their own.
	pub async fn stranger(&self, spec: Spec) -> (User, Entity) {
		let user = new_user(&self.state).await;
		let entity = insert_entity(&self.state, user, &spec).await;
		(user, entity)
	}

	pub async fn add_entity(&self, spec: Spec) -> Entity {
		insert_entity(&self.state, self.user, &spec).await
	}

	/// Changes an entity row directly, as the earlier tests' raw SQL did.
	pub async fn edit(&self, entity: &Entity, change: impl FnOnce(&mut Entity)) -> Entity {
		let mut row = Entity::query()
			.filter(|e| e.id.eq(entity.id))
			.one(&self.state.db)
			.await
			.unwrap();
		change(&mut row);
		row.save(&self.state.db).await.unwrap();
		self.state.invalidate_entity(entity.id);
		row
	}

	pub async fn call(&self, method: &str, args: Value) -> Result<Value> {
		self.call_as(self.user, method, args).await
	}

	pub async fn call_as(&self, user: User, method: &str, args: Value) -> Result<Value> {
		Box::pin(handle(&self.state, &self.env, user, method, &args))
			.await
			.map(|out| out.expect("a tax method"))
	}

	/// Saves the default profile for `entity`, as `saveTaxProfile` did.
	pub async fn save_profile(&self, entity: &Entity) -> Result<Value> {
		let kind = EntityKind::parse(&entity.kind).unwrap();
		let json = match TaxJurisdiction::from_country_code(&entity.country_code) {
			Some(jurisdiction) => TaxProfile::default_for(jurisdiction, kind).to_json_string(),
			None => "{}".into(),
		};
		self.save_profile_json(entity, &json).await
	}

	pub async fn save_profile_json(&self, entity: &Entity, json: &str) -> Result<Value> {
		self.call(
			"saveProfile",
			json!({
				"entityId": entity.id.to_string(),
				"jurisdiction": entity.country_code,
				"entityKind": entity.kind,
				"profileJson": json,
			}),
		)
		.await
	}

	pub async fn account(&self, entity: &Entity, currency: &str) -> Account {
		self.named_account(entity, currency, currency).await
	}

	pub async fn named_account(&self, entity: &Entity, name: &str, currency: &str) -> Account {
		NewAccount {
			entity_id: entity.id,
			name: name.into(),
			kind: "checking".into(),
			currency_code: currency.into(),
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
		.insert(&self.state.db)
		.await
		.unwrap()
	}

	pub async fn envelope(&self, entity: &Entity, name: &str) -> Envelope {
		let category = match Category::query()
			.filter(|c| c.entity_id.eq(entity.id))
			.first(&self.state.db)
			.await
			.unwrap()
		{
			Some(category) => category,
			None => NewCategory {
				entity_id: entity.id,
				name: "Bills".into(),
				sort_order: 0,
				is_hidden: false,
			}
			.insert(&self.state.db)
			.await
			.unwrap(),
		};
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
		.unwrap()
	}

	/// One transaction with `lines`; no lines means one uncoded line for
	/// the whole amount, as the writer stores it.
	pub async fn txn(
		&self,
		account: &Account,
		on: NaiveDate,
		description: &str,
		amount: i64,
		lines: Vec<Line>,
	) -> (Transaction, Vec<TransactionLine>) {
		let lines = if lines.is_empty() {
			vec![line(amount)]
		} else {
			lines
		};
		let stamp = super::midnight(on);
		let header = NewTransaction {
			entity_id: account.entity_id,
			account_id: account.id,
			date: stamp,
			amount_minor: amount,
			base_amount_minor: amount,
			fx_rate: "1".into(),
			fx_rate_date: stamp,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "cleared".into(),
			flag: None,
			payee_id: None,
			description: description.into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(&self.state.db)
		.await
		.unwrap();
		let mut stored = vec![];
		for (index, spec) in lines.into_iter().enumerate() {
			stored.push(
				NewTransactionLine {
					transaction_id: header.id,
					amount_minor: spec.amount,
					base_amount_minor: spec.amount,
					envelope_id: spec.envelope,
					ledger_account_id: None,
					tax_category_code: spec.code.map(str::to_owned),
					business_use_percent: spec.business,
					sales_tax_minor: spec.sales,
					memo: spec.memo.map(str::to_owned),
					sort_order: index as i32,
					filing: None,
				}
				.insert(&self.state.db)
				.await
				.unwrap(),
			);
		}
		(header, stored)
	}

	/// A coded single-line transaction on 15 June 2026.
	pub async fn coded(
		&self,
		account: &Account,
		amount: i64,
		code: &'static str,
	) -> TransactionLine {
		self.coded_on(account, date(2026, 6, 15), amount, code)
			.await
	}

	pub async fn coded_on(
		&self,
		account: &Account,
		on: NaiveDate,
		amount: i64,
		code: &'static str,
	) -> TransactionLine {
		let (_, lines) = self
			.txn(
				account,
				on,
				"Transaction",
				amount,
				vec![line(amount).code(code)],
			)
			.await;
		lines.into_iter().next().unwrap()
	}

	/// The default uncoded −£100 transaction on 15 June 2026.
	pub async fn plain(&self, account: &Account) -> TransactionLine {
		let (_, lines) = self
			.txn(account, date(2026, 6, 15), "Transaction", -10000, vec![])
			.await;
		lines.into_iter().next().unwrap()
	}

	/// Two linked legs moving `amount` from `from` to `to`.
	pub async fn transfer(
		&self,
		from: &Account,
		to: &Account,
		on: NaiveDate,
		amount: i64,
	) -> [TransactionLine; 2] {
		let (mut out, out_lines) = self.txn(from, on, "Transfer", -amount, vec![]).await;
		let (mut into, in_lines) = self.txn(to, on, "Transfer", amount, vec![]).await;
		for leg in [&mut out, &mut into] {
			leg.kind = "transfer".into();
			leg.save(&self.state.db).await.unwrap();
		}
		NewTransfer {
			from_transaction_id: out.id,
			to_transaction_id: into.id,
		}
		.insert(&self.state.db)
		.await
		.unwrap();
		[out_lines[0].clone(), in_lines[0].clone()]
	}

	/// A stored USD-based rate row, fetched two hours after its day began.
	pub async fn rate(&self, on: NaiveDate, currency: &str, rate: &str) -> FxRate {
		let stamp = super::midnight(on);
		NewFxRate {
			rate_date: stamp,
			currency_code: currency.into(),
			rate: rate.into(),
			provider: "currencyapi".into(),
			fetched_at: stamp + chrono::Duration::hours(2),
		}
		.insert(&self.state.db)
		.await
		.unwrap()
	}

	pub async fn stored_line(&self, id: Id<TransactionLine>) -> TransactionLine {
		TransactionLine::query()
			.filter(|l| l.id.eq(id))
			.one(&self.state.db)
			.await
			.unwrap()
	}
}

fn state_on(db: openbudget_db::Db) -> BackendState {
	BackendState::new_with_providers(
		db,
		"https://app.openbudget.test",
		b"synthetic-tax-test-signing-key",
		None,
		|_| None,
	)
	.unwrap()
}

async fn new_user(state: &BackendState) -> User {
	let uuid = Uuid::new_v4();
	state
		.db
		.execute(Statement {
			sql: if state.db.dialect() == openbudget_db::Dialect::Postgres {
				"INSERT INTO auth.accounts(id,created_at) VALUES ($1,$2)"
			} else {
				"INSERT INTO auth_accounts(id,created_at) VALUES (?1,?2)"
			}
			.into(),
			args: vec![
				openbudget_db::Value::Uuid(uuid),
				openbudget_db::Value::Timestamp(frozen()),
			],
		})
		.await
		.unwrap();
	Id::from_uuid(uuid)
}

async fn insert_entity(state: &BackendState, owner_id: User, spec: &Spec) -> Entity {
	NewEntity {
		owner_id,
		name: spec.name.into(),
		kind: spec.kind.name().into(),
		base_currency_code: spec.currency.into(),
		country_code: spec.country.into(),
		time_zone: spec.time_zone.into(),
		accounting_mode: if spec.ledger { "ledger" } else { "envelope" }.into(),
		fiscal_year_end_month: spec.year_end.0,
		fiscal_year_end_day: spec.year_end.1,
		include_in_net_worth: true,
		linked_personal_entity_id: spec.linked,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&state.db)
	.await
	.unwrap()
}

/// Sends `/tax/{method}` with no bearer token through the full router and
/// returns the refusal code. The router future is large in debug builds, so
/// it runs on its own thread with a bigger stack.
pub(super) async fn anonymous(book: &Book, method: &str, args: Value) -> String {
	use tower::ServiceExt;

	let app = crate::api::router::<()>(book.state.clone());
	let request = axum::http::Request::post(format!("/tax/{method}"))
		.header(axum::http::header::CONTENT_TYPE, "application/json")
		.header(axum::http::header::ACCEPT, "application/json")
		.body(axum::body::Body::from(args.to_string()))
		.unwrap();
	let response = on_big_stack(app.oneshot(request)).await.unwrap();
	assert_eq!(response.status(), axum::http::StatusCode::UNAUTHORIZED);
	let body = axum::body::to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap();
	serde_json::from_slice::<Value>(&body).unwrap()["code"]
		.as_str()
		.unwrap()
		.to_owned()
}

pub(super) async fn on_big_stack<T: Send + 'static>(
	future: impl Future<Output = T> + Send + 'static,
) -> T {
	let runtime = tokio::runtime::Handle::current();
	let (send, receive) = tokio::sync::oneshot::channel();
	let thread = std::thread::Builder::new()
		.stack_size(8 * 1024 * 1024)
		.spawn(move || {
			let _ = send.send(runtime.block_on(future));
		})
		.unwrap();
	let out = receive.await.unwrap();
	thread.join().unwrap();
	out
}
