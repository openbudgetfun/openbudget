//! Ports of the earlier server's `test/catalogue` suites: categories,
//! envelopes, envelope goals, envelope reassignment and their races.
//!
//! The old tests also asserted realtime change events. Nothing native
//! publishes them, so those assertions are dropped and every other
//! assertion of the same test is kept.

use openbudget_db::AuditEvent;
use openbudget_db::BudgetTemplateLine;
use openbudget_db::Category;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::MonthlyAllocation;
use openbudget_db::RecurringTransaction;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::TransactionRule;
use openbudget_db::Transfer;
use serde_json::Value;
use serde_json::json;

use super::super::writer::MAX_SAFE_MINOR;
use super::*;

fn archived_at() -> Option<Timestamp> {
	Some(date(2026, 11, 1))
}

async fn archived_entity(book: &Book) -> Entity {
	book.add_entity(|e| e.archived_at = archived_at()).await
}

async fn category_exists(book: &Book, id: Id<Category>) -> bool {
	Category::query().filter(|c| c.id.eq(id)).exists(&book.state.db).await.expect("category")
}

async fn envelope_exists(book: &Book, id: Id<Envelope>) -> bool {
	Envelope::query().filter(|e| e.id.eq(id)).exists(&book.state.db).await.expect("envelope")
}

async fn categories_in(book: &Book, entity: &Entity) -> usize {
	Category::query().filter(|c| c.entity_id.eq(entity.id)).count(&book.state.db).await.expect("count") as usize
}

async fn envelopes_in(book: &Book, entity: &Entity) -> usize {
	Envelope::query().filter(|e| e.entity_id.eq(entity.id)).count(&book.state.db).await.expect("count") as usize
}

async fn lines_of(book: &Book, id: Id<Transaction>) -> Vec<TransactionLine> {
	TransactionLine::query()
		.filter(|l| l.transaction_id.eq(id))
		.all(&book.state.db)
		.await
		.expect("lines")
}

async fn header(book: &Book, id: Id<Transaction>) -> Transaction {
	Transaction::query().filter(|t| t.id.eq(id)).one(&book.state.db).await.expect("transaction")
}

async fn allocations_of(book: &Book) -> Vec<MonthlyAllocation> {
	let mut rows = MonthlyAllocation::query()
		.filter(|m| m.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.expect("allocations");
	rows.sort_by_key(|m| m.month);
	rows
}

async fn goals_of(book: &Book, entity: &Entity) -> Vec<EnvelopeGoal> {
	EnvelopeGoal::query()
		.filter(|g| g.entity_id.eq(entity.id))
		.all(&book.state.db)
		.await
		.expect("goals")
}

async fn audits_of(book: &Book) -> Vec<AuditEvent> {
	AuditEvent::query()
		.filter(|a| a.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.expect("audits")
}

/// The old `createExpense`: one line for the whole amount in `envelope`.
async fn expense(book: &Book, account: &Account, envelope: &Envelope, amount: i64, on: Timestamp) -> Transaction {
	book.write(account, on, amount, &[(amount, Some(envelope))]).await
}

/// The old `TransactionWriter.createTransfer` with an envelope on the
/// from-leg: the from-leg carries the envelope, the to-leg one blank line.
async fn transfer(book: &Book, from: &Account, to: &Account, amount: i64, envelope: &Envelope) -> (Transaction, Transaction) {
	let on = book.day(0);
	let out = book.write(from, on, -amount, &[(-amount, Some(envelope))]).await;
	let into = book.write(to, on, amount, &[]).await;
	book.link_transfer(&out, &into).await;
	(out, into)
}

fn delete_args(source: &Envelope, destination: Option<String>) -> Value {
	let mut args = json!({"envelopeId": source.id.to_string()});
	if let Some(destination) = destination {
		args["reassignToEnvelopeId"] = json!(destination);
	}
	args
}

async fn reassign(book: &Book, source: &Envelope, destination: &Envelope) -> Result<Value, ApiError> {
	book.call("envelope", "delete", delete_args(source, Some(destination.id.to_string()))).await
}

// ---- category_test ----

#[tokio::test]
async fn create_trims_the_name_and_appends_the_next_position() {
	let book = Book::new().await;
	let first = book.ok("category", "create", json!({"entityId": book.eid(), "name": "  Food  "})).await;
	let second = book.ok("category", "create", json!({"entityId": book.eid(), "name": "Transport"})).await;
	assert_eq!(s(&first, "name"), "Food");
	assert_eq!(s(&first, "entityId"), book.eid());
	assert_eq!(n(&first, "sortOrder"), 0);
	assert_eq!(first["isHidden"], json!(false));
	assert_eq!(n(&second, "sortOrder"), 1);
}

#[tokio::test]
async fn create_rejects_an_empty_name_and_archived_writes() {
	let book = Book::new().await;
	let archived = archived_entity(&book).await;
	let archived_category = book.add_category_to(&archived, "Old", 0, false).await;
	let aid = archived.id.to_string();
	let acid = archived_category.id.to_string();
	expect_code(book.call("category", "create", json!({"entityId": book.eid(), "name": "   "})).await, VALIDATION);
	expect_code(book.call("category", "create", json!({"entityId": aid, "name": "Food"})).await, VALIDATION);
	expect_code(book.call("category", "update", json!({"categoryId": acid, "name": "Changed"})).await, VALIDATION);
	expect_code(book.call("category", "reorder", json!({"entityId": aid, "categoryIds": [acid]})).await, VALIDATION);
	expect_code(book.call("category", "delete", json!({"categoryId": acid})).await, VALIDATION);
	assert_eq!(categories_in(&book, &book.entity).await, 0);
	assert_eq!(categories_in(&book, &archived).await, 1);
}

#[tokio::test]
async fn list_and_get_include_hidden_categories() {
	let book = Book::new().await;
	let visible = book.add_category_to(&book.entity, "Visible", 0, false).await;
	let hidden = book.add_category_to(&book.entity, "Hidden", 1, true).await;
	let listed = book.ok("category", "list", json!({"entityId": book.eid()})).await;
	let loaded = book.ok("category", "get", json!({"categoryId": hidden.id.to_string()})).await;
	assert_eq!(ids(&listed), [visible.id.to_string(), hidden.id.to_string()]);
	assert_eq!(loaded["isHidden"], json!(true));
	assert_eq!(s(&loaded, "name"), "Hidden");
	let reordered = book
		.ok(
			"category",
			"reorder",
			json!({"entityId": book.eid(), "categoryIds": [hidden.id.to_string(), visible.id.to_string()]}),
		)
		.await;
	assert_eq!(ids(&reordered), [hidden.id.to_string(), visible.id.to_string()]);
}

#[tokio::test]
async fn update_renames_and_hides_a_category() {
	let book = Book::new().await;
	let category = book.add_category("Food", 0).await;
	let updated = book
		.ok(
			"category",
			"update",
			json!({"categoryId": category.id.to_string(), "name": "  Dining  ", "isHidden": true}),
		)
		.await;
	assert_eq!(s(&updated, "name"), "Dining");
	assert_eq!(updated["isHidden"], json!(true));
	assert_eq!(n(&updated, "sortOrder"), i64::from(category.sort_order));
}

#[tokio::test]
async fn category_reorder_writes_the_exact_order_and_rolls_back_a_bad_list() {
	let book = Book::new().await;
	let first = book.add_category("First", 0).await.id.to_string();
	let second = book.add_category("Second", 1).await.id.to_string();
	let third = book.add_category("Third", 2).await.id.to_string();
	let reorder = |list: Vec<String>| book.call("category", "reorder", json!({"entityId": book.eid(), "categoryIds": list}));
	let reordered = reorder(vec![third.clone(), first.clone(), second.clone()]).await.expect("reorder");
	assert_eq!(ids(&reordered), [third.clone(), first.clone(), second.clone()]);
	let orders: Vec<i64> = reordered.as_array().unwrap().iter().map(|r| n(r, "sortOrder")).collect();
	assert_eq!(orders, [0, 1, 2]);
	expect_code(reorder(vec![first.clone(), first.clone()]).await, VALIDATION);
	expect_code(reorder(vec![first.clone(), second.clone()]).await, VALIDATION);
	let unknown = uuid::Uuid::now_v7().to_string();
	expect_code(reorder(vec![first.clone(), second.clone(), third.clone(), unknown]).await, VALIDATION);
	let stored = book.ok("category", "list", json!({"entityId": book.eid()})).await;
	assert_eq!(ids(&stored), [third, first, second]);
}

#[tokio::test]
async fn delete_rejects_a_category_with_a_hidden_envelope() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	book.add_envelope_to(&category, "Hidden pot", 0, true).await;
	expect_code(book.call("category", "delete", json!({"categoryId": category.id.to_string()})).await, VALIDATION);
	assert!(category_exists(&book, category.id).await);
	let left = Envelope::query()
		.filter(|e| e.category_id.eq(category.id))
		.count(&book.state.db)
		.await
		.expect("count");
	assert_eq!(left, 1);
}

#[tokio::test]
async fn delete_removes_an_empty_category_and_publishes_after_commit() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let reply = book.ok("category", "delete", json!({"categoryId": category.id.to_string()})).await;
	assert_eq!(reply, Value::Null);
	assert!(!category_exists(&book, category.id).await);
}

#[tokio::test]
async fn every_category_operation_rejects_a_foreign_entity_or_id() {
	let book = Book::new().await;
	let other = book.sibling().await;
	let other_category = other.add_category("Private", 0).await.id.to_string();
	let own = book.add_category("Mine", 0).await;
	let oid = other.eid();
	expect_code(book.call("category", "create", json!({"entityId": oid, "name": "Nope"})).await, FORBIDDEN);
	expect_code(book.call("category", "list", json!({"entityId": oid})).await, FORBIDDEN);
	expect_code(book.call("category", "get", json!({"categoryId": other_category})).await, NOT_FOUND);
	expect_code(book.call("category", "update", json!({"categoryId": other_category, "name": "Steal"})).await, NOT_FOUND);
	expect_code(book.call("category", "reorder", json!({"entityId": oid, "categoryIds": []})).await, FORBIDDEN);
	expect_code(book.call("category", "delete", json!({"categoryId": other_category})).await, NOT_FOUND);
	let reordered = book
		.ok("category", "reorder", json!({"entityId": book.eid(), "categoryIds": [own.id.to_string()]}))
		.await;
	assert_eq!(ids(&reordered), [own.id.to_string()]);
}

#[tokio::test]
async fn category_unauthenticated_calls_fail_before_any_write() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await.id.to_string();
	let state = &book.state;
	let eid = book.eid();
	expect_code(anonymous(state, "category", "list", json!({"entityId": eid})).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "category", "get", json!({"categoryId": category})).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "category", "create", json!({"entityId": eid, "name": "Nope"})).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "category", "update", json!({"categoryId": category, "name": "Nope"})).await, AUTH_REQUIRED);
	expect_code(
		anonymous(state, "category", "reorder", json!({"entityId": eid, "categoryIds": [category]})).await,
		AUTH_REQUIRED,
	);
	expect_code(anonymous(state, "category", "delete", json!({"categoryId": category})).await, AUTH_REQUIRED);
	assert_eq!(categories_in(&book, &book.entity).await, 1);
}

// ---- envelope_test ----

#[tokio::test]
async fn envelope_create_trims_stores_metadata_and_appends_per_category() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await.id.to_string();
	let first = book
		.ok(
			"envelope",
			"create",
			json!({
				"categoryId": category,
				"name": "  Groceries  ",
				"note": "  weekly shop  ",
				"taxCategoryCode": " gb.ind.employment ",
			}),
		)
		.await;
	let second = book.ok("envelope", "create", json!({"categoryId": category, "name": "Dining"})).await;
	assert_eq!(s(&first, "name"), "Groceries");
	assert_eq!(s(&first, "note"), "weekly shop");
	assert_eq!(s(&first, "taxCategoryCode"), "gb.ind.employment");
	assert_eq!(s(&first, "entityId"), book.eid());
	assert_eq!(n(&first, "sortOrder"), 0);
	assert_eq!(n(&second, "sortOrder"), 1);
}

#[tokio::test]
async fn envelope_create_validates_name_tax_code_and_archived_entities() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await.id.to_string();
	let archived = archived_entity(&book).await;
	let archived_category = book.add_category_to(&archived, "Old", 0, false).await;
	let archived_envelope = book.add_envelope_to(&archived_category, "Old pot", 0, false).await;
	let acid = archived_category.id.to_string();
	let aeid = archived_envelope.id.to_string();
	expect_code(book.call("envelope", "create", json!({"categoryId": category, "name": "   "})).await, VALIDATION);
	expect_code(
		book.call(
			"envelope",
			"create",
			json!({"categoryId": category, "name": "Bad code", "taxCategoryCode": "not.a.real.code"}),
		)
		.await,
		VALIDATION,
	);
	expect_code(book.call("envelope", "create", json!({"categoryId": acid, "name": "Old pot"})).await, VALIDATION);
	expect_code(book.call("envelope", "update", json!({"envelopeId": aeid, "name": "Changed"})).await, VALIDATION);
	expect_code(book.call("envelope", "reorder", json!({"categoryId": acid, "envelopeIds": [aeid]})).await, VALIDATION);
	expect_code(book.call("envelope", "delete", json!({"envelopeId": aeid})).await, VALIDATION);
	assert_eq!(envelopes_in(&book, &book.entity).await, 0);
	assert_eq!(envelopes_in(&book, &archived).await, 1);
}

#[tokio::test]
async fn list_returns_every_envelope_in_category_then_position_order() {
	let book = Book::new().await;
	let first_category = book.add_category("First", 0).await;
	let second_category = book.add_category("Second", 1).await;
	let late = book.add_envelope_to(&first_category, "Late", 2, false).await.id.to_string();
	let hidden = book.add_envelope_to(&first_category, "Hidden", 1, true).await.id.to_string();
	let other = book.add_envelope_to(&second_category, "Other", 0, false).await.id.to_string();
	let listed = book.ok("envelope", "list", json!({"entityId": book.eid()})).await;
	assert_eq!(ids(&listed), [hidden.clone(), late.clone(), other]);
	let hidden_count = listed.as_array().unwrap().iter().filter(|r| r["isHidden"] == json!(true)).count();
	assert_eq!(hidden_count, 1);
	let reordered = book
		.ok(
			"envelope",
			"reorder",
			json!({"categoryId": first_category.id.to_string(), "envelopeIds": [late, hidden]}),
		)
		.await;
	assert_eq!(ids(&reordered), [late, hidden]);
}

#[tokio::test]
async fn update_moves_a_category_and_appends_to_its_new_list() {
	let book = Book::new().await;
	let first_category = book.add_category("First", 0).await;
	let second_category = book.add_category("Second", 1).await;
	let envelope = book.add_envelope_to(&first_category, "Move me", 4, false).await;
	book.add_envelope_to(&second_category, "Existing", 0, false).await;
	let updated = book
		.ok(
			"envelope",
			"update",
			json!({
				"envelopeId": envelope.id.to_string(),
				"categoryId": second_category.id.to_string(),
				"name": "Moved",
			}),
		)
		.await;
	assert_eq!(s(&updated, "categoryId"), second_category.id.to_string());
	assert_eq!(n(&updated, "sortOrder"), 1);
	assert_eq!(s(&updated, "name"), "Moved");
	assert_eq!(s(&updated, "entityId"), book.eid());
}

#[tokio::test]
async fn update_rejects_a_foreign_category() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let other = book.sibling().await;
	let foreign_category = other.add_category("Private", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	expect_code(
		book.call(
			"envelope",
			"update",
			json!({"envelopeId": envelope.id.to_string(), "categoryId": foreign_category.id.to_string()}),
		)
		.await,
		NOT_FOUND,
	);
	let stored = Envelope::query().filter(|e| e.id.eq(envelope.id)).one(&book.state.db).await.expect("envelope");
	assert_eq!(stored.category_id, category.id);
}

#[tokio::test]
async fn update_handles_note_tax_code_and_ledger_default_clears() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await.id.to_string();
	let ledger = book.add_ledger_account(&book.entity, |_| {}).await;
	let coded = book
		.ok(
			"envelope",
			"update",
			json!({
				"envelopeId": envelope,
				"note": "  keep this  ",
				"taxCategoryCode": "gb.ind.employment",
				"defaultLedgerAccountId": ledger.id.to_string(),
			}),
		)
		.await;
	assert_eq!(s(&coded, "note"), "keep this");
	assert_eq!(s(&coded, "taxCategoryCode"), "gb.ind.employment");
	assert_eq!(s(&coded, "defaultLedgerAccountId"), ledger.id.to_string());
	let cleared = book
		.ok(
			"envelope",
			"update",
			json!({
				"envelopeId": envelope,
				"note": "   ",
				"clearTaxCategoryCode": true,
				"clearDefaultLedgerAccount": true,
			}),
		)
		.await;
	assert!(cleared["note"].is_null());
	assert!(cleared["taxCategoryCode"].is_null());
	assert!(cleared["defaultLedgerAccountId"].is_null());
}

#[tokio::test]
async fn update_rejects_conflicting_clear_flags() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await.id.to_string();
	expect_code(
		book.call(
			"envelope",
			"update",
			json!({"envelopeId": envelope, "taxCategoryCode": "gb.ind.employment", "clearTaxCategoryCode": true}),
		)
		.await,
		VALIDATION,
	);
	expect_code(
		book.call(
			"envelope",
			"update",
			json!({
				"envelopeId": envelope,
				"defaultLedgerAccountId": uuid::Uuid::now_v7().to_string(),
				"clearDefaultLedgerAccount": true,
			}),
		)
		.await,
		VALIDATION,
	);
}

#[tokio::test]
async fn ledger_default_must_be_active_same_entity_and_not_a_bank() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await.id.to_string();
	let foreign = book.add_entity(|e| e.name = "Foreign book".into()).await;
	let foreign_account = book.add_ledger_account(&foreign, |l| l.code = "7000".into()).await;
	let archived = book
		.add_ledger_account(&book.entity, |l| {
			l.code = "7001".into();
			l.archived_at = archived_at();
		})
		.await;
	let bank = book
		.add_ledger_account(&book.entity, |l| {
			l.code = "1000".into();
			l.name = "Bank".into();
			l.kind = "asset".into();
			l.system_role = Some("bank".into());
		})
		.await;
	let point_at = |id: String| book.call("envelope", "update", json!({"envelopeId": envelope, "defaultLedgerAccountId": id}));
	expect_code(point_at(foreign_account.id.to_string()).await, NOT_FOUND);
	expect_code(point_at(archived.id.to_string()).await, VALIDATION);
	expect_code(point_at(bank.id.to_string()).await, VALIDATION);
}

#[tokio::test]
async fn envelope_reorder_writes_the_exact_order_and_rolls_back_a_bad_list() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let first = book.add_envelope_to(&category, "First", 0, false).await.id.to_string();
	let second = book.add_envelope_to(&category, "Second", 1, false).await.id.to_string();
	let third = book.add_envelope_to(&category, "Third", 2, false).await.id.to_string();
	let cid = category.id.to_string();
	let reorder = |list: Vec<String>| book.call("envelope", "reorder", json!({"categoryId": cid, "envelopeIds": list}));
	let reordered = reorder(vec![third.clone(), first.clone(), second.clone()]).await.expect("reorder");
	assert_eq!(ids(&reordered), [third.clone(), first.clone(), second.clone()]);
	let orders: Vec<i64> = reordered.as_array().unwrap().iter().map(|r| n(r, "sortOrder")).collect();
	assert_eq!(orders, [0, 1, 2]);
	expect_code(reorder(vec![first.clone(), first.clone()]).await, VALIDATION);
	expect_code(reorder(vec![first.clone(), second.clone()]).await, VALIDATION);
	let stored = book.ok("envelope", "list", json!({"entityId": book.eid()})).await;
	assert_eq!(ids(&stored), [third, first, second]);
}

#[tokio::test]
async fn delete_removes_an_unused_envelope() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	let reply = book.ok("envelope", "delete", delete_args(&envelope, None)).await;
	assert_eq!(reply, Value::Null);
	assert!(!envelope_exists(&book, envelope.id).await);
}

#[tokio::test]
async fn delete_rejects_an_envelope_used_by_transaction_lines() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	let account = book.add_account(|_| {}).await;
	expense(&book, &account, &envelope, -1000, book.day(0)).await;
	expect_code(book.call("envelope", "delete", delete_args(&envelope, None)).await, VALIDATION);
	assert!(envelope_exists(&book, envelope.id).await);
}

#[tokio::test]
async fn every_envelope_operation_rejects_a_foreign_entity_or_id() {
	let book = Book::new().await;
	let other = book.sibling().await;
	let other_category = other.add_category("Private", 0).await;
	let other_envelope = other.add_envelope_to(&other_category, "Groceries", 0, false).await.id.to_string();
	let ocid = other_category.id.to_string();
	let category = book.add_category("Everyday", 0).await;
	let own = book.add_envelope_to(&category, "Groceries", 0, false).await.id.to_string();
	expect_code(book.call("envelope", "create", json!({"categoryId": ocid, "name": "Nope"})).await, NOT_FOUND);
	expect_code(book.call("envelope", "list", json!({"entityId": other.eid()})).await, FORBIDDEN);
	expect_code(book.call("envelope", "get", json!({"envelopeId": other_envelope})).await, NOT_FOUND);
	expect_code(book.call("envelope", "update", json!({"envelopeId": other_envelope, "name": "Steal"})).await, NOT_FOUND);
	expect_code(
		book.call("envelope", "reorder", json!({"categoryId": ocid, "envelopeIds": [other_envelope]})).await,
		NOT_FOUND,
	);
	expect_code(book.call("envelope", "delete", json!({"envelopeId": other_envelope})).await, NOT_FOUND);
	let reordered = book
		.ok("envelope", "reorder", json!({"categoryId": category.id.to_string(), "envelopeIds": [own]}))
		.await;
	assert_eq!(ids(&reordered), [own]);
}

#[tokio::test]
async fn envelope_unauthenticated_calls_fail_before_any_write() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	let cid = category.id.to_string();
	let id = envelope.id.to_string();
	let state = &book.state;
	expect_code(anonymous(state, "envelope", "list", json!({"entityId": book.eid()})).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "envelope", "get", json!({"envelopeId": id})).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "envelope", "create", json!({"categoryId": cid, "name": "Nope"})).await, AUTH_REQUIRED);
	expect_code(anonymous(state, "envelope", "update", json!({"envelopeId": id, "name": "Nope"})).await, AUTH_REQUIRED);
	expect_code(
		anonymous(state, "envelope", "reorder", json!({"categoryId": cid, "envelopeIds": [id]})).await,
		AUTH_REQUIRED,
	);
	expect_code(anonymous(state, "envelope", "delete", json!({"envelopeId": id})).await, AUTH_REQUIRED);
	assert!(envelope_exists(&book, envelope.id).await);
}

// ---- envelope_goal_test ----

fn upsert_args(envelope: &Envelope, kind: &str, amount: i64, target: Option<&str>) -> Value {
	let mut args = json!({"envelopeId": envelope.id.to_string(), "kind": kind, "amountMinor": amount});
	if let Some(target) = target {
		args["targetDate"] = json!(target);
	}
	args
}

#[tokio::test]
async fn upsert_creates_updates_and_lists_one_goal_per_envelope() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	let created = book.ok("envelopeGoal", "upsert", upsert_args(&envelope, "monthlyFunding", 25000, None)).await;
	assert_eq!(s(&created, "entityId"), book.eid());
	assert_eq!(s(&created, "envelopeId"), envelope.id.to_string());
	assert_eq!(s(&created, "kind"), "monthlyFunding");
	assert_eq!(n(&created, "amountMinor"), 25000);
	assert!(created["targetDate"].is_null());
	let target = iso(date(2027, 4, 1));
	let updated = book
		.ok("envelopeGoal", "upsert", upsert_args(&envelope, "targetByDate", 90000, Some(&target)))
		.await;
	assert_eq!(s(&updated, "id"), s(&created, "id"));
	assert_eq!(s(&updated, "kind"), "targetByDate");
	assert_eq!(n(&updated, "amountMinor"), 90000);
	assert_eq!(at(&updated, "targetDate"), date(2027, 4, 1));
	let cleared = book.ok("envelopeGoal", "upsert", upsert_args(&envelope, "monthlyFunding", 30000, None)).await;
	assert_eq!(s(&cleared, "id"), s(&created, "id"));
	assert_eq!(s(&cleared, "kind"), "monthlyFunding");
	assert_eq!(n(&cleared, "amountMinor"), 30000);
	assert!(cleared["targetDate"].is_null());
	let listed = book.ok("envelopeGoal", "list", json!({"entityId": book.eid()})).await;
	assert_eq!(ids(&listed), [s(&created, "id")]);
}

#[tokio::test]
async fn upsert_validates_amount_minor() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	for amount in [0, -1, MAX_SAFE_MINOR + 1] {
		expect_code(
			book.call("envelopeGoal", "upsert", upsert_args(&envelope, "monthlyFunding", amount, None)).await,
			VALIDATION,
		);
	}
	assert!(goals_of(&book, &book.entity).await.is_empty());
}

#[tokio::test]
async fn upsert_applies_the_target_date_rules_by_kind() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	let upsert = |kind: &'static str, target: Option<String>| {
		book.call("envelopeGoal", "upsert", upsert_args(&envelope, kind, 1000, target.as_deref()))
	};
	expect_code(upsert("targetByDate", None).await, VALIDATION);
	expect_code(upsert("monthlyFunding", Some(iso(date(2027, 1, 1)))).await, VALIDATION);
	expect_code(upsert("targetByDate", Some("2027-01-01T12:00:00.000Z".into())).await, VALIDATION);
	let past = iso(date(2020, 1, 1));
	let accepted = upsert("targetByDate", Some(past.clone())).await.expect("accepted");
	assert_eq!(at(&accepted, "targetDate"), date(2020, 1, 1));
}

#[tokio::test]
async fn every_goal_operation_rejects_foreign_ids_and_archived_writes() {
	let book = Book::new().await;
	let other = book.sibling().await;
	let other_category = other.add_category("Private", 0).await;
	let other_envelope = other.add_envelope_to(&other_category, "Groceries", 0, false).await;
	let other_goal = other.add_goal(&other_envelope, "monthlyFunding", 1000).await;
	let archived = archived_entity(&book).await;
	let archived_category = book.add_category_to(&archived, "Old", 0, false).await;
	let archived_envelope = book.add_envelope_to(&archived_category, "Groceries", 0, false).await;
	let archived_goal = book.add_goal(&archived_envelope, "monthlyFunding", 1000).await;
	expect_code(
		book.call("envelopeGoal", "upsert", upsert_args(&other_envelope, "monthlyFunding", 1000, None)).await,
		NOT_FOUND,
	);
	expect_code(book.call("envelopeGoal", "list", json!({"entityId": other.eid()})).await, FORBIDDEN);
	expect_code(book.call("envelopeGoal", "delete", json!({"goalId": other_goal.id.to_string()})).await, NOT_FOUND);
	expect_code(
		book.call("envelopeGoal", "upsert", upsert_args(&archived_envelope, "monthlyFunding", 1000, None)).await,
		VALIDATION,
	);
	expect_code(book.call("envelopeGoal", "delete", json!({"goalId": archived_goal.id.to_string()})).await, VALIDATION);
	let listed = book.ok("envelopeGoal", "list", json!({"entityId": archived.id.to_string()})).await;
	assert_eq!(listed.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn goal_delete_removes_the_goal_and_publishes_after_commit() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	let goal = book.add_goal(&envelope, "monthlyFunding", 5000).await;
	let reply = book.ok("envelopeGoal", "delete", json!({"goalId": goal.id.to_string()})).await;
	assert_eq!(reply, Value::Null);
	assert!(goals_of(&book, &book.entity).await.is_empty());
}

#[tokio::test]
async fn goal_list_returns_only_the_entity_goals() {
	let book = Book::new().await;
	let other = book.sibling().await;
	let category = book.add_category("Everyday", 0).await;
	let first = book.add_envelope_to(&category, "First", 0, false).await;
	let second = book.add_envelope_to(&category, "Second", 1, false).await;
	book.add_goal(&first, "monthlyFunding", 1000).await;
	book.add_goal(&second, "monthlyFunding", 2000).await;
	let other_category = other.add_category("Everyday", 0).await;
	let other_envelope = other.add_envelope_to(&other_category, "Groceries", 0, false).await;
	other.add_goal(&other_envelope, "monthlyFunding", 1000).await;
	let listed = book.ok("envelopeGoal", "list", json!({"entityId": book.eid()})).await;
	let mut envelopes: Vec<String> = listed.as_array().unwrap().iter().map(|g| s(g, "envelopeId")).collect();
	envelopes.sort();
	let mut expected = vec![first.id.to_string(), second.id.to_string()];
	expected.sort();
	assert_eq!(envelopes, expected);
}

#[tokio::test]
async fn goal_unauthenticated_calls_fail_before_any_write() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let envelope = book.add_envelope_to(&category, "Groceries", 0, false).await;
	let goal = book.add_goal(&envelope, "monthlyFunding", 1000).await;
	let state = &book.state;
	expect_code(anonymous(state, "envelopeGoal", "list", json!({"entityId": book.eid()})).await, AUTH_REQUIRED);
	expect_code(
		anonymous(state, "envelopeGoal", "upsert", upsert_args(&envelope, "monthlyFunding", 1000, None)).await,
		AUTH_REQUIRED,
	);
	expect_code(anonymous(state, "envelopeGoal", "delete", json!({"goalId": goal.id.to_string()})).await, AUTH_REQUIRED);
	let goals = goals_of(&book, &book.entity).await;
	assert_eq!(goals.len(), 1);
	assert_eq!(goals[0].id, goal.id);
	assert_eq!(goals[0].amount_minor, 1000);
}

// ---- envelope_reassign_test ----

#[tokio::test]
async fn reassign_moves_every_reference_and_preserves_stored_money() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let source_category = book.add_category("Source", 0).await;
	let destination_category = book.add_category("Destination", 1).await;
	let source = book.add_envelope_to(&source_category, "Old", 0, false).await;
	let destination = book.add_envelope_to(&destination_category, "New", 0, false).await;
	book.add_allocation(&source, 202611, 1000).await;
	book.add_allocation(&destination, 202611, 2500).await;
	book.add_allocation(&source, 202612, 700).await;
	book.add_goal(&source, "monthlyFunding", 5000).await;
	let payee = book.add_payee("Grocer").await;
	book.add_rule(&payee, &source, true).await;
	book.add_recurring(&account, Some(&source), |_| {}).await;
	let template = book.add_template("Usual").await;
	book.add_template_line(&template, &source, 1000).await;
	book.add_template_line(&template, &destination, 2500).await;
	let created = expense(&book, &account, &source, -1000, book.day(0)).await;
	let before_line = lines_of(&book, created.id).await.remove(0);
	let before_balance = book.reload(account.id).await.balance_minor;

	assert_eq!(reassign(&book, &source, &destination).await.expect("reassign"), Value::Null);

	assert!(!envelope_exists(&book, source.id).await);
	assert!(envelope_exists(&book, destination.id).await);
	let after = header(&book, created.id).await;
	assert_eq!(after.amount_minor, created.amount_minor);
	assert_eq!(after.base_amount_minor, created.base_amount_minor);
	assert_eq!(after.fx_rate, created.fx_rate);
	assert_eq!(after.date, created.date);
	assert_eq!(after.account_id, created.account_id);
	assert_eq!(book.reload(account.id).await.balance_minor, before_balance);
	let after_lines = lines_of(&book, created.id).await;
	assert_eq!(after_lines.len(), 1);
	assert_eq!(after_lines[0].envelope_id, Some(destination.id));
	assert_eq!(after_lines[0].amount_minor, before_line.amount_minor);
	assert_eq!(after_lines[0].base_amount_minor, before_line.base_amount_minor);
	let allocations: Vec<(i32, i64)> = allocations_of(&book).await.iter().map(|m| (m.month, m.allocated_minor)).collect();
	assert_eq!(allocations, [(202611, 3500), (202612, 700)]);
	let goals = goals_of(&book, &book.entity).await;
	assert_eq!(goals.len(), 1);
	assert_eq!(goals[0].envelope_id, destination.id);
	let rules = TransactionRule::query()
		.filter(|r| r.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.expect("rules");
	assert_eq!(rules[0].envelope_id, destination.id);
	let recurring = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.expect("recurring");
	assert_eq!(recurring[0].envelope_id, Some(destination.id));
	let template_lines = BudgetTemplateLine::query()
		.filter(|l| l.template_id.eq(template.id))
		.all(&book.state.db)
		.await
		.expect("template lines");
	assert_eq!(template_lines.len(), 1);
	assert_eq!(template_lines[0].envelope_id, destination.id);
	assert_eq!(template_lines[0].allocated_minor, 3500);
	book.expect_balances_consistent().await;
}

/// The old test checked the order of realtime events against the commit.
/// Natively nothing is published; what stays checkable is that the
/// committed state the events described is all there.
#[tokio::test]
async fn reassign_announces_months_only_after_the_row_is_gone() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	book.add_allocation(&source, 202611, 1000).await;
	let created = expense(&book, &account, &source, -500, book.day(0)).await;
	reassign(&book, &source, &destination).await.expect("reassign");
	assert!(!envelope_exists(&book, source.id).await);
	assert_eq!(lines_of(&book, created.id).await[0].envelope_id, Some(destination.id));
	let allocations = allocations_of(&book).await;
	assert_eq!(allocations.len(), 1);
	assert_eq!((allocations[0].month, allocations[0].envelope_id), (202611, destination.id));
}

#[tokio::test]
async fn ledger_reassignment_preserves_fx_and_writes_one_revision_audit() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let opened = book.day(-2);
	book.seed_market_rate("EUR", "GBP", opened, "1.1", "0.8").await;
	let account = book
		.add_account(|a| {
			a.name = "Euro account".into();
			a.currency_code = "EUR".into();
		})
		.await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	let created = expense(&book, &account, &source, -1000, opened).await;
	let before_balance = book.reload(account.id).await.balance_minor;
	assert_ne!(created.fx_rate, "1");
	reassign(&book, &source, &destination).await.expect("reassign");
	let after = header(&book, created.id).await;
	assert_eq!(after.fx_rate, created.fx_rate);
	assert_eq!(after.base_amount_minor, created.base_amount_minor);
	assert_eq!(after.amount_minor, created.amount_minor);
	assert_eq!(after.revision, created.revision + 1);
	assert_eq!(book.reload(account.id).await.balance_minor, before_balance);
	let audits: Vec<AuditEvent> = audits_of(&book)
		.await
		.into_iter()
		.filter(|a| a.subject_id == Some(created.id.uuid()))
		.collect();
	assert_eq!(audits.len(), 1);
	assert_eq!(audits[0].action, "transactionEdited");
	assert!(audits[0].payload_json.contains("before"));
}

#[tokio::test]
async fn a_transfer_leg_moves_through_the_transfer_writer() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let on_budget = book.add_account(|_| {}).await;
	let off_budget = book
		.add_account(|a| {
			a.name = "Savings".into();
			a.on_budget = false;
		})
		.await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	let (from, to) = transfer(&book, &on_budget, &off_budget, 500, &source).await;
	let from_balance = book.reload(on_budget.id).await.balance_minor;
	let to_balance = book.reload(off_budget.id).await.balance_minor;
	reassign(&book, &source, &destination).await.expect("reassign");
	let link = Transfer::query()
		.filter(|t| t.from_transaction_id.eq(from.id))
		.first(&book.state.db)
		.await
		.expect("transfer");
	assert!(link.is_some());
	assert_eq!(lines_of(&book, from.id).await[0].envelope_id, Some(destination.id));
	assert_eq!(lines_of(&book, to.id).await[0].envelope_id, None);
	assert_eq!(book.reload(on_budget.id).await.balance_minor, from_balance);
	assert_eq!(book.reload(off_budget.id).await.balance_minor, to_balance);
	assert_eq!(header(&book, from.id).await.revision, from.revision + 1);
}

#[tokio::test]
async fn a_transfer_keeps_each_leg_metadata_when_its_envelope_moves() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let on_budget = book.add_account(|_| {}).await;
	let off_budget = book
		.add_account(|a| {
			a.name = "Brokerage".into();
			a.on_budget = false;
		})
		.await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	let outflow_payee = book.add_payee("Broker fee").await;
	let inflow_payee = book.add_payee("Broker sweep").await;
	let (from, to) = transfer(&book, &on_budget, &off_budget, 500, &source).await;
	// The old test edited each leg through the register writer; the
	// register owns that path, so the fixture sets the same columns.
	let mut out = header(&book, from.id).await;
	out.status = "cleared".into();
	out.memo = Some("Outflow memo".into());
	out.flag = Some("blue".into());
	out.payee_id = Some(outflow_payee.id);
	out.description = "Broker fee".into();
	out.save(&book.state.db).await.expect("from leg");
	let mut into = header(&book, to.id).await;
	into.status = "uncleared".into();
	into.memo = Some("Inflow memo".into());
	into.flag = Some("green".into());
	into.payee_id = Some(inflow_payee.id);
	into.description = "Broker sweep".into();
	into.save(&book.state.db).await.expect("to leg");
	let before_from = header(&book, from.id).await;
	let before_to = header(&book, to.id).await;
	let from_balance = book.reload(on_budget.id).await.balance_minor;
	let to_balance = book.reload(off_budget.id).await.balance_minor;

	reassign(&book, &source, &destination).await.expect("reassign");

	assert!(!envelope_exists(&book, source.id).await);
	let after_from = header(&book, from.id).await;
	let after_to = header(&book, to.id).await;
	assert_eq!(after_from.status, "cleared");
	assert_eq!(after_from.memo.as_deref(), Some("Outflow memo"));
	assert_eq!(after_from.flag.as_deref(), Some("blue"));
	assert_eq!(after_from.payee_id, Some(outflow_payee.id));
	assert_eq!(after_from.description, "Broker fee");
	assert_eq!(after_to.status, "uncleared");
	assert_eq!(after_to.memo.as_deref(), Some("Inflow memo"));
	assert_eq!(after_to.flag.as_deref(), Some("green"));
	assert_eq!(after_to.payee_id, Some(inflow_payee.id));
	assert_eq!(after_to.description, "Broker sweep");
	for (before, after) in [(&before_from, &after_from), (&before_to, &after_to)] {
		assert_eq!(after.amount_minor, before.amount_minor);
		assert_eq!(after.base_amount_minor, before.base_amount_minor);
		assert_eq!(after.fx_rate, before.fx_rate);
		assert_eq!(after.fx_rate_date, before.fx_rate_date);
		assert_eq!(after.fx_rate_source, before.fx_rate_source);
		assert_eq!(after.date, before.date);
		assert_eq!(after.account_id, before.account_id);
		assert_eq!(after.entity_id, before.entity_id);
	}
	assert_eq!(after_from.revision, before_from.revision + 1);
	assert_eq!(after_to.revision, before_to.revision);
	let from_line = lines_of(&book, from.id).await.remove(0);
	let to_line = lines_of(&book, to.id).await.remove(0);
	assert_eq!(from_line.envelope_id, Some(destination.id));
	assert_eq!(from_line.amount_minor, -500);
	assert_eq!(from_line.base_amount_minor, before_from.base_amount_minor);
	assert_eq!(to_line.envelope_id, None);
	assert_eq!(to_line.amount_minor, 500);
	assert_eq!(book.reload(on_budget.id).await.balance_minor, from_balance);
	assert_eq!(book.reload(off_budget.id).await.balance_minor, to_balance);
	let audits = audits_of(&book).await;
	assert_eq!(audits.len(), 1);
	assert_eq!(audits[0].action, "transactionEdited");
	assert_eq!(audits[0].subject_id, Some(from.id.uuid()));
	assert!(audits[0].payload_json.contains("before"));
}

#[tokio::test]
async fn a_reconciled_transfer_peer_rejects_the_whole_reassignment() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let on_budget = book.add_account(|_| {}).await;
	let off_budget = book
		.add_account(|a| {
			a.name = "Brokerage".into();
			a.on_budget = false;
		})
		.await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	let (from, to) = transfer(&book, &on_budget, &off_budget, 500, &source).await;
	let mut reconciled = header(&book, to.id).await;
	reconciled.status = "reconciled".into();
	reconciled.save(&book.state.db).await.expect("reconcile");
	let before_from = header(&book, from.id).await;
	let before_to = header(&book, to.id).await;
	let from_balance = book.reload(on_budget.id).await.balance_minor;
	let to_balance = book.reload(off_budget.id).await.balance_minor;
	expect_code(reassign(&book, &source, &destination).await, VALIDATION);
	assert!(envelope_exists(&book, source.id).await);
	assert_eq!(lines_of(&book, from.id).await[0].envelope_id, Some(source.id));
	let after_from = header(&book, from.id).await;
	let after_to = header(&book, to.id).await;
	assert_eq!(after_from.revision, before_from.revision);
	assert_eq!(after_to.revision, before_to.revision);
	assert_eq!(after_from.status, before_from.status);
	assert_eq!(after_to.status, "reconciled");
	assert_eq!(book.reload(on_budget.id).await.balance_minor, from_balance);
	assert_eq!(book.reload(off_budget.id).await.balance_minor, to_balance);
	assert!(audits_of(&book).await.is_empty());
}

#[tokio::test]
async fn a_conflicting_goal_rejects_the_whole_reassignment() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	book.add_allocation(&source, 202611, 1000).await;
	book.add_allocation(&destination, 202611, 2500).await;
	book.add_goal(&source, "monthlyFunding", 5000).await;
	book.add_goal(&destination, "targetBalance", 9000).await;
	expense(&book, &account, &source, -500, book.day(0)).await;
	expect_code(reassign(&book, &source, &destination).await, VALIDATION);
	assert!(envelope_exists(&book, source.id).await);
	let allocations = allocations_of(&book).await;
	assert_eq!(allocations.len(), 2);
	let kept = allocations.iter().find(|m| m.envelope_id == destination.id).expect("destination");
	assert_eq!(kept.allocated_minor, 2500);
	let lines = TransactionLine::query()
		.filter(|l| l.envelope_id.eq(Some(source.id)))
		.count(&book.state.db)
		.await
		.expect("lines");
	assert_eq!(lines, 1);
}

#[tokio::test]
async fn a_reconciled_line_rejects_the_whole_reassignment() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	book.add_allocation(&source, 202611, 1000).await;
	let created = expense(&book, &account, &source, -500, book.day(0)).await;
	let mut reconciled = header(&book, created.id).await;
	reconciled.status = "reconciled".into();
	reconciled.save(&book.state.db).await.expect("reconcile");
	expect_code(reassign(&book, &source, &destination).await, VALIDATION);
	assert!(envelope_exists(&book, source.id).await);
	assert_eq!(lines_of(&book, created.id).await[0].envelope_id, Some(source.id));
	let allocations = allocations_of(&book).await;
	assert_eq!((allocations[0].envelope_id, allocations[0].allocated_minor), (source.id, 1000));
}

#[tokio::test]
async fn a_period_lock_rejects_the_whole_reassignment() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	let created = expense(&book, &account, &source, -500, book.day(-1)).await;
	book.add_period_lock(book.day(0)).await;
	expect_code(reassign(&book, &source, &destination).await, VALIDATION);
	assert!(envelope_exists(&book, source.id).await);
	assert_eq!(header(&book, created.id).await.revision, created.revision);
	assert!(audits_of(&book).await.is_empty());
}

#[tokio::test]
async fn destination_validation_rejects_itself_a_missing_id_and_a_foreign_id() {
	let book = Book::new().await;
	let source = book.add_envelope("Source").await;
	let other = book.sibling().await;
	let foreign = other.add_envelope("Foreign").await;
	let to = |id: String| book.call("envelope", "delete", delete_args(&source, Some(id)));
	expect_code(to(source.id.to_string()).await, VALIDATION);
	expect_code(to(uuid::Uuid::now_v7().to_string()).await, NOT_FOUND);
	expect_code(to(foreign.id.to_string()).await, NOT_FOUND);
	assert!(envelope_exists(&book, source.id).await);
}

#[tokio::test]
async fn identical_goals_merge_while_a_zero_allocation_disappears() {
	let book = Book::new().await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	book.add_allocation(&source, 202611, 1000).await;
	book.add_allocation(&destination, 202611, -1000).await;
	book.add_goal(&source, "monthlyFunding", 5000).await;
	book.add_goal(&destination, "monthlyFunding", 5000).await;
	let payee = book.add_payee("Grocer").await;
	book.add_rule(&payee, &source, true).await;
	reassign(&book, &source, &destination).await.expect("reassign");
	assert!(allocations_of(&book).await.is_empty());
	let goals = goals_of(&book, &book.entity).await;
	assert_eq!(goals.len(), 1);
	assert_eq!(goals[0].envelope_id, destination.id);
	let rules = TransactionRule::query()
		.filter(|r| r.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.expect("rules");
	assert_eq!(rules.len(), 1);
	assert_eq!(rules[0].envelope_id, destination.id);
}

// ---- envelope_concurrency_test ----

#[tokio::test]
async fn interleaved_category_creates_get_distinct_positions() {
	let book = Book::new().await;
	let create = |name: &'static str| book.call("category", "create", json!({"entityId": book.eid(), "name": name}));
	let (first, second) = tokio::join!(create("First"), create("Second"));
	let mut orders = vec![n(&first.expect("first"), "sortOrder"), n(&second.expect("second"), "sortOrder")];
	orders.sort_unstable();
	assert_eq!(orders, [0, 1]);
	let stored = book.ok("category", "list", json!({"entityId": book.eid()})).await;
	let stored: Vec<i64> = stored.as_array().unwrap().iter().map(|r| n(r, "sortOrder")).collect();
	assert_eq!(stored, [0, 1]);
}

#[tokio::test]
async fn interleaved_envelope_creates_get_distinct_positions() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await.id.to_string();
	let create = |name: &'static str| book.call("envelope", "create", json!({"categoryId": category, "name": name}));
	let (first, second) = tokio::join!(create("First"), create("Second"));
	let mut orders = vec![n(&first.expect("first"), "sortOrder"), n(&second.expect("second"), "sortOrder")];
	orders.sort_unstable();
	assert_eq!(orders, [0, 1]);
	let stored = book.ok("envelope", "list", json!({"entityId": book.eid()})).await;
	let stored: Vec<i64> = stored.as_array().unwrap().iter().map(|r| n(r, "sortOrder")).collect();
	assert_eq!(stored, [0, 1]);
}

#[tokio::test]
async fn reorders_in_either_order_leave_one_exact_permutation() {
	let book = Book::new().await;
	let first = book.add_category("First", 0).await.id.to_string();
	let second = book.add_category("Second", 1).await.id.to_string();
	let third = book.add_category("Third", 2).await.id.to_string();
	let reorder = |list: Vec<String>| book.call("category", "reorder", json!({"entityId": book.eid(), "categoryIds": list}));
	let (a, b) = tokio::join!(
		reorder(vec![first.clone(), second.clone(), third.clone()]),
		reorder(vec![third.clone(), second.clone(), first.clone()]),
	);
	a.expect("first reorder");
	b.expect("second reorder");
	let stored = book.ok("category", "list", json!({"entityId": book.eid()})).await;
	let orders: Vec<i64> = stored.as_array().unwrap().iter().map(|r| n(r, "sortOrder")).collect();
	assert_eq!(orders, [0, 1, 2]);
	let mut listed = ids(&stored);
	listed.sort();
	let mut expected = vec![first, second, third];
	expected.sort();
	assert_eq!(listed, expected);
}

#[tokio::test]
async fn reassignments_in_either_order_leave_one_coherent_destination() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Source").await;
	let first_destination = book.add_envelope("First destination").await;
	let second_destination = book.add_envelope("Second destination").await;
	book.add_allocation(&source, 202611, 1000).await;
	let created = expense(&book, &account, &source, -500, book.day(0)).await;
	let (a, b) = tokio::join!(
		reassign(&book, &source, &first_destination),
		reassign(&book, &source, &second_destination),
	);
	assert_eq!([a.is_err(), b.is_err()].iter().filter(|failed| **failed).count(), 1);
	assert!(!envelope_exists(&book, source.id).await);
	let landed = lines_of(&book, created.id).await[0].envelope_id.expect("envelope");
	assert_ne!(landed, source.id);
	assert!([first_destination.id, second_destination.id].contains(&landed));
	let allocations = allocations_of(&book).await;
	assert_eq!(allocations.len(), 1);
	assert_eq!(allocations[0].envelope_id, landed);
	assert_eq!(allocations[0].allocated_minor, 1000);
}

/// The register writer owns line writes. This stand-in does what it does
/// for an envelope line: it locks the envelope row, rejects a missing one,
/// then inserts through the household writer in the same transaction.
async fn write_envelope_line(book: &Book, account: &Account, envelope: &Envelope, amount: i64) -> Result<(), ApiError> {
	let entity = book.entity.clone();
	let account = book.reload(account.id).await;
	let envelope_id = envelope.id;
	let on = book.day(0);
	book.state
		.db
		.transaction(async |tx| {
			super::super::locks::rows(tx, "envelope", &[envelope_id.uuid()], super::super::locks::Mode::NoKeyUpdate).await?;
			if !Envelope::query().filter(|e| e.id.eq(envelope_id)).exists(tx).await? {
				return Err(ApiError::validation("Envelope not found"));
			}
			let draft = writer::Draft {
				date: on,
				amount_minor: amount,
				kind: "standard",
				payee_id: None,
				description: String::new(),
				memo: None,
				external_id: None,
				recurring_id: None,
				lines: vec![writer::DraftLine {
					amount_minor: amount,
					envelope_id: Some(envelope_id),
				}],
			};
			writer::insert(tx, &entity, &account, draft).await?;
			Ok::<_, ApiError>(())
		})
		.await
}

#[tokio::test]
async fn a_line_write_and_a_reassignment_in_either_order_leave_no_dangling_rows() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let second_account = book.add_account(|a| a.name = "Second".into()).await;
	let source = book.add_envelope("Source").await;
	let destination = book.add_envelope("Destination").await;
	let existing = expense(&book, &account, &source, -500, book.day(0)).await;
	let (deleted, written) = tokio::join!(
		reassign(&book, &source, &destination),
		write_envelope_line(&book, &second_account, &source, -700),
	);
	if let Err(error) = deleted {
		assert_eq!(error.code, VALIDATION, "{}", error.message);
		assert!(envelope_exists(&book, source.id).await);
		reassign(&book, &source, &destination).await.expect("retry");
	}
	let _ = written;
	assert!(!envelope_exists(&book, source.id).await);
	let dangling = TransactionLine::query()
		.filter(|l| l.envelope_id.eq(Some(source.id)))
		.count(&book.state.db)
		.await
		.expect("lines");
	assert_eq!(dangling, 0);
	assert_eq!(lines_of(&book, existing.id).await[0].envelope_id, Some(destination.id));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn a_category_delete_and_an_envelope_create_in_either_order_never_orphan() {
	let book = Book::new().await;
	let category = book.add_category("Everyday", 0).await;
	let cid = category.id.to_string();
	let (deleted, created) = tokio::join!(
		book.call("category", "delete", json!({"categoryId": cid})),
		book.call("envelope", "create", json!({"categoryId": cid, "name": "Racing envelope"})),
	);
	assert_eq!([deleted.is_err(), created.is_err()].iter().filter(|failed| **failed).count(), 1);
	let envelopes = Envelope::query()
		.filter(|e| e.category_id.eq(category.id))
		.count(&book.state.db)
		.await
		.expect("envelopes");
	if category_exists(&book, category.id).await {
		assert_eq!(envelopes, 1);
	} else {
		assert_eq!(envelopes, 0);
	}
}
