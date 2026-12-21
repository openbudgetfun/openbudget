//! The earlier server's `budget_query_plan_test` on PostgreSQL: ten years of
//! history folded exactly in a fixed number of statements, the aggregates
//! backed by the `(entity_id, date)` index, and a read paused after its
//! first aggregate still answering from one snapshot. Also the plan-write
//! race the SQLite suite can only run in turn.

use openbudget_db::Dialect;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;

use super::*;

/// One header and one line, no writer, as the old `seedTransactionRows`.
async fn seed(tx: &Tx, account: &Account, on: Timestamp, amount: i64, envelope: Option<&Envelope>) {
	let header = NewTransaction {
		entity_id: account.entity_id,
		account_id: account.id,
		date: on,
		amount_minor: amount,
		base_amount_minor: amount,
		fx_rate: "1".into(),
		fx_rate_date: on,
		fx_rate_source: "identity".into(),
		kind: "standard".into(),
		status: "uncleared".into(),
		flag: None,
		payee_id: None,
		description: "Seeded".into(),
		memo: None,
		external_id: None,
		recurring_transaction_id: None,
		revision: 0,
	}
	.insert(tx)
	.await
	.unwrap();
	NewTransactionLine {
		transaction_id: header.id,
		amount_minor: amount,
		base_amount_minor: amount,
		envelope_id: envelope.map(|e| e.id),
		ledger_account_id: None,
		tax_category_code: None,
		business_use_percent: None,
		sales_tax_minor: None,
		memo: None,
		sort_order: 0,
	}
	.insert(tx)
	.await
	.unwrap();
}

/// The old `seedTenYears`: from 2017 to 2026, each month 3 000.00 in
/// unassigned, 1 200.00 out of the first envelope and 200.00 out of the
/// second, with 1 000.00 and 500.00 planned; plus twenty off-budget rows a
/// month that must not reach the plan.
async fn ten_years(book: &Book) -> (Account, Vec<Envelope>) {
	let account = book.add_account(|a| a.name = "Current".into()).await;
	let off_budget = book
		.add_account(|a| {
			a.name = "Off budget".into();
			a.on_budget = false;
		})
		.await;
	let mut envelopes = Vec::new();
	for index in 0..2 {
		let category = book.add_category(&format!("Category {index}"), index).await;
		envelopes.push(book.add_envelope_to(&category, &format!("Envelope {index}"), 0, false).await);
	}
	let tx = book.state.db.begin().await.unwrap();
	let (mut on_total, mut off_total) = (0_i64, 0_i64);
	for year in 2017..=2026 {
		for month in 1..=12 {
			let on = date(year, month, 5);
			seed(&tx, &account, on, 300_000, None).await;
			seed(&tx, &account, on, -120_000, Some(&envelopes[0])).await;
			seed(&tx, &account, on, -20_000, Some(&envelopes[1])).await;
			on_total += 160_000;
			for _ in 0..20 {
				seed(&tx, &off_budget, date(year, month, 6), 1_000, None).await;
				off_total += 1_000;
			}
			let key = year * 100 + i32::try_from(month).unwrap();
			for (envelope, amount) in [(&envelopes[0], 100_000), (&envelopes[1], 50_000)] {
				NewMonthlyAllocation {
					entity_id: book.entity.id,
					envelope_id: envelope.id,
					month: key,
					allocated_minor: amount,
				}
				.insert(&tx)
				.await
				.unwrap();
			}
		}
	}
	// The cached balances follow the rows, so the nightly check run by a
	// later test finds nothing to repair here.
	for (id, total) in [(account.id, on_total), (off_budget.id, off_total)] {
		Account::update().filter(|a| a.id.eq(id)).set(|a| a.balance_minor, total).run(&tx).await.unwrap();
	}
	tx.commit().await.unwrap();
	(account, envelopes)
}

/// The statements the month read ran for `entity`, from the test-only
/// recorder (the earlier server's `debugStatementLabels`).
fn month_reads(entity: Id<Entity>) -> Vec<&'static str> {
	let mut reads = super::super::super::plan::MONTH_READS.lock().unwrap();
	let mine = reads.iter().filter(|(of, _)| *of == entity).map(|(_, label)| *label).collect();
	reads.retain(|(of, _)| *of != entity);
	mine
}

/// Ten years of history fold to the old figures, in seven statements inside
/// the snapshot, as the earlier server counted: the entity, then the shared
/// plan's three fact reads, then the catalogue. The owner's role needs no
/// membership read.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn given_ten_years_of_history_when_read_then_the_fold_is_exact_and_stays_bounded_to_seven_statements() {
	let (book, token) = book().await;
	let (_, envelopes) = ten_years(&book).await;
	month_reads(book.entity.id);
	let started = std::time::Instant::now();
	let view = call_signed_in(&book.state, &token, "budget", "getMonth", json!({"entityId": book.eid(), "month": 202612})).await.unwrap();
	let elapsed = started.elapsed();
	let summary = &view["summary"];
	assert_eq!(n(summary, "incomeMinor"), 300_000);
	assert_eq!(n(summary, "uncategorizedMinor"), 0);
	assert_eq!(n(summary, "fxDifferenceMinor"), 0);
	assert_eq!(n(summary, "allocatedMinor"), 150_000);
	assert_eq!(n(summary, "activityMinor"), -140_000);
	assert_eq!(n(summary, "overspentLastMonthMinor"), 20_000);
	assert_eq!(n(summary, "assignedInFutureMinor"), 0);
	assert_eq!(n(summary, "readyToAssignMinor"), 15_620_000);
	assert_eq!(n(summary, "availableMinor"), 3_580_000);
	let rows = view["envelopes"].as_array().unwrap();
	let available = |envelope: &Envelope| {
		let row = rows.iter().find(|r| r["envelope"]["id"] == json!(envelope.id.to_string())).unwrap();
		n(row, "availableMinor")
	};
	assert_eq!(available(&envelopes[0]), -20_000);
	assert_eq!(available(&envelopes[1]), 3_600_000);
	assert_eq!(
		month_reads(book.entity.id),
		["entity", "envelopeActivity", "uncategorisedFlows", "allocations", "categories", "envelopes", "goals"]
	);
	// Printed so the rehearsal log records the measurement, not a claim.
	println!("10-year plan read: {} us, 7 statements", elapsed.as_micros());
}

/// Runs `EXPLAIN (ANALYZE, FORMAT JSON)` of `statement` in its own
/// transaction, with sequential scans off when `force_index`.
async fn explain(book: &Book, statement: Statement, force_index: bool) -> Value {
	let tx = book.state.db.begin().await.unwrap();
	if force_index {
		tx.execute(Statement { sql: "SET LOCAL enable_seqscan = off".into(), args: vec![] }).await.unwrap();
	}
	let rows = tx
		.fetch(Statement {
			sql: format!("EXPLAIN (ANALYZE, FORMAT JSON) {}", statement.sql),
			args: statement.args,
		})
		.await
		.unwrap();
	tx.rollback().await.unwrap();
	match &rows[0][0] {
		Sql::Json(plan) => plan.clone(),
		Sql::Text(plan) => serde_json::from_str(plan).unwrap(),
		other => panic!("plan {other:?}"),
	}
}

/// How `plan` reads the statement's own `transaction` rows (alias `tx`):
/// each scan's node type and the index condition that bounds it.
fn transaction_scans(plan: &Value) -> Vec<(String, String)> {
	fn walk(node: &Value, out: &mut Vec<(String, String)>) {
		if node["Relation Name"] == "transaction" && node["Alias"] == "tx" {
			let kind = node["Node Type"].as_str().unwrap_or_default().to_owned();
			// A bitmap heap scan carries its condition on its index child.
			let cond = node["Index Cond"]
				.as_str()
				.or_else(|| node["Plans"].as_array()?.iter().find_map(|child| child["Index Cond"].as_str()))
				.unwrap_or_default()
				.to_owned();
			out.push((kind, cond));
		}
		for child in node["Plans"].as_array().into_iter().flatten() {
			walk(child, out);
		}
	}
	let mut out = vec![];
	walk(&plan[0]["Plan"], &mut out);
	out
}

/// The two aggregate shapes the month and the summaries run read the
/// book's `transaction` rows through an index bounded by both the entity
/// and the cutoff date, never a scan of the table; the allocation read is
/// a plain query. Each plan is printed for the rehearsal log.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn given_the_aggregate_shapes_when_explained_then_each_is_index_backed_and_the_plan_is_printed() {
	let (book, _) = book().await;
	ten_years(&book).await;
	let cutoff = super::super::super::plan::first_day_of_next_month(202612).unwrap();
	let ids = [book.entity.id];
	let activity = || super::super::super::facts::activity_statement(Dialect::Postgres, &ids, cutoff);
	let flows = || super::super::super::facts::flows_statement(Dialect::Postgres, &ids, cutoff);
	println!("activity plan: {}", explain(&book, activity(), false).await);
	println!("flow plan: {}", explain(&book, flows(), false).await);
	for (shape, plan) in [("activity", explain(&book, activity(), true).await), ("flows", explain(&book, flows(), true).await)] {
		let scans = transaction_scans(&plan);
		assert!(!scans.is_empty(), "{shape}: no transaction scan in {plan}");
		for (kind, cond) in &scans {
			assert!(
				["Index Scan", "Index Only Scan", "Bitmap Heap Scan"].contains(&kind.as_str()),
				"{shape}: {kind} in {plan}"
			);
			assert!(cond.contains("entity_id ="), "{shape}: {cond}");
			assert!(cond.contains("date <"), "{shape}: {cond}");
		}
	}
}

/// The old test wrote a future allocation from another session right after
/// the read's first aggregate. Here the read is stopped at its second
/// statement by a lock on `transfer`, which only that statement reads;
/// the allocation commits; the read resumes. Its snapshot was taken at the
/// first statement, so the allocation is not in it, and the next read
/// sees it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn given_a_competing_write_after_the_first_aggregate_when_read_then_the_view_still_comes_from_one_snapshot() {
	let (book, token) = book().await;
	let account = book.add_account(|_| {}).await;
	let first = book.add_envelope("Rent").await;
	book.write(&account, date(2026, 10, 1), 5_000, &[]).await;
	book.add_allocation(&first, 202610, 1_000).await;
	let gate = Gate::open(&book, "LOCK TABLE transfer IN ACCESS EXCLUSIVE MODE", vec![]).await;
	let read = routed(&book, &token, "budget", "getMonth", json!({"entityId": book.eid(), "month": 202610}));
	behind(&book, &gate, "LEFT JOIN transfer tf", 1).await;
	book.add_allocation(&first, 202612, 900).await;
	gate.commit().await;
	let before = read.await.unwrap().unwrap();
	assert_eq!(n(&before["summary"], "assignedInFutureMinor"), 0);
	assert_eq!(n(&before["summary"], "readyToAssignMinor"), 4_000);
	let after = call_signed_in(&book.state, &token, "budget", "getMonth", json!({"entityId": book.eid(), "month": 202610})).await.unwrap();
	assert_eq!(n(&after["summary"], "assignedInFutureMinor"), 900);
	assert_eq!(n(&after["summary"], "readyToAssignMinor"), 3_100);
}

/// Two moves between the same envelopes, both queued behind the book: each
/// re-reads the allocations under the lock, so neither update is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn racing_moves_between_two_envelopes_lose_no_update() {
	let (book, _) = book().await;
	let first = book.add_envelope("Rent").await;
	let second = book.add_envelope("Food").await;
	book.add_allocation(&first, 202610, 1_000).await;
	book.add_allocation(&second, 202610, 1_000).await;
	let movement = |from: &Envelope, to: &Envelope, amount: i64| {
		json!({"entityId": book.eid(), "month": 202610, "fromEnvelopeId": from.id.to_string(),
			"toEnvelopeId": to.id.to_string(), "amountMinor": amount})
	};
	let gate = hold(&book).await;
	let left = household(&book, "budget", "moveMoney", movement(&first, &second, 10));
	let right = household(&book, "budget", "moveMoney", movement(&second, &first, 30));
	let (left, right) = release(&book, gate, left, right).await;
	left.expect("first move");
	right.expect("second move");
	let stored = MonthlyAllocation::query()
		.filter(|m| m.entity_id.eq(book.entity.id) & m.month.eq(202610))
		.all(&book.state.db)
		.await
		.unwrap();
	let of = |envelope: &Envelope| stored.iter().find(|m| m.envelope_id == envelope.id).unwrap().allocated_minor;
	assert_eq!((stored.len(), of(&first), of(&second)), (2, 1_020, 980));
}
