#[cfg(feature = "history-rehearsal")]
mod postgres;

use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::NewAccountValuation;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::*;

/// A rolled-back write moves nothing, a write in another budget moves
/// nothing here, and a committed write moves its area. That a write still
/// open is unseen from another connection is shown on PostgreSQL.
#[tokio::test]
async fn a_change_reaches_only_its_budget_and_a_rolled_back_one_none() {
	let book = Book::new().await;
	let args = json!({"entityId": book.eid()});
	let before = book.ok("entity", "changes", args.clone()).await;
	assert_eq!(
		before,
		json!({"budget":1,"plan":0,"register":0,"accounts":0,"members":0,
		"recurring":0,"books":0,"tax":0,"planning":0,"proposals":0})
	);
	let since = json!({"entityId":book.eid(), "since":before});
	let other = book.sibling().await;
	other.add_category("Other", 0).await;
	let tx = book.state.db.begin().await.unwrap();
	tx.execute(Statement {
		sql: "UPDATE entity SET name='Rolled back'".into(),
		args: vec![],
	})
	.await
	.unwrap();
	tx.rollback().await.unwrap();
	assert_eq!(
		book.ok("entity", "changes", since.clone()).await,
		Value::Null
	);
	book.ok(
		"entity",
		"update",
		json!({"entityId":book.eid(),"name":"Renamed"}),
	)
	.await;
	let mut expected = before;
	expected["budget"] = json!(2);
	assert_eq!(book.ok("entity", "changes", since).await, expected);
	let account = book.add_account(|_| {}).await;
	let envelope = book.add_envelope("Travel").await;
	book.add_recurring(&account, Some(&envelope), |_| {}).await;
	book.add_period_lock(book.day(-3)).await;
	book.write(&account, book.day(0), -100, &[(-100, Some(&envelope))])
		.await;
	let after = book.ok("entity", "changes", args).await;
	for area in ["accounts", "plan", "recurring", "books", "register"] {
		assert!(n(&after, area) > 0, "{area}: {after}");
	}
}

#[tokio::test]
async fn unknown_foreign_and_removed_watchers_get_the_household_errors() {
	let book = Book::new().await;
	let args = json!({"entityId": book.eid()});
	expect_code(
		anonymous(&book.state, "entity", "changes", args.clone()).await,
		AUTH_REQUIRED,
	);
	expect_code(
		book.call(
			"entity",
			"changes",
			json!({"entityId":uuid::Uuid::new_v4()}),
		)
		.await,
		NOT_FOUND,
	);
	let other = book.sibling().await;
	expect_code(
		other.call("entity", "changes", args.clone()).await,
		FORBIDDEN,
	);
	let invite = book
		.ok(
			"member",
			"invite",
			json!({"entityId":book.eid(),"role":"viewer"}),
		)
		.await;
	other
		.ok("member", "acceptInvite", json!({"token":invite["token"]}))
		.await;
	let before = other.ok("entity", "changes", args.clone()).await;
	assert!(n(&before, "members") > 0);
	book.ok(
		"member",
		"remove",
		json!({"entityId":book.eid(),"userId":other.user.to_string()}),
	)
	.await;
	expect_code(other.call("entity", "changes", args).await, FORBIDDEN);
}

/// The areas whose counters moved between two answers.
fn moved(before: &Value, after: &Value) -> Vec<String> {
	let mut areas: Vec<String> = after
		.as_object()
		.unwrap()
		.keys()
		.filter(|area| after[area.as_str()] != before[area.as_str()])
		.cloned()
		.collect();
	areas.sort();
	areas
}

/// What each kind of write signals: the earlier stream's scopes (entity,
/// accounts, transactions, plan, ledger, proposals) as counters, and nothing
/// for a write in another budget.
#[tokio::test]
async fn each_kind_of_write_moves_only_its_own_areas() {
	let book = Book::new().await;
	let args = json!({"entityId": book.eid()});
	let mut last = book.ok("entity", "changes", args.clone()).await;
	let mut step = async |expected: &[&str]| {
		let now = book.ok("entity", "changes", args.clone()).await;
		assert_eq!(moved(&last, &now), expected, "{last} -> {now}");
		last = now;
	};
	book.ok("entity", "update", json!({"entityId": book.eid(), "name": "Renamed"})).await;
	step(&["budget"]).await;
	let account = book.add_account(|_| {}).await;
	step(&["accounts"]).await;
	let envelope = book.add_envelope("Travel").await;
	step(&["plan"]).await;
	book.write(&account, book.day(0), -100, &[(-100, Some(&envelope))]).await;
	step(&["accounts", "register"]).await;
	book.add_recurring(&account, Some(&envelope), |_| {}).await;
	step(&["recurring"]).await;
	book.add_period_lock(book.day(-3)).await;
	step(&["books"]).await;
	book.ok("member", "invite", json!({"entityId": book.eid(), "role": "viewer"})).await;
	step(&["members"]).await;
	let other = book.sibling().await;
	other.add_category("Elsewhere", 0).await;
	step(&[]).await;
}

/// The answer is the ten counters and nothing else, and nothing at all when
/// they still match.
#[tokio::test]
async fn the_answer_carries_counters_only() {
	let book = Book::new().await;
	let args = json!({"entityId": book.eid()});
	let first = book.ok("entity", "changes", args.clone()).await;
	let mut keys: Vec<&str> = first.as_object().unwrap().keys().map(String::as_str).collect();
	keys.sort_unstable();
	let mut areas = openbudget_db::changes::AREAS.to_vec();
	areas.sort_unstable();
	assert_eq!(keys, areas);
	assert!(first.as_object().unwrap().values().all(Value::is_i64));
	let since = json!({"entityId": book.eid(), "since": first});
	assert_eq!(book.ok("entity", "changes", since).await, Value::Null);
	expect_code(
		book.call("entity", "changes", json!({"entityId": book.eid(), "since": {"budget": "one"}})).await,
		VALIDATION,
	);
}

/// `sql` with `$n` placeholders as the database spells them.
fn spelled(db: &impl Connection, sql: &str) -> String {
	if db.dialect() == Dialect::Sqlite {
		let mut out = sql.to_owned();
		for n in (1..=9).rev() {
			out = out.replace(&format!("${n}"), "?");
		}
		out
	} else {
		sql.to_owned()
	}
}

async fn run(book: &Book, sql: &str, args: Vec<Sql>) {
	let sql = spelled(&book.state.db, sql);
	book.state.db.execute(Statement { sql, args }).await.unwrap();
}

async fn count(book: &Book, sql: &str, id: uuid::Uuid) -> i64 {
	let sql = spelled(&book.state.db, sql);
	let rows = book.state.db.fetch(Statement { sql, args: vec![Sql::Uuid(id)] }).await.unwrap();
	match rows[0][0] {
		Sql::Int(n) => n,
		ref other => panic!("{other:?}"),
	}
}

/// A row moved to another budget changes both budgets, whether it names its
/// budget itself or through its parent. Run on both databases.
pub(super) async fn moving_rows_between_budgets_notes_both(book: &Book) {
	let other = book.add_entity(|e| e.name = "Other".into()).await;
	let read = async |id: String| book.ok("entity", "changes", json!({"entityId": id})).await;
	let payee = book.add_payee("Moves").await;
	let here = book.add_account(|_| {}).await;
	let there = account_row(&other).insert(&book.state.db).await.unwrap();
	let valuation = NewAccountValuation {
		account_id: here.id,
		valuation_date: book.day(0),
		value_minor: 100,
		source: "manual".into(),
		note: None,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let (first, second) = (read(book.eid()).await, read(other.id.to_string()).await);
	run(book, "UPDATE payee SET entity_id = $1 WHERE id = $2", vec![Sql::Uuid(other.id.uuid()), Sql::Uuid(payee.id.uuid())]).await;
	let (first_now, second_now) = (read(book.eid()).await, read(other.id.to_string()).await);
	assert_eq!(moved(&first, &first_now), ["register"]);
	assert_eq!(moved(&second, &second_now), ["register"]);
	run(
		book,
		"UPDATE account_valuation SET account_id = $1 WHERE id = $2",
		vec![Sql::Uuid(there.id.uuid()), Sql::Uuid(valuation.id.uuid())],
	)
	.await;
	let (first_last, second_last) = (read(book.eid()).await, read(other.id.to_string()).await);
	assert_eq!(moved(&first_now, &first_last), ["accounts"]);
	assert_eq!(moved(&second_now, &second_last), ["accounts"]);
	// A change inside one budget is counted once.
	run(book, "UPDATE payee SET name = 'Renamed' WHERE id = $1", vec![Sql::Uuid(payee.id.uuid())]).await;
	assert_eq!(n(&read(other.id.to_string()).await, "register"), n(&second_last, "register") + 1);
}

/// Deleting a budget removes its notes and counters in the same
/// transaction, cascades included. Run on both databases.
pub(super) async fn a_deleted_budget_leaves_no_notes_or_counters(book: &Book) {
	let gone = book.add_entity(|e| e.name = "Gone".into()).await;
	let account = account_row(&gone).insert(&book.state.db).await.unwrap();
	NewAccountValuation {
		account_id: account.id,
		valuation_date: book.day(0),
		value_minor: 1,
		source: "manual".into(),
		note: None,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let id = gone.id.uuid();
	book.ok("entity", "changes", json!({"entityId": gone.id.to_string()})).await;
	if let Dialect::Postgres = book.state.db.dialect() {
		assert!(count(book, "SELECT count(*) FROM budget_change WHERE budget_id = $1", id).await > 0);
	} else {
		assert_eq!(count(book, "SELECT count(*) FROM budget_revision WHERE id = $1", id).await, 1);
	}
	book.ok("entity", "delete", json!({"entityId": gone.id.to_string(), "confirmName": "Gone"})).await;
	assert_eq!(count(book, "SELECT count(*) FROM budget_change WHERE budget_id = $1", id).await, 0);
	assert_eq!(count(book, "SELECT count(*) FROM budget_revision WHERE id = $1", id).await, 0);
	expect_code(book.call("entity", "changes", json!({"entityId": gone.id.to_string()})).await, NOT_FOUND);
}

#[tokio::test]
async fn moving_rows_between_budgets_notes_both_on_sqlite() {
	moving_rows_between_budgets_notes_both(&Book::new().await).await;
}

#[tokio::test]
async fn a_deleted_budget_leaves_no_notes_or_counters_on_sqlite() {
	a_deleted_budget_leaves_no_notes_or_counters(&Book::new().await).await;
}

/// Only the app's own signed-in session reads the counters. A personal
/// access token made for an AI app is refused here: those tokens are
/// accepted by `/mcp` alone, and no MCP tool offers the counters.
#[tokio::test]
async fn a_personal_access_token_cannot_read_the_counters() {
	use tower::ServiceExt;
	let book = Book::new().await;
	let (member, token) = signed_up(&book.state).await;
	openbudget_db::NewEntityMember {
		entity_id: book.entity.id,
		user_id: member,
		role: "viewer".into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let args = json!({"entityId": book.eid()});
	call_signed_in(&book.state, &token, "entity", "changes", args.clone()).await.unwrap();
	let request = axum::http::Request::post("/agentToken/create")
		.header(axum::http::header::AUTHORIZATION, format!("Bearer {token}"))
		.header(axum::http::header::CONTENT_TYPE, "application/json")
		.body(axum::body::Body::from(json!({"name": "AI app", "canPropose": true}).to_string()))
		.unwrap();
	let response = crate::api::router(book.state.clone()).oneshot(request).await.unwrap();
	assert!(response.status().is_success());
	let created: Value = serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
	let pat = created["token"].as_str().unwrap();
	assert!(pat.starts_with("obk_"));
	expect_code(call_signed_in(&book.state, pat, "entity", "changes", args).await, AUTH_REQUIRED);
	let catalog = include_str!("../../../../mcp/catalog.json");
	assert!(!catalog.contains("entity/changes") && !catalog.contains("budget_changes"));
}
