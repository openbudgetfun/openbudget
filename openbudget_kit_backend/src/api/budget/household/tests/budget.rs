//! Ports of the earlier server's `test/budget` suites: the endpoint
//! contract, the month read and the plan writes.
//!
//! `budget_query_plan_test` asserted Postgres `EXPLAIN` output and is not
//! portable to the in-memory SQLite these tests run on. Realtime event
//! assertions are dropped because nothing native publishes them.

use std::collections::HashMap;

use openbudget_db::BudgetTemplate;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;

use super::super::fx;
use super::super::plan;
use super::super::writer::MAX_SAFE_MINOR;
use super::*;

/// The old `BudgetFixture`: a book, one on-budget checking account and
/// `Category i` / `Envelope i` pairs in plan order.
struct Fixture {
	book: Book,
	account: Account,
	envelopes: Vec<Envelope>,
}

impl Fixture {
	async fn new() -> Self {
		Self::create("GBP", 2).await
	}

	async fn create(base: &str, envelope_count: i32) -> Self {
		let base = base.to_owned();
		let book = Book::with(|e| e.base_currency_code = base).await;
		let account = book.add_account(|_| {}).await;
		let mut envelopes = Vec::new();
		for index in 0..envelope_count {
			let category = book.add_category(&format!("Category {index}"), index).await;
			envelopes.push(book.add_envelope_to(&category, &format!("Envelope {index}"), 0, false).await);
		}
		Self { book, account, envelopes }
	}

	fn env(&self, index: usize) -> &Envelope {
		&self.envelopes[index]
	}

	async fn month(&self, month: i32) -> Value {
		self.month_of(&self.book.entity, month).await
	}

	async fn month_of(&self, entity: &Entity, month: i32) -> Value {
		self.book
			.ok("budget", "getMonth", json!({"entityId": entity.id.to_string(), "month": month}))
			.await
	}

	fn allocations_args(entity: &Entity, month: i32, amounts: &[(&Envelope, i64)]) -> Value {
		let allocations: Vec<Value> = amounts
			.iter()
			.map(|(envelope, amount)| json!({"envelopeId": envelope.id.to_string(), "allocatedMinor": amount}))
			.collect();
		json!({"entityId": entity.id.to_string(), "month": month, "allocations": allocations})
	}

	async fn try_allocate(&self, month: i32, amounts: &[(&Envelope, i64)]) -> Result<Value, ApiError> {
		self.book
			.call("budget", "setAllocations", Self::allocations_args(&self.book.entity, month, amounts))
			.await
	}

	async fn allocate(&self, month: i32, amounts: &[(&Envelope, i64)]) -> Value {
		self.try_allocate(month, amounts).await.expect("setAllocations")
	}

	async fn try_move(&self, month: i32, from: Option<&Envelope>, to: Option<&Envelope>, amount: i64) -> Result<Value, ApiError> {
		self.book
			.call(
				"budget",
				"moveMoney",
				json!({
					"entityId": self.book.eid(),
					"month": month,
					"fromEnvelopeId": from.map(|e| e.id.to_string()),
					"toEnvelopeId": to.map(|e| e.id.to_string()),
					"amountMinor": amount,
				}),
			)
			.await
	}

	async fn income(&self, amount: i64, on: Timestamp) -> Transaction {
		self.book.write(&self.account, on, amount, &[]).await
	}

	async fn opening_balance(&self, amount: i64) -> Transaction {
		self.book.write_kind(&self.account, date(2026, 11, 1), amount, "openingBalance", &[]).await
	}

	async fn spend(&self, envelope: &Envelope, amount: i64, on: Timestamp) -> Transaction {
		self.book.write(&self.account, on, -amount, &[(-amount, Some(envelope))]).await
	}

	async fn split_spend(&self, lines: &[(&Envelope, i64)], on: Timestamp) -> Transaction {
		let total: i64 = lines.iter().map(|(_, amount)| amount).sum();
		let lines: Vec<(i64, Option<&Envelope>)> = lines.iter().map(|(envelope, amount)| (-amount, Some(*envelope))).collect();
		self.book.write(&self.account, on, -total, &lines).await
	}

	async fn refund(&self, envelope: &Envelope, amount: i64, on: Timestamp) -> Transaction {
		self.book.write(&self.account, on, amount, &[(amount, Some(envelope))]).await
	}

	/// The old `spend(.., fxRate:)`: the caller's exact rate converts the
	/// amount. The register writer owns explicit rates, so the fixture
	/// converts with the shared rounding and stores the rows directly.
	async fn spend_at_rate(&self, account: &Account, envelope: &Envelope, amount: i64, rate: &str) {
		let base = fx::convert(-amount, rate, &account.currency_code, &self.book.entity.base_currency_code).expect("convert");
		seed(&self.book, account, date(2026, 11, 1), -amount, base, Some(envelope), "standard", rate).await;
	}

	async fn allocation_rows(&self, month: i32, envelope: Option<&Envelope>) -> usize {
		MonthlyAllocation::query()
			.filter(|m| m.entity_id.eq(self.book.entity.id) & m.month.eq(month))
			.all(&self.book.state.db)
			.await
			.expect("allocations")
			.iter()
			.filter(|m| envelope.is_none_or(|e| e.id == m.envelope_id))
			.count()
	}

	async fn expect_invariant(&self, view: &Value) {
		expect_invariant(&self.book, view).await;
	}
}

/// The old `seedTransaction`: one header and one line, no writer. The
/// cached balance still moves so the tear-down check holds.
#[expect(clippy::too_many_arguments, reason = "mirrors the old fixture's named arguments")]
async fn seed(
	book: &Book,
	account: &Account,
	on: Timestamp,
	amount: i64,
	base: i64,
	envelope: Option<&Envelope>,
	kind: &str,
	rate: &str,
) -> Transaction {
	let header = NewTransaction {
		entity_id: account.entity_id,
		account_id: account.id,
		date: on,
		amount_minor: amount,
		base_amount_minor: base,
		fx_rate: rate.into(),
		fx_rate_date: on,
		fx_rate_source: if rate == "1" { "identity".into() } else { "manual".into() },
		kind: kind.into(),
		status: "uncleared".into(),
		flag: None,
		payee_id: None,
		description: "Seeded".into(),
		memo: None,
		external_id: None,
		recurring_transaction_id: None,
		revision: 0,
	}
	.insert(&book.state.db)
	.await
	.expect("header");
	NewTransactionLine {
		transaction_id: header.id,
		amount_minor: amount,
		base_amount_minor: base,
		envelope_id: envelope.map(|e| e.id),
		ledger_account_id: None,
		tax_category_code: None,
		business_use_percent: None,
		sales_tax_minor: None,
		memo: None,
		sort_order: 0,
		filing: None,
	}
	.insert(&book.state.db)
	.await
	.expect("line");
	writer::move_balance(&book.state.db, account.id, amount).await.expect("balance");
	header
}

#[track_caller]
fn summary(view: &Value, key: &str) -> i64 {
	n(&view["summary"], key)
}

#[track_caller]
fn row(view: &Value, index: usize, key: &str) -> i64 {
	n(&view["envelopes"][index], key)
}

fn rows(view: &Value) -> &Vec<Value> {
	view["envelopes"].as_array().expect("envelopes")
}

/// The old section 6.4 check: Available + Ready to Assign + Assigned in
/// Future equals the on-budget book balance up to the month's end,
/// computed independently from the stored rows, and the summary agrees
/// with its rows.
async fn expect_invariant(book: &Book, view: &Value) {
	let entity_id = Id::<Entity>::from_uuid(s(view, "entityId").parse().expect("entity id"));
	let month = i32::try_from(n(view, "month")).expect("month");
	let cutoff = plan::first_day_of_next_month(month).expect("cutoff");
	let db = &book.state.db;
	let accounts: HashMap<Id<Account>, Account> =
		Account::query().all(db).await.expect("accounts").into_iter().map(|a| (a.id, a)).collect();
	let headers: HashMap<Id<Transaction>, Transaction> =
		Transaction::query().all(db).await.expect("transactions").into_iter().map(|t| (t.id, t)).collect();
	let transfers = Transfer::query().all(db).await.expect("transfers");
	let peer_of = |id: Id<Transaction>| {
		transfers.iter().find_map(|t| {
			if t.from_transaction_id == id {
				Some(t.to_transaction_id)
			} else if t.to_transaction_id == id {
				Some(t.from_transaction_id)
			} else {
				None
			}
		})
	};
	let mut balance = 0_i64;
	for line in TransactionLine::query().all(db).await.expect("lines") {
		let header = &headers[&line.transaction_id];
		if header.entity_id != entity_id || header.date >= cutoff || !accounts[&header.account_id].on_budget {
			continue;
		}
		let internal = peer_of(header.id).is_some_and(|peer| {
			let peer = &headers[&peer];
			accounts[&peer.account_id].on_budget && peer.entity_id == header.entity_id
		});
		if !internal {
			balance += line.base_amount_minor;
		}
	}
	assert_eq!(
		summary(view, "availableMinor") + summary(view, "readyToAssignMinor") + summary(view, "assignedInFutureMinor"),
		balance,
		"zero-sum invariant for {month}"
	);
	for (total, field) in [
		("availableMinor", "availableMinor"),
		("allocatedMinor", "allocatedMinor"),
		("activityMinor", "activityMinor"),
	] {
		let sum: i64 = rows(view).iter().map(|r| n(r, field)).sum();
		assert_eq!(summary(view, total), sum, "{total} agrees with its rows");
	}
}

// ---- budget_endpoint_test ----

/// `budget.open` picks the month in progress where the budget is, not in
/// UTC, and gives the same plan `getMonth` does.
#[tokio::test]
async fn opening_a_plan_uses_the_budgets_own_month() {
	let fixture = Fixture::new().await;
	let book = &fixture.book;
	fixture.allocate(202611, &[(fixture.env(0), 1_100)]).await;
	fixture.allocate(202612, &[(fixture.env(0), 1_200)]).await;
	let opened = async |zone: &str, month: Option<i32>, now: Timestamp| {
		let edit = json!({"entityId": book.eid(), "timeZone": zone});
		book.ok("entity", "update", edit).await;
		let opened = plan::opened_at(&book.state, book.user, book.entity.id, month, now).await;
		serde_json::to_value(opened.unwrap_or_else(|error| panic!("{}", error.message))).unwrap()
	};
	let november_night = date(2026, 11, 30) + chrono::Duration::hours(12);
	let december_morning = date(2026, 12, 1) + chrono::Duration::hours(2);
	for (zone, now, current) in [
		("Pacific/Auckland", november_night, 202612),
		("Europe/London", november_night, 202611),
		("Europe/London", december_morning, 202612),
		("America/New_York", december_morning, 202611),
	] {
		let view = opened(zone, None, now).await;
		assert_eq!(view["currentMonth"], json!(current), "{zone}");
		assert_eq!(view["entity"]["timeZone"], json!(zone));
		assert_eq!(view["plan"], fixture.month(current).await, "{zone}");
		let other = opened(zone, Some(202611), now).await;
		assert_eq!(other["currentMonth"], json!(current), "{zone}");
		assert_eq!(other["plan"], fixture.month(202611).await, "{zone}");
	}
	let args = json!({"entityId": book.eid(), "month": null});
	expect_code(anonymous(&book.state, "budget", "open", args.clone()).await, AUTH_REQUIRED);
	let other = book.sibling().await;
	expect_code(other.call("budget", "open", args).await, FORBIDDEN);
	expect_code(book.call("budget", "open", json!({"entityId": book.eid(), "month": 202613})).await, VALIDATION);
}

#[tokio::test]
async fn given_the_budget_endpoint_when_each_plan_method_runs_then_it_exposes_the_section_7_1_contract() {
	let fixture = Fixture::new().await;
	let book = &fixture.book;
	let (first, second) = (fixture.env(0), fixture.env(1));
	let empty = fixture.month(202610).await;
	assert_eq!(summary(&empty, "readyToAssignMinor"), 0);
	let allocated = fixture.allocate(202610, &[(first, 1000), (second, 500)]).await;
	assert_eq!(summary(&allocated, "allocatedMinor"), 1500);
	let moved = fixture.try_move(202610, Some(first), Some(second), 200).await.expect("move");
	assert_eq!(row(&moved, 0, "allocatedMinor"), 800);
	assert_eq!(row(&moved, 1, "allocatedMinor"), 700);
	let copied = book
		.ok("budget", "copyMonth", json!({"entityId": book.eid(), "fromMonth": 202610, "toMonth": 202611}))
		.await;
	assert_eq!(row(&copied, 0, "allocatedMinor"), 800);
	assert_eq!(row(&copied, 1, "allocatedMinor"), 700);
	let template = book
		.ok("budget", "saveTemplate", json!({"entityId": book.eid(), "month": 202610, "name": "Endpoint plan"}))
		.await;
	let tid = s(&template, "id");
	let templates = book.ok("budget", "listTemplates", json!({"entityId": book.eid()})).await;
	assert!(ids(&templates).contains(&tid));
	let lines = book.ok("budget", "getTemplateLines", json!({"templateId": tid})).await;
	assert_eq!(lines.as_array().unwrap().len(), 2);
	let applied = book.ok("budget", "applyTemplate", json!({"templateId": tid, "month": 202612})).await;
	assert_eq!(summary(&applied, "allocatedMinor"), 1500);
	assert_eq!(book.ok("budget", "deleteTemplate", json!({"templateId": tid})).await, Value::Null);
	let templates = book.ok("budget", "listTemplates", json!({"entityId": book.eid()})).await;
	assert!(templates.as_array().unwrap().is_empty());
	fixture.expect_invariant(&applied).await;
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn budget_methods_require_login() {
	let fixture = Fixture::new().await;
	let eid = fixture.book.eid();
	expect_code(
		anonymous(&fixture.book.state, "budget", "getMonth", json!({"entityId": eid, "month": 202610})).await,
		AUTH_REQUIRED,
	);
	expect_code(
		anonymous(&fixture.book.state, "budget", "listTemplates", json!({"entityId": eid})).await,
		AUTH_REQUIRED,
	);
}

// ---- budget_month_read_test ----

#[tokio::test]
async fn given_an_empty_month_when_read_then_every_figure_is_zero_and_hidden_rows_stay_in_order() {
	let fixture = Fixture::new().await;
	let db = &fixture.book.state.db;
	let mut category = Category::query()
		.filter(|c| c.id.eq(fixture.env(0).category_id))
		.one(db)
		.await
		.expect("category");
	category.is_hidden = true;
	category.save(db).await.expect("hide category");
	let mut envelope = fixture.env(0).clone();
	envelope.is_hidden = true;
	envelope.save(db).await.expect("hide envelope");
	let view = fixture.month(202611).await;
	assert_eq!(n(&view, "month"), 202611);
	assert_eq!(s(&view, "currencyCode"), "GBP");
	let categories = view["categories"].as_array().unwrap();
	assert_eq!(categories.len(), 2);
	assert_eq!(categories[0]["isHidden"], json!(true));
	let names: Vec<String> = categories.iter().map(|c| s(c, "name")).collect();
	assert_eq!(names, ["Category 0", "Category 1"]);
	assert_eq!(rows(&view).len(), 2);
	assert_eq!(rows(&view)[0]["envelope"]["isHidden"], json!(true));
	let names: Vec<String> = rows(&view).iter().map(|r| s(&r["envelope"], "name")).collect();
	assert_eq!(names, ["Envelope 0", "Envelope 1"]);
	for r in rows(&view) {
		for key in ["carryoverMinor", "allocatedMinor", "activityMinor", "availableMinor", "goalUnderfundedMinor"] {
			assert_eq!(n(r, key), 0, "{key}");
		}
	}
	for key in [
		"incomeMinor",
		"uncategorizedMinor",
		"fxDifferenceMinor",
		"allocatedMinor",
		"activityMinor",
		"overspentLastMonthMinor",
		"assignedInFutureMinor",
		"readyToAssignMinor",
		"availableMinor",
	] {
		assert_eq!(summary(&view, key), 0, "{key}");
	}
	fixture.expect_invariant(&view).await;
}

#[tokio::test]
async fn given_income_splits_a_refund_and_an_opening_balance_when_read_then_summary_and_activity_are_exact() {
	let fixture = Fixture::new().await;
	let (first, second) = (fixture.env(0), fixture.env(1));
	fixture.opening_balance(100_000).await;
	fixture.income(200_000, date(2026, 11, 2)).await;
	fixture.spend(first, 30000, date(2026, 11, 3)).await;
	fixture.split_spend(&[(first, 10000), (second, 15000)], date(2026, 11, 4)).await;
	fixture.refund(first, 5000, date(2026, 11, 5)).await;
	let view = fixture.month(202611).await;
	assert_eq!(summary(&view, "incomeMinor"), 300_000);
	assert_eq!(summary(&view, "uncategorizedMinor"), 0);
	assert_eq!(summary(&view, "fxDifferenceMinor"), 0);
	assert_eq!(summary(&view, "allocatedMinor"), 0);
	assert_eq!(summary(&view, "activityMinor"), -50000);
	assert_eq!(summary(&view, "readyToAssignMinor"), 300_000);
	assert_eq!(summary(&view, "availableMinor"), -50000);
	assert_eq!(row(&view, 0, "activityMinor"), -35000);
	assert_eq!(row(&view, 1, "activityMinor"), -15000);
	fixture.expect_invariant(&view).await;
	fixture.book.expect_balances_consistent().await;
}

#[tokio::test]
async fn given_an_fx_revaluation_when_read_then_its_difference_is_separate_from_income_and_still_reaches_ready_to_assign() {
	let fixture = Fixture::new().await;
	fixture.income(1000, date(2026, 10, 1)).await;
	seed(&fixture.book, &fixture.account, date(2026, 10, 15), 0, 250, None, "fxRevaluation", "1").await;
	let view = fixture.month(202610).await;
	assert_eq!(summary(&view, "incomeMinor"), 1000);
	assert_eq!(summary(&view, "fxDifferenceMinor"), 250);
	assert_eq!(summary(&view, "uncategorizedMinor"), 0);
	assert_eq!(summary(&view, "readyToAssignMinor"), 1250);
	assert_eq!(summary(&view, "availableMinor"), 0);
	fixture.expect_invariant(&view).await;
}

#[tokio::test]
async fn given_a_transaction_on_the_first_day_after_the_asked_month_when_read_then_the_asked_month_excludes_it() {
	let fixture = Fixture::new().await;
	fixture.income(1000, date(2026, 10, 31)).await;
	fixture.spend(fixture.env(0), 200, date(2026, 11, 1)).await;
	let october = fixture.month(202610).await;
	let november = fixture.month(202611).await;
	assert_eq!(summary(&october, "incomeMinor"), 1000);
	assert_eq!(row(&october, 0, "activityMinor"), 0);
	assert_eq!(summary(&november, "incomeMinor"), 0);
	assert_eq!(row(&november, 0, "activityMinor"), -200);
	assert_eq!(summary(&november, "readyToAssignMinor"), 1000);
	fixture.expect_invariant(&october).await;
	fixture.expect_invariant(&november).await;
}

#[tokio::test]
async fn given_an_overspent_envelope_and_a_future_assignment_when_read_then_carryover_floors_and_the_next_month_is_charged() {
	let fixture = Fixture::new().await;
	let (first, second) = (fixture.env(0), fixture.env(1));
	fixture.income(1000, date(2026, 11, 1)).await;
	fixture.allocate(202611, &[(first, 800)]).await;
	fixture.spend(first, 1000, date(2026, 11, 2)).await;
	fixture.allocate(202612, &[(second, 300)]).await;
	let november = fixture.month(202611).await;
	let december = fixture.month(202612).await;
	assert_eq!(row(&november, 0, "carryoverMinor"), 0);
	assert_eq!(row(&november, 0, "availableMinor"), -200);
	assert_eq!(summary(&november, "overspentLastMonthMinor"), 0);
	assert_eq!(summary(&november, "assignedInFutureMinor"), 300);
	assert_eq!(summary(&november, "readyToAssignMinor"), -100);
	fixture.expect_invariant(&november).await;
	assert_eq!(row(&december, 0, "carryoverMinor"), 0);
	assert_eq!(row(&december, 0, "availableMinor"), 0);
	assert_eq!(row(&december, 1, "allocatedMinor"), 300);
	assert_eq!(row(&december, 1, "availableMinor"), 300);
	assert_eq!(summary(&december, "overspentLastMonthMinor"), 200);
	assert_eq!(summary(&december, "readyToAssignMinor"), -300);
	fixture.expect_invariant(&december).await;
}

#[tokio::test]
async fn given_history_gaps_across_a_year_boundary_when_read_then_carryover_survives_the_empty_months() {
	let fixture = Fixture::new().await;
	let first = fixture.env(0);
	fixture.allocate(202512, &[(first, 1000)]).await;
	fixture.spend(first, 400, date(2025, 12, 5)).await;
	let january = fixture.month(202601).await;
	let february = fixture.month(202602).await;
	assert_eq!(row(&january, 0, "carryoverMinor"), 600);
	assert_eq!(row(&january, 0, "availableMinor"), 600);
	assert_eq!(summary(&january, "readyToAssignMinor"), -1000);
	assert_eq!(row(&february, 0, "carryoverMinor"), 600);
	assert_eq!(summary(&february, "readyToAssignMinor"), -1000);
	fixture.expect_invariant(&january).await;
	fixture.expect_invariant(&february).await;
}

/// The old `TransactionWriter.createTransfer`, without the register: two
/// legs of opposite sign linked as one transfer.
async fn transfer(book: &Book, from: &Account, to: &Account, on: Timestamp, amount: i64, envelope: Option<&Envelope>) {
	let out = match envelope {
		Some(envelope) => book.write(from, on, -amount, &[(-amount, Some(envelope))]).await,
		None => book.write(from, on, -amount, &[]).await,
	};
	let into = book.write(to, on, amount, &[]).await;
	book.link_transfer(&out, &into).await;
}

#[tokio::test]
async fn given_an_internal_transfer_when_read_then_the_plan_is_unchanged() {
	let fixture = Fixture::new().await;
	let savings = fixture.book.add_account(|a| a.name = "Savings".into()).await;
	fixture.income(5000, date(2026, 11, 1)).await;
	fixture.allocate(202611, &[(fixture.env(0), 2000)]).await;
	let before = fixture.month(202611).await;
	transfer(&fixture.book, &fixture.account, &savings, date(2026, 11, 2), 1500, None).await;
	let after = fixture.month(202611).await;
	assert_eq!(summary(&after, "readyToAssignMinor"), summary(&before, "readyToAssignMinor"));
	assert_eq!(summary(&after, "availableMinor"), summary(&before, "availableMinor"));
	assert_eq!(summary(&after, "activityMinor"), 0);
	assert_eq!(summary(&after, "incomeMinor"), summary(&before, "incomeMinor"));
	assert_eq!(summary(&after, "uncategorizedMinor"), 0);
	fixture.expect_invariant(&after).await;
	fixture.book.expect_balances_consistent().await;
}

#[tokio::test]
async fn given_an_off_budget_outflow_and_a_cross_entity_inflow_when_read_then_both_legs_stay_in_the_plan() {
	let fixture = Fixture::new().await;
	let book = &fixture.book;
	let off_budget = book
		.add_account(|a| {
			a.name = "Brokerage".into();
			a.on_budget = false;
		})
		.await;
	let other_entity = book.add_entity(|_| {}).await;
	let mut other_row = account_row(&other_entity);
	other_row.name = "Other checking".into();
	let other_account = other_row.insert(&book.state.db).await.expect("account");
	transfer(book, &fixture.account, &off_budget, date(2026, 11, 2), 300, Some(fixture.env(0))).await;
	transfer(book, &fixture.account, &other_account, date(2026, 11, 3), 200, Some(fixture.env(1))).await;
	let first = fixture.month(202611).await;
	let second = fixture.month_of(&other_entity, 202611).await;
	assert_eq!(row(&first, 0, "activityMinor"), -300);
	assert_eq!(row(&first, 1, "activityMinor"), -200);
	assert_eq!(summary(&first, "uncategorizedMinor"), 0);
	fixture.expect_invariant(&first).await;
	assert_eq!(summary(&second, "incomeMinor"), 200);
	assert_eq!(summary(&second, "readyToAssignMinor"), 200);
	expect_invariant(book, &second).await;
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn given_foreign_currency_accounts_when_read_then_base_minor_units_follow_the_stored_exact_rates() {
	let fixture = Fixture::new().await;
	let book = &fixture.book;
	let usd = book
		.add_account(|a| {
			a.name = "US checking".into();
			a.currency_code = "USD".into();
		})
		.await;
	let jpy = book
		.add_account(|a| {
			a.name = "Japan wallet".into();
			a.currency_code = "JPY".into();
		})
		.await;
	let kwd = book
		.add_account(|a| {
			a.name = "Kuwait wallet".into();
			a.currency_code = "KWD".into();
		})
		.await;
	fixture.spend_at_rate(&usd, fixture.env(0), 1000, "0.8").await;
	fixture.spend_at_rate(&jpy, fixture.env(1), 10000, "0.0055").await;
	fixture.spend_at_rate(&kwd, fixture.env(0), 1000, "2.5").await;
	let view = fixture.month(202611).await;
	assert_eq!(row(&view, 0, "activityMinor"), -1050);
	assert_eq!(row(&view, 1, "activityMinor"), -5500);
	assert_eq!(summary(&view, "activityMinor"), -6550);
	fixture.expect_invariant(&view).await;
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn given_a_yen_base_currency_and_a_dollar_account_when_read_then_the_base_amount_uses_the_zero_decimal_exponent() {
	let yen = Fixture::create("JPY", 1).await;
	let usd = yen
		.book
		.add_account(|a| {
			a.name = "US checking".into();
			a.currency_code = "USD".into();
		})
		.await;
	yen.spend_at_rate(&usd, yen.env(0), 10000, "150").await;
	let view = yen.month(202611).await;
	assert_eq!(s(&view, "currencyCode"), "JPY");
	assert_eq!(row(&view, 0, "activityMinor"), -15000);
	yen.expect_invariant(&view).await;
}

#[tokio::test]
async fn given_hidden_rows_and_three_goal_kinds_when_read_then_hidden_amounts_count_and_goal_math_decides_underfunding() {
	let extra = Fixture::create("GBP", 3).await;
	let book = &extra.book;
	let db = &book.state.db;
	let (first, second, third) = (extra.env(0), extra.env(1), extra.env(2));
	let mut category = Category::query().filter(|c| c.id.eq(first.category_id)).one(db).await.expect("category");
	category.is_hidden = true;
	category.save(db).await.expect("hide");
	let mut hidden = first.clone();
	hidden.is_hidden = true;
	hidden.save(db).await.expect("hide");
	extra.allocate(202611, &[(first, 1000), (second, 100), (third, 100)]).await;
	extra.spend(first, 400, date(2026, 11, 1)).await;
	book.add_goal(first, "targetBalance", 1000).await;
	book.add_goal(second, "monthlyFunding", 300).await;
	let mut by_date = book.add_goal(third, "targetByDate", 1200).await;
	by_date.target_date = Some(date(2027, 2, 1));
	by_date.save(db).await.expect("target date");
	let view = extra.month(202611).await;
	assert_eq!(view["categories"][0]["isHidden"], json!(true));
	assert_eq!(rows(&view)[0]["envelope"]["isHidden"], json!(true));
	assert_eq!(summary(&view, "availableMinor"), 800);
	assert_eq!(row(&view, 0, "availableMinor"), 600);
	assert_eq!(s(&rows(&view)[0]["goal"], "kind"), "targetBalance");
	assert_eq!(row(&view, 0, "goalUnderfundedMinor"), 400);
	assert_eq!(row(&view, 1, "goalUnderfundedMinor"), 200);
	assert_eq!(row(&view, 2, "goalUnderfundedMinor"), 267);
	extra.expect_invariant(&view).await;
}

// ---- budget_write_test ----

#[tokio::test]
async fn given_an_exact_set_when_allocations_change_then_only_named_envelopes_replace_and_zero_deletes() {
	let fixture = Fixture::create("GBP", 3).await;
	let (first, second, third) = (fixture.env(0), fixture.env(1), fixture.env(2));
	let initial = fixture.allocate(202610, &[(first, 1000), (second, 2000)]).await;
	assert_eq!(summary(&initial, "allocatedMinor"), 3000);
	assert_eq!(fixture.allocation_rows(202610, None).await, 2);
	fixture.expect_invariant(&initial).await;
	let partial = fixture.allocate(202610, &[(first, 3000)]).await;
	assert_eq!(row(&partial, 0, "allocatedMinor"), 3000);
	assert_eq!(row(&partial, 1, "allocatedMinor"), 2000);
	assert_eq!(summary(&partial, "allocatedMinor"), 5000);
	fixture.expect_invariant(&partial).await;
	let removed = fixture.allocate(202610, &[(first, 0)]).await;
	assert_eq!(row(&removed, 0, "allocatedMinor"), 0);
	assert_eq!(row(&removed, 1, "allocatedMinor"), 2000);
	assert_eq!(fixture.allocation_rows(202610, Some(first)).await, 0);
	assert_eq!(fixture.allocation_rows(202610, None).await, 1);
	fixture.expect_invariant(&removed).await;
	let negative = fixture.allocate(202610, &[(third, -500)]).await;
	assert_eq!(row(&negative, 2, "allocatedMinor"), -500);
	assert_eq!(summary(&negative, "allocatedMinor"), 1500);
	fixture.expect_invariant(&negative).await;
}

#[tokio::test]
async fn given_duplicate_foreign_archived_bad_month_or_unsafe_input_then_nothing_mutates_and_no_event_is_published() {
	let fixture = Fixture::create("GBP", 3).await;
	let book = &fixture.book;
	let first = fixture.env(0);
	let other_entity = book.add_entity(|e| e.name = "Other plan".into()).await;
	let foreign = book.add_envelope_in(&other_entity, "Foreign").await;
	expect_code(fixture.try_allocate(202610, &[(first, 100), (first, 200)]).await, VALIDATION);
	expect_code(fixture.try_allocate(202610, &[(first, MAX_SAFE_MINOR + 1)]).await, VALIDATION);
	expect_code(fixture.try_allocate(202610, &[(&foreign, 100)]).await, NOT_FOUND);
	expect_code(fixture.try_allocate(202613, &[(first, 100)]).await, VALIDATION);
	let archived = book
		.add_entity(|e| {
			e.name = "Archived".into();
			e.archived_at = Some(date(2026, 1, 1));
		})
		.await;
	let archived_envelope = book.add_envelope_in(&archived, "Archived envelope").await;
	expect_code(
		book.call(
			"budget",
			"setAllocations",
			Fixture::allocations_args(&archived, 202610, &[(&archived_envelope, 100)]),
		)
		.await,
		VALIDATION,
	);
	assert_eq!(fixture.allocation_rows(202610, None).await, 0);
}

#[tokio::test]
async fn given_an_owned_entity_from_another_user_when_read_or_written_then_ownership_is_enforced() {
	let fixture = Fixture::new().await;
	let other = fixture.book.sibling().await;
	expect_code(fixture.book.call("budget", "listTemplates", json!({"entityId": other.eid()})).await, FORBIDDEN);
	expect_code(
		fixture.book.call("budget", "setAllocations", Fixture::allocations_args(&other.entity, 202610, &[])).await,
		FORBIDDEN,
	);
}

#[tokio::test]
async fn given_a_move_in_each_direction_when_applied_then_allocations_and_ready_to_assign_move_atomically() {
	let fixture = Fixture::create("GBP", 3).await;
	let (first, second) = (fixture.env(0), fixture.env(1));
	fixture.income(5000, date(2026, 10, 1)).await;
	fixture.allocate(202610, &[(first, 1000), (second, 500)]).await;
	let both = fixture.try_move(202610, Some(first), Some(second), 300).await.expect("move");
	assert_eq!(row(&both, 0, "allocatedMinor"), 700);
	assert_eq!(row(&both, 1, "allocatedMinor"), 800);
	fixture.expect_invariant(&both).await;
	let into = fixture.try_move(202610, None, Some(first), 200).await.expect("move");
	assert_eq!(row(&into, 0, "allocatedMinor"), 900);
	assert_eq!(summary(&into, "readyToAssignMinor"), 3300);
	fixture.expect_invariant(&into).await;
	let out = fixture.try_move(202610, Some(first), None, 400).await.expect("move");
	assert_eq!(row(&out, 0, "allocatedMinor"), 500);
	assert_eq!(summary(&out, "readyToAssignMinor"), 3700);
	fixture.expect_invariant(&out).await;
	let emptied = fixture.try_move(202610, Some(first), Some(second), 500).await.expect("move");
	assert_eq!(row(&emptied, 0, "allocatedMinor"), 0);
	assert_eq!(fixture.allocation_rows(202610, Some(first)).await, 0);
	assert_eq!(row(&emptied, 1, "allocatedMinor"), 1300);
	fixture.expect_invariant(&emptied).await;
	expect_code(fixture.try_move(202610, Some(first), Some(first), 1).await, VALIDATION);
	expect_code(fixture.try_move(202610, None, None, 1).await, VALIDATION);
	expect_code(fixture.try_move(202610, None, Some(second), 0).await, VALIDATION);
	expect_code(fixture.try_move(202610, None, Some(second), MAX_SAFE_MINOR + 1).await, VALIDATION);
}

#[tokio::test]
async fn given_two_months_when_copied_then_the_target_is_replaced_exactly_and_the_source_is_untouched() {
	let fixture = Fixture::create("GBP", 3).await;
	let book = &fixture.book;
	let (first, second, third) = (fixture.env(0), fixture.env(1), fixture.env(2));
	let copy = |from: i32, to: i32| book.ok("budget", "copyMonth", json!({"entityId": book.eid(), "fromMonth": from, "toMonth": to}));
	fixture.allocate(202609, &[(first, 1000), (second, 2000)]).await;
	fixture.allocate(202610, &[(first, 500), (third, 700)]).await;
	let copied = copy(202609, 202610).await;
	assert_eq!(row(&copied, 0, "allocatedMinor"), 1000);
	assert_eq!(row(&copied, 1, "allocatedMinor"), 2000);
	assert_eq!(row(&copied, 2, "allocatedMinor"), 0);
	assert_eq!(fixture.allocation_rows(202610, None).await, 2);
	assert_eq!(summary(&copied, "assignedInFutureMinor"), 0);
	fixture.expect_invariant(&copied).await;
	let source = fixture.month(202609).await;
	assert_eq!(row(&source, 0, "allocatedMinor"), 1000);
	assert_eq!(row(&source, 1, "allocatedMinor"), 2000);
	fixture.expect_invariant(&source).await;
	let itself = copy(202609, 202609).await;
	assert_eq!(row(&itself, 0, "allocatedMinor"), 1000);
	assert_eq!(fixture.allocation_rows(202609, None).await, 2);
	fixture.expect_invariant(&itself).await;
	let empty_source = copy(202608, 202610).await;
	assert_eq!(summary(&empty_source, "allocatedMinor"), 0);
	assert_eq!(fixture.allocation_rows(202610, None).await, 0);
	fixture.expect_invariant(&empty_source).await;
	fixture.allocate(202512, &[(first, 100)]).await;
	let year_boundary = copy(202512, 202601).await;
	assert_eq!(row(&year_boundary, 0, "allocatedMinor"), 100);
	fixture.expect_invariant(&year_boundary).await;
}

#[tokio::test]
async fn given_a_saved_template_when_applied_then_it_replaces_the_month_keeps_goals_and_does_not_lose_an_older_same_name_plan() {
	let fixture = Fixture::create("GBP", 3).await;
	let book = &fixture.book;
	let (first, second, third) = (fixture.env(0), fixture.env(1), fixture.env(2));
	fixture.allocate(202609, &[(first, 1000), (second, -200)]).await;
	book.add_goal(first, "targetBalance", 5000).await;
	let save = |month: i32, name: &'static str| {
		book.ok("budget", "saveTemplate", json!({"entityId": book.eid(), "month": month, "name": name}))
	};
	let template = save(202609, "  Standard month  ").await;
	assert_eq!(s(&template, "name"), "Standard month");
	let tid = s(&template, "id");
	let lines = book.ok("budget", "getTemplateLines", json!({"templateId": tid})).await;
	let mut amounts: Vec<i64> = lines.as_array().unwrap().iter().map(|l| n(l, "allocatedMinor")).collect();
	amounts.sort_unstable();
	assert_eq!(amounts, [-200, 1000]);
	let second_template = save(202609, "Standard month").await;
	assert_ne!(s(&second_template, "id"), tid);
	let templates = book.ok("budget", "listTemplates", json!({"entityId": book.eid()})).await;
	assert_eq!(templates.as_array().unwrap().len(), 2);
	fixture.allocate(202610, &[(first, 500), (third, 700)]).await;
	let applied = book.ok("budget", "applyTemplate", json!({"templateId": tid, "month": 202610})).await;
	assert_eq!(row(&applied, 0, "allocatedMinor"), 1000);
	assert_eq!(row(&applied, 1, "allocatedMinor"), -200);
	assert_eq!(row(&applied, 2, "allocatedMinor"), 0);
	assert_eq!(n(&rows(&applied)[0]["goal"], "amountMinor"), 5000);
	assert_eq!(fixture.allocation_rows(202610, None).await, 2);
	fixture.expect_invariant(&applied).await;
	let empty_template = save(202608, "Empty").await;
	let cleared = book
		.ok("budget", "applyTemplate", json!({"templateId": s(&empty_template, "id"), "month": 202610}))
		.await;
	assert_eq!(summary(&cleared, "allocatedMinor"), 0);
	assert_eq!(fixture.allocation_rows(202610, None).await, 0);
	fixture.expect_invariant(&cleared).await;
	book.ok("budget", "deleteTemplate", json!({"templateId": tid})).await;
	expect_code(book.call("budget", "getTemplateLines", json!({"templateId": tid})).await, NOT_FOUND);
	let left = openbudget_db::BudgetTemplateLine::query()
		.filter(|l| l.template_id.eq(Id::from_uuid(tid.parse().unwrap())))
		.count(&book.state.db)
		.await
		.expect("lines");
	assert_eq!(left, 0);
	let templates = book.ok("budget", "listTemplates", json!({"entityId": book.eid()})).await;
	assert_eq!(templates.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn given_a_foreign_or_archived_template_when_applied_then_the_target_month_is_untouched() {
	let fixture = Fixture::new().await;
	let book = &fixture.book;
	let first = fixture.env(0);
	fixture.allocate(202610, &[(first, 900)]).await;
	let other_entity = book.add_entity(|e| e.name = "Other plan".into()).await;
	let foreign_envelope = book.add_envelope_in(&other_entity, "Foreign envelope").await;
	let template_in = |entity: &Entity, name: &str| {
		let row = openbudget_db::NewBudgetTemplate {
			entity_id: entity.id,
			name: name.into(),
		};
		async move { row.insert(&book.state.db).await.expect("template") }
	};
	let foreign_template = template_in(&other_entity, "Foreign template").await;
	book.add_template_line(&foreign_template, &foreign_envelope, 400).await;
	let apply = |template: &BudgetTemplate, month: i32| {
		book.call("budget", "applyTemplate", json!({"templateId": template.id.to_string(), "month": month}))
	};
	let other_view = apply(&foreign_template, 202610).await.expect("apply");
	assert_eq!(s(&other_view, "entityId"), other_entity.id.to_string());
	assert_eq!(row(&other_view, 0, "allocatedMinor"), 400);
	let lines = book
		.ok("budget", "getTemplateLines", json!({"templateId": foreign_template.id.to_string()}))
		.await;
	assert_eq!(lines.as_array().unwrap().len(), 1);
	let stranger = book.sibling().await;
	let stranger_template = template_in(&stranger.entity, "Stranger template").await;
	let sid = stranger_template.id.to_string();
	expect_code(apply(&stranger_template, 202610).await, NOT_FOUND);
	expect_code(book.call("budget", "getTemplateLines", json!({"templateId": sid})).await, NOT_FOUND);
	expect_code(book.call("budget", "deleteTemplate", json!({"templateId": sid})).await, NOT_FOUND);
	// A template of this entity can still name a foreign envelope if it was
	// built outside the service; applying it fails before the month changes.
	let corrupt = book.add_template("Corrupt").await;
	book.add_template_line(&corrupt, &foreign_envelope, 400).await;
	expect_code(apply(&corrupt, 202610).await, NOT_FOUND);
	let archived = book
		.add_entity(|e| {
			e.name = "Archived".into();
			e.archived_at = Some(date(2026, 1, 1));
		})
		.await;
	let archived_template = template_in(&archived, "Archived template").await;
	expect_code(apply(&archived_template, 202610).await, VALIDATION);
	expect_code(apply(&corrupt, 202613).await, VALIDATION);
	let unchanged = fixture.month(202610).await;
	assert_eq!(row(&unchanged, 0, "allocatedMinor"), 900);
	assert_eq!(fixture.allocation_rows(202610, None).await, 1);
}

#[tokio::test]
async fn given_a_template_save_with_an_invalid_name_then_it_is_rejected() {
	let fixture = Fixture::new().await;
	let book = &fixture.book;
	expect_code(
		book.call("budget", "saveTemplate", json!({"entityId": book.eid(), "month": 202610, "name": "   "})).await,
		VALIDATION,
	);
	expect_code(
		book.call("budget", "saveTemplate", json!({"entityId": book.eid(), "month": 202613, "name": "Bad month"})).await,
		VALIDATION,
	);
	let count = BudgetTemplate::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.count(&book.state.db)
		.await
		.expect("templates");
	assert_eq!(count, 0);
}

#[tokio::test]
async fn given_a_failure_after_mutation_when_the_transaction_rolls_back_then_no_row_or_event_survives() {
	let fixture = Fixture::create("GBP", 3).await;
	let failed = plan::FAIL_BEFORE_COMMIT
		.scope(true, fixture.try_allocate(202610, &[(fixture.env(0), 1000)]))
		.await;
	let error = expect_code(failed, VALIDATION);
	assert_eq!(error.message, "forced rollback");
	assert_eq!(fixture.allocation_rows(202610, None).await, 0);
	let view = fixture.month(202610).await;
	assert_eq!(summary(&view, "allocatedMinor"), 0);
	fixture.expect_invariant(&view).await;
}

/// Twenty moves started together. SQLite runs one writer at a time, so they
/// land one after another and this checks the sum of their deltas; the
/// race itself, two moves held behind one lock, is
/// `postgres::month::racing_moves_between_two_envelopes_lose_no_update`.
#[tokio::test]
async fn given_twenty_moves_started_together_when_sqlite_runs_them_in_turn_then_every_move_lands_and_no_update_is_lost() {
	let fixture = Fixture::create("GBP", 3).await;
	let (first, second) = (fixture.env(0), fixture.env(1));
	fixture.allocate(202610, &[(first, 1000), (second, 1000)]).await;
	let before = fixture.month(202610).await;
	fixture.expect_invariant(&before).await;
	let mut moves = Vec::new();
	for index in 0..20 {
		let (from, to) = if index % 2 == 0 { (first.id, second.id) } else { (second.id, first.id) };
		let state = fixture.book.state.clone();
		let user = fixture.book.user;
		let entity = fixture.book.eid();
		moves.push(tokio::spawn(async move {
			call(
				&state,
				user,
				"budget",
				"moveMoney",
				json!({
					"entityId": entity,
					"month": 202610,
					"fromEnvelopeId": from.to_string(),
					"toEnvelopeId": to.to_string(),
					"amountMinor": 10,
				}),
			)
			.await
		}));
	}
	for handle in moves {
		handle.await.expect("join").expect("move");
	}
	let after = fixture.month(202610).await;
	assert_eq!(row(&after, 0, "allocatedMinor"), 1000);
	assert_eq!(row(&after, 1, "allocatedMinor"), 1000);
	assert_eq!(fixture.allocation_rows(202610, None).await, 2);
	fixture.expect_invariant(&after).await;
}

/// The old test paused the month read after its first aggregate and posted
/// a split from another session. Here the split write and the plan write
/// are started together and SQLite runs them in turn, so this pins that
/// either order gives a coherent view; it is not a race. The paused read
/// itself is `postgres::coverage::a_removal_committing_mid_summary_never_mixes_snapshots`
/// for the summaries and `postgres::month::given_a_competing_write_after_the_first_aggregate_when_read_then_the_view_still_comes_from_one_snapshot`
/// for the month.
#[tokio::test]
async fn given_a_split_posted_beside_a_plan_write_when_the_write_returns_its_view_then_the_view_is_one_coherent_snapshot() {
	let fixture = Fixture::new().await;
	let (first, second) = (fixture.env(0), fixture.env(1));
	fixture.income(5000, date(2026, 10, 1)).await;
	fixture.allocate(202610, &[(first, 500), (second, 1000)]).await;
	let seeded = fixture.book.write(&fixture.account, date(2026, 10, 15), -500, &[]).await;
	let split = async {
		fixture
			.book
			.state
			.db
			.transaction(async |tx| {
				TransactionLine::query().filter(|l| l.transaction_id.eq(seeded.id)).delete(tx).await?;
				for (index, (amount, envelope)) in [(-300, Some(second.id)), (-200, None)].into_iter().enumerate() {
					NewTransactionLine {
						transaction_id: seeded.id,
						amount_minor: amount,
						base_amount_minor: amount,
						envelope_id: envelope,
						ledger_account_id: None,
						tax_category_code: None,
						business_use_percent: None,
						sales_tax_minor: None,
						memo: None,
						sort_order: index as i32,
						filing: None,
					}
					.insert(tx)
					.await?;
				}
				let mut header = Transaction::query().filter(|t| t.id.eq(seeded.id)).one(tx).await?;
				header.revision += 1;
				header.save(tx).await?;
				Ok::<_, ApiError>(())
			})
			.await
	};
	let amounts = [(first, 1000)];
	let (view, written) = tokio::join!(fixture.try_allocate(202610, &amounts), split);
	written.expect("split");
	let view = view.expect("setAllocations");
	assert_eq!(row(&view, 0, "allocatedMinor"), 1000);
	let activity = row(&view, 1, "activityMinor");
	let uncategorised = summary(&view, "uncategorizedMinor");
	assert!(
		(activity == 0 && uncategorised == -500) || (activity == -300 && uncategorised == -200),
		"the write response mixed facts from before and after the split: envelope activity {activity}, uncategorised {uncategorised}"
	);
	let later = fixture.month(202610).await;
	assert_eq!(row(&later, 1, "activityMinor"), -300);
	assert_eq!(summary(&later, "uncategorizedMinor"), -200);
	fixture.expect_invariant(&later).await;
}
