use super::*;
#[tokio::test]
async fn when_creating_then_reads_updates_matches_and_deletes_one_rule() {
	let f = Fixture::new().await;
	let k = f.k;
	let env = f.env;
	let p = f.payee("Shop").await;
	let r = f.rule(&p).await;
	let key = json!({"ruleId":r});
	let args = f.rule_args(&p);
	let got = f.ok(R, "get", key.clone()).await;
	assert_eq!(got["id"], r);
	assert_eq!(got["entityId"], json!(k));
	assert_eq!(got["payeeId"], p);
	assert_eq!(got["enabled"], true);
	assert_eq!(f.rules().await, json!([got]));
	assert_eq!(
		f.ok(R, "findMatchingEnvelope", args.clone()).await,
		json!(env)
	);
	let second = envelope(f.db(), k).await;
	let changed = f
		.ok(
			R,
			"update",
			json!({"ruleId":r,"enabled":false,"envelopeId":second}),
		)
		.await;
	assert_eq!(changed["enabled"], false);
	assert_eq!(changed["envelopeId"], json!(second));
	assert!(
		f.ok(R, "findMatchingEnvelope", args.clone())
			.await
			.is_null()
	);
	assert_eq!(
		f.ok(R, "update", json!({"ruleId":r,"enabled":true})).await["enabled"],
		true
	);
	assert_eq!(f.ok(R, "findMatchingEnvelope", args).await, json!(second));
	assert_eq!(f.ok(R, "delete", key).await["id"], r);
	assert_eq!(f.rules().await, json!([]));
	assert!(!f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn when_another_payee_has_a_rule_then_a_second_rule_is_rejected() {
	let f = Fixture::new().await;
	let k = f.k;
	let p = f.payee("Shop").await;
	f.rule(&p).await;
	f.events();
	f.err(
		R,
		"create",
		with(
			f.rule_args(&p),
			json!({"envelopeId":envelope(f.db(),k).await}),
		),
		BAD,
	)
	.await;
	assert_eq!(f.rules().await.as_array().unwrap().len(), 1);
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn when_two_creates_run_in_turn_then_exactly_one_rule_survives() {
	let f = Fixture::new().await;
	let k = f.k;
	let p = f.payee("Shop").await;
	let args = f.rule_args(&p);
	let second = with(args.clone(), json!({"envelopeId":envelope(f.db(),k).await}));
	let (x, y) = tokio::join!(
		f.call_as(f.user, R, "create", args),
		f.call_as(f.user, R, "create", second)
	);
	assert_ne!(x.is_ok(), y.is_ok());
	assert_eq!(x.err().or(y.err()).unwrap().code, BAD);
	assert_eq!(f.rules().await.as_array().unwrap().len(), 1);
	f.check().await;
}
#[tokio::test]
async fn when_listing_with_tied_creation_times_then_orders_by_id() {
	let f = Fixture::new().await;
	let mut ids = vec![];
	for n in ["A", "B"] {
		let p = f.payee(n).await;
		let r = f.rule(&p).await;
		let mut t = parties::rule(f.db(), parse_id(r.as_str().unwrap(), "id").unwrap())
			.await
			.unwrap();
		t.created_at = dt(DATE);
		t.save(f.db()).await.unwrap();
		ids.push(t.id)
	}
	ids.sort();
	let rows = f.rules().await;
	assert_eq!(rows[0]["id"], json!(ids[0]));
	assert_eq!(rows[1]["id"], json!(ids[1]));
	f.check().await;
}
#[tokio::test]
async fn when_the_entity_is_archived_then_every_write_rejects_it() {
	let f = Fixture::new().await;
	let p = f.payee("Shop").await;
	let r = f.rule(&p).await;
	f.archive().await;
	for (m, v) in [
		("create", f.rule_args(&p)),
		("update", json!({"ruleId":r,"enabled":false})),
		("delete", json!({"ruleId":r})),
	] {
		f.err(R, m, v, BAD).await
	}
	assert_eq!(f.rules().await[0]["enabled"], true);
	f.check().await;
}
#[tokio::test]
async fn when_unauthenticated_then_every_method_requires_a_login() {
	anonymous(
		R,
		&[
			"create",
			"list",
			"get",
			"update",
			"findMatchingEnvelope",
			"delete",
		],
	)
	.await;
}
#[tokio::test]
async fn when_another_owner_calls_then_every_method_is_forbidden() {
	let f = Fixture::new().await;
	let p = f.payee("Shop").await;
	let r = f.rule(&p).await;
	let u = owner(f.db()).await;
	for m in [
		"create",
		"list",
		"get",
		"update",
		"findMatchingEnvelope",
		"delete",
	] {
		let args = with(f.rule_args(&p), json!({"ruleId":r}));
		assert_eq!(f.call_as(u, R, m, args).await.unwrap_err().code, DENIED)
	}
	f.check().await;
}
#[tokio::test]
async fn when_a_reference_belongs_to_another_entity_then_create_and_update_reject() {
	let f = Fixture::new().await;
	let k = f.k;
	let env = f.env;
	let other = entity(f.db(), f.user, "GBP").await;
	let foreign = envelope(f.db(), other).await;
	let p = f.payee("Shop").await;
	let other_p = f
		.ok(P, "create", json!({"entityId":other,"name":"Other"}))
		.await;
	let r = f.rule(&p).await;
	f.err(R, "create", f.rule_args(&other_p["id"]), GONE).await;
	for m in ["create", "update"] {
		f.err(
			R,
			m,
			json!({"entityId":k,"ruleId":r,"payeeId":p,"envelopeId":foreign}),
			GONE,
		)
		.await
	}
	assert_eq!(f.rules().await[0]["envelopeId"], json!(env));
	f.check().await;
}
#[tokio::test]
async fn when_finding_a_match_for_a_foreign_payee_then_returns_not_found() {
	let f = Fixture::new().await;
	let other = entity(f.db(), f.user, "GBP").await;
	let p = f
		.ok(P, "create", json!({"entityId":other,"name":"Other"}))
		.await;
	f.err(R, "findMatchingEnvelope", f.rule_args(&p["id"]), GONE)
		.await;
	f.check().await;
}
#[tokio::test]
async fn when_an_ordinary_outflow_has_no_envelope_then_the_rule_fills_it() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let env = f.env;
	let p = f.payee("Shop").await;
	f.rule(&p).await;
	let other = envelope(f.db(), k).await;
	for (n, lines, want) in [
		(-1000, json!([]), json!(env)),
		(
			-1000,
			json!([{"amountMinor":-1000,"envelopeId":other}]),
			json!(other),
		),
		(1000, json!([]), Value::Null),
	] {
		let t = f
			.add(with(entry(a, n), json!({"payeeId":p,"lines":lines})))
			.await;
		let [l] = t["lines"].as_array().unwrap().as_slice() else {
			panic!("one line: {t}")
		};
		assert_eq!(l["envelopeId"], want)
	}
	f.check().await;
}
#[tokio::test]
async fn when_the_account_is_off_budget_or_the_rule_is_disabled_then_it_stays_uncoded() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let off = bank(f.db(), k, "GBP", false).await;
	let p = f.payee("Shop").await;
	f.rule(&p).await;
	let disabled = f.payee("Disabled shop").await;
	let r = f.rule(&disabled).await;
	f.ok(R, "update", json!({"ruleId":r,"enabled":false})).await;
	for (account, payee) in [(off, &p), (a, &disabled)] {
		let t = f
			.add(with(entry(account, -1000), json!({"payeeId":payee})))
			.await;
		let [l] = t["lines"].as_array().unwrap().as_slice() else {
			panic!("one line: {t}")
		};
		assert!(l["envelopeId"].is_null())
	}
	f.check().await;
}
#[tokio::test]
async fn when_importing_a_payee_row_then_the_rule_fills_the_line() {
	let f = Fixture::new().await;
	let a = f.a;
	let env = f.env;
	let p = f.payee("Shop").await;
	f.rule(&p).await;
	assert_eq!(
		f.tx(
			"importRows",
			import(
				a,
				json!([with(row(-1250), json!({"description":"Weekly shop","payeeName":"Shop"}))])
			)
		)
		.await["insertedCount"],
		1
	);
	let rows = f.rows(a).await;
	assert_eq!(rows.len(), 1);
	let view = f.get(rows[0].id).await;
	let [l] = view["lines"].as_array().unwrap().as_slice() else {
		panic!("one line: {view}")
	};
	assert_eq!(l["envelopeId"], json!(env));
	f.check().await;
}
#[tokio::test]
async fn when_a_rule_is_created_later_then_history_keeps_its_old_coding() {
	let f = Fixture::new().await;
	let a = f.a;
	let env = f.env;
	let p = f.payee("Shop").await;
	let v = with(entry(a, -1000), json!({"payeeId":p}));
	let t = f.add(v.clone()).await;
	assert!(t["lines"][0]["envelopeId"].is_null());
	f.rule(&p).await;
	assert_eq!(f.get(tid(&t)).await, t);
	assert_eq!(f.add(v).await["lines"][0]["envelopeId"], json!(env));
	f.check().await;
}
#[tokio::test]
async fn suggest_offers_payees_whose_year_went_to_one_category() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let env = f.env;
	let second = envelope(f.db(), k).await;
	let recent = (chrono::Utc::now() - chrono::Duration::days(10))
		.format("%Y-%m-%d")
		.to_string();
	let old = (chrono::Utc::now() - chrono::Duration::days(500))
		.format("%Y-%m-%d")
		.to_string();
	let cafe = f.payee("Cafe").await;
	let mixed = f.payee("Mixed").await;
	let ruled = f.payee("Ruled").await;
	let twice = f.payee("Twice").await;
	let gone = f.payee("Long ago").await;
	let add = async |p: &Value, env: Id<Envelope>, date: &str| {
		f.add(with(
			paid(a, p, -1000),
			json!({"date": date, "lines": [coded(-1000, env)]}),
		))
		.await;
	};
	for _ in 0..4 {
		add(&cafe, env, &recent).await;
		add(&ruled, env, &recent).await;
		add(&gone, env, &old).await;
	}
	add(&cafe, second, &recent).await;
	for _ in 0..2 {
		add(&mixed, env, &recent).await;
		add(&mixed, second, &recent).await;
		add(&twice, second, &recent).await;
	}
	f.rule(&ruled).await;
	assert_eq!(
		f.ok(R, "suggest", json!({"entityId": k})).await,
		json!([{"payeeId": cafe, "envelopeId": env, "count": 4}])
	);
	f.check().await;
}
