use super::*;
#[tokio::test]
async fn pages_equal_dates_stably_by_date_desc_id_desc() {
	let f = Fixture::new().await;
	let a = f.a;
	for _ in 0..7 {
		f.add(entry(a, 100)).await;
	}
	let mut expected = f
		.rows(a)
		.await
		.into_iter()
		.map(|t| t.id)
		.collect::<Vec<_>>();
	expected.sort_by(|x, y| y.cmp(x));
	for size in [2, 3] {
		let mut ids = vec![];
		let mut cursor = Value::Null;
		let mut pages = 0;
		loop {
			let page = f.page(json!({"limit":size,"cursor":cursor})).await;
			pages += 1;
			let items = page["items"].as_array().unwrap();
			assert!(items.len() <= size);
			ids.extend(items.iter().map(tid));
			assert!(pages < 10);
			cursor = page["nextCursor"].clone();
			if cursor.is_null() {
				break;
			}
		}
		assert_eq!(pages, 7usize.div_ceil(size));
		assert_eq!(ids, expected)
	}
	f.check().await;
}
#[tokio::test]
async fn returns_one_row_for_a_split_transaction_with_many_lines() {
	let f = Fixture::new().await;
	let a = f.a;
	let env = f.env;
	let t=f.add(with(entry(a,-600),json!({"lines":[{"amountMinor":-100,"memo":"A"},{"amountMinor":-200,"memo":"B"},coded(-300,env)]}))).await;
	let page = f.page(json!({"accountId":a})).await;
	assert_eq!(page["items"], json!([t]));
	assert!(page["nextCursor"].is_null());
	f.check().await;
}
#[tokio::test]
async fn applies_account_envelope_payee_status_and_inclusive_dates() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let env = f.env;
	let p = f.payee("Shop").await;
	let other = envelope(f.db(), k).await;
	let nine = "2026-03-09";
	let x = tid(&f
		.add(with(
			paid(a, &p, -1000),
			json!({"date":nine,"status":"cleared","lines":[coded(-1000,env)]}),
		))
		.await);
	let y = tid(&f
		.add(with(entry(a, -1000), json!({"lines":[coded(-1000,other)]})))
		.await);
	let z = tid(&f
		.add(with(entry(b, -1000), json!({"lines":[coded(-1000,env)]})))
		.await);
	for (filter, mut want) in [
		(json!({"accountId":a}), vec![x, y]),
		(json!({"envelopeId":env}), vec![x, z]),
		(json!({"payeeId":p}), vec![x]),
		(json!({"status":"cleared"}), vec![x]),
		(json!({"fromDate":DATE,"toDate":DATE}), vec![y, z]),
		(json!({"fromDate":nine,"toDate":nine}), vec![x]),
		(
			json!({"accountId":a,"fromDate":nine,"toDate":DATE}),
			vec![x, y],
		),
	] {
		let mut got = f.page(filter).await["items"]
			.as_array()
			.unwrap()
			.iter()
			.map(tid)
			.collect::<Vec<_>>();
		got.sort();
		want.sort();
		assert_eq!(got, want)
	}
	f.check().await;
}
#[tokio::test]
async fn searches_description_memo_and_payee_name_case_insensitively() {
	let f = Fixture::new().await;
	let a = f.a;
	for data in [
		json!({"description":"COFFEE beans"}),
		json!({"description":"Tea","memo":"coffee with milk"}),
		json!({"description":"Water","payeeName":"Coffee Shop"}),
	] {
		f.add(with(entry(a, -1), data)).await;
	}
	for (search, n) in [("coffee", 3), ("COFFEE", 3), ("tea", 1)] {
		assert_eq!(
			f.page(json!({"search":search})).await["items"]
				.as_array()
				.unwrap()
				.len(),
			n
		)
	}
	f.check().await;
}
#[tokio::test]
async fn escapes_like_metacharacters_so_they_match_literally() {
	let f = Fixture::new().await;
	let a = f.a;
	for desc in [
		"100% cocoa",
		"100x cocoa",
		"a_b",
		"axb",
		"back\\slash",
		"backslash",
	] {
		f.add(with(entry(a, -1), json!({"description":desc}))).await;
	}
	for (s, want) in [
		("%", "100% cocoa"),
		("100%", "100% cocoa"),
		("_", "a_b"),
		("a_b", "a_b"),
		("\\", "back\\slash"),
	] {
		let page = f.page(json!({"search":s})).await;
		assert_eq!(page["items"].as_array().unwrap().len(), 1);
		assert_eq!(page["items"][0]["transaction"]["description"], want)
	}
	assert_eq!(
		f.page(json!({"search":"back"})).await["items"]
			.as_array()
			.unwrap()
			.len(),
		2
	);
	f.check().await;
}
#[tokio::test]
async fn uncategorizedonly_keeps_on_budget_outflows_and_skips_internal_transfers() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let env = f.env;
	let off = bank(f.db(), k, "GBP", false).await;
	let x = tid(&f.add(entry(a, -500)).await);
	f.add(entry(a, 500)).await;
	f.add(with(entry(a, -500), json!({"lines":[coded(-500,env)]})))
		.await;
	f.add(entry(off, -500)).await;
	f.pair(movement(a, b, 400)).await;
	let y = tid(&f.pair(movement(a, off, 300)).await[0]);
	let page = f.page(json!({"uncategorizedOnly":true})).await;
	let items = page["items"].as_array().unwrap();
	assert_eq!(items.len(), 2);
	assert_eq!(
		items.iter().map(tid).collect::<HashSet<_>>(),
		HashSet::from([x, y])
	);
	f.check().await;
}
#[tokio::test]
async fn validates_references_limits_dates_and_cursors() {
	let f = Fixture::new().await;
	let k = f.k;
	// A row on DATE, so the valid cursor below has something it must skip.
	f.add(entry(f.a, -1000)).await;
	use base64::Engine;
	let enc = |text: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text);
	let other = entity(f.db(), owner(f.db()).await, "GBP").await;
	let foreign = bank(f.db(), other, "GBP", true).await;
	let foreign_env = envelope(f.db(), other).await;
	let p = NewPayee {
		entity_id: other,
		name: "Test".into(),
	}
	.insert(f.db())
	.await
	.unwrap();
	for filters in [
		json!({"accountId":foreign}),
		json!({"envelopeId":foreign_env}),
		json!({"payeeId":p.id}),
	] {
		f.err(T, "list", with(json!({"entityId":k}), filters), GONE)
			.await
	}
	f.err(T, "list", json!({"entityId":other}), DENIED).await;
	for filters in [
		json!({"limit":0}),
		json!({"limit":201}),
		json!({"limit":"20"}),
		json!({"limit":2.5}),
		json!({"fromDate":"2026-03-10T00:00:00"}),
		json!({"toDate":"2026-03-10T01:00:00Z"}),
	] {
		f.bad("list", with(json!({"entityId":k}), filters)).await
	}
	for c in [
		String::new(),
		"not-base64!!".into(),
		enc("not-a-cursor"),
		enc(&format!("2026-02-30|{k}")),
		enc("2026-03-10|not-a-uuid"),
		enc(&format!("1899-03-10|{k}")),
		"a".repeat(101),
	] {
		f.bad("list", json!({"entityId":k,"cursor":c})).await
	}
	assert_eq!(
		f.page(json!({"cursor":enc(&format!("2026-03-01|{k}"))}))
			.await,
		json!({"items":[],"nextCursor":null})
	);
	f.check().await;
}
#[tokio::test]
async fn builds_views_with_a_bounded_number_of_relation_queries() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let env = f.env;
	let p = f.payee("Bounded").await;
	for _ in 0..20 {
		f.add(with(
			paid(a, &p, -100),
			json!({"lines":[coded(-50,env),{"amountMinor":-50}]}),
		))
		.await;
	}
	for _ in 0..10 {
		f.pair(movement(a, b, 100)).await;
	}
	let rows = Transaction::query().all(f.db()).await.unwrap();
	assert_eq!(rows.len(), 40);
	let r = Register::start(&f.state, f.user, T, "list", &json!({"entityId":k}))
		.await
		.unwrap();
	for count in [40, 1] {
		assert_eq!(r.views(&rows[..count]).await.unwrap().len(), count);
		let reads = r.view_reads.swap(0, std::sync::atomic::Ordering::Relaxed);
		assert!((1..=6).contains(&reads))
	}
	r.finish().await.unwrap();
	f.check().await;
}
#[tokio::test]
async fn matches_the_same_signed_amount_within_three_civil_days() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	for d in [6, 7, 8, 10, 12, 13, 14] {
		f.add(with(
			entry(a, -500),
			json!({"date":format!("2026-03-{d:02}"),"description":d.to_string()}),
		))
		.await;
	}
	f.add(entry(a, -501)).await;
	f.add(entry(b, -500)).await;
	let found = f.tx("findDuplicates", entry(a, -500)).await;
	assert_eq!(
		found
			.as_array()
			.unwrap()
			.iter()
			.map(|v| v["transaction"]["description"].as_str().unwrap())
			.collect::<Vec<_>>(),
		["13", "12", "10", "8", "7"]
	);
	assert_eq!(f.tx("findDuplicates", entry(a, 500)).await, json!([]));
	f.check().await;
}
#[tokio::test]
async fn is_bounded_ownership_checked_and_date_validated() {
	let f = Fixture::new().await;
	let a = f.a;
	for _ in 0..25 {
		f.add(entry(a, -700)).await;
	}
	assert_eq!(
		f.tx("findDuplicates", entry(a, -700))
			.await
			.as_array()
			.unwrap()
			.len(),
		20
	);
	f.bad(
		"findDuplicates",
		with(entry(a, -700), json!({"date":"2026-03-10T00:00:00"})),
	)
	.await;
	assert_eq!(
		f.call_as(owner(f.db()).await, T, "findDuplicates", entry(a, -700))
			.await
			.unwrap_err()
			.code,
		DENIED
	);
	f.check().await;
}
#[tokio::test]
async fn setstatus_counts_unique_changed_rows_and_preserves_money_and_fx() {
	let f = Fixture::new().await;
	let k = f.k;
	let usd = f.account("USD").await;
	let x = f
		.add(with(
			entry(usd, -1000),
			json!({"fxRate":"0.8","description":"First"}),
		))
		.await;
	let y = f
		.add(with(
			entry(usd, -500),
			json!({"fxRate":"0.8","description":"Second"}),
		))
		.await;
	let before = f.rows(usd).await;
	let mut bases = before.iter().map(|t| t.base_amount_minor).collect::<Vec<_>>();
	bases.sort();
	assert_eq!(bases, [-800, -400]);
	let balance = f.acc(usd).await.balance_minor;
	f.events();
	let v = json!({"transactionIds":[tid(&x),tid(&y),tid(&x)],"status":"cleared"});
	assert_eq!(f.tx("setStatus", v).await, 2);
	assert_eq!(
		f.tx(
			"setStatus",
			json!({"transactionIds":[tid(&x)],"status":"cleared"})
		)
		.await,
		0
	);
	for row in f.rows(usd).await {
		let old = before.iter().find(|t| t.id == row.id).unwrap();
		assert_eq!(row.status, "cleared");
		assert_eq!(row.fx_rate, "0.8");
		assert_eq!(row.fx_rate_source, "manual");
		assert_eq!(row.fx_rate_date, dt(DATE));
		assert_eq!(row.revision, old.revision);
		assert_eq!(row.base_amount_minor, old.base_amount_minor);
	}
	for t in [x, y] {
		same_money(&t, &f.get(tid(&t)).await);
	}
	assert_eq!(f.acc(usd).await.balance_minor, balance);
	assert_eq!(f.events(), [Change(k, Some(usd), Some(202603))]);
	f.balance(usd, -1500).await;
	f.check().await;
}
#[tokio::test]
async fn setstatus_unlocks_a_reconciled_row_without_re_pricing_or_re_balancing() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let t = f
		.add(with(
			entry(usd, -1000),
			json!({"fxRate":"0.8","status":"reconciled"}),
		))
		.await;
	assert_eq!(
		f.tx(
			"setStatus",
			json!({"transactionIds":[tid(&t)],"status":"cleared"})
		)
		.await,
		1
	);
	let after = f.get(tid(&t)).await;
	same_money(&t, &after);
	assert_eq!(after["transaction"]["status"], "cleared");
	f.balance(usd, -1000).await;
	f.check().await;
}
#[tokio::test]
async fn setstatus_rejects_reconciled_forgery_and_empty_ids_is_a_no_op() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f.add(entry(a, 1)).await;
	f.events();
	f.bad(
		"setStatus",
		json!({"transactionIds":[tid(&t)],"status":"reconciled"}),
	)
	.await;
	assert_eq!(f.get(tid(&t)).await, t);
	assert_eq!(
		f.tx("setStatus", json!({"transactionIds":[],"status":"cleared"}))
			.await,
		0
	);
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn one_foreign_row_rejects_the_whole_bulk_change() {
	let f = Fixture::new().await;
	let a = f.a;
	let u = owner(f.db()).await;
	let other = entity(f.db(), u, "GBP").await;
	let foreign = bank(f.db(), other, "GBP", true).await;
	let x = f.add(entry(a, -100)).await;
	let y = f
		.call_as(u, T, "create", entry(foreign, -100))
		.await
		.unwrap();
	f.events();
	for m in ["setStatus", "setFlag"] {
		f.err(
			T,
			m,
			json!({"transactionIds":[tid(&x),tid(&y)],"status":"cleared","flag":"green"}),
			GONE,
		)
		.await
	}
	assert_eq!(f.get(tid(&x)).await, x);
	assert_eq!(f.call_as(u, T, "get", txid(tid(&y))).await.unwrap(), y);
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn caps_a_bulk_request_at_one_page() {
	let f = Fixture::new().await;
	let ids = (0..201).map(|_| Uuid::new_v4()).collect::<Vec<_>>();
	f.bad(
		"setStatus",
		json!({"transactionIds":ids,"status":"cleared"}),
	)
	.await;
	f.check().await;
}
#[tokio::test]
async fn setflag_sets_and_clears_the_colour_without_changing_money() {
	let f = Fixture::new().await;
	let a = f.a;
	let ids = [
		tid(&f.add(entry(a, -400)).await),
		tid(&f.add(entry(a, -600)).await),
	];
	f.events();
	for (flag, n) in [(Some("blue"), 2), (None, 2), (None, 0)] {
		assert_eq!(
			f.tx("setFlag", json!({"transactionIds":ids,"flag":flag}))
				.await,
			n
		);
		assert!(f.rows(a).await.iter().all(|t| t.flag.as_deref() == flag));
		assert_eq!(f.events().len(), usize::from(n != 0));
		f.balance(a, -1000).await
	}
	f.check().await;
}
#[tokio::test]
async fn publishes_scoped_changes_only_after_commit() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let x = tid(&f.add(with(entry(a, 1), json!({"description":"March"}))).await);
	let y = tid(&f
		.add(with(
			entry(a, 2),
			json!({"date":"2026-02-10","description":"February"}),
		))
		.await);
	f.events();
	let v = json!({"transactionIds":[x,y],"status":"cleared"});
	assert_eq!(f.tx("setStatus", v).await, 2);
	let mut events = f.events();
	events.sort_by_key(|c| c.2);
	assert_eq!(
		events,
		[
			Change(k, Some(a), Some(202602)),
			Change(k, Some(a), Some(202603))
		]
	);
	let z = tid(&f.add(with(entry(a, 3), json!({"description":"Rollback"}))).await);
	f.rollback("setStatus", json!({"transactionIds":[z],"status":"cleared"}))
		.await;
	assert_eq!(f.get(z).await["transaction"]["status"], "uncleared");
	f.check().await;
}
#[tokio::test]
async fn metadata_changes_never_fetch_a_rate() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let t = f
		.add(with(entry(usd, -1000), json!({"fxRate":"0.8"})))
		.await;
	// No rate is stored, so a lookup would fail the call and ask for a
	// backfill. Neither may happen for a status or flag change.
	assert!(FxRate::query().all(f.db()).await.unwrap().is_empty());
	assert_eq!(
		f.tx(
			"setStatus",
			json!({"transactionIds":[tid(&t)],"status":"cleared"})
		)
		.await,
		1
	);
	assert_eq!(
		f.tx(
			"setFlag",
			json!({"transactionIds":[tid(&t)],"flag":"purple"})
		)
		.await,
		1
	);
	assert!(
		!f.state
			.fx_cache
			.read()
			.unwrap()
			.keys()
			.any(|(tag, _)| tag == "backfill")
	);
	same_money(&t, &f.get(tid(&t)).await);
	f.check().await;
}
#[tokio::test]
async fn respects_period_locks_and_archived_entities_as_the_writer_does() {
	let f = Fixture::new().await;
	let a = f.a;
	f.ledger().await;
	let x = tid(&f.add(entry(a, -1000)).await);
	f.lock().await;
	f.bad("delete", txid(x)).await;
	assert_eq!(
		f.tx(
			"setStatus",
			json!({"transactionIds":[x],"status":"cleared"})
		)
		.await,
		1
	);
	// A separate, unlocked archived book: only the archive can refuse it.
	let (archived, from) = f.archived_book().await;
	let to = bank(f.db(), archived, "GBP", true).await;
	f.bad("createTransfer", movement(from, to, 100)).await;
	assert!(f.rows(from).await.is_empty());
	f.check().await;
}
#[tokio::test]
async fn filters_page_through_more_than_two_hundred_rows_in_sql() {
	let f = Fixture::new().await;
	let a = f.a;
	let cafe = f.payee("Cafe").await;
	f.rule(&cafe).await;
	// 450 rows; three of each kind sit 150 rows apart, so every match is
	// beyond the first 200 rows of the one before it.
	let rows = (0..450i64)
		.map(|i| match i % 150 {
			7 => json!({"date":DATE,"amountMinor":-(10+i),"description":format!("COFFEE 50%_off {i}"),"payeeName":"Cafe"}),
			70 => json!({"date":DATE,"amountMinor":-(10+i),"description":format!("Uncoded {i}")}),
			100 => json!({"date":DATE,"amountMinor":i+1,"description":format!("coffee 50 off {i}")}),
			_ => json!({"date":DATE,"amountMinor":i+1,"description":format!("Pay {i}")}),
		})
		.collect::<Vec<_>>();
	assert_eq!(
		f.tx("importRows", import(a, json!(rows))).await["insertedCount"],
		450
	);
	let mut all = f.rows(a).await;
	all.sort_by_key(|t| std::cmp::Reverse(t.id.uuid()));
	let pick = |text: &str| {
		all.iter()
			.filter(|t| t.description.starts_with(text))
			.map(|t| json!(t.id))
			.collect::<Vec<_>>()
	};
	for (filters, want) in [
		(json!({"search":"coffee 50%_"}), pick("COFFEE")),
		(json!({"envelopeId":f.env}), pick("COFFEE")),
		(json!({"uncategorizedOnly":true}), pick("Uncoded")),
		(json!({"search":"UNCODED","uncategorizedOnly":true}), pick("Uncoded")),
	] {
		assert_eq!(want.len(), 3);
		let mut seen = vec![];
		let mut cursor = Value::Null;
		loop {
			let page = f
				.page(with(filters.clone(), json!({"limit":2,"cursor":cursor})))
				.await;
			seen.extend(
				page["items"]
					.as_array()
					.unwrap()
					.iter()
					.map(|v| v["transaction"]["id"].clone()),
			);
			cursor = page["nextCursor"].clone();
			if cursor.is_null() {
				break;
			}
		}
		assert_eq!(seen, want, "{filters}");
	}
	f.check().await;
}
#[tokio::test]
async fn setstatus_requires_a_status_and_never_unlocks_by_default() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f
		.add(with(entry(a, -100), json!({"status":"reconciled"})))
		.await;
	for v in [
		json!({"transactionIds":[tid(&t)]}),
		json!({"transactionIds":[tid(&t)],"status":null}),
	] {
		f.bad("setStatus", v).await
	}
	assert_eq!(f.get(tid(&t)).await, t);
	f.check().await;
}
