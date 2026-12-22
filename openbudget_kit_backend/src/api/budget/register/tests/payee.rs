use super::*;
#[tokio::test]
async fn when_creating_the_same_trimmed_name_twice_then_reuses_one_row() {
	let f = Fixture::new().await;
	let k = f.k;
	let p = f.payee(" Corner Shop ").await;
	assert_eq!(p, f.payee("Corner Shop").await);
	let rows = f.payees().await;
	assert_eq!(rows.as_array().unwrap().len(), 1);
	assert_eq!(rows[0]["name"], "Corner Shop");
	assert_eq!(rows[0]["entityId"], json!(k));
	assert!(!f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn when_listing_then_orders_by_name_and_returns_a_gettable_row() {
	let f = Fixture::new().await;
	let z = f.payee("Zeta").await;
	let alpha = f.payee("Alpha").await;
	let beta = f.payee("Beta").await;
	let rows = f.payees().await;
	for (i, (pid, name)) in [(alpha, "Alpha"), (beta, "Beta"), (z, "Zeta")]
		.into_iter()
		.enumerate()
	{
		assert_eq!(rows[i]["name"], name);
		assert_eq!(rows[i]["id"], pid);
		assert_eq!(f.ok(P, "get", json!({"payeeId":pid})).await, rows[i])
	}
	f.check().await;
}
#[tokio::test]
async fn when_two_creates_run_in_turn_then_both_return_the_same_row() {
	let f = Fixture::new().await;
	let (x, y) = tokio::join!(f.payee("Race"), f.payee("Race"));
	assert_eq!(x, y);
	assert_eq!(f.payees().await.as_array().unwrap().len(), 1);
	f.check().await;
}
#[tokio::test]
async fn when_a_name_is_blank_then_create_and_update_reject_it() {
	let f = Fixture::new().await;
	let k = f.k;
	let p = f.payee("Before").await;
	for m in ["create", "update"] {
		f.err(P, m, json!({"entityId":k,"payeeId":p,"name":" "}), BAD)
			.await
	}
	assert_eq!(f.payees().await[0]["name"], "Before");
	f.check().await;
}
#[tokio::test]
async fn when_renaming_to_a_used_name_then_rejects_and_keeps_both_rows() {
	let f = Fixture::new().await;
	f.payee("Alpha").await;
	let p = f.payee("Beta").await;
	let before = f.payees().await;
	f.err(P, "update", json!({"payeeId":p,"name":"Alpha"}), BAD)
		.await;
	assert_eq!(before, f.payees().await);
	assert_eq!(
		f.ok(P, "update", json!({"payeeId":p,"name":" Gamma "}))
			.await["name"],
		"Gamma"
	);
	f.check().await;
}
#[tokio::test]
async fn when_two_renames_run_in_turn_then_one_keeps_the_name_and_one_is_rejected() {
	let f = Fixture::new().await;
	let p = f.payee("One").await;
	let q = f.payee("Two").await;
	let rename = |pid| f.call_as(f.user, P, "update", json!({"payeeId":pid,"name":"Same"}));
	let (x, y) = tokio::join!(rename(p), rename(q));
	assert_ne!(x.is_ok(), y.is_ok());
	assert_eq!(x.err().or(y.err()).unwrap().code, BAD);
	assert_eq!(
		f.payees()
			.await
			.as_array()
			.unwrap()
			.iter()
			.filter(|v| v["name"] == "Same")
			.count(),
		1
	);
	f.check().await;
}
#[tokio::test]
async fn when_the_entity_is_archived_then_every_write_rejects_it() {
	let f = Fixture::new().await;
	let k = f.k;
	let p = f.payee("One").await;
	let q = f.payee("Two").await;
	f.archive().await;
	for m in ["create", "update", "merge", "delete"] {
		f.err(
			P,
			m,
			with(
				merge(&p, &q),
				json!({"name":"New","entityId":k,"payeeId":p}),
			),
			BAD,
		)
		.await
	}
	assert_eq!(f.payees().await.as_array().unwrap().len(), 2);
	f.check().await;
}
#[tokio::test]
async fn when_unauthenticated_then_every_method_requires_a_login() {
	anonymous(
		P,
		&[
			"create",
			"list",
			"get",
			"update",
			"lastUsedEnvelopeId",
			"merge",
			"delete",
		],
	)
	.await;
}
#[tokio::test]
async fn when_another_owner_calls_then_every_method_is_forbidden() {
	let f = Fixture::new().await;
	let k = f.k;
	let p = f.payee("One").await;
	let q = f.payee("Two").await;
	let u = owner(f.db()).await;
	for m in [
		"create",
		"list",
		"get",
		"update",
		"lastUsedEnvelopeId",
		"merge",
		"delete",
	] {
		assert_eq!(
			f.call_as(
				u,
				P,
				m,
				with(
					merge(&p, &q),
					json!({"name":"New","entityId":k,"payeeId":p})
				)
			)
			.await
			.unwrap_err()
			.code,
			DENIED
		)
	}
	f.check().await;
}
#[tokio::test]
async fn when_there_is_no_coded_history_then_returns_null() {
	let f = Fixture::new().await;
	let a = f.a;
	let p = f.payee("One").await;
	for i in 0..2 {
		if i == 1 {
			f.add(paid(a, &p, -1000)).await;
			f.rule(&p).await;
		}
		assert!(
			f.ok(P, "lastUsedEnvelopeId", f.rule_args(&p))
				.await
				.is_null()
		)
	}
	f.check().await;
}
#[tokio::test]
async fn when_transactions_split_and_tie_then_picks_the_latest_deterministically() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let env = f.env;
	let p = f.payee("Corner").await;
	let second = envelope(f.db(), k).await;
	let third = envelope(f.db(), k).await;
	for (date, lines, want) in [
		(
			"2026-03-01",
			json!([coded(-100, env), coded(-900, second)]),
			second,
		),
		("2026-02-01", json!([coded(-1000, third)]), second),
		(
			"2026-03-02",
			json!([coded(-500, second), coded(-500, env)]),
			env.min(second),
		),
		("2026-03-02", json!([coded(-1000, third)]), third),
	] {
		f.add(with(paid(a, &p, -1000), json!({"date":date,"lines":lines})))
			.await;
		assert_eq!(
			f.ok(P, "lastUsedEnvelopeId", f.rule_args(&p)).await,
			json!(want)
		)
	}
	f.check().await;
}
#[tokio::test]
async fn when_the_payee_and_entity_disagree_then_returns_not_found() {
	let f = Fixture::new().await;
	let stranger = owner(f.db()).await;
	let other = entity(f.db(), stranger, "GBP").await;
	let p = f
		.call_as(stranger, P, "create", json!({"entityId":other,"name":"Other"}))
		.await
		.unwrap();
	f.err(P, "lastUsedEnvelopeId", f.rule_args(&p["id"]), GONE)
		.await;
	f.check().await;
}
#[tokio::test]
async fn when_the_full_reference_graph_moves_then_counts_and_facts_survive() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let env = f.env;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	f.rule(&p).await;
	let one = f.add(paid(a, &p, -1000)).await;
	let two = f
		.add(with(paid(a, &p, -2000), json!({"status":"reconciled"})))
		.await;
	let existing = f.add(paid(a, &q, -1000)).await;
	let off = bank(f.db(), k, "GBP", false).await;
	let pair = f
		.pair(with(movement(a, off, 5000), json!({"envelopeId":env})))
		.await;
	let leg = f
		.tx("update", edit(tid(&pair[0]), paid(a, &p, -5000)))
		.await;
	let schedule = f.recurring(&p).await;
	f.events();
	assert_eq!(f.ok(P, "merge", merge(&p, &q)).await, 3);
	assert_eq!(f.payees().await.as_array().unwrap().len(), 1);
	let rules = f.rules().await;
	let [rule] = rules.as_array().unwrap().as_slice() else {
		panic!("one rule: {rules}")
	};
	assert_eq!(rule["payeeId"], q);
	for before in [one, two, leg, existing] {
		let after = f.get(tid(&before)).await;
		same_money(&before, &after);
		assert_eq!(after["transaction"]["payeeId"], q);
		assert_eq!(
			after["transaction"]["status"],
			before["transaction"]["status"]
		);
		assert_eq!(after["transferPeer"], before["transferPeer"])
	}
	assert_eq!(f.get(tid(&pair[1])).await, pair[1]);
	assert_eq!(f.schedule(schedule).await, q);
	assert!(!f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn when_rules_are_identical_then_collapses_them_without_loss() {
	let f = Fixture::new().await;
	let env = f.env;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	f.rule(&p).await;
	let r = f.rule(&q).await;
	f.ok(P, "merge", merge(&p, &q)).await;
	let rules = f.rules().await;
	assert_eq!(rules.as_array().unwrap().len(), 1);
	assert_eq!(rules[0]["id"], r);
	assert_eq!(rules[0]["enabled"], true);
	assert_eq!(rules[0]["envelopeId"], json!(env));
	assert_eq!(rules[0]["payeeId"], q);
	f.check().await;
}
#[tokio::test]
async fn when_rules_differ_then_rejects_and_rolls_the_whole_merge_back() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	f.rule(&p).await;
	f.ok(
		R,
		"create",
		with(
			f.rule_args(&q),
			json!({"envelopeId":envelope(f.db(),k).await}),
		),
	)
	.await;
	let t = f.add(paid(a, &p, -1000)).await;
	let s = f.recurring(&p).await;
	let rules = f.rules().await;
	f.events();
	f.err(P, "merge", merge(&p, &q), BAD).await;
	assert_eq!(f.get(tid(&t)).await, t);
	assert_eq!(f.rules().await, rules);
	assert_eq!(f.schedule(s).await, p);
	assert_eq!(f.payees().await.as_array().unwrap().len(), 2);
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn when_rules_differ_only_by_enabled_then_rejects_without_loss() {
	let f = Fixture::new().await;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	f.rule(&p).await;
	let r = f.rule(&q).await;
	f.ok(R, "update", json!({"ruleId":r,"enabled":false})).await;
	let rules = f.rules().await;
	f.err(P, "merge", merge(&p, &q), BAD).await;
	assert_eq!(rules, f.rules().await);
	f.check().await;
}
#[tokio::test]
async fn when_the_payees_are_the_same_or_in_different_entities_then_rejects() {
	let f = Fixture::new().await;
	let p = f.payee("Source").await;
	let other = entity(f.db(), owner(f.db()).await, "GBP").await;
	let q = NewPayee {
		entity_id: other,
		name: "Target".into(),
	}
	.insert(f.db())
	.await
	.unwrap();
	for target in [p.clone(), json!(q.id)] {
		f.err(P, "merge", merge(&p, &target), BAD).await
	}
	assert_eq!(Payee::query().all(f.db()).await.unwrap().len(), 2);
	f.check().await;
}
#[tokio::test]
async fn when_fx_rates_are_gone_then_keeps_the_stored_manual_rate_and_revision() {
	let f = Fixture::new().await;
	let env = f.env;
	f.ledger().await;
	let usd = f.account("USD").await;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	let t = f
		.add(with(
			paid(usd, &p, -1000),
			json!({"fxRate":"0.8","lines":[coded(-1000,env)]}),
		))
		.await;
	assert_eq!(t["transaction"]["baseAmountMinor"], -800);
	assert_eq!(t["transaction"]["fxRateSource"], "manual");
	assert_eq!(f.ok(P, "merge", merge(&p, &q)).await, 1);
	let after = f.get(tid(&t)).await;
	same_money(&t, &after);
	assert_eq!(after["transaction"]["payeeId"], q);
	f.check().await;
}
#[tokio::test]
async fn when_two_opposite_merges_run_in_turn_then_one_row_and_its_references_survive() {
	let f = Fixture::new().await;
	let a = f.a;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	let t = f
		.add(with(paid(a, &p, -1000), json!({"lines":[coded(-1000,f.env)]})))
		.await;
	let (x, y) = tokio::join!(
		f.call_as(f.user, P, "merge", merge(&p, &q)),
		f.call_as(f.user, P, "merge", merge(&q, &p))
	);
	assert_ne!(x.is_ok(), y.is_ok());
	// Whichever merge reaches the budget first wins. Only the first payee has
	// a transaction to move, so the winner reports one row or none.
	let moved = if x.is_ok() { 1 } else { 0 };
	assert_eq!(x.as_ref().or(y.as_ref()).unwrap(), &json!(moved));
	assert!([GONE, BAD].contains(&x.err().or(y.err()).unwrap().code));
	let rows = f.payees().await;
	assert_eq!(rows.as_array().unwrap().len(), 1);
	assert_eq!(rows[0]["id"], if moved == 1 { q.clone() } else { p.clone() });
	assert_eq!(
		f.get(tid(&t)).await["transaction"]["payeeId"],
		rows[0]["id"]
	);
	f.check().await;
}
#[tokio::test]
async fn when_a_merge_and_a_writer_run_in_turn_then_no_dangling_payee_remains() {
	let f = Fixture::new().await;
	let a = f.a;
	let p = f.payee("Source").await;
	let q = f.payee("Target").await;
	f.rule(&p).await;
	f.add(with(paid(a, &p, -1000), json!({"lines":[coded(-1000,f.env)]})))
		.await;
	let (x, y) = tokio::join!(
		f.call_as(f.user, P, "merge", merge(&p, &q)),
		f.call_as(
			f.user,
			T,
			"create",
			with(paid(a, &p, -500), json!({"date":"2026-03-02"}))
		)
	);
	// The merge always wins. It moves the new row too when the create ran
	// first; a create that ran second finds its payee gone.
	match y {
		Ok(_) => assert_eq!(x.unwrap(), json!(2)),
		Err(e) => {
			assert_eq!(e.code, GONE);
			assert_eq!(x.unwrap(), json!(1));
		},
	}
	let ids = f
		.payees()
		.await
		.as_array()
		.unwrap()
		.iter()
		.map(|p| p["id"].clone())
		.collect::<Vec<_>>();
	for t in f.rows(a).await {
		assert!(ids.contains(&json!(t.payee_id)), "{:?}", t.payee_id)
	}
	f.check().await;
}
#[tokio::test]
async fn when_deleting_then_nulls_references_drops_the_rule_and_keeps_history() {
	let f = Fixture::new().await;
	let a = f.a;
	let p = f.payee("Gone").await;
	f.rule(&p).await;
	let t = f.add(paid(a, &p, -1000)).await;
	let s = f.recurring(&p).await;
	f.events();
	assert_eq!(f.ok(P, "delete", json!({"payeeId":p})).await["id"], p);
	assert_eq!(f.payees().await, json!([]));
	assert_eq!(f.rules().await, json!([]));
	let after = f.get(tid(&t)).await;
	same_money(&t, &after);
	assert!(after["transaction"]["payeeId"].is_null());
	assert!(f.schedule(s).await.is_null());
	assert!(!f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn stats_count_each_payees_year_with_money_out_and_in() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let env = f.env;
	let day = |days: i64| {
		(chrono::Utc::now() - chrono::Duration::days(days))
			.format("%Y-%m-%d")
			.to_string()
	};
	let shop = f.payee("Shop").await;
	let quiet = f.payee("Quiet").await;
	let gone = f.payee("Long ago").await;
	for (amount, date) in [(-1000, day(40)), (-250, day(5)), (300, day(20))] {
		f.add(with(
			paid(a, &shop, amount),
			json!({"date": date, "lines": [coded(amount, env)]}),
		))
		.await;
	}
	f.add(with(
		paid(a, &gone, -500),
		json!({"date": day(500), "lines": [coded(-500, env)]}),
	))
	.await;
	let _ = quiet;
	assert_eq!(
		f.ok(P, "stats", json!({"entityId": k})).await,
		json!([{"payeeId": shop, "count": 3, "outMinor": 1250, "inMinor": 300, "lastDate": day(5)}])
	);
	f.check().await;
}
