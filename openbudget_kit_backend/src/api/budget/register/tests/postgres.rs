//! Real races on the disposable PostgreSQL that `recovery/rehearse.py`
//! starts. Each test uses its own budget, starts writers on a multi-thread
//! runtime and waits until PostgreSQL reports them blocked before letting
//! them go, so a passing test shows the lock, the unique index or the
//! in-place balance update doing the work. Run serially.
use super::*;
use super::super::writer::simple_line;
use std::sync::Arc;

async fn database() -> Db {
	// Sole database transport is the private Unix socket created by the harness.
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	let token = folder.strip_prefix("/tmp/native-history-").unwrap();
	assert!(
		!token.is_empty()
			&& token
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_')
	);
	let directory = std::path::Path::new(&folder);
	assert_eq!(directory.canonicalize().unwrap(), directory);
	let name = std::env::var("HISTORY_DB").unwrap();
	let suffix = name.strip_prefix("synthetic_history_").unwrap();
	assert!(suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()));
	let socket = folder.replace('/', "%2F");
	let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
	// Twenty blocked writers each hold a connection, plus the gate and the
	// observer.
	openbudget_db::connect_and_migrate(&url, 24).await.unwrap()
}

async fn fixture() -> Arc<Fixture> {
	Arc::new(Fixture::in_db(database().await).await)
}

fn start(f: &Arc<Fixture>, ep: &'static str, m: &'static str, v: Value) -> tokio::task::JoinHandle<Result<Value>> {
	let f = f.clone();
	tokio::spawn(async move { f.call_as(f.user, ep, m, v).await })
}

/// Waits, without sleeping as proof, until PostgreSQL reports `count`
/// sessions blocked on a lock while running a statement that contains
/// `statement`.
async fn waiting(f: &Fixture, count: i64, statement: &str) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND position($1 in query) > 0";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = f
				.db()
				.fetch(Statement {
					sql: query.into(),
					args: vec![openbudget_db::Value::Text(statement.into())],
				})
				.await
				.unwrap();
			if matches!(&rows[0][0], openbudget_db::Value::Int(n) if *n == count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the writers never blocked");
}

/// Holds the budget's row lock, the one every register write takes first.
async fn gate(f: &Fixture) -> Tx {
	let tx = f.db().begin().await.unwrap();
	tx.execute(Statement {
		sql: "SELECT id FROM entity WHERE id=$1 FOR UPDATE".into(),
		args: vec![openbudget_db::Value::Uuid(f.k.uuid())],
	})
	.await
	.unwrap();
	tx
}

/// Starts every call behind the budget lock, waits until all of them are
/// blocked on it, then releases them together.
async fn race(f: &Arc<Fixture>, calls: Vec<(&'static str, &'static str, Value)>) -> Vec<Result<Value>> {
	let held = gate(f).await;
	let n = calls.len() as i64;
	let handles = calls
		.into_iter()
		.map(|(ep, m, v)| start(f, ep, m, v))
		.collect::<Vec<_>>();
	waiting(f, n, "FROM entity WHERE id=$1 FOR UPDATE").await;
	held.commit().await.unwrap();
	let mut out = vec![];
	for h in handles {
		out.push(h.await.unwrap());
	}
	out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn twenty_parallel_creates_on_one_account_leave_the_exact_balance() {
	let f = fixture().await;
	let a = f.a;
	let calls = (0..20)
		.map(|i| {
			(
				T,
				"create",
				json!({"input":with(entry(a, 137), json!({"description":format!("Row {i}")}))}),
			)
		})
		.collect();
	for r in race(&f, calls).await {
		r.unwrap();
	}
	assert_eq!(f.rows(a).await.len(), 20);
	f.balance(a, 2740).await;
	f.check().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_balance_change_never_overwrites_a_concurrent_account_edit() {
	let f = fixture().await;
	let a = f.a;
	// Another account writer holds the row: it renames the account and
	// moves its balance, as a valuation or bank refresh would.
	let other = f.db().begin().await.unwrap();
	other
		.execute(Statement {
			sql: "UPDATE account SET name='Renamed', balance_minor=balance_minor+5 WHERE id=$1".into(),
			args: vec![openbudget_db::Value::Uuid(a.uuid())],
		})
		.await
		.unwrap();
	let writer = start(&f, T, "create", json!({"input":entry(a, 137)}));
	waiting(&f, 1, "UPDATE account SET balance_minor=balance_minor+").await;
	other.commit().await.unwrap();
	writer.await.unwrap().unwrap();
	let after = f.acc(a).await;
	assert_eq!(after.name, "Renamed");
	assert_eq!(after.balance_minor, 142);
	// Take back the outside +5, which has no row, so later tests sharing
	// this database find every cached balance true.
	f.db()
		.execute(Statement {
			sql: "UPDATE account SET balance_minor=balance_minor-5 WHERE id=$1".into(),
			args: vec![openbudget_db::Value::Uuid(a.uuid())],
		})
		.await
		.unwrap();
	f.check().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_identical_imports_keep_one_copy_and_one_balance() {
	let f = fixture().await;
	let a = f.a;
	let rows = (0..5)
		.map(|i| {
			with(
				row(10 + i),
				json!({"externalId":format!("row-{i}"),"description":format!("Row {i}")}),
			)
		})
		.collect::<Vec<_>>();
	let v = import(a, json!(rows));
	let results = race(&f, vec![(T, "importRows", v.clone()), (T, "importRows", v)])
		.await
		.into_iter()
		.map(Result::unwrap)
		.collect::<Vec<_>>();
	for key in ["insertedCount", "skippedDuplicateCount"] {
		assert_eq!(results.iter().map(|r| r[key].as_i64().unwrap()).sum::<i64>(), 5);
	}
	assert!(results.iter().all(|r| r["errors"] == json!([])));
	assert_eq!(f.rows(a).await.len(), 5);
	f.balance(a, 60).await;
	f.check().await;
}

fn synced(f: &Fixture, a: Bank, n: i64, external: &str) -> NewTransaction {
	NewTransaction {
		entity_id: f.k,
		account_id: a,
		date: dt(DATE),
		amount_minor: n,
		base_amount_minor: n,
		fx_rate: "1".into(),
		fx_rate_date: dt(DATE),
		fx_rate_source: "identity".into(),
		kind: "standard".into(),
		status: "uncleared".into(),
		flag: None,
		payee_id: None,
		description: "Bank sync".into(),
		memo: None,
		external_id: Some(external.into()),
		recurring_transaction_id: None,
		revision: 0,
	}
}

/// Stores a synced row with its line and balance change in one transaction,
/// as a bank sync does, without the register's budget lock.
async fn sync(tx: &Tx, row: NewTransaction) -> std::result::Result<(), openbudget_db::DbError> {
	let (a, n) = (row.account_id, row.amount_minor);
	let t = row.insert(tx).await?;
	simple_line(&t, None).insert(tx).await?;
	tx.execute(Statement {
		sql: "UPDATE account SET balance_minor=balance_minor+$1 WHERE id=$2".into(),
		args: vec![openbudget_db::Value::Int(n), openbudget_db::Value::Uuid(a.uuid())],
	})
	.await?;
	Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_writers_outside_the_register_store_one_identifier_once() {
	let f = fixture().await;
	let a = f.a;
	// Two bank syncs store the same identifier at once. Neither takes the
	// register's budget lock: the unique index alone keeps one copy.
	let first = f.db().begin().await.unwrap();
	sync(&first, synced(&f, a, -100, "bank-1")).await.unwrap();
	let second = {
		let f = f.clone();
		tokio::spawn(async move {
			let tx = f.db().begin().await.unwrap();
			let stored = sync(&tx, synced(&f, a, -100, "bank-1")).await;
			if stored.is_ok() {
				tx.commit().await.unwrap();
			}
			stored
		})
	};
	waiting(&f, 1, "INSERT INTO \"transaction\"").await;
	first.commit().await.unwrap();
	assert!(second.await.unwrap().is_err());
	// A later import of the same file row counts it as a duplicate.
	let v = import(
		a,
		json!([with(row(-100), json!({"externalId":"bank-1"})), with(row(-300), json!({"externalId":"bank-2"}))]),
	);
	assert_eq!(
		f.import_counts(v).await,
		json!({"insertedCount":1,"skippedDuplicateCount":1,"errors":[]})
	);
	assert_eq!(f.rows(a).await.len(), 2);
	f.balance(a, -400).await;
	f.check().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_statement_review_answers_as_the_one_row_lookups_do() {
	let db = database().await;
	for _ in 0..2 {
		// A second budget beside the first changes nothing for either.
		let f = Fixture::in_db(db.clone()).await;
		super::review::duplicates_match(&f).await;
		let f = Fixture::in_db(db.clone()).await;
		super::review::categories_match(&f).await;
	}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn an_update_racing_a_delete_of_a_transfer_never_leaves_an_orphan_leg() {
	let f = fixture().await;
	let (a, b) = (f.a, f.b);
	let p = f.pair(movement(a, b, 1000)).await;
	let results = race(
		&f,
		vec![
			(T, "updateTransfer", change(&p, movement(a, b, 1100))),
			(T, "delete", txid(tid(&p[1]))),
		],
	)
	.await;
	// The delete always lands; the update either ran first or finds its
	// transfer gone.
	let mut results = results.into_iter();
	let update = results.next().unwrap();
	results.next().unwrap().unwrap();
	if let Err(err) = update {
		assert_eq!(err.code, GONE, "{err:?}");
	}
	assert!(Transaction::query()
		.filter(|t| t.entity_id.eq(f.k))
		.all(f.db())
		.await
		.unwrap()
		.is_empty());
	assert!(link(f.db(), tid(&p[0])).await.unwrap().is_none());
	f.balance(a, 0).await;
	f.balance(b, 0).await;
	f.check().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn opposite_payee_merges_leave_one_payee_and_its_references() {
	let f = fixture().await;
	let a = f.a;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	let t = f
		.add(with(paid(a, &p, -1000), json!({"lines":[coded(-1000,f.env)]})))
		.await;
	let results = race(&f, vec![(P, "merge", merge(&p, &q)), (P, "merge", merge(&q, &p))]).await;
	// Whichever merge takes the budget first wins. Only the first payee has a
	// transaction to move, so the winner reports one row or none.
	let moved = if results[0].is_ok() { 1 } else { 0 };
	let (won, lost): (Vec<_>, Vec<_>) = results.into_iter().partition(Result::is_ok);
	assert_eq!(won.len(), 1);
	assert_eq!(won[0].as_ref().unwrap(), &json!(moved));
	assert!([GONE, BAD].contains(&lost[0].as_ref().unwrap_err().code));
	let rows = f.payees().await;
	assert_eq!(rows.as_array().unwrap().len(), 1);
	assert_eq!(rows[0]["id"], if moved == 1 { q.clone() } else { p.clone() });
	assert_eq!(f.get(tid(&t)).await["transaction"]["payeeId"], rows[0]["id"]);
	f.check().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_reconciles_write_one_adjustment() {
	let f = fixture().await;
	let a = f.a;
	f.posted(a, -1000).await;
	let results = race(
		&f,
		vec![(T, "reconcile", rec(a, -500, true)), (T, "reconcile", rec(a, -500, true))],
	)
	.await
	.into_iter()
	.map(Result::unwrap)
	.collect::<Vec<_>>();
	assert_eq!(
		results.iter().filter(|r| !r["adjustmentTransactionId"].is_null()).count(),
		1
	);
	assert_eq!(
		f.rows(a).await.iter().filter(|t| t.kind == "balanceAdjustment").count(),
		1
	);
	f.balance(a, -500).await;
	assert_eq!(f.acc(a).await.reconciled_through_date, Some(dt(DATE)));
	f.check().await;
}
