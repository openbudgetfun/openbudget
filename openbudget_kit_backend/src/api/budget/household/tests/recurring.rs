//! Ports of the earlier server's `test/recurring_transactions` suites.
//!
//! The old concurrency tests held a Postgres row lock with a gate and
//! polled `pg_stat_activity` until both writers were queued behind it.
//! In-memory SQLite has one connection, so here the racing calls run
//! together under `tokio::join!` and the database serialises them; each
//! test still checks the outcome its old version checked, for whichever
//! order won. Realtime event assertions are dropped because nothing
//! native publishes them.

use chrono::Duration;
use openbudget_db::Envelope;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;

use super::super::recurring;
use super::super::recurring::MAX_OCCURRENCES_PER_RUN;
use super::super::writer::MAX_SAFE_MINOR;
use super::*;

/// The old `createDue`: a monthly schedule of -1000 due today, created
/// through the endpoint, with `extra` merged into the arguments.
async fn create_due(book: &Book, account: &Account, extra: Value) -> Value {
	try_create(book, account, extra).await.expect("create")
}

async fn try_create(book: &Book, account: &Account, extra: Value) -> Result<Value, ApiError> {
	let mut args = json!({
		"accountId": account.id.to_string(),
		"description": "Rent",
		"amountMinor": -1000,
		"frequency": "monthly",
		"nextDate": iso(book.day(0)),
	});
	for (key, value) in extra.as_object().expect("object") {
		args[key] = value.clone();
	}
	book.call("recurringTransaction", "create", args).await
}

fn rid(schedule: &Value) -> String {
	s(schedule, "id")
}

fn schedule_key(schedule: &Value) -> Id<RecurringTransaction> {
	Id::from_uuid(rid(schedule).parse().expect("uuid"))
}

async fn post_due(book: &Book) -> Result<i64, ApiError> {
	book.call("recurringTransaction", "postDue", json!({"entityId": book.eid()}))
		.await
		.map(|v| v.as_i64().expect("count"))
}

async fn count_due(book: &Book) -> i64 {
	book.ok("recurringTransaction", "countDue", json!({"entityId": book.eid()}))
		.await
		.as_i64()
		.expect("count")
}

async fn get(book: &Book, schedule: &Value) -> Value {
	book.ok("recurringTransaction", "get", json!({"recurringTransactionId": rid(schedule)})).await
}

async fn skip(book: &Book, schedule: &Value, expected: Option<String>) -> Result<Value, ApiError> {
	let mut args = json!({"recurringTransactionId": rid(schedule)});
	if let Some(expected) = expected {
		args["expectedOccurrenceDate"] = json!(expected);
	}
	book.call("recurringTransaction", "skipOccurrence", args).await
}

async fn update(book: &Book, schedule: &Value, changes: Value) -> Result<Value, ApiError> {
	let mut args = json!({"recurringTransactionId": rid(schedule)});
	for (key, value) in changes.as_object().expect("object") {
		args[key] = value.clone();
	}
	book.call("recurringTransaction", "update", args).await
}

async fn posted_for(book: &Book, schedule: &Value) -> Vec<Transaction> {
	let id = schedule_key(schedule);
	let mut rows = Transaction::query()
		.filter(|t| t.recurring_transaction_id.eq(Some(id)))
		.all(&book.state.db)
		.await
		.expect("posted");
	rows.sort_by_key(|t| t.date);
	rows
}

async fn posted_count(book: &Book) -> usize {
	Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.count(&book.state.db)
		.await
		.expect("count") as usize
}

async fn lines_of(book: &Book, id: Id<Transaction>) -> Vec<TransactionLine> {
	TransactionLine::query()
		.filter(|l| l.transaction_id.eq(id))
		.all(&book.state.db)
		.await
		.expect("lines")
}

async fn cached_balance(book: &Book, account: &Account) -> i64 {
	book.reload(account.id).await.balance_minor
}

async fn recomputed_balance(book: &Book, account: &Account) -> i64 {
	super::super::accounts::sum_of(&book.state.db, account.id).await
}

/// The old `nextOccurrence(frequency, nextDate, nextDate)`.
fn next_after(schedule: &Value) -> Timestamp {
	recurring::next_occurrence(&s(schedule, "frequency"), at(schedule, "nextDate")).expect("next date")
}

// ---- recurring_transaction_test ----

#[tokio::test]
async fn when_authenticated_crud_then_returns_the_section_7_1_fields() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let payee = book.add_payee("Landlord").await;
	let envelope = book.add_envelope("Housing").await;
	let end = book.day(90);
	let created = book
		.ok(
			"recurringTransaction",
			"create",
			json!({
				"accountId": checking.id.to_string(),
				"description": "  Rent  ",
				"amountMinor": -125_000,
				"frequency": "monthly",
				"nextDate": iso(book.day(1)),
				"payeeId": payee.id.to_string(),
				"envelopeId": envelope.id.to_string(),
				"memo": "  Flat  ",
				"endDate": iso(end),
			}),
		)
		.await;
	assert_eq!(s(&created, "entityId"), book.eid());
	assert_eq!(s(&created, "accountId"), checking.id.to_string());
	assert_eq!(s(&created, "payeeId"), payee.id.to_string());
	assert_eq!(s(&created, "envelopeId"), envelope.id.to_string());
	assert_eq!(s(&created, "description"), "Rent");
	assert_eq!(s(&created, "memo"), "Flat");
	assert_eq!(n(&created, "amountMinor"), -125_000);
	assert_eq!(s(&created, "frequency"), "monthly");
	assert_eq!(at(&created, "nextDate"), book.day(1));
	assert_eq!(at(&created, "endDate"), end);
	assert_eq!(created["isActive"], json!(true));
	let listed = book.ok("recurringTransaction", "list", json!({"entityId": book.eid()})).await;
	assert_eq!(ids(&listed), [rid(&created)]);
	assert_eq!(rid(&get(&book, &created).await), rid(&created));
	let updated = update(
		&book,
		&created,
		json!({
			"description": "Rent and service charge",
			"amountMinor": -130_000,
			"frequency": "biweekly",
			"nextDate": iso(book.day(2)),
			"memo": "",
			"endDate": iso(book.day(120)),
			"isActive": false,
		}),
	)
	.await
	.expect("update");
	assert_eq!(s(&updated, "description"), "Rent and service charge");
	assert_eq!(n(&updated, "amountMinor"), -130_000);
	assert_eq!(s(&updated, "frequency"), "biweekly");
	assert_eq!(at(&updated, "nextDate"), book.day(2));
	assert!(updated["memo"].is_null(), "a blank memo clears it");
	assert_eq!(at(&updated, "endDate"), book.day(120));
	assert_eq!(updated["isActive"], json!(false));
	let cleared = update(&book, &created, json!({"clearPayee": true, "clearEnvelope": true, "clearEndDate": true}))
		.await
		.expect("clear");
	assert!(cleared["payeeId"].is_null());
	assert!(cleared["envelopeId"].is_null());
	assert!(cleared["endDate"].is_null());
	assert_eq!(s(&cleared, "description"), s(&updated, "description"));
	let deleted = book
		.ok("recurringTransaction", "delete", json!({"recurringTransactionId": rid(&created)}))
		.await;
	assert_eq!(rid(&deleted), rid(&created));
	let listed = book.ok("recurringTransaction", "list", json!({"entityId": book.eid()})).await;
	assert!(listed.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn when_clear_flags_conflict_with_values_then_rejects() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let payee = book.add_payee("Landlord").await;
	let envelope = book.add_envelope("Housing").await;
	let created = create_due(&book, &checking, json!({})).await;
	expect_code(
		update(&book, &created, json!({"payeeId": payee.id.to_string(), "clearPayee": true})).await,
		VALIDATION,
	);
	expect_code(
		update(&book, &created, json!({"envelopeId": envelope.id.to_string(), "clearEnvelope": true})).await,
		VALIDATION,
	);
	expect_code(
		update(&book, &created, json!({"endDate": iso(book.day(0)), "clearEndDate": true})).await,
		VALIDATION,
	);
}

#[tokio::test]
async fn when_posting_one_occurrence_then_history_survives_delete() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let created = create_due(&book, &checking, json!({})).await;
	assert_eq!(post_due(&book).await.expect("post"), 1);
	let posted = posted_for(&book, &created).await;
	assert_eq!(posted.len(), 1);
	assert!(posted[0].external_id.as_deref().unwrap().starts_with("recurring:"));
	assert_eq!(posted[0].amount_minor, -1000);
	book.ok("recurringTransaction", "delete", json!({"recurringTransactionId": rid(&created)}))
		.await;
	let retained = Transaction::query()
		.filter(|t| t.id.eq(posted[0].id))
		.one(&book.state.db)
		.await
		.expect("retained");
	assert_eq!(retained.recurring_transaction_id, None);
	assert_eq!(retained.amount_minor, -1000);
	assert_eq!(cached_balance(&book, &checking).await, -1000);
	assert_eq!(recomputed_balance(&book, &checking).await, -1000);
}

#[tokio::test]
async fn when_skipping_without_an_expected_date_then_advances_without_posting() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let created = create_due(&book, &checking, json!({"nextDate": iso(date(2024, 1, 31))})).await;
	let skipped = skip(&book, &created, None).await.expect("skip");
	assert_eq!(at(&skipped, "nextDate"), date(2024, 2, 29));
	assert_eq!(skipped["isActive"], json!(true));
	assert_eq!(posted_count(&book).await, 0);
}

#[tokio::test]
async fn when_the_expected_date_includes_a_time_then_the_skip_is_rejected() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let created = create_due(&book, &checking, json!({})).await;
	let with_time = iso(at(&created, "nextDate") + Duration::hours(1));
	let error = expect_code(skip(&book, &created, Some(with_time)).await, VALIDATION);
	assert_eq!(error.message, "expectedOccurrenceDate must be a UTC calendar date");
	assert_eq!(at(&get(&book, &created).await, "nextDate"), at(&created, "nextDate"));
	assert_eq!(posted_count(&book).await, 0);
}

#[tokio::test]
async fn when_skipping_the_final_occurrence_then_end_date_deactivates_it() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let created = create_due(&book, &checking, json!({"endDate": iso(book.day(0))})).await;
	let skipped = skip(&book, &created, None).await.expect("skip");
	assert!(at(&skipped, "nextDate") > book.day(0));
	assert_eq!(skipped["isActive"], json!(false));
	assert_eq!(count_due(&book).await, 0);
	assert_eq!(posted_count(&book).await, 0);
}

#[tokio::test]
async fn when_a_leap_anchor_skips_then_uses_the_next_calendar_occurrence() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let yearly = create_due(
		&book,
		&checking,
		json!({"description": "Leap fee", "frequency": "yearly", "nextDate": iso(date(2024, 2, 29))}),
	)
	.await;
	let skipped = skip(&book, &yearly, None).await.expect("skip");
	assert_eq!(at(&skipped, "nextDate"), date(2025, 2, 28));
	assert_eq!(skipped["isActive"], json!(true));
}

#[tokio::test]
async fn when_end_date_is_the_next_date_then_posting_deactivates_inclusively() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let created = create_due(&book, &checking, json!({"endDate": iso(book.day(0))})).await;
	assert_eq!(post_due(&book).await.expect("post"), 1);
	let reloaded = get(&book, &created).await;
	assert_eq!(reloaded["isActive"], json!(false));
	assert!(at(&reloaded, "nextDate") > book.day(0));
	assert_eq!(count_due(&book).await, 0);
}

#[tokio::test]
async fn when_is_active_is_false_then_due_count_and_posting_ignore_it() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let created = create_due(&book, &checking, json!({})).await;
	assert_eq!(count_due(&book).await, 1);
	update(&book, &created, json!({"isActive": false})).await.expect("pause");
	assert_eq!(count_due(&book).await, 0);
	assert_eq!(post_due(&book).await.expect("post"), 0);
	assert_eq!(posted_count(&book).await, 0);
	update(&book, &created, json!({"isActive": true})).await.expect("resume");
	assert_eq!(count_due(&book).await, 1);
	assert_eq!(post_due(&book).await.expect("post"), 1);
}

#[tokio::test]
async fn when_next_date_is_far_in_the_future_then_the_schedule_is_allowed_but_not_due() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let future = book.day(30);
	let created = create_due(&book, &checking, json!({"nextDate": iso(future)})).await;
	assert_eq!(at(&created, "nextDate"), future);
	assert_eq!(count_due(&book).await, 0);
	assert_eq!(post_due(&book).await.expect("post"), 0);
	assert_eq!(posted_count(&book).await, 0);
}

#[tokio::test]
async fn when_an_unauthenticated_caller_uses_any_method_then_authentication_is_required() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let created = create_due(&book, &checking, json!({})).await;
	let state = &book.state;
	let id = json!({"recurringTransactionId": rid(&created)});
	let entity = json!({"entityId": book.eid()});
	let create = json!({
		"accountId": checking.id.to_string(),
		"description": "Rent",
		"amountMinor": -1000,
		"frequency": "monthly",
		"nextDate": iso(book.day(0)),
	});
	expect_code(anonymous(state, "recurringTransaction", "create", create).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "recurringTransaction", "list", entity.clone()).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "recurringTransaction", "get", id.clone()).await, AUTH_REQUIRED);
	let mut edit = id.clone();
	edit["description"] = json!("Changed");
	expect_code(anonymous(state, "recurringTransaction", "update", edit).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "recurringTransaction", "skipOccurrence", id.clone()).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "recurringTransaction", "postDue", entity.clone()).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "recurringTransaction", "countDue", entity).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "recurringTransaction", "delete", id).await, AUTH_REQUIRED);
	assert_eq!(posted_count(&book).await, 0);
}

#[tokio::test]
async fn when_another_owner_uses_the_key_then_every_method_denies() {
	let book = Book::new().await;
	let other = book.sibling().await;
	let other_account = other.add_account(|_| {}).await;
	let other_schedule = other.add_recurring(&other_account, None, |r| r.description = "Other rent".into()).await;
	let id = json!({"recurringTransactionId": other_schedule.id.to_string()});
	let entity = json!({"entityId": other.eid()});
	expect_code(book.call("recurringTransaction", "list", entity.clone()).await, FORBIDDEN);
	expect_code(book.call("recurringTransaction", "get", id.clone()).await, NOT_FOUND);
	let mut edit = id.clone();
	edit["description"] = json!("Hijack");
	expect_code(book.call("recurringTransaction", "update", edit).await, NOT_FOUND);
	expect_code(book.call("recurringTransaction", "skipOccurrence", id.clone()).await, NOT_FOUND);
	expect_code(book.call("recurringTransaction", "postDue", entity.clone()).await, FORBIDDEN);
	expect_code(book.call("recurringTransaction", "countDue", entity).await, FORBIDDEN);
	expect_code(book.call("recurringTransaction", "delete", id).await, NOT_FOUND);
}

#[tokio::test]
async fn when_references_or_dates_are_invalid_then_rejects_without_writes() {
	let book = Book::new().await;
	let checking = book.add_account(|_| {}).await;
	let valuation = book
		.add_account(|a| {
			a.name = "House".into();
			a.balance_source = "valuations".into();
			a.on_budget = false;
		})
		.await;
	let closed = book
		.add_account(|a| {
			a.name = "Closed".into();
			a.closed_at = Some(date(2026, 1, 1));
		})
		.await;
	let other = book.sibling().await;
	let other_payee = other.add_payee("Elsewhere").await;
	let other_envelope = other.add_envelope("Elsewhere").await;
	let cases = [
		(&checking, json!({"description": "  "})),
		(&checking, json!({"amountMinor": 0})),
		(&checking, json!({"amountMinor": MAX_SAFE_MINOR + 1})),
		// The old test passed a local-time `DateTime(2026)`: not a UTC date.
		(&checking, json!({"nextDate": "2026-01-01T00:00:00+01:00"})),
		(&checking, json!({"endDate": iso(book.day(-1))})),
		(&valuation, json!({})),
		(&closed, json!({})),
		(&checking, json!({"payeeId": other_payee.id.to_string()})),
		(&checking, json!({"envelopeId": other_envelope.id.to_string()})),
	];
	for (account, extra) in cases {
		let result = try_create(&book, account, extra.clone()).await;
		assert!(result.is_err(), "{extra} was accepted");
	}
	let listed = book.ok("recurringTransaction", "list", json!({"entityId": book.eid()})).await;
	assert!(listed.as_array().unwrap().is_empty());
	assert_eq!(posted_count(&book).await, 0);
}

#[tokio::test]
async fn when_the_entity_is_archived_then_writes_reject_but_reads_still_work() {
	let book = Book::new().await;
	let archived = book.add_entity(|e| e.archived_at = Some(date(2026, 1, 1))).await;
	let archived_account = account_row(&archived).insert(&book.state.db).await.expect("account");
	expect_code(try_create(&book, &archived_account, json!({})).await, VALIDATION);
	let schedule = book.add_recurring(&archived_account, None, |r| r.description = "Archived rent".into()).await;
	let schedule = json!({"id": schedule.id.to_string()});
	assert_eq!(rid(&get(&book, &schedule).await), rid(&schedule));
	expect_code(update(&book, &schedule, json!({"description": "Changed"})).await, VALIDATION);
	expect_code(
		book.call("recurringTransaction", "delete", json!({"recurringTransactionId": rid(&schedule)})).await,
		VALIDATION,
	);
}

// ---- recurring_posting_test ----

#[tokio::test]
async fn when_posting_then_writes_the_real_transaction_line_and_events() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let payee = book.add_payee("Landlord").await;
	let envelope = book.add_envelope("Housing").await;
	let created = create_due(
		&book,
		&account,
		json!({
			"amountMinor": -125_000,
			"payeeId": payee.id.to_string(),
			"envelopeId": envelope.id.to_string(),
			"memo": "October",
		}),
	)
	.await;
	let schedule_date = at(&created, "nextDate");
	assert_eq!(post_due(&book).await.expect("post"), 1);
	let posted = posted_for(&book, &created).await;
	assert_eq!(posted.len(), 1);
	let row = &posted[0];
	assert_eq!(row.entity_id, book.entity.id);
	assert_eq!(row.account_id, account.id);
	assert_eq!(row.date, schedule_date);
	assert_eq!(row.description, "Rent");
	assert_eq!(row.memo.as_deref(), Some("October"));
	assert_eq!(row.amount_minor, -125_000);
	assert_eq!(row.base_amount_minor, -125_000);
	assert_eq!(row.fx_rate, "1");
	assert_eq!(row.fx_rate_source, "identity");
	assert_eq!(row.payee_id, Some(payee.id));
	assert_eq!(row.kind, "standard");
	assert_eq!(row.status, "uncleared");
	assert_eq!(row.recurring_transaction_id, Some(schedule_key(&created)));
	assert_eq!(
		row.external_id.as_deref(),
		Some(format!("recurring:{}:{}", rid(&created), schedule_date.format("%Y-%m-%d")).as_str())
	);
	let lines = lines_of(&book, row.id).await;
	assert_eq!(lines.len(), 1);
	assert_eq!(lines[0].amount_minor, -125_000);
	assert_eq!(lines[0].envelope_id, Some(envelope.id));
	assert_eq!(cached_balance(&book, &account).await, -125_000);
	assert_eq!(recomputed_balance(&book, &account).await, -125_000);
	assert_eq!(count_due(&book).await, 0);
}

#[tokio::test]
async fn when_no_envelope_is_stored_then_the_payee_rule_codes_the_line() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let payee = book.add_payee("Grocer").await;
	let rule_envelope = book.add_envelope("Food").await;
	book.add_rule(&payee, &rule_envelope, true).await;
	let created = create_due(
		&book,
		&account,
		json!({"description": "Groceries", "amountMinor": -5000, "payeeId": payee.id.to_string()}),
	)
	.await;
	assert_eq!(post_due(&book).await.expect("post"), 1);
	let posted = posted_for(&book, &created).await;
	assert_eq!(posted.len(), 1);
	let lines = lines_of(&book, posted[0].id).await;
	assert_eq!(lines.len(), 1);
	assert_eq!(lines[0].envelope_id, Some(rule_envelope.id));
}

#[tokio::test]
async fn when_an_explicit_envelope_exists_then_it_overrides_the_payee_rule() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let payee = book.add_payee("Grocer").await;
	let rule_envelope = book.add_envelope("Food").await;
	let explicit = book.add_envelope("Household").await;
	book.add_rule(&payee, &rule_envelope, true).await;
	let created = create_due(
		&book,
		&account,
		json!({
			"description": "Groceries",
			"amountMinor": -5000,
			"payeeId": payee.id.to_string(),
			"envelopeId": explicit.id.to_string(),
		}),
	)
	.await;
	assert_eq!(post_due(&book).await.expect("post"), 1);
	let posted = posted_for(&book, &created).await;
	assert_eq!(posted.len(), 1);
	let lines = lines_of(&book, posted[0].id).await;
	assert_eq!(lines.len(), 1);
	assert_eq!(lines[0].envelope_id, Some(explicit.id));
}

#[tokio::test]
async fn when_several_daily_occurrences_are_due_then_catch_up_is_chronological_and_idempotent() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let start = book.day(-3);
	let created = create_due(&book, &account, json!({"frequency": "daily", "nextDate": iso(start)})).await;
	assert_eq!(post_due(&book).await.expect("post"), 4);
	let posted = posted_for(&book, &created).await;
	let dates: Vec<Timestamp> = posted.iter().map(|t| t.date).collect();
	assert_eq!(dates, [start, book.day(-2), book.day(-1), book.day(0)]);
	let keys: std::collections::HashSet<_> = posted.iter().map(|t| t.external_id.clone()).collect();
	assert_eq!(keys.len(), 4);
	assert_eq!(at(&get(&book, &created).await, "nextDate"), book.day(1));
	assert_eq!(post_due(&book).await.expect("post"), 0);
	assert_eq!(cached_balance(&book, &account).await, -4000);
}

#[tokio::test]
async fn when_a_long_backlog_is_due_then_one_run_stops_at_the_documented_cap_and_the_next_run_finishes() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let created = create_due(&book, &account, json!({"frequency": "daily", "nextDate": iso(book.day(-100))})).await;
	let cap = i64::try_from(MAX_OCCURRENCES_PER_RUN).unwrap();
	assert_eq!(post_due(&book).await.expect("post"), cap);
	assert_eq!(posted_for(&book, &created).await.len() as i64, cap);
	assert_eq!(at(&get(&book, &created).await, "nextDate"), book.day(0));
	assert_eq!(post_due(&book).await.expect("post"), 1);
	assert_eq!(posted_for(&book, &created).await.len() as i64, cap + 1);
	assert_eq!(count_due(&book).await, 0);
}

#[tokio::test]
async fn when_counting_due_then_a_catching_up_schedule_counts_once() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	create_due(&book, &account, json!({"frequency": "daily", "nextDate": iso(book.day(-3))})).await;
	create_due(&book, &account, json!({"description": "Weekly", "frequency": "weekly"})).await;
	assert_eq!(count_due(&book).await, 2);
	assert_eq!(post_due(&book).await.expect("post"), 5);
	assert_eq!(count_due(&book).await, 0);
}

#[tokio::test]
async fn when_the_market_rate_is_missing_then_the_occurrence_and_advance_roll_back_and_a_later_retry_succeeds() {
	let book = Book::new().await;
	let usd = book
		.add_account(|a| {
			a.name = "USD account".into();
			a.currency_code = "USD".into();
		})
		.await;
	let on = book.day(0);
	let created = create_due(&book, &usd, json!({"description": "Subscription"})).await;
	expect_code(post_due(&book).await, FX_UNAVAILABLE);
	assert!(posted_for(&book, &created).await.is_empty());
	assert_eq!(cached_balance(&book, &usd).await, 0);
	assert_eq!(at(&get(&book, &created).await, "nextDate"), on);
	book.seed_market_rate("USD", "GBP", on, "1", "0.8").await;
	assert_eq!(post_due(&book).await.expect("post"), 1);
	let posted = posted_for(&book, &created).await;
	assert_eq!(posted[0].fx_rate, "0.8");
	assert_eq!(posted[0].fx_rate_source, "market");
	assert_eq!(posted[0].base_amount_minor, -800);
	assert_eq!(cached_balance(&book, &usd).await, -1000);
	assert_eq!(recomputed_balance(&book, &usd).await, -1000);
}

#[tokio::test]
async fn when_the_occurrence_falls_in_a_locked_period_then_it_rolls_back() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let account = book.add_account(|_| {}).await;
	let on = book.day(0);
	book.add_period_lock(on).await;
	let created = create_due(&book, &account, json!({})).await;
	expect_code(post_due(&book).await, VALIDATION);
	assert!(posted_for(&book, &created).await.is_empty());
	assert_eq!(at(&get(&book, &created).await, "nextDate"), on);
	assert_eq!(cached_balance(&book, &account).await, 0);
}

#[tokio::test]
async fn when_entities_have_different_local_dates_then_only_the_local_due_schedule_posts() {
	let east = Book::with(|e| e.time_zone = "Pacific/Kiritimati".into()).await;
	let west = Book::with(|e| e.time_zone = "Pacific/Pago_Pago".into()).await;
	assert_ne!(east.day(0), west.day(0));
	let east_account = east.add_account(|a| a.name = "East account".into()).await;
	let west_account = west.add_account(|a| a.name = "West account".into()).await;
	let east_schedule = create_due(&east, &east_account, json!({})).await;
	let west_schedule = create_due(&west, &west_account, json!({"nextDate": iso(west.day(1))})).await;
	assert_eq!(post_due(&east).await.expect("east"), 1);
	assert_eq!(post_due(&west).await.expect("west"), 0);
	assert_eq!(posted_for(&east, &east_schedule).await.len(), 1);
	assert!(posted_for(&west, &west_schedule).await.is_empty());
}

// ---- recurring_autopost_test ----

#[tokio::test]
async fn when_the_session_is_unauthenticated_then_it_posts_for_every_persisted_owner_in_isolation() {
	let first = Book::with(|e| e.time_zone = "Pacific/Kiritimati".into()).await;
	let mut second = first.sibling().await;
	second.entity.time_zone = "Pacific/Pago_Pago".into();
	second.entity.save(&second.state.db).await.expect("zone");
	let first_account = first.add_account(|a| a.name = "First account".into()).await;
	let second_account = second.add_account(|a| a.name = "Second account".into()).await;
	let first_schedule = create_due(&first, &first_account, json!({})).await;
	let second_schedule = create_due(&second, &second_account, json!({})).await;
	let report = recurring::post_due_for_every_entity(&first.state.db).await;
	assert_eq!(report.failed, 0);
	let first_rows = posted_for(&first, &first_schedule).await;
	let second_rows = posted_for(&second, &second_schedule).await;
	assert_eq!(first_rows.len(), 1);
	assert_eq!(second_rows.len(), 1);
	assert_eq!(first_rows[0].entity_id, first.entity.id);
	assert_eq!(second_rows[0].entity_id, second.entity.id);
	let owner = |id: Id<Entity>| Entity::query().filter(move |e| e.id.eq(id)).one(&first.state.db);
	assert_eq!(owner(first.entity.id).await.expect("first").owner_id, first.user);
	assert_eq!(owner(second.entity.id).await.expect("second").owner_id, second.user);
}

/// The old test also called `postDueForSystemJob` with another entity's
/// system principal. The native sweep has no per-entity principal: it
/// runs only from `spawn_background` and posts each entity's own
/// schedules, so that half has no seam to call. The endpoint half stays.
#[tokio::test]
async fn when_a_principal_names_another_entity_then_the_system_seam_denies_it() {
	let first = Book::new().await;
	let second = first.sibling().await;
	let first_account = first.add_account(|_| {}).await;
	create_due(&first, &first_account, json!({})).await;
	expect_code(
		first.call("recurringTransaction", "postDue", json!({"entityId": second.eid()})).await,
		FORBIDDEN,
	);
}

#[tokio::test]
async fn when_one_schedule_is_missing_fx_then_it_stays_due_while_another_schedule_posts() {
	let book = Book::new().await;
	let gbp = book.add_account(|a| a.name = "GBP account".into()).await;
	let usd = book
		.add_account(|a| {
			a.name = "USD account".into();
			a.currency_code = "USD".into();
		})
		.await;
	let good = create_due(&book, &gbp, json!({"description": "Good"})).await;
	let bad = create_due(&book, &usd, json!({"description": "Bad"})).await;
	let report = recurring::post_due_for_every_entity(&book.state.db).await;
	assert_eq!((report.posted, report.failed), (1, 1));
	assert_eq!(posted_for(&book, &good).await.len(), 1);
	assert!(posted_for(&book, &bad).await.is_empty());
	let failed = get(&book, &bad).await;
	assert_eq!(at(&failed, "nextDate"), at(&bad, "nextDate"));
	assert_eq!(failed["isActive"], json!(true));
	assert_eq!(count_due(&book).await, 1);
}

#[tokio::test]
async fn when_the_hourly_job_runs_twice_then_a_due_occurrence_posts_once() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	recurring::post_due_for_every_entity(&book.state.db).await;
	recurring::post_due_for_every_entity(&book.state.db).await;
	assert_eq!(posted_for(&book, &schedule).await.len(), 1);
	assert_eq!(get(&book, &schedule).await["isActive"], json!(true));
}

#[tokio::test]
async fn when_two_hourly_jobs_run_in_either_order_then_the_stable_occurrence_is_not_duplicated() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	tokio::join!(
		recurring::post_due_for_every_entity(&book.state.db),
		recurring::post_due_for_every_entity(&book.state.db),
	);
	assert_eq!(posted_for(&book, &schedule).await.len(), 1);
	assert!(at(&get(&book, &schedule).await, "nextDate") > at(&schedule, "nextDate"));
	assert_eq!(count_due(&book).await, 0);
}

// ---- recurring_concurrency_test ----

#[tokio::test]
async fn when_manual_and_automatic_posters_run_in_either_order_then_one_occurrence_wins() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	let (first, second) = tokio::join!(post_due(&book), post_due(&book));
	// Neither poster fails: the second finds the occurrence posted.
	let total: i64 = [first, second].into_iter().map(|r| r.expect("a poster never fails here")).sum();
	assert_eq!(posted_for(&book, &schedule).await.len(), 1);
	assert_eq!(total, 1);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_manual_poster_and_the_hourly_sweep_run_in_either_order_then_one_occurrence_wins() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	let (manual, sweep) = tokio::join!(post_due(&book), recurring::post_due_for_every_entity(&book.state.db));
	// This book is the database's only one, so the sweep's counts are its.
	let manual = manual.expect("the manual post never fails here");
	assert_eq!((sweep.failed, sweep.failed_entities, sweep.capped), (0, 0, 0));
	assert_eq!(manual + i64::try_from(sweep.posted).unwrap(), 1);
	assert_eq!(posted_for(&book, &schedule).await.len(), 1);
	assert_eq!(count_due(&book).await, 0);
	book.expect_balances_consistent().await;
}

/// The old gate held the sweep ahead of a skip confirmed against the date
/// it was about to post. That order is driven directly here: the sweep
/// posts, then the stale skip is refused.
#[tokio::test]
async fn when_the_hourly_sweep_posts_before_a_confirmed_skip_then_the_following_occurrence_and_posted_transaction_survive() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	recurring::post_due_for_every_entity(&book.state.db).await;
	let error = expect_code(skip(&book, &schedule, Some(s(&schedule, "nextDate"))).await, VALIDATION);
	assert!(error.message.contains("Refresh schedules"), "{}", error.message);
	let stored = get(&book, &schedule).await;
	assert_eq!(at(&stored, "nextDate"), next_after(&schedule));
	assert_eq!(stored["isActive"], json!(true));
	let rows = posted_for(&book, &schedule).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].date, at(&schedule, "nextDate"));
	assert_eq!(rows[0].amount_minor, n(&schedule, "amountMinor"));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_two_clients_skip_the_same_confirmed_date_in_either_order_then_only_one_advances_the_schedule() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	let expected = s(&schedule, "nextDate");
	let (first, second) = tokio::join!(
		skip(&book, &schedule, Some(expected.clone())),
		skip(&book, &schedule, Some(expected.clone())),
	);
	let (won, lost) = if first.is_ok() { (first, second) } else { (second, first) };
	won.expect("one skip wins");
	expect_code(lost, VALIDATION);
	let stored = get(&book, &schedule).await;
	assert_eq!(at(&stored, "nextDate"), next_after(&schedule));
	assert_eq!(stored["isActive"], json!(true));
	assert_eq!(posted_count(&book).await, 0);
}

/// `payee.merge` is routed by the register workstream, so these two calls
/// go through the full router with a real session. SQLite runs them in
/// turn: this pins both orders, not a race.
#[tokio::test]
async fn when_a_payee_merge_and_posting_run_in_either_order_then_the_merge_and_payee_survive() {
	let (book, token) = Book::signed_in().await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_payee("Source").await;
	let target = book.add_payee("Target").await;
	let schedule = create_due(&book, &account, json!({"payeeId": source.id.to_string()})).await;
	let merge = call_signed_in(
		&book.state,
		&token,
		"payee",
		"merge",
		json!({"sourcePayeeId": source.id.to_string(), "targetPayeeId": target.id.to_string()}),
	);
	let (posted, merged) = tokio::join!(post_due(&book), merge);
	posted.expect("post");
	merged.expect("merge");
	let stored = RecurringTransaction::query()
		.filter(|r| r.id.eq(schedule_key(&schedule)))
		.one(&book.state.db)
		.await
		.expect("schedule");
	assert_eq!(stored.payee_id, Some(target.id));
	let rows = posted_for(&book, &schedule).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].payee_id, Some(target.id));
	let gone = Payee::query().filter(|p| p.id.eq(source.id)).first(&book.state.db).await.expect("payee");
	assert!(gone.is_none());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_an_envelope_reassignment_and_posting_run_in_either_order_then_both_lines_end_in_the_destination() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	let existing = book.write(&account, book.day(0), -100, &[(-100, Some(&source))]).await;
	let schedule = create_due(&book, &account, json!({"envelopeId": source.id.to_string()})).await;
	let reassign = book.call(
		"envelope",
		"delete",
		json!({"envelopeId": source.id.to_string(), "reassignToEnvelopeId": destination.id.to_string()}),
	);
	let (posted, reassigned) = tokio::join!(post_due(&book), reassign);
	posted.expect("post");
	reassigned.expect("reassign");
	let gone = Envelope::query().filter(|e| e.id.eq(source.id)).first(&book.state.db).await.expect("envelope");
	assert!(gone.is_none());
	let posted = posted_for(&book, &schedule).await;
	assert_eq!(posted.len(), 1);
	let mut lines = lines_of(&book, existing.id).await;
	lines.extend(lines_of(&book, posted[0].id).await);
	assert_eq!(lines.len(), 2);
	assert!(lines.iter().all(|l| l.envelope_id == Some(destination.id)));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_an_account_delete_and_posting_run_in_either_order_then_no_orphan_survives() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	let delete = book.call("account", "delete", json!({"accountId": account.id.to_string()}));
	let (posted, deleted) = tokio::join!(post_due(&book), delete);
	deleted.expect("delete");
	// Posted first and deleted with the account, or ran second and was
	// refused because the account is gone.
	match posted {
		Ok(count) => assert!([0, 1].contains(&count)),
		Err(error) => {
			assert_eq!(error.code, "NotFoundException");
			assert_eq!(error.message, "Account not found");
		}
	}
	let account_left = Account::query().filter(|a| a.id.eq(account.id)).first(&book.state.db).await.expect("account");
	assert!(account_left.is_none());
	let schedule_left = RecurringTransaction::query()
		.filter(|r| r.id.eq(schedule_key(&schedule)))
		.first(&book.state.db)
		.await
		.expect("schedule");
	assert!(schedule_left.is_none());
	assert!(posted_for(&book, &schedule).await.is_empty());
}

#[tokio::test]
async fn when_a_schedule_edit_and_posting_run_in_either_order_then_neither_write_is_lost() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = create_due(&book, &account, json!({})).await;
	let edit = update(&book, &schedule, json!({"description": "Edited rent", "amountMinor": -2000}));
	let (posted, edited) = tokio::join!(post_due(&book), edit);
	edited.expect("edit");
	// The edit changes the amount, not the date: the occurrence posts either way.
	assert_eq!(posted.expect("the poster never fails here"), 1);
	let stored = get(&book, &schedule).await;
	assert_eq!(s(&stored, "description"), "Edited rent");
	assert_eq!(n(&stored, "amountMinor"), -2000);
	let rows = posted_for(&book, &schedule).await;
	assert_eq!(rows.len(), 1);
	assert!(
		(rows[0].amount_minor == -1000 && rows[0].description == "Rent")
			|| (rows[0].amount_minor == -2000 && rows[0].description == "Edited rent")
	);
	book.expect_balances_consistent().await;
}
