use super::*;
#[tokio::test]
async fn a_repeated_file_derives_the_same_ids_and_inserts_nothing_new() {
	let f = Fixture::new().await;
	let a = f.a;
	use sha2::Digest;
	use sha2::Sha256;
	let coffee = with(row(-400), json!({"description":"Coffee"}));
	let v = import(
		a,
		json!([
			with(row(-1250), json!({"externalId":" bank-1 "})),
			row(2500),
			coffee,
			coffee,
			coffee
		]),
	);
	assert_eq!(
		f.tx("importRows", v.clone()).await,
		json!({"insertedCount":5,"skippedDuplicateCount":0,"errors":[]})
	);
	f.balance(a, 50).await;
	assert_eq!(f.events().len(), 1);
	let rows = f.rows(a).await;
	let ids = rows
		.iter()
		.filter(|t| t.description == "Coffee")
		.map(|t| t.external_id.clone().unwrap())
		.collect::<HashSet<_>>();
	assert_eq!(ids.len(), 3);
	assert!(ids.iter().all(|x| x.starts_with("csv:") && x.len() == 68));
	assert!(ids.contains(&format!(
		"csv:{:x}",
		Sha256::digest(b"2026-03-10|-400|Coffee|1")
	)));
	assert!(
		rows.iter()
			.any(|t| t.external_id.as_deref() == Some("bank-1") && t.amount_minor == -1250)
	);
	assert_eq!(
		f.tx("importRows", v).await,
		json!({"insertedCount":0,"skippedDuplicateCount":5,"errors":[]})
	);
	assert_eq!(f.rows(a).await.len(), 5);
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn scopes_ids_per_account_and_inserts_a_repeated_batch_id_once() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	for (acc, n) in [(a, 100), (b, 200)] {
		assert_eq!(
			f.tx(
				"importRows",
				import(acc, json!([with(row(n), json!({"externalId":"shared"}))]))
			)
			.await["insertedCount"],
			1
		)
	}
	let v = import(
		a,
		json!([
			with(
				row(300),
				json!({"externalId":"batch","description":"First"})
			),
			with(
				row(-300),
				json!({"externalId":"batch","description":"Second"})
			)
		]),
	);
	assert_eq!(
		f.tx("importRows", v).await,
		json!({"insertedCount":1,"skippedDuplicateCount":1,"errors":[]})
	);
	assert!(f.rows(a).await.iter().any(|t| t.description == "First"));
	f.balance(a, 400).await;
	f.check().await;
}
/// A row the register created, then tagged with a bank identifier the way
/// the earlier writer's internal metadata path stored one. No RPC accepts an
/// identifier on create.
async fn created_with_external_id(f: &Fixture, a: Bank, n: i64, external: &str) -> Tid {
	let key = tid(&f.add(entry(a, n)).await);
	let mut t = header(f.db(), key).await.unwrap();
	t.external_id = Some(external.into());
	t.save(f.db()).await.unwrap();
	key
}
#[tokio::test]
async fn an_existing_duplicate_skips_payload_validation() {
	let f = Fixture::new().await;
	let a = f.a;
	created_with_external_id(&f, a, -100, "bank-9").await;
	f.events();
	let future = f.today_plus(5).await;
	assert_eq!(
		f.tx(
			"importRows",
			import(
				a,
				json!([{"externalId":"bank-9","amountMinor":0,"date":future,"description":""}])
			)
		)
		.await,
		json!({"insertedCount":0,"skippedDuplicateCount":1,"errors":[]})
	);
	assert_eq!(f.rows(a).await.len(), 1);
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_rejected_row_never_claims_its_id_for_a_later_row() {
	let f = Fixture::new().await;
	let a = f.a;
	let v = f
		.tx(
			"importRows",
			import(
				a,
				json!([
					with(row(0), json!({"externalId":"retry"})),
					with(row(500), json!({"externalId":"retry"}))
				]),
			),
		)
		.await;
	assert_eq!(v["insertedCount"], 1);
	assert_eq!(v["errors"].as_array().unwrap().len(), 1);
	assert!(v["errors"][0].as_str().unwrap().starts_with("0: "));
	let rows = f.rows(a).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].amount_minor, 500);
	f.balance(a, 500).await;
	f.check().await;
}
#[tokio::test]
async fn reports_0_based_indexes_and_commits_the_valid_rows() {
	let f = Fixture::new().await;
	let a = f.a;
	let rows = json!([
		row(-1000),
		row(0),
		with(row(1), json!({"date":"2026-03-10T12:00:00"})),
		with(row(1), json!({"date":"2099-01-01"})),
		row(MAX + 1),
		with(row(1), json!({"externalId":" "})),
		with(row(1), json!({"externalId":"x".repeat(256)})),
		with(row(1), json!({"externalId":"bad\u{1}id"}))
	]);
	let v = f.tx("importRows", import(a, rows)).await;
	assert_eq!(v["insertedCount"], 1);
	assert_eq!(v["skippedDuplicateCount"], 0);
	assert_eq!(v["errors"].as_array().unwrap().len(), 7);
	for (i, reason) in [
		"must not be zero",
		"UTC calendar date",
		"today plus one",
		"safe minor-unit range",
		"must not be blank",
		"at most 255 characters",
		"control characters",
	]
	.iter()
	.enumerate()
	{
		let s = v["errors"][i].as_str().unwrap();
		assert!(
			s.starts_with(&format!("{}:", i + 1)) && s.contains(reason),
			"{s}"
		)
	}
	f.balance(a, -1000).await;
	f.check().await;
}
#[tokio::test]
async fn a_period_lock_rejects_one_row_not_the_whole_import() {
	let f = Fixture::new().await;
	let a = f.a;
	f.lock().await;
	let v = f
		.tx(
			"importRows",
			import(
				a,
				json!([row(-100), with(row(-200), json!({"date":"2026-03-11","description":"After"}))]),
			),
		)
		.await;
	assert_eq!(v["insertedCount"], 1);
	let [e] = v["errors"].as_array().unwrap().as_slice() else {
		panic!("one error: {v}")
	};
	assert!(e.as_str().unwrap().starts_with("0: "));
	assert!(e.as_str().unwrap().contains("period lock"));
	f.balance(a, -200).await;
	f.check().await;
}
#[tokio::test]
async fn imports_are_ordinary_uncleared_postings_without_metadata() {
	let f = Fixture::new().await;
	let a = f.a;
	f.tx("importRows", import(a, json!([row(-500)]))).await;
	let rows = f.rows(a).await;
	let t = &rows[0];
	assert_eq!(
		(&*t.status, &*t.kind, t.revision),
		("uncleared", "standard", 0)
	);
	assert!(t.flag.is_none() && t.payee_id.is_none() && t.recurring_transaction_id.is_none());
	assert!(link(f.db(), t.id).await.unwrap().is_none());
	f.check().await;
}
#[tokio::test]
async fn checks_authentication_and_ownership_for_an_empty_batch() {
	let f = Fixture::new().await;
	let a = f.a;
	let v = import(a, json!([]));
	assert_eq!(
		f.tx("importRows", v.clone()).await,
		json!({"insertedCount":0,"skippedDuplicateCount":0,"errors":[]})
	);
	anonymous(T, &["importRows"]).await;
	assert_eq!(
		f.call_as(owner(f.db()).await, T, "importRows", v)
			.await
			.unwrap_err()
			.code,
		DENIED
	);
	f.err(
		T,
		"importRows",
		import(Id::from_uuid(Uuid::new_v4()), json!([])),
		GONE,
	)
	.await;
	f.check().await;
}
#[tokio::test]
async fn closed_valuation_and_archived_targets_fail_the_whole_call() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let mut closed = f.acc(a).await;
	closed.closed_at = Some(dt(DATE));
	closed.save(f.db()).await.unwrap();
	let mut val = f.acc(b).await;
	val.balance_source = "valuations".into();
	val.save(f.db()).await.unwrap();
	let unknown = f.account("ZZZ").await;
	for (acc, code) in [(a, BAD), (b, "StateError"), (unknown, BAD)] {
		f.err(T, "importRows", import(acc, json!([row(1)])), code)
			.await
	}
	let open = f.account("GBP").await;
	f.archive().await;
	f.bad("importRows", import(open, json!([row(1)]))).await;
	assert!(Transaction::query().all(f.db()).await.unwrap().is_empty());
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn an_oversized_batch_is_rejected_before_any_row_is_written() {
	let f = Fixture::new().await;
	let a = f.a;
	f.bad("importRows", import(a, json!(vec![row(-1); 1001])))
		.await;
	assert!(f.rows(a).await.is_empty());
	f.balance(a, 0).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_caller_rollback_writes_nothing_and_emits_nothing() {
	let f = Fixture::new().await;
	let a = f.a;
	f.rollback(
		"importRows",
		import(
			a,
			json!([with(row(-100), json!({"payeeName":"Rolled back"}))]),
		),
	)
	.await;
	assert!(f.rows(a).await.is_empty());
	assert_eq!(f.payees().await, json!([]));
	f.check().await;
}
#[tokio::test]
async fn events_dedupe_by_month_and_only_cover_new_facts() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let v = import(
		a,
		json!([
			row(-100),
			with(row(-200), json!({"date":"2026-03-20"})),
			with(row(-300), json!({"date":"2026-04-01"}))
		]),
	);
	let mut r = Register::start(&f.state, f.user, T, "importRows", &v)
		.await
		.unwrap();
	r.import(&v).await.unwrap();
	assert!(f.events().is_empty());
	r.finish().await.unwrap();
	assert_eq!(
		f.events(),
		[
			Change(k, Some(a), Some(202603)),
			Change(k, Some(a), Some(202604))
		]
	);
	f.tx("importRows", v).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn aggregate_overflow_rolls_back_facts_payees_and_events() {
	let f = Fixture::new().await;
	let a = f.a;
	f.add(entry(a, MAX)).await;
	f.events();
	f.bad(
		"importRows",
		import(
			a,
			json!([
				with(row(100), json!({"payeeName":"Overflow shop"})),
				row(-50)
			]),
		),
	)
	.await;
	assert_eq!(f.rows(a).await.len(), 1);
	assert_eq!(f.payees().await, json!([]));
	f.balance(a, MAX).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn one_net_delta_lands_a_balance_a_per_row_step_would_overflow() {
	let f = Fixture::new().await;
	let a = f.a;
	f.add(entry(a, MAX - 1)).await;
	assert_eq!(
		f.tx("importRows", import(a, json!([row(2), row(-1)])))
			.await["insertedCount"],
		2
	);
	f.balance(a, MAX).await;
	f.check().await;
}
#[tokio::test]
async fn sequential_identical_imports_keep_one_copy_and_one_balance() {
	let f = Fixture::new().await;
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
	let (x, y) = tokio::join!(f.tx("importRows", v.clone()), f.tx("importRows", v));
	for key in ["insertedCount", "skippedDuplicateCount"] {
		assert_eq!(x[key].as_i64().unwrap() + y[key].as_i64().unwrap(), 5)
	}
	assert_eq!(x["errors"], json!([]));
	assert_eq!(y["errors"], json!([]));
	assert_eq!(f.rows(a).await.len(), 5);
	f.balance(a, 60).await;
	f.check().await;
}
fn imported(f: &Fixture, a: Bank, n: i64, external: &str) -> Transaction {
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
	.into_row()
}
#[tokio::test]
async fn the_unique_index_turns_away_an_identifier_stored_after_the_duplicate_read() {
	let f = Fixture::new().await;
	let a = f.a;
	let v = import(a, json!([]));
	let r = Register::start(&f.state, f.user, T, "importRows", &v)
		.await
		.unwrap();
	// Another writer's row, stored after the import read the identifiers.
	let theirs = imported(&f, a, -100, "late");
	openbudget_db::insert_many_fast(&r.tx, vec![theirs.clone()])
		.await
		.unwrap();
	let mine = imported(&f, a, -100, "late");
	let fresh = imported(&f, a, -300, "fresh");
	let elsewhere = imported(&f, f.b, -100, "late");
	let stored = r
		.insert_new(&[mine.clone(), fresh.clone(), elsewhere.clone()])
		.await
		.unwrap();
	assert_eq!(stored, HashSet::from([fresh.id, elsewhere.id]));
	r.tx.rollback().await.unwrap();
	// The index itself: a second row with one account and identifier fails.
	openbudget_db::insert_many_fast(f.db(), vec![imported(&f, a, -1, "x")])
		.await
		.unwrap();
	assert!(
		openbudget_db::insert_many_fast(f.db(), vec![imported(&f, a, -1, "x")])
			.await
			.is_err()
	);
	assert!(
		openbudget_db::insert_many_fast(f.db(), vec![imported(&f, f.b, -1, "x")])
			.await
			.is_ok()
	);
}
#[tokio::test]
async fn a_foreign_row_keeps_the_market_rate_date_and_exact_base() {
	let f = Fixture::new().await;
	let eur = f.account("EUR").await;
	f.rate("EUR", "0.8").await;
	f.rate("GBP", "1").await;
	assert_eq!(
		f.tx("importRows", import(eur, json!([row(-1000)]))).await["insertedCount"],
		1
	);
	let t = &f.rows(eur).await[0];
	assert_eq!(
		(
			&*t.fx_rate,
			&*t.fx_rate_source,
			t.fx_rate_date,
			t.base_amount_minor
		),
		("1.25", "market", dt(DATE), -1250)
	);
	assert_eq!(f.get(t.id).await["lines"][0]["baseAmountMinor"], -1250);
	f.balance(eur, -1000).await;
	f.check().await;
}
#[tokio::test]
async fn a_missing_market_rate_rejects_only_its_row() {
	let f = Fixture::new().await;
	let eur = f.account("EUR").await;
	f.rate("EUR", "0.8").await;
	f.rate("GBP", "1").await;
	let result = f
		.tx(
			"importRows",
			import(
				eur,
				json!([with(row(-100), json!({"date":"2026-03-09"})), row(-200)]),
			),
		)
		.await;
	assert_eq!(result["insertedCount"], 1);
	assert!(
		result["errors"][0]
			.as_str()
			.unwrap()
			.starts_with("0: Exchange rate not available")
	);
	f.balance(eur, -200).await;
	f.check().await;
}
#[tokio::test]
async fn payee_rules_and_new_payees_follow_the_create_path() {
	let f = Fixture::new().await;
	let a = f.a;
	let env = f.env;
	let p = f.payee("Corner shop").await;
	f.rule(&p).await;
	let rows = [
		(-500, "Shop 1", " Corner shop "),
		(-700, "Shop 2", "Corner shop"),
		(-300, "New 1", "New shop"),
		(-400, "New 2", "New shop"),
	]
	.map(|(n, d, name)| with(row(n), json!({"description":d,"payeeName":name})));
	assert_eq!(
		f.tx("importRows", import(a, json!(rows))).await["insertedCount"],
		4
	);
	let stored = f.rows(a).await;
	let ruled = stored
		.iter()
		.filter(|t| json!(t.payee_id) == p)
		.collect::<Vec<_>>();
	assert_eq!(ruled.len(), 2);
	for t in ruled {
		let lines = f.get(t.id).await["lines"].clone();
		let [l] = lines.as_array().unwrap().as_slice() else {
			panic!("one line: {lines}")
		};
		assert_eq!(l["envelopeId"], json!(env))
	}
	let named = async |name: &str| {
		f.payees()
			.await
			.as_array()
			.unwrap()
			.iter()
			.filter(|x| x["name"] == name)
			.cloned()
			.collect::<Vec<_>>()
	};
	let [q] = named("New shop").await.try_into().unwrap();
	assert_eq!(
		stored.iter().filter(|t| json!(t.payee_id) == q["id"]).count(),
		2
	);
	created_with_external_id(&f, a, -100, "dup-id").await;
	let dup = with(
		row(-100),
		json!({"externalId":"dup-id","description":"","payeeName":"Ghost shop"}),
	);
	assert_eq!(
		f.tx("importRows", import(a, json!([dup]))).await["skippedDuplicateCount"],
		1
	);
	assert!(named("Ghost shop").await.is_empty());
	f.check().await;
}
#[tokio::test]
async fn the_service_and_endpoint_delegate_to_the_writer() {
	let f = Fixture::new().await;
	let a = f.a;
	let v = import(a, json!([row(-100)]));
	let mut r = Register::start(&f.state, f.user, T, "importRows", &v)
		.await
		.unwrap();
	assert_eq!(r.import(&v).await.unwrap()["insertedCount"], 1);
	r.finish().await.unwrap();
	assert_eq!(
		f.tx("importRows", import(a, json!([row(-200)]))).await["insertedCount"],
		1
	);
	f.balance(a, -300).await;
	f.check().await;
}
#[tokio::test]
async fn an_import_row_without_a_description_fails_the_whole_call() {
	let f = Fixture::new().await;
	let a = f.a;
	let v = import(
		a,
		json!([row(-100), {"date":DATE,"amountMinor":-200}, with(row(-300), json!({"description":null}))]),
	);
	let e = f.call_as(f.user, T, "importRows", v).await.unwrap_err();
	assert_eq!(e.code, BAD);
	assert!(e.message.contains("rows[1].description"), "{}", e.message);
	assert!(f.rows(a).await.is_empty());
	f.check().await;
}
