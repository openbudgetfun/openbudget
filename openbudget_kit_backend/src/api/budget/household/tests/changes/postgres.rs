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

/// Inserts one row of `table` for the book's budget inside `tx`.
async fn write_in(tx: &impl Connection, book: &Book, table: &str) {
	tx.execute(Statement {
		sql: format!(
			"INSERT INTO {table} (id, entity_id, name, created_at{more}) VALUES (gen_random_uuid(), $1, 'Open', now(){values})",
			more = if table == "payee" { "" } else { ", updated_at" },
			values = if table == "payee" { "" } else { ", now()" },
		),
		args: vec![Sql::Uuid(book.entity.id.uuid())],
	})
	.await
	.unwrap();
}

/// Two transactions write to one budget at once, neither waiting for the
/// other: the notes share no row and take no lock the other needs. While
/// both are open, a reader on another connection sees neither; each counts
/// once it commits, and the counters never go back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_open_writers_in_one_budget_never_wait_and_count_only_once_committed() {
	let (book, token) = book().await;
	let before = counters(&book, &token).await;
	let first = book.state.db.begin().await.unwrap();
	let second = book.state.db.begin().await.unwrap();
	let quick = std::time::Duration::from_secs(5);
	tokio::time::timeout(quick, write_in(&first, &book, "payee")).await.expect("the first writer never waits");
	tokio::time::timeout(quick, write_in(&second, &book, "category")).await.expect("the second writer never waits");
	tokio::time::timeout(quick, write_in(&first, &book, "category")).await.expect("nor does the first, again");
	assert_eq!(counters(&book, &token).await, before, "an open write is unseen");
	second.commit().await.unwrap();
	let middle = counters(&book, &token).await;
	assert_eq!(moved(&before, &middle), ["plan"]);
	first.commit().await.unwrap();
	let after = counters(&book, &token).await;
	assert_eq!(moved(&middle, &after), ["plan", "register"]);
	assert_eq!(n(&after, "plan"), n(&before, "plan") + 2);
	assert_eq!(n(&after, "register"), n(&before, "register") + 1);
	// Folding in between changes nothing a reader sees.
	while openbudget_db::changes::fold_budget_changes(&book.state.db).await.unwrap() > 0 {}
	assert_eq!(counters(&book, &token).await, after);
}

/// A category created through the router while another write in the budget
/// holds it: the counters stay put until that write commits, and then move
/// by exactly the two writes, never skipping or going back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_queued_write_moves_the_counters_only_after_it_commits() {
	let (book, token) = book().await;
	let read = || routed(&book, &token, "entity", "changes", json!({"entityId":book.eid()}));
	let before = read().await.unwrap().unwrap();
	let gate = hold(&book).await;
	gate.execute(
		"INSERT INTO category (id, entity_id, name, created_at, updated_at) VALUES (gen_random_uuid(), $1, 'Gate', now(), now())",
		vec![Sql::Uuid(book.entity.id.uuid())],
	)
	.await;
	let create = routed(&book, &token, "category", "create", json!({"entityId":book.eid(),"name":"Queued"}));
	behind(&book, &gate, ENTITY_LOCK, 1).await;
	assert_eq!(read().await.unwrap().unwrap(), before, "neither write is committed");
	gate.commit().await;
	let mut last = n(&before, "plan");
	loop {
		let finished = create.is_finished();
		let current = n(&read().await.unwrap().unwrap(), "plan");
		assert!(current >= last);
		last = current;
		if finished {
			break;
		}
	}
	create.await.unwrap().unwrap();
	assert_eq!(n(&read().await.unwrap().unwrap(), "plan"), n(&before, "plan") + 2);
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

/// Ten thousand rows in one call give one note, not one per row, whether
/// the table names its budget itself or through a parent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_bulk_insert_writes_one_note_per_budget() {
	let (book, token) = book().await;
	let payees: Vec<openbudget_db::Payee> = (0..10_000)
		.map(|i| openbudget_db::Payee {
			id: Id::new(),
			entity_id: book.entity.id,
			name: format!("Payee {i}"),
			created_at: leptoskit_db::now(),
		})
		.collect();
	// Many child rows under few parents: 100 templates, each with a line for
	// each of 100 envelopes (a template holds one line per envelope).
	let mut templates = Vec::new();
	let mut envelopes = Vec::new();
	for i in 0..100 {
		templates.push(book.add_template(&format!("Bulk {i}")).await);
		envelopes.push(book.add_envelope(&format!("Bulk {i}")).await);
	}
	let lines: Vec<openbudget_db::BudgetTemplateLine> = templates
		.iter()
		.flat_map(|template| envelopes.iter().map(move |envelope| (template, envelope)))
		.map(|(template, envelope)| openbudget_db::BudgetTemplateLine {
			id: Id::new(),
			template_id: template.id,
			envelope_id: envelope.id,
			allocated_minor: 100,
		})
		.collect();
	assert_eq!(lines.len(), 10_000);
	while openbudget_db::changes::fold_budget_changes(&book.state.db).await.unwrap() > 0 {}
	let before = counters(&book, &token).await;
	openbudget_db::insert_many_fast(&book.state.db, payees).await.unwrap();
	assert_eq!(notes(&book, book.entity.id.uuid()).await, 1);
	openbudget_db::insert_many_fast(&book.state.db, lines).await.unwrap();
	assert_eq!(notes(&book, book.entity.id.uuid()).await, 2);
	let after = counters(&book, &token).await;
	assert_eq!(moved(&before, &after), ["plan", "register"]);
	assert_eq!(n(&after, "register"), n(&before, "register") + 1);
	assert_eq!(n(&after, "plan"), n(&before, "plan") + 1);
}

/// The statement a child table's trigger runs, for `rows`, read from the
/// migration's own SQL.
fn child_note(table: &str, key: &str) -> String {
	let sql = openbudget_db::changes::postgres_triggers();
	let function = sql
		.split("CREATE FUNCTION ")
		.find(|part| part.starts_with(&format!("public.budget_note_{table}_{key}()")))
		.unwrap();
	let insert = &function[function.find("INSERT INTO").unwrap()..];
	insert[..insert.find(';').unwrap()].to_owned()
}

/// A big child insert finds each row's budget through its parent's primary
/// key. It never reads the whole parent table, which holds every budget's
/// rows: 20,000 new lines against 300,000 templates.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_child_rows_budget_is_found_by_its_parents_key_not_a_scan() {
	let (book, _) = book().await;
	let db = &book.state.db;
	let sql = |sql: &str| Statement { sql: sql.into(), args: vec![] };
	db.execute(Statement {
		sql: "INSERT INTO budget_template (id, entity_id, name, created_at, updated_at)
			SELECT gen_random_uuid(), $1, 'Template ' || g, now(), now() FROM generate_series(1, 300000) g"
			.into(),
		args: vec![Sql::Uuid(book.entity.id.uuid())],
	})
	.await
	.unwrap();
	db.execute(sql("ANALYZE budget_template")).await.unwrap();
	let tx = db.begin().await.unwrap();
	tx.execute(sql("CREATE TEMP TABLE new_rows ON COMMIT DROP AS SELECT * FROM budget_template_line WITH NO DATA"))
		.await
		.unwrap();
	tx.execute(sql(
		"INSERT INTO new_rows (id, template_id, envelope_id, allocated_minor)
			SELECT gen_random_uuid(), id, gen_random_uuid(), 0 FROM budget_template LIMIT 20000",
	))
	.await
	.unwrap();
	tx.execute(sql("ANALYZE new_rows")).await.unwrap();
	let plan: Vec<String> = tx
		.fetch(sql(&format!("EXPLAIN {}", child_note("budget_template_line", "template_id"))))
		.await
		.unwrap()
		.into_iter()
		.map(|row| match &row[0] {
			Sql::Text(line) => line.clone(),
			other => panic!("{other:?}"),
		})
		.collect();
	tx.rollback().await.unwrap();
	let plan = plan.join("\n");
	assert!(!plan.contains("Seq Scan on budget_template "), "{plan}");
	assert!(plan.contains("budget_template_pkey"), "{plan}");
	db.execute(Statement {
		sql: "DELETE FROM budget_template WHERE entity_id = $1".into(),
		args: vec![Sql::Uuid(book.entity.id.uuid())],
	})
	.await
	.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn moving_rows_between_budgets_notes_both_on_postgres() {
	let (book, _) = book().await;
	super::moving_rows_between_budgets_notes_both(&book).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_deleted_budget_leaves_no_notes_or_counters_on_postgres() {
	let (book, _) = book().await;
	super::a_deleted_budget_leaves_no_notes_or_counters(&book).await;
}

/// The migration that adds the triggers on a live database. While a write
/// holds a table it needs, the migration gives way within half a second and
/// tries again, so other tables never stay blocked and that write is never
/// cancelled, even when it goes on to a table the migration wanted too.
/// Once the write commits, startup finishes the migration.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn the_trigger_migration_gives_way_to_running_writes_and_finishes_after() {
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	let name = format!("{}_live", std::env::var("HISTORY_DB").unwrap());
	let socket = folder.replace('/', "%2F");
	let url = |db: &str| format!("postgres://synthetic@{socket}:5432/{db}?sslmode=disable");
	let admin = leptoskit_db::Db::connect(&url("postgres")).await.unwrap();
	let sql = |sql: &str| Statement { sql: sql.into(), args: vec![] };
	admin.execute(sql(&format!("CREATE DATABASE {name}"))).await.unwrap();
	let db = leptoskit_db::Db::connect(&url(&name)).await.unwrap();
	let migrations = openbudget_db::MIGRATIONS;
	let before_triggers = migrations
		.iter()
		.position(|migration| migration.name.ends_with("_budget_revisions"))
		.expect("budget revisions migration");
	db.migrate(&migrations[..before_triggers]).await.unwrap();
	// An app transaction writing the register.
	let writer = db.begin().await.unwrap();
	writer.execute(sql("LOCK TABLE \"transaction\" IN ROW EXCLUSIVE MODE")).await.unwrap();
	let migrating = {
		let db = db.clone();
		tokio::spawn(async move { openbudget_db::ensure_schema(&db).await })
	};
	// Wait until the migration is queued behind the writer.
	let probe = leptoskit_db::Db::connect(&url(&name)).await.unwrap();
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = probe
				// The migration's text, as far as PostgreSQL keeps it, starts
				// with the tables it creates.
				.fetch(sql("SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query LIKE '%CREATE TABLE \"budget_change\"%'"))
				.await
				.unwrap();
			if matches!(rows[0][0], Sql::Int(n) if n > 0) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(5)).await;
		}
	})
	.await
	.expect("the migration waits for the writer");
	// The writer goes on to tables the migration locks before `transaction`:
	// it waits at most for one attempt, and is never picked as a deadlock.
	let quick = std::time::Duration::from_secs(3);
	for table in ["account", "entity", "payee"] {
		tokio::time::timeout(quick, writer.execute(sql(&format!("LOCK TABLE \"{table}\" IN ROW EXCLUSIVE MODE"))))
			.await
			.expect("the writer is not held")
			.expect("the writer is not cancelled");
	}
	tokio::time::sleep(std::time::Duration::from_secs(1)).await;
	assert!(!migrating.is_finished(), "the migration keeps trying while the writer runs");
	let applied = probe.fetch(sql("SELECT count(*) FROM _leptoskit_migrations")).await.unwrap();
	assert!(matches!(applied[0][0], Sql::Int(n) if n == before_triggers as i64));
	writer.commit().await.unwrap();
	tokio::time::timeout(std::time::Duration::from_secs(60), migrating)
		.await
		.expect("the migration finishes once the writer is done")
		.unwrap()
		.unwrap();
	let applied = probe.fetch(sql("SELECT count(*) FROM _leptoskit_migrations")).await.unwrap();
	assert!(matches!(applied[0][0], Sql::Int(n) if n == migrations.len() as i64));
	let triggers = probe
		.fetch(sql("SELECT count(*) FROM pg_trigger WHERE tgname LIKE 'budget_note_%'"))
		.await
		.unwrap();
	assert!(matches!(triggers[0][0], Sql::Int(144)), "{triggers:?}");
	drop((db, probe));
	admin.execute(sql(&format!("DROP DATABASE {name} WITH (FORCE)"))).await.unwrap();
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
