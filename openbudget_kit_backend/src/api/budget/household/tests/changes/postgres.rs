//! Change counters on real PostgreSQL. Every write anywhere now runs the
//! note triggers, so the point here is that writers which never waited for
//! each other still do not, and that none of them fails because of the
//! counters: transactions in this backend run at READ COMMITTED (most
//! writes) or SERIALIZABLE (goals, purchases, bank sync), and nothing
//! retries a serialization failure or a deadlock.
//!
//! Each test makes the overlap real: a gate holds a lock one writer needs
//! after its transaction has started, PostgreSQL reports it waiting, and the
//! other writer commits in the meantime.

use std::time::Instant;

use openbudget_db::Connection;
use openbudget_db::NewEntityMember;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::super::postgres::behind;
use super::super::postgres::book;
use super::super::postgres::hold;
use super::super::postgres::hold_row;
use super::super::postgres::routed;
use super::super::postgres::ENTITY_LOCK;
use super::*;

/// One RPC through the application's own router, the way a client sends it.
/// Answers the JSON body, or the error's `code`.
async fn through_router(state: &BackendState, token: &str, endpoint: &str, method: &str, args: Value) -> Result<Value, String> {
	use tower::ServiceExt;
	let router: axum::Router = crate::api::router(state.clone());
	let request = axum::http::Request::post(format!("/{endpoint}/{method}"))
		.header(axum::http::header::AUTHORIZATION, format!("Bearer {token}"))
		.header(axum::http::header::CONTENT_TYPE, "application/json")
		.body(axum::body::Body::from(serde_json::to_vec(&args).unwrap()))
		.unwrap();
	let response = router.oneshot(request).await.unwrap();
	let ok = response.status().is_success();
	let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap_or(Value::Null);
	if ok { Ok(body) } else { Err(body["code"].as_str().unwrap_or("unknown").to_owned()) }
}

async fn counters(book: &Book, token: &str) -> Value {
	call_signed_in(&book.state, token, "entity", "changes", json!({"entityId": book.eid()}))
		.await
		.unwrap()
}

/// Notes still waiting to be folded for `id`.
async fn notes(book: &Book, id: uuid::Uuid) -> i64 {
	let rows = book
		.state
		.db
		.fetch(Statement {
			sql: "SELECT count(*) FROM budget_change WHERE budget_id=$1".into(),
			args: vec![Sql::Uuid(id)],
		})
		.await
		.unwrap();
	match rows[0][0] {
		Sql::Int(n) => n,
		ref other => panic!("{other:?}"),
	}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_writers_advance_the_revision_without_intermediate_or_lost_updates() {
	let (book, token) = book().await;
	let read = || routed(&book, &token, "entity", "changes", json!({"entityId":book.eid()}));
	let before = read().await.unwrap().unwrap();
	let gate = hold(&book).await;
	let create = |name: &str| {
		routed(
			&book,
			&token,
			"category",
			"create",
			json!({"entityId":book.eid(),"name":name}),
		)
	};
	let left = create("One");
	let right = create("Two");
	behind(&book, &gate, ENTITY_LOCK, 2).await;
	assert_eq!(read().await.unwrap().unwrap(), before);
	gate.commit().await;
	let mut last = n(&before, "plan");
	loop {
		let finished = left.is_finished() && right.is_finished();
		let current = n(&read().await.unwrap().unwrap(), "plan");
		assert!(current >= last);
		last = current;
		if finished {
			break;
		}
	}
	left.await.unwrap().unwrap();
	right.await.unwrap().unwrap();
	assert_eq!(last, n(&before, "plan") + 2);
}

/// A goal save runs SERIALIZABLE. While it waits on its goal row, a
/// category is created in the same budget and commits. A shared counter row
/// would make the goal's commit fail with a serialization error; with notes
/// keyed by transaction both commit, and both areas move.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_serializable_goal_save_commits_beside_another_write_in_its_budget() {
	let (book, token) = book().await;
	let travel = |cost: i64| {
		json!({"entityId": book.eid(), "request": {
			"kind": "travel", "title": "Visit 10 countries",
			"answers": {"trips": 10, "costPerTrip": cost}, "months": 12}})
	};
	let saved = through_router(&book.state, &token, "goal", "save", travel(80_000)).await.unwrap();
	let goal = s(&saved["goal"], "id");
	let before = counters(&book, &token).await;
	let gate = hold_row(&book, "life_goal", goal.parse().unwrap(), "FOR UPDATE").await;
	let mut edit = travel(100_000);
	edit["id"] = json!(goal);
	let save = {
		let (state, token) = (book.state.clone(), token.clone());
		tokio::spawn(async move { through_router(&state, &token, "goal", "save", edit).await })
	};
	behind(&book, &gate, "life_goal", 1).await;
	call_signed_in(
		&book.state,
		&token,
		"category",
		"create",
		json!({"entityId": book.eid(), "name": "Meanwhile"}),
	)
	.await
	.expect("the other write commits while the goal save waits");
	gate.commit().await;
	save.await.unwrap().expect("the serializable goal save still commits");
	let after = counters(&book, &token).await;
	assert!(n(&after, "planning") > n(&before, "planning"), "{after}");
	assert!(n(&after, "plan") > n(&before, "plan"), "{after}");
}

/// Transfers between two budgets in opposite directions, released at once.
/// Both commit and both budgets' register counters move twice: nothing at
/// commit takes a lock in an order of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn opposite_transfers_between_two_budgets_both_commit_and_note_both() {
	let (book, token) = book().await;
	let other = book.add_entity(|e| e.name = "Second".into()).await;
	let here = book.add_account(|a| a.name = "Here".into()).await;
	let there = account_row(&other).insert(&book.state.db).await.unwrap();
	let read = |id: &str| {
		let (state, token, id) = (book.state.clone(), token.clone(), id.to_owned());
		async move {
			call_signed_in(&state, &token, "entity", "changes", json!({"entityId": id}))
				.await
				.unwrap()
		}
	};
	let (first, second) = (read(&book.eid()).await, read(&other.id.to_string()).await);
	let transfer = |from: &str, to: &str| {
		routed(
			&book,
			&token,
			"transaction",
			"createTransfer",
			json!({"input": {"fromAccountId": from, "toAccountId": to,
				"date": book.day(0).date_naive().to_string(), "fromAmountMinor": 400}}),
		)
	};
	// Both writers lock the two budgets in id order, so both queue on the
	// lower one's gate; the higher one is released first.
	let gate = hold(&book).await;
	let gate_other = hold_row(&book, "entity", other.id.uuid(), "FOR UPDATE").await;
	let (lower, higher) = if book.entity.id.uuid() < other.id.uuid() { (gate, gate_other) } else { (gate_other, gate) };
	let left = transfer(&here.id.to_string(), &there.id.to_string());
	let right = transfer(&there.id.to_string(), &here.id.to_string());
	behind(&book, &lower, ENTITY_LOCK, 2).await;
	higher.commit().await;
	lower.commit().await;
	left.await.unwrap().expect("one direction");
	right.await.unwrap().expect("the other direction");
	let (first_after, second_after) = (read(&book.eid()).await, read(&other.id.to_string()).await);
	assert_eq!(n(&first_after, "register"), n(&first, "register") + 2);
	assert_eq!(n(&second_after, "register"), n(&second, "register") + 2);
}

/// The hourly recurring post runs while a person edits the same budget;
/// both commit.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn the_recurring_post_and_an_edit_in_its_budget_both_commit() {
	let (book, token) = book().await;
	let account = book.add_account(|_| {}).await;
	let schedule = book.add_recurring(&account, None, |_| {}).await;
	let before = counters(&book, &token).await;
	let gate = hold(&book).await;
	let db = book.state.db.clone();
	let sweep = tokio::spawn(async move { crate::api::budget::post_due_for_every_entity(&db).await });
	let edit = routed(
		&book,
		&token,
		"category",
		"create",
		json!({"entityId": book.eid(), "name": "During the sweep"}),
	);
	behind(&book, &gate, ENTITY_LOCK, 2).await;
	gate.commit().await;
	edit.await.unwrap().expect("the edit");
	let report = sweep.await.unwrap();
	assert_eq!(report.failed, 0);
	let posted = Transaction::query()
		.filter(|t| t.recurring_transaction_id.eq(Some(schedule.id)))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(posted, 1);
	let after = counters(&book, &token).await;
	for area in ["plan", "register", "recurring"] {
		assert!(n(&after, area) > n(&before, area), "{area}: {after}");
	}
}

/// Ten thousand rows in one statement cost one note, not one per row.
/// Prints the time with and without the triggers for the report.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_bulk_insert_writes_one_note_per_budget() {
	let (book, token) = book().await;
	let rows = |prefix: &str| -> Vec<openbudget_db::Payee> {
		(0..10_000)
			.map(|i| openbudget_db::Payee {
				id: Id::new(),
				entity_id: book.entity.id,
				name: format!("{prefix} {i}"),
				created_at: leptoskit_db::now(),
			})
			.collect()
	};
	let before = counters(&book, &token).await;
	let fold = openbudget_db::changes::fold_budget_changes(&book.state.db);
	fold.await.unwrap();
	let started = Instant::now();
	openbudget_db::insert_many_fast(&book.state.db, rows("noted")).await.unwrap();
	let noted = started.elapsed();
	assert_eq!(notes(&book, book.entity.id.uuid()).await, 1);
	let after = counters(&book, &token).await;
	assert_eq!(n(&after, "register"), n(&before, "register") + 1);
	let toggle = |on: &str| Statement {
		sql: format!("ALTER TABLE payee {on} TRIGGER budget_note_entity_id_insert"),
		args: vec![],
	};
	book.state.db.execute(toggle("DISABLE")).await.unwrap();
	let started = Instant::now();
	let plain = openbudget_db::insert_many_fast(&book.state.db, rows("plain")).await;
	let without = started.elapsed();
	book.state.db.execute(toggle("ENABLE")).await.unwrap();
	plain.unwrap();
	eprintln!("10,000 payees in one call: {noted:?} with notes, {without:?} without");
}

/// A member removed through one server instance stops getting counters from
/// another at once, although that instance still caches the role.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_member_removed_on_another_instance_stops_reading_at_once() {
	let (book, token) = book().await;
	let second = BackendState::new(book.state.db.clone(), "https://app.openbudget.test", b"household-test-key", None).unwrap();
	let (member, member_token) = signed_up(&second).await;
	NewEntityMember {
		entity_id: book.entity.id,
		user_id: member,
		role: "viewer".into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let args = json!({"entityId": book.eid()});
	// Warm the second instance's role cache.
	call_signed_in(&second, &member_token, "entity", "get", args.clone()).await.unwrap();
	call_signed_in(&second, &member_token, "entity", "changes", args.clone()).await.unwrap();
	call_signed_in(
		&book.state,
		&token,
		"member",
		"remove",
		json!({"entityId": book.eid(), "userId": member.to_string()}),
	)
	.await
	.unwrap();
	expect_code(
		call_signed_in(&second, &member_token, "entity", "changes", args).await,
		FORBIDDEN,
	);
}

/// Folding moves committed notes into the counters without changing what a
/// reader sees, leaves a transaction still running alone, and forgets a
/// deleted budget.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn folding_keeps_every_counter_and_skips_running_writers() {
	let (book, token) = book().await;
	let db = &book.state.db;
	book.add_category("Food", 0).await;
	book.add_account(|_| {}).await;
	let before = counters(&book, &token).await;
	assert!(notes(&book, book.entity.id.uuid()).await > 0);
	// A writer whose note is written but not committed.
	let running = db.begin().await.unwrap();
	running
		.execute(Statement {
			sql: "INSERT INTO category (id, entity_id, name, created_at, updated_at)
				VALUES (gen_random_uuid(), $1, 'Running', now(), now())"
				.into(),
			args: vec![Sql::Uuid(book.entity.id.uuid())],
		})
		.await
		.unwrap();
	while openbudget_db::changes::fold_budget_changes(db).await.unwrap() > 0 {}
	assert_eq!(notes(&book, book.entity.id.uuid()).await, 0);
	assert_eq!(counters(&book, &token).await, before);
	running.commit().await.unwrap();
	let committed = counters(&book, &token).await;
	assert_eq!(n(&committed, "plan"), n(&before, "plan") + 1);
	while openbudget_db::changes::fold_budget_changes(db).await.unwrap() > 0 {}
	assert_eq!(counters(&book, &token).await, committed);
	// A deleted budget leaves neither notes nor counters behind.
	let gone = book.add_entity(|e| e.name = "Gone".into()).await;
	while openbudget_db::changes::fold_budget_changes(db).await.unwrap() > 0 {}
	let folded = db
		.fetch(Statement {
			sql: "SELECT count(*) FROM budget_revision WHERE id=$1".into(),
			args: vec![Sql::Uuid(gone.id.uuid())],
		})
		.await
		.unwrap();
	assert!(matches!(folded[0][0], Sql::Int(1)));
	call_signed_in(&book.state, &token, "entity", "delete", json!({"entityId": gone.id.to_string(), "confirmName": "Gone"}))
		.await
		.unwrap();
	while openbudget_db::changes::fold_budget_changes(db).await.unwrap() > 0 {}
	assert_eq!(notes(&book, gone.id.uuid()).await, 0);
	let left = db
		.fetch(Statement {
			sql: "SELECT count(*) FROM budget_revision WHERE id=$1".into(),
			args: vec![Sql::Uuid(gone.id.uuid())],
		})
		.await
		.unwrap();
	assert!(matches!(left[0][0], Sql::Int(0)));
}
