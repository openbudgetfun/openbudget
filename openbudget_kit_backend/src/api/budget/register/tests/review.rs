//! The batch review answers what the one-row lookups do, for any number of
//! rows, and only from the account's own budget.
use super::*;

fn ask(a: Bank, rows: Value, payees: Value) -> Value {
	json!({"accountId":a,"rows":rows,"payeeIds":payees})
}
fn on(date: &str, n: i64) -> Value {
	json!({"date":date,"amountMinor":n})
}
async fn filed(f: &Fixture, a: Bank, p: &Value, date: &str, lines: Value) {
	let n = lines
		.as_array()
		.unwrap()
		.iter()
		.map(|l| l["amountMinor"].as_i64().unwrap())
		.sum();
	f.add(with(paid(a, p, n), json!({"date":date,"lines":lines})))
		.await;
}
/// What the one-payee lookups give the review: the rule's envelope, and
/// without one the last used.
async fn one_by_one(f: &Fixture, p: &Value) -> Value {
	let ruled = f.ok(R, "findMatchingEnvelope", f.rule_args(p)).await;
	if ruled.is_null() {
		f.ok(P, "lastUsedEnvelopeId", f.rule_args(p)).await
	} else {
		ruled
	}
}

#[tokio::test]
async fn finds_the_rows_the_one_row_lookup_finds() {
	duplicates_match(&Fixture::new().await).await;
}

/// Also run on PostgreSQL, whose statements differ.
pub(super) async fn duplicates_match(f: &Fixture) {
	for (bank, date, n) in [
		(f.a, "2026-03-10", -900),
		(f.a, "2026-03-20", -900),
		(f.a, "2026-01-01", 2500),
		(f.b, "2026-03-10", -777),
	] {
		f.add(with(entry(bank, n), json!({"date":date}))).await;
	}
	let rows = [
		on("2026-03-06", -900),
		on("2026-03-07", -900),
		on("2026-03-13", -900),
		on("2026-03-14", -900),
		on("2026-03-23T00:00:00.000Z", -900),
		on("2026-03-10", 900),
		on("2026-03-10", -777),
		on("2025-12-29", 2500),
		on("2024-01-01", 2500),
	];
	let mut expected = vec![];
	for (i, row) in rows.iter().enumerate() {
		let found = f
			.tx(
				"findDuplicates",
				with(json!({"accountId":f.a}), row.clone()),
			)
			.await;
		if found != json!([]) {
			expected.push(i);
		}
	}
	assert_eq!(expected, [1, 2, 4, 7]);
	let review = f.tx("reviewImport", ask(f.a, json!(rows), json!([]))).await;
	assert_eq!(review, json!({"duplicates":expected,"categories":{}}));
	f.check().await;
}

#[tokio::test]
async fn names_the_category_the_one_payee_lookups_name() {
	categories_match(&Fixture::new().await).await;
}

/// Also run on PostgreSQL, whose statements differ.
pub(super) async fn categories_match(f: &Fixture) {
	let second = envelope(f.db(), f.k).await;
	let (low, high) = if f.env < second {
		(f.env, second)
	} else {
		(second, f.env)
	};
	let ruled = f.payee("Ruled").await;
	let paused = f.payee("Paused rule").await;
	let split = f.payee("Split").await;
	let tied = f.payee("Tied").await;
	let unfiled_since = f.payee("Unfiled since").await;
	let never = f.payee("Never filed").await;
	for p in [&ruled, &paused] {
		filed(f, f.a, p, "2026-03-01", json!([coded(-100, second)])).await;
	}
	f.rule(&ruled).await;
	let rule = f.rule(&paused).await;
	f.ok(R, "update", json!({"ruleId":rule,"enabled":false}))
		.await;
	filed(f, f.a, &split, "2026-03-01", json!([coded(-900, f.env)])).await;
	filed(
		f,
		f.b,
		&split,
		"2026-03-05",
		json!([coded(-100, f.env), coded(-300, second)]),
	)
	.await;
	filed(
		f,
		f.a,
		&tied,
		"2026-03-05",
		json!([coded(-200, high), coded(-200, low)]),
	)
	.await;
	filed(
		f,
		f.a,
		&unfiled_since,
		"2026-03-01",
		json!([coded(-100, second)]),
	)
	.await;
	f.add(with(
		paid(f.a, &unfiled_since, -100),
		json!({"date":"2026-03-09"}),
	))
	.await;
	f.add(paid(f.a, &never, -100)).await;

	let payees = [&ruled, &paused, &split, &tied, &unfiled_since, &never];
	let categories = f
		.tx(
			"reviewImport",
			ask(
				f.a,
				json!([]),
				json!([payees.to_vec(), vec![&ruled]].concat()),
			),
		)
		.await["categories"]
		.clone();
	for p in payees {
		assert_eq!(
			categories[p.as_str().unwrap()],
			one_by_one(f, p).await,
			"{p}"
		);
	}
	assert_eq!(categories[ruled.as_str().unwrap()], json!(f.env));
	assert_eq!(categories[paused.as_str().unwrap()], json!(second));
	assert_eq!(categories[split.as_str().unwrap()], json!(second));
	assert_eq!(categories[tied.as_str().unwrap()], json!(low));
	assert_eq!(
		categories.as_object().unwrap().len(),
		5,
		"a payee never filed is left out"
	);
	f.check().await;
}

#[tokio::test]
async fn says_nothing_about_another_budget() {
	let f = Fixture::new().await;
	let stranger = owner(f.db()).await;
	let other = entity(f.db(), stranger, "GBP").await;
	let account = bank(f.db(), other, "GBP", true).await;
	let env = envelope(f.db(), other).await;
	let theirs = f
		.call_as(
			stranger,
			P,
			"create",
			json!({"entityId":other,"name":"Theirs"}),
		)
		.await
		.unwrap()["id"]
		.clone();
	let spent =
		json!({"input":with(paid(account, &theirs, -900), json!({"lines":[coded(-900, env)]}))});
	f.call_as(stranger, T, "create", spent).await.unwrap();

	// Their payee and their movement say nothing to a review of our account.
	let review = ask(
		f.a,
		json!([on(DATE, -900)]),
		json!([theirs, Uuid::new_v4()]),
	);
	assert_eq!(
		f.tx("reviewImport", review.clone()).await,
		json!({"duplicates":[],"categories":{}})
	);
	// Nor can either person review the other's account.
	f.err(
		T,
		"reviewImport",
		ask(account, json!([on(DATE, -900)]), json!([theirs])),
		DENIED,
	)
	.await;
	assert_eq!(
		f.call_as(stranger, T, "reviewImport", review)
			.await
			.unwrap_err()
			.code,
		DENIED
	);
	f.err(
		T,
		"reviewImport",
		ask(Id::from_uuid(Uuid::new_v4()), json!([]), json!([])),
		GONE,
	)
	.await;

	// A viewer may review, as they may look one row up.
	let viewer = owner(f.db()).await;
	NewEntityMember {
		entity_id: f.k,
		user_id: viewer,
		invited_by_id: Some(f.user),
		role: "viewer".into(),
	}
	.insert(f.db())
	.await
	.unwrap();
	f.call_as(viewer, T, "reviewImport", ask(f.a, json!([]), json!([])))
		.await
		.unwrap();
	f.check().await;
}

#[tokio::test]
async fn refuses_a_batch_that_is_too_large_or_malformed() {
	let f = Fixture::new().await;
	let many = |n: usize| json!(vec![on(DATE, -1); n]);
	f.tx("reviewImport", ask(f.a, many(1000), json!([]))).await;
	f.bad("reviewImport", ask(f.a, many(1001), json!([]))).await;
	f.bad(
		"reviewImport",
		ask(f.a, json!([]), json!(vec![f.env; 1001])),
	)
	.await;
	f.bad("reviewImport", json!({"accountId":f.a})).await;
	f.bad(
		"reviewImport",
		ask(f.a, json!([on("yesterday", -1)]), json!([])),
	)
	.await;
	f.bad(
		"reviewImport",
		ask(f.a, json!([{"date":DATE,"amountMinor":"1"}]), json!([])),
	)
	.await;
	f.bad("reviewImport", ask(f.a, json!([]), json!(["nobody"])))
		.await;
	f.check().await;
}

/// Two years of a busy account: 3,000 rows in batches, as the app sends
/// them, with identical rows either side of a batch's edge.
#[tokio::test]
async fn two_years_import_in_batches_are_recognised_and_come_back_out() {
	let f = Fixture::new().await;
	let first = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
	let payees = (0..40).map(|i| format!("Shop {i}")).collect::<Vec<_>>();
	let mut rows = (0..3000_i64)
		.map(|i| {
			let date = first + Days::new(i as u64 / 4);
			json!({"date":date.to_string(),"amountMinor":-100 - i,"description":format!("Card {i}"),
				"payeeName":payees[i as usize % 40],"envelopeId":f.env})
		})
		.collect::<Vec<_>>();
	// The same coffee four times on one day, spread over three batches.
	for (n, i) in [10, 499, 500, 1200].into_iter().enumerate() {
		rows[i] = json!({"date":"2024-03-02","amountMinor":-350,"description":"Coffee","payeeName":"Shop 1"});
		if n > 0 {
			rows[i]["occurrence"] = json!(n);
		}
	}
	let total = rows
		.iter()
		.map(|r| r["amountMinor"].as_i64().unwrap())
		.sum::<i64>();
	let mut ids = vec![];
	for batch in rows.chunks(500) {
		let result = f.tx("importRows", import(f.a, json!(batch))).await;
		assert_eq!(result["insertedCount"], 500, "{}", result["errors"]);
		for (i, one) in result["inserted"].as_array().unwrap().iter().enumerate() {
			assert_eq!(one["row"], i);
			assert_eq!(
				one["transaction"]["transaction"]["amountMinor"],
				batch[i]["amountMinor"]
			);
			assert_eq!(
				one["transaction"]["lines"][0]["envelopeId"],
				batch[i]["envelopeId"]
			);
			ids.push(tid(&one["transaction"]));
		}
	}
	f.balance(f.a, total).await;
	assert_eq!(f.payees().await.as_array().unwrap().len(), 40);

	// The same file again: every batch is known, and every payee filed.
	let named = f.payees().await;
	let named = named
		.as_array()
		.unwrap()
		.iter()
		.map(|p| p["id"].clone())
		.collect::<Vec<_>>();
	for batch in rows.chunks(1000) {
		let review = f
			.tx("reviewImport", ask(f.a, json!(batch), json!(named)))
			.await;
		assert_eq!(review["duplicates"].as_array().unwrap().len(), 1000);
		let categories = review["categories"].as_object().unwrap();
		assert_eq!(categories.len(), 40);
		assert!(categories.values().all(|env| *env == json!(f.env)));
	}
	for batch in rows.chunks(500) {
		assert_eq!(
			f.import_counts(import(f.a, json!(batch))).await,
			json!({"insertedCount":0,"skippedDuplicateCount":500,"errors":[]})
		);
	}

	// Undo takes out those exact rows and leaves what was there beside them.
	let kept = f.posted(f.a, -42).await;
	for batch in ids.chunks(200) {
		assert_eq!(
			f.tx("deleteMany", json!({"transactionIds":batch})).await,
			batch.len()
		);
	}
	assert_eq!(
		f.rows(f.a).await.iter().map(|t| t.id).collect::<Vec<_>>(),
		[kept]
	);
	f.check().await;
}

#[tokio::test]
async fn a_chosen_category_stands_in_for_the_rule_and_must_be_the_budget_s() {
	let f = Fixture::new().await;
	let chosen = envelope(f.db(), f.k).await;
	let p = f.payee("Corner shop").await;
	f.rule(&p).await;
	let stranger = owner(f.db()).await;
	let other = entity(f.db(), stranger, "GBP").await;
	let foreign = envelope(f.db(), other).await;
	let shop = |n: i64, extra: Value| with(with(row(n), json!({"payeeName":"Corner shop"})), extra);
	let result = f
		.tx(
			"importRows",
			import(
				f.a,
				json!([
					shop(-1, json!({})),
					shop(-2, json!({"envelopeId":chosen})),
					shop(-3, json!({"envelopeId":foreign})),
					shop(-4, json!({"envelopeId":Uuid::new_v4()})),
					shop(-5, json!({"envelopeId":"food"})),
					shop(-6, json!({})),
				]),
			),
		)
		.await;
	let filed = result["inserted"]
		.as_array()
		.unwrap()
		.iter()
		.map(|one| {
			(
				one["row"].as_u64().unwrap(),
				one["transaction"]["lines"][0]["envelopeId"].clone(),
			)
		})
		.collect::<Vec<_>>();
	assert_eq!(
		filed,
		[(0, json!(f.env)), (1, json!(chosen)), (5, json!(f.env))]
	);
	let errors = result["errors"].as_array().unwrap();
	assert_eq!(errors.len(), 3, "{errors:?}");
	for (error, place) in errors.iter().zip(["2: ", "3: ", "4: "]) {
		assert!(error.as_str().unwrap().starts_with(place), "{error}");
	}
	let off = bank(f.db(), f.k, "GBP", false).await;
	let result = f
		.tx(
			"importRows",
			import(off, json!([shop(-7, json!({"envelopeId":chosen}))])),
		)
		.await;
	assert_eq!(result["insertedCount"], 0);
	assert!(result["errors"][0].as_str().unwrap().contains("off-budget"));
	let result = f
		.tx(
			"importRows",
			import(f.a, json!([with(row(-8), json!({"occurrence":-1}))])),
		)
		.await;
	assert_eq!(result["insertedCount"], 0);
	f.check().await;
}

#[tokio::test]
async fn deleting_many_takes_all_of_them_or_none() {
	let f = Fixture::new().await;
	let ids = [f.posted(f.a, -100).await, f.posted(f.a, -200).await];
	f.tx("reconcile", rec(f.a, -300, false)).await;
	let open = tid(&f.add(entry(f.a, -5)).await);
	f.bad("deleteMany", json!({"transactionIds":[open, ids[0]]}))
		.await;
	f.err(
		T,
		"deleteMany",
		json!({"transactionIds":[open, Uuid::new_v4()]}),
		GONE,
	)
	.await;
	f.bad(
		"deleteMany",
		json!({"transactionIds":(0..201).map(|_| Uuid::new_v4()).collect::<Vec<_>>()}),
	)
	.await;
	assert_eq!(f.rows(f.a).await.len(), 3);
	assert_eq!(
		f.tx("deleteMany", json!({"transactionIds":[open]})).await,
		1
	);
	f.balance(f.a, -300).await;
	f.check().await;
}
