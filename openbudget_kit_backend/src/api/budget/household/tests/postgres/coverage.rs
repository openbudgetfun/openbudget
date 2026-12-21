//! Every PostgreSQL-only statement of the household module, run through
//! its real route.
//!
//! SQLite runs one writer at a time, so on it every `locks::*` helper is a
//! no-op and the dialect's own SQL in `facts.rs` and the balance check is a
//! different string. None of that is proved by the in-memory suite. Here
//! each lock is held by a gate on another connection, the route is called
//! through the router with a session (`call_signed_in`), and the test waits
//! until PostgreSQL shows that route's exact statement blocked behind the
//! gate. Only then does the gate commit, and the route must finish. A
//! statement that never ran, ran against the wrong row or used a weaker
//! mode never waits, and the test fails on its timeout instead.

use openbudget_db::AuditEvent;
use openbudget_db::EntityMember;
use openbudget_db::UserSettings;

use super::*;

/// `locks::entity` and `locks::rows` on one id, as PostgreSQL shows them
/// with quotes dropped.
fn by_id(table: &str, mode: &str) -> String {
	format!("SELECT id FROM {table} WHERE id IN ($1) ORDER BY id {mode}")
}

/// `locks::rows_in` on one id.
fn in_book(table: &str, mode: &str) -> String {
	format!("SELECT id FROM {table} WHERE entity_id = $1 AND id IN ($2) ORDER BY id {mode}")
}

const NO_KEY: &str = "FOR NO KEY UPDATE";
const UPDATE: &str = "FOR UPDATE";

/// Calls `endpoint`/`method` with `token`'s session while `gate` holds a
/// row, waits until `statement` is blocked behind the gate, opens it and
/// answers the route's result, which must succeed.
async fn through(book: &Book, token: &str, gate: Gate, statement: &str, endpoint: &'static str, method: &'static str, args: Value) -> Value {
	let pending = routed(book, token, endpoint, method, args);
	behind(book, &gate, statement, 1).await;
	gate.commit().await;
	pending
		.await
		.unwrap()
		.unwrap_or_else(|e| panic!("{endpoint}/{method} after `{statement}`: {} {}", e.code, e.message))
}

/// Holds the book's entity row, the gate for `locks::entity`.
async fn entity_gate(book: &Book) -> Gate {
	hold_row(book, "entity", book.entity.id.uuid(), UPDATE).await
}

/// `entity/create`, plain: an individual book in envelope mode and a
/// company in ledger mode with its chart, both on PostgreSQL.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn entity_create_makes_both_kinds_of_book_on_postgres() {
	let (book, token) = book().await;
	let create = |kind: &str| json!({"name": kind, "kind": kind, "countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London"});
	let person = call_signed_in(&book.state, &token, "entity", "create", create("individual")).await.unwrap();
	assert_eq!(person["accountingMode"], json!("envelope"));
	let company = call_signed_in(&book.state, &token, "entity", "create", create("company")).await.unwrap();
	assert_eq!(company["accountingMode"], json!("ledger"));
	let id: Id<Entity> = Id::from_uuid(s(&company, "id").parse().unwrap());
	let chart = LedgerAccount::query().filter(|l| l.entity_id.eq(id)).count(&book.state.db).await.unwrap();
	assert!(chart > 0);
}

/// `locks::entity` (`FOR NO KEY UPDATE` on the book) from every route
/// family that takes it, and `FOR UPDATE` from the delete.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn every_route_waits_on_its_entity_lock() {
	let (book, token) = book().await;
	let entity = by_id("entity", NO_KEY);
	let eid = book.eid();

	through(&book, &token, entity_gate(&book).await, &entity, "entity", "update", json!({"entityId": eid, "name": "Renamed"})).await;

	// A company linked to this personal book locks the personal book first.
	let company = json!({"name": "Shop", "kind": "company", "countryCode": "GB", "baseCurrencyCode": "GBP",
		"timeZone": "Europe/London", "linkedPersonalEntityId": eid});
	let created = through(&book, &token, entity_gate(&book).await, &entity, "entity", "create", company).await;
	assert_eq!(created["linkedPersonalEntityId"], json!(eid));

	let account = through(
		&book,
		&token,
		entity_gate(&book).await,
		&entity,
		"account",
		"create",
		json!({"entityId": eid, "name": "Current", "kind": "checking", "currencyCode": "GBP", "onBudget": true}),
	)
	.await;
	through(&book, &token, entity_gate(&book).await, &entity, "category", "create", json!({"entityId": eid, "name": "Bills"})).await;
	let envelope = book.add_envelope("Rent").await;
	through(
		&book,
		&token,
		entity_gate(&book).await,
		&entity,
		"budget",
		"setAllocations",
		json!({"entityId": eid, "month": 202612, "allocations": [{"envelopeId": envelope.id.to_string(), "allocatedMinor": 100}]}),
	)
	.await;
	through(
		&book,
		&token,
		entity_gate(&book).await,
		&entity,
		"recurringTransaction",
		"create",
		json!({"accountId": s(&account, "id"), "description": "Rent", "amountMinor": -100, "frequency": "monthly", "nextDate": iso(book.day(1))}),
	)
	.await;
	through(&book, &token, entity_gate(&book).await, &entity, "member", "invite", json!({"entityId": eid, "role": "viewer"})).await;
	let member = member(&book, "viewer").await;
	through(
		&book,
		&token,
		entity_gate(&book).await,
		&entity,
		"member",
		"changeRole",
		json!({"entityId": eid, "userId": member.to_string(), "role": "editor"}),
	)
	.await;
	through(&book, &token, entity_gate(&book).await, &entity, "member", "remove", json!({"entityId": eid, "userId": member.to_string()})).await;

	// Deleting takes the stronger lock: it must wait for key-share holders.
	let (doomed, token) = super::book().await;
	let gate = hold_row(&doomed, "entity", doomed.entity.id.uuid(), "FOR KEY SHARE").await;
	through(
		&doomed,
		&token,
		gate,
		&by_id("entity", UPDATE),
		"entity",
		"delete",
		json!({"entityId": doomed.eid(), "confirmName": doomed.entity.name}),
	)
	.await;
	assert!(Entity::query().filter(|e| e.id.eq(doomed.entity.id)).first(&doomed.state.db).await.unwrap().is_none());
}

/// `locks::rows_in`: each route waits on the one row of its book it
/// changes, in the mode it needs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn every_route_waits_on_the_row_of_its_book_it_changes() {
	let (book, token) = book().await;
	let account = book.add_account(|a| a.name = "Current".into()).await;
	let row = |table: &'static str, id: Uuid| {
		let book = &book;
		async move { hold_row(book, table, id, UPDATE).await }
	};

	// Reordering only needs other writers kept off the row.
	through(
		&book,
		&token,
		row("account", account.id.uuid()).await,
		&in_book("account", NO_KEY),
		"account",
		"reorder",
		json!({"entityId": book.eid(), "accountIds": [account.id.to_string()]}),
	)
	.await;
	let renamed = through(
		&book,
		&token,
		row("account", account.id.uuid()).await,
		&in_book("account", UPDATE),
		"account",
		"update",
		json!({"accountId": account.id.to_string(), "name": "Renamed"}),
	)
	.await;
	assert_eq!(renamed["name"], json!("Renamed"));

	let category = book.add_category("Bills", 0).await;
	through(
		&book,
		&token,
		row("category", category.id.uuid()).await,
		&in_book("category", UPDATE),
		"category",
		"update",
		json!({"categoryId": category.id.to_string(), "name": "Home"}),
	)
	.await;
	// A new envelope holds its category, so a category delete cannot pass it.
	let created = through(
		&book,
		&token,
		row("category", category.id.uuid()).await,
		&in_book("category", UPDATE),
		"envelope",
		"create",
		json!({"categoryId": category.id.to_string(), "name": "Rent"}),
	)
	.await;
	let envelope: Id<Envelope> = Id::from_uuid(s(&created, "id").parse().unwrap());
	through(
		&book,
		&token,
		row("envelope", envelope.uuid()).await,
		&in_book("envelope", UPDATE),
		"envelope",
		"update",
		json!({"envelopeId": envelope.to_string(), "name": "Housing"}),
	)
	.await;
	through(
		&book,
		&token,
		row("envelope", envelope.uuid()).await,
		&in_book("envelope", UPDATE),
		"budget",
		"setAllocations",
		json!({"entityId": book.eid(), "month": 202612, "allocations": [{"envelopeId": envelope.to_string(), "allocatedMinor": 300}]}),
	)
	.await;

	let template = book.add_template("Usual").await;
	through(
		&book,
		&token,
		row("budget_template", template.id.uuid()).await,
		&in_book("budget_template", UPDATE),
		"budget",
		"deleteTemplate",
		json!({"templateId": template.id.to_string()}),
	)
	.await;

	// A new schedule holds its account; editing and posting hold the schedule.
	let created = through(
		&book,
		&token,
		row("account", account.id.uuid()).await,
		&in_book("account", UPDATE),
		"recurringTransaction",
		"create",
		json!({"accountId": account.id.to_string(), "description": "Rent", "amountMinor": -100, "frequency": "monthly", "nextDate": iso(book.day(0))}),
	)
	.await;
	let schedule: Uuid = s(&created, "id").parse().unwrap();
	through(
		&book,
		&token,
		row("recurring_transaction", schedule).await,
		&in_book("recurring_transaction", UPDATE),
		"recurringTransaction",
		"update",
		json!({"recurringTransactionId": schedule.to_string(), "description": "Flat"}),
	)
	.await;
	through(
		&book,
		&token,
		row("recurring_transaction", schedule).await,
		&in_book("recurring_transaction", UPDATE),
		"recurringTransaction",
		"postOne",
		json!({"recurringTransactionId": schedule.to_string()}),
	)
	.await;
	assert_eq!(book.reload(account.id).await.balance_minor, -100);

	let invite = call_signed_in(&book.state, &token, "member", "invite", json!({"entityId": book.eid(), "role": "viewer"})).await.unwrap();
	let invite_id: Uuid = s(&invite["invite"], "id").parse().unwrap();
	let (_, guest) = signed_up(&book.state).await;
	let accept = {
		let (state, guest, token) = (book.state.clone(), guest.clone(), s(&invite, "token"));
		tokio::spawn(async move { call_signed_in(&state, &guest, "member", "acceptInvite", json!({"token": token})).await })
	};
	let gate = row("entity_invite", invite_id).await;
	behind(&book, &gate, &in_book("entity_invite", UPDATE), 1).await;
	gate.commit().await;
	accept.await.unwrap().expect("the guest joins");

	let second = call_signed_in(&book.state, &token, "member", "invite", json!({"entityId": book.eid(), "role": "viewer"})).await.unwrap();
	let second_id: Uuid = s(&second["invite"], "id").parse().unwrap();
	through(&book, &token, row("entity_invite", second_id).await, &in_book("entity_invite", UPDATE), "member", "revokeInvite", json!({"inviteId": second_id.to_string()})).await;
}

/// `locks::rows`: the reorders, the envelope delete's accounts and moved
/// rows, and the account delete.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn every_route_waits_on_the_rows_it_locks_by_id() {
	let (book, token) = book().await;
	let category = book.add_category("Bills", 0).await;
	through(
		&book,
		&token,
		hold_row(&book, "category", category.id.uuid(), UPDATE).await,
		&by_id("category", UPDATE),
		"category",
		"reorder",
		json!({"entityId": book.eid(), "categoryIds": [category.id.to_string()]}),
	)
	.await;
	let envelope = book.add_envelope_to(&category, "Rent", 0, false).await;
	through(
		&book,
		&token,
		hold_row(&book, "envelope", envelope.id.uuid(), UPDATE).await,
		&by_id("envelope", UPDATE),
		"envelope",
		"reorder",
		json!({"categoryId": category.id.to_string(), "envelopeIds": [envelope.id.to_string()]}),
	)
	.await;

	// The envelope delete holds every account with a line on the envelope
	// (no key update) and then every moved transaction (update).
	let account = book.add_account(|a| a.name = "Current".into()).await;
	let spent = book.write(&account, book.day(0), -400, &[(-400, Some(&envelope))]).await;
	let food = book.add_envelope_to(&category, "Food", 1, false).await;
	let doomed = book.add_envelope_to(&category, "Doomed", 2, false).await;
	let other = book.write(&account, book.day(0), -50, &[(-50, Some(&doomed))]).await;
	through(
		&book,
		&token,
		hold_row(&book, "account", account.id.uuid(), UPDATE).await,
		&by_id("account", NO_KEY),
		"envelope",
		"delete",
		json!({"envelopeId": doomed.id.to_string(), "reassignToEnvelopeId": food.id.to_string()}),
	)
	.await;
	let moved = TransactionLine::query().filter(|l| l.transaction_id.eq(other.id)).one(&book.state.db).await.unwrap();
	assert_eq!(moved.envelope_id, Some(food.id));
	through(
		&book,
		&token,
		hold_row(&book, "transaction", spent.id.uuid(), UPDATE).await,
		&by_id("transaction", UPDATE),
		"envelope",
		"delete",
		json!({"envelopeId": envelope.id.to_string(), "reassignToEnvelopeId": food.id.to_string()}),
	)
	.await;
	let moved = TransactionLine::query().filter(|l| l.transaction_id.eq(spent.id)).one(&book.state.db).await.unwrap();
	assert_eq!(moved.envelope_id, Some(food.id));

	let spare = book.add_account(|a| a.name = "Spare".into()).await;
	through(
		&book,
		&token,
		hold_row(&book, "account", spare.id.uuid(), UPDATE).await,
		&by_id("account", UPDATE),
		"account",
		"delete",
		json!({"accountId": spare.id.to_string()}),
	)
	.await;
	assert!(Account::query().filter(|a| a.id.eq(spare.id)).first(&book.state.db).await.unwrap().is_none());
	book.expect_balances_consistent().await;
}

/// `locks::advisory`: two first settings reads of one person queue on the
/// advisory lock and make one row between them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_first_settings_reads_wait_on_the_advisory_lock_and_make_one_row() {
	let (book, token) = book().await;
	assert_eq!(UserSettings::query().filter(|s| s.user_id.eq(book.user)).count(&book.state.db).await.unwrap(), 0);
	let gate = Gate::open(
		&book,
		"SELECT true FROM pg_advisory_xact_lock(hashtextextended($1, 0))",
		vec![Sql::Text(format!("user-settings:{}", book.user))],
	)
	.await;
	let left = routed(&book, &token, "settings", "get", json!({}));
	let right = routed(&book, &token, "settings", "get", json!({}));
	behind(&book, &gate, "pg_advisory_xact_lock(hashtextextended($1, 0))", 2).await;
	gate.commit().await;
	let (left, right) = (left.await.unwrap().unwrap(), right.await.unwrap().unwrap());
	assert_eq!(left["id"], right["id"]);
	assert_eq!(left["reportingCurrencyCode"], json!("GBP"));
	assert_eq!(UserSettings::query().filter(|s| s.user_id.eq(book.user)).count(&book.state.db).await.unwrap(), 1);
}

/// The base-currency change upgrades its entity lock to `FOR UPDATE`, which
/// a transaction insert's key-share check blocks: a transaction committing
/// meanwhile is seen, and the change refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_base_currency_change_waits_for_a_transaction_insert_and_then_refuses() {
	let (book, token) = book().await;
	let account = book.add_account(|_| {}).await;
	// The gate is an insert in flight: its foreign key holds the book with
	// a key share, which the first (no key update) lock passes.
	let gate = hold_row(&book, "entity", book.entity.id.uuid(), "FOR KEY SHARE").await;
	writer::insert(
		&gate.tx,
		&book.entity,
		&account,
		writer::Draft {
			date: book.day(0),
			amount_minor: 250,
			kind: "standard",
			payee_id: None,
			description: String::new(),
			memo: None,
			external_id: None,
			recurring_id: None,
			lines: Vec::new(),
		},
	)
	.await
	.unwrap();
	let change = routed(&book, &token, "entity", "update", json!({"entityId": book.eid(), "baseCurrencyCode": "USD"}));
	behind(&book, &gate, &by_id("entity", UPDATE), 1).await;
	gate.commit().await;
	let error = change.await.unwrap().unwrap_err();
	assert_eq!((error.code, error.message.as_str()), (VALIDATION, "Base currency is fixed after the first transaction"));
	let stored = Entity::query().filter(|e| e.id.eq(book.entity.id)).one(&book.state.db).await.unwrap();
	assert_eq!(stored.base_currency_code, "GBP");

	// With no insert behind the key share, the same wait ends in the change.
	let (fresh, token) = super::book().await;
	let gate = hold_row(&fresh, "entity", fresh.entity.id.uuid(), "FOR KEY SHARE").await;
	let changed = through(&fresh, &token, gate, &by_id("entity", UPDATE), "entity", "update", json!({"entityId": fresh.eid(), "baseCurrencyCode": "USD"})).await;
	assert_eq!(changed["baseCurrencyCode"], json!("USD"));
}

/// `facts.rs` builds its own SQL per dialect (placeholders, the month of a
/// timestamp). On PostgreSQL the month view and the summaries answer the
/// same figures the SQLite suite pins.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn the_month_and_the_summaries_read_their_facts_on_postgres() {
	let (book, token) = book().await;
	let account = book.add_account(|_| {}).await;
	let envelope = book.add_envelope("Rent").await;
	book.write(&account, book.day(0), 1_000, &[]).await;
	book.write(&account, book.day(0), -300, &[]).await;
	book.write(&account, book.day(0), -50, &[(-50, Some(&envelope))]).await;
	book.add_recurring(&account, None, |r| r.next_date = book.day(0)).await;
	let month = clock::month_of(book.day(0));
	let view = call_signed_in(&book.state, &token, "budget", "getMonth", json!({"entityId": book.eid(), "month": month})).await.unwrap();
	assert_eq!(n(&view["summary"], "readyToAssignMinor"), 700);
	assert_eq!(n(&view["summary"], "activityMinor"), -50);
	let summaries = call_signed_in(&book.state, &token, "entity", "listSummaries", json!({})).await.unwrap();
	let one = summaries.as_array().unwrap().iter().find(|s| s["entity"]["id"] == json!(book.eid())).unwrap();
	assert_eq!(n(one, "netWorthMinor"), 650);
	assert_eq!(n(one, "readyToAssignMinor"), 700);
	assert_eq!(n(one, "overspentEnvelopeCount"), 1);
	assert_eq!(n(one, "uncategorizedCount"), 1);
	assert_eq!(n(one, "dueRecurringCount"), 1);
}

/// The summaries read membership in the same snapshot as the figures: a
/// removal and a new transaction committing while the read is under way are
/// both invisible to it, and visible to the next read.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_removal_committing_mid_summary_never_mixes_snapshots() {
	let (book, _) = book().await;
	let account = book.add_account(|_| {}).await;
	book.write(&account, book.day(0), 1_000, &[]).await;
	let (viewer, viewer_token) = signed_up(&book.state).await;
	openbudget_db::NewEntityMember {
		entity_id: book.entity.id,
		user_id: viewer,
		role: "viewer".into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	// Schedules are the summaries' last read: holding their table stops the
	// read after membership and every figure but that one were taken.
	let gate = Gate::open(&book, "LOCK TABLE recurring_transaction IN ACCESS EXCLUSIVE MODE", vec![]).await;
	let read = {
		let (state, token) = (book.state.clone(), viewer_token.clone());
		tokio::spawn(async move { call_signed_in(&state, &token, "entity", "listSummaries", json!({})).await })
	};
	behind(&book, &gate, "FROM recurring_transaction", 1).await;
	EntityMember::query()
		.filter(|m| m.entity_id.eq(book.entity.id) & m.user_id.eq(viewer))
		.delete(&book.state.db)
		.await
		.unwrap();
	book.write(&account, book.day(0), -400, &[]).await;
	gate.commit().await;
	let seen = read.await.unwrap().unwrap();
	let list = seen.as_array().unwrap();
	assert_eq!(list.len(), 1);
	assert_eq!(list[0]["entity"]["id"], json!(book.eid()));
	assert_eq!(list[0]["role"], json!("viewer"));
	// Neither the -400 nor its uncategorised outflow is in the snapshot.
	assert_eq!(n(&list[0], "netWorthMinor"), 1_000);
	assert_eq!(n(&list[0], "uncategorizedCount"), 0);
	let after = call_signed_in(&book.state, &viewer_token, "entity", "listSummaries", json!({})).await.unwrap();
	assert_eq!(after, json!([]));
}

/// The nightly balance check holds the book (no key update) and then the
/// account before it recomputes, so a register write racing it is never
/// lost: whichever commits second builds on the first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn the_balance_check_racing_a_register_write_loses_neither() {
	let (book, token) = book().await;
	let account = book.add_account(|_| {}).await;
	book.write(&account, book.day(0), 700, &[]).await;
	Account::update()
		.filter(|a| a.id.eq(account.id))
		.set(|a| a.balance_minor, 1_000)
		.run(&book.state.db)
		.await
		.unwrap();
	let gate = hold(&book).await;
	let check = {
		let state = book.state.clone();
		tokio::spawn(async move { crate::api::budget::register::verify::verify_balances(&state, chrono::Utc::now()).await })
	};
	behind(&book, &gate, "SELECT id FROM entity WHERE id = $1 FOR NO KEY UPDATE", 1).await;
	let write = routed(
		&book,
		&token,
		"transaction",
		"create",
		json!({"input": {"accountId": account.id.to_string(), "date": today(&book), "amountMinor": -200, "description": "Shop"}}),
	);
	behind(&book, &gate, "SELECT id FROM entity WHERE id=$1 FOR UPDATE", 1).await;
	gate.commit().await;
	let report = check.await.unwrap().unwrap();
	write.await.unwrap().expect("the write lands");
	assert_eq!(report.failed, 0);
	assert_eq!(book.reload(account.id).await.balance_minor, 500);
	book.expect_balances_consistent().await;
	let repairs = AuditEvent::query()
		.filter(|e| e.entity_id.eq(book.entity.id) & e.action.eq("balanceRepaired".to_owned()))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(repairs, 1);

	// The account lock on its own: a register write holding the account
	// keeps the check waiting on that row.
	Account::update()
		.filter(|a| a.id.eq(account.id))
		.set(|a| a.balance_minor, 9)
		.run(&book.state.db)
		.await
		.unwrap();
	let gate = hold_row(&book, "account", account.id.uuid(), UPDATE).await;
	let check = {
		let state = book.state.clone();
		tokio::spawn(async move { crate::api::budget::register::verify::verify_balances(&state, chrono::Utc::now()).await })
	};
	behind(&book, &gate, "SELECT id FROM account WHERE id = $1 FOR UPDATE", 1).await;
	gate.commit().await;
	assert_eq!(check.await.unwrap().unwrap().failed, 0);
	assert_eq!(book.reload(account.id).await.balance_minor, 500);
}
