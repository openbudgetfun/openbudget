use super::*;
const OPEN: &str = "2023-12-31";
const TODAY: &str = "2026-06-15";
const BOTH: &[&str] = &["scope", "accounts", "transactions", "valuations", "fx"];
use super::worth_tests::history;
use super::worth_tests::property;

#[tokio::test]
async fn opening_daily_movements_one_query() {
	let b = Book::new().await;
	let a = b.cash("USD", 0).await;
	for (d, n) in [(OPEN, 1000), ("2024-01-05", -200), ("2024-01-07", 50)] {
		b.movement(&a, d, n).await;
	}
	let p = measured(
		history(&b, "2024-01-05", "2024-01-07", "day"),
		&["scope", "accounts", "transactions"],
	)
	.await;
	assert_eq!(
		values(&p, "date"),
		json!(["2024-01-05", "2024-01-06", "2024-01-07"])
	);
	for k in ["netWorthMinor", "assetsMinor"] {
		assert_eq!(values(&p, k), json!([800, 800, 850]))
	}
	assert_eq!(values(&p, "liabilitiesMinor"), json!([0, 0, 0]));
	assert_eq!(values(&p, "isComplete"), json!([true, true, true]));
}
#[tokio::test]
async fn zero_before_first_fact() {
	let b = Book::new().await;
	let a = b.cash("USD", 0).await;
	b.movement(&a, "2024-01-02", 500).await;
	let p = history(&b, "2024-01-01", "2024-01-03", "day").await;
	assert_eq!(values(&p, "netWorthMinor"), json!([0, 500, 500]));
	assert_eq!(values(&p, "isComplete"), json!([true, true, true]));
}
#[tokio::test]
async fn dated_valuations_including_zero() {
	let b = Book::new().await;
	let a = property(&b, "USD", 0).await;
	for (d, n) in [
		("2023-12-01", 100000),
		("2024-01-15", 100000),
		("2024-02-01", 0),
		("2024-03-01", 250000),
	] {
		b.value(&a, d, n).await;
	}
	let p = measured(
		history(&b, "2024-01-01", "2024-03-31", "month"),
		&["scope", "accounts", "valuations"],
	)
	.await;
	assert_eq!(
		values(&p, "date"),
		json!(["2024-01-31", "2024-02-29", "2024-03-31"])
	);
	assert_eq!(values(&p, "netWorthMinor"), json!([100000, 0, 250000]));
	assert_eq!(p[1]["assetsMinor"], 0);
	assert_eq!(values(&p, "isComplete"), json!([true, true, true]));
}
#[tokio::test]
async fn two_fact_sources_one_fx_query() {
	let b = Book::new().await;
	for (c, n) in [("USD", 10000), ("EUR", 5000)] {
		let a = b.cash(c, 0).await;
		b.movement(&a, OPEN, n).await;
	}
	let a = property(&b, "GBP", 0).await;
	b.value(&a, "2023-12-01", 200000).await;
	b.rates("2024-01-31", &[("EUR", "0.9"), ("GBP", "0.8")])
		.await;
	let p = measured(history(&b, "2024-01-01", "2024-01-31", "month"), BOTH).await;
	assert_eq!(single(&p)["netWorthMinor"], 265556);
	assert_eq!(single(&p)["assetsMinor"], 265556);
	assert_eq!(single(&p)["isComplete"], true);
}
#[tokio::test]
async fn seven_days_exclusive_backfill() {
	let b = Book::new().await;
	let a = b.cash("EUR", 0).await;
	b.movement(&a, OPEN, 1000).await;
	b.rates("2024-01-03", &[("EUR", "0.9")]).await;
	let p = history(&b, "2024-01-09", "2024-01-10", "day").await;
	assert_eq!(values(&p, "date"), json!(["2024-01-09", "2024-01-10"]));
	assert_eq!(values(&p, "netWorthMinor"), json!([1111, 0]));
	assert_eq!(values(&p, "isComplete"), json!([true, false]));
	assert_eq!(fx::pending(&b.state), [day("2024-01-10")]);
}
#[tokio::test]
async fn two_missing_one_backfill() {
	let b = Book::new().await;
	for c in ["EUR", "JPY"] {
		let a = b.cash(c, 0).await;
		b.movement(&a, OPEN, 1000).await;
	}
	let p = history(&b, "2024-01-05", "2024-01-05", "day").await;
	assert_eq!(single(&p)["netWorthMinor"], 0);
	assert_eq!(single(&p)["isComplete"], false);
	assert_eq!(fx::pending(&b.state), [day("2024-01-05")]);
}
#[tokio::test]
async fn edit_delete_late_import_follow_live_facts() {
	let b = Book::new().await;
	let a = b.cash("USD", 0).await;
	let opening = b.movement(&a, OPEN, 1000).await;
	let mid = b.movement(&a, "2024-01-02", 500).await;
	let read = || async {
		values(
			&history(&b, "2024-01-01", "2024-01-03", "day").await,
			"netWorthMinor",
		)
	};
	assert_eq!(read().await, json!([1000, 1500, 1500]));
	b.write("transaction","update",json!({"transactionId":opening.id,"input":{"accountId":a.id,"date":OPEN,"amountMinor":1200,"description":"Edited","lines":[]}})).await;
	assert_eq!(read().await, json!([1200, 1700, 1700]));
	b.write("transaction", "delete", json!({"transactionId":mid.id}))
		.await;
	assert_eq!(read().await, json!([1200, 1200, 1200]));
	let result=b.write("transaction","importRows",json!({"accountId":a.id,"rows":[{"date":"2024-01-03","description":"Imported","externalId":"import:1","amountMinor":300}]})).await;
	assert_eq!(result["insertedCount"], 1);
	assert_eq!(read().await, json!([1200, 1200, 1500]));
}
#[tokio::test]
async fn current_and_one_point_agree() {
	let b = Book::new().await;
	let a = b.cash("USD", 0).await;
	b.movement(&a, "2026-01-01", 1000).await;
	b.movement(&a, "2026-02-01", -300).await;
	let eur = b.cash("EUR", 0).await;
	b.movement(&eur, "2026-03-01", 500).await;
	let house = property(&b, "GBP", 0).await;
	b.value(&house, "2026-04-01", 200000).await;
	b.rates(TODAY, &[("EUR", "0.9"), ("GBP", "0.8")]).await;
	let v = b.current().await;
	let p = history(&b, TODAY, TODAY, "day").await;
	assert_eq!(p.as_array().unwrap().len(), 1);
	for k in [
		"assetsMinor",
		"liabilitiesMinor",
		"netWorthMinor",
		"isComplete",
	] {
		assert_eq!(v[k], single(&p)[k])
	}
	assert_eq!(v["netWorthMinor"], 251256);
}
#[tokio::test]
async fn sqlite_writer_commits_after_the_reader() {
	// Kit starts SQLite transactions with BEGIN IMMEDIATE. The competing
	// write starts between the two reads and commits once the reader exits.
	let dir = tempfile::tempdir().unwrap();
	let url = format!("sqlite://{}", dir.path().join("history.db").display());
	let db = connect_and_migrate(&url, 2).await.unwrap();
	let user = user(&db).await;
	let e = entity(&db, user, 0).await;
	let b = Book {
		state: BackendState::new(
			db,
			"https://app.openbudget.test",
			b"synthetic-signing-key",
			None,
		)
		.unwrap(),
		user,
		e,
	};
	let a = b.cash("USD", 0).await;
	b.movement(&a, OPEN, 100).await;
	let house = property(&b, "USD", 0).await;
	b.value(&house, "2023-12-01", 100000).await;
	let read = || history(&b, "2024-01-05", "2024-01-06", "day");
	let signal = std::sync::Arc::new(tokio::sync::Notify::new());
	let write = async {
		signal.notified().await;
		b.value(&house, "2024-01-05", 999999).await;
		AccountValuation::query()
			.filter(|v| {
				v.account_id.eq(house.id) & v.valuation_date.eq(midnight(day("2024-01-05")))
			})
			.one(b.db())
			.await
			.unwrap()
	};
	let (first, committed) = tokio::join!(WRITER.scope((signal.clone(), None), read()), write);
	assert_eq!(committed.value_minor, 999999);
	assert_eq!(values(&first, "netWorthMinor"), json!([100100, 100100]));
	assert_eq!(
		values(&read().await, "netWorthMinor"),
		json!([1000099, 1000099])
	);
}

async fn explain(b: &Book, mut stmt: Statement, expected: &str) {
	stmt.sql = format!("EXPLAIN QUERY PLAN {}", stmt.sql);
	let rows = b.db().fetch(stmt).await.unwrap();
	let text = format!("{rows:?}").to_lowercase();
	assert!(text.contains(expected), "{text}");
}
#[tokio::test]
async fn four_hundred_months_constant_queries_indexed() {
	let b = Book::new().await;
	let start = "2020-01-01";
	let end = "2053-04-30";
	let mut accounts = vec![];
	let mut houses = vec![];
	for i in 0..10 {
		let c = ["USD", "EUR", "GBP"][i % 3];
		let a = b.cash(c, 0).await;
		b.movement(&a, "2019-12-31", 1000 + i as i64).await;
		accounts.push(a.id);
		let house = property(&b, c, 0).await;
		b.value(&house, "2019-12-01", 2000 + i as i64).await;
		houses.push(house.id);
	}
	let dates =
		worth::periods(&json!({"fromDate":start,"toDate":end,"granularity":"month"})).unwrap();
	let tx = b.db().begin().await.unwrap();
	for d in dates {
		for (c, r) in [("USD", "1"), ("EUR", "0.9"), ("GBP", "0.8")] {
			NewFxRate {
				currency_code: c.into(),
				rate_date: midnight(d),
				rate: r.into(),
				provider: "currencyapi".into(),
				fetched_at: midnight(d) + Duration::hours(2),
			}
			.insert(&tx)
			.await
			.unwrap();
		}
	}
	tx.commit().await.unwrap();
	let p = measured(history(&b, start, end, "month"), BOTH).await;
	assert_eq!(p.as_array().unwrap().len(), 400);
	assert_eq!(p[0]["date"], "2020-01-31");
	assert_eq!(p[399]["date"], end);
	assert!(
		p.as_array()
			.unwrap()
			.iter()
			.all(|x| x["isComplete"] == true)
	);
	measured(history(&b, start, "2020-03-31", "month"), BOTH).await;
	for (ids, val, expected) in [
		(accounts, false, "account_id=? and date<?"),
		(houses, true, "account_id=? and valuation_date<?"),
	] {
		explain(
			&b,
			worth::facts_sql(Dialect::Sqlite, ids, day(start), day(end), val),
			expected,
		)
		.await;
	}
	for query in [
		"currency_code IN ('EUR','USD','GBP') AND rate_date > '2019-12-25' AND rate_date <= '2053-04-30'",
		"currency_code = 'EUR' AND rate_date > '2053-04-23' AND rate_date <= '2053-04-30' ORDER BY rate_date DESC LIMIT 1",
	] {
		explain(
			&b,
			Statement {
				sql: format!(
					"SELECT currency_code, rate_date, rate, fetched_at FROM fx_rate WHERE {query}"
				),
				args: vec![],
			},
			"currency_code=? and rate_date>? and rate_date<?",
		)
		.await;
	}
}
#[tokio::test]
async fn invalid_range_and_no_login() {
	anonymous("report", "netWorthHistory").await;
	let b = Book::new().await;
	assert_eq!(
		b.rpc(
			"netWorthHistory",
			json!({"fromDate":"2024-01-02","toDate":"2024-01-01","granularity":"day"})
		)
		.await
		.unwrap_err()
		.code,
		"ValidationException"
	);
}
