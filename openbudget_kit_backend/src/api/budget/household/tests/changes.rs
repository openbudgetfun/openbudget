#[cfg(feature = "history-rehearsal")]
mod postgres;

use openbudget_db::Connection;
use openbudget_db::Statement;

use super::*;

#[tokio::test]
async fn a_change_reaches_only_its_budget_and_only_after_commit() {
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
