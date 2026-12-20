use super::*;
#[tokio::test]
async fn writes_both_legs_one_link_and_exact_balances() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let v = f.pair(movement(a, b, 1250)).await;
	zero_sum(&v);
	let p = link(f.db(), tid(&v[0])).await.unwrap().unwrap();
	assert_eq!(
		(p.from_transaction_id, p.to_transaction_id),
		(tid(&v[0]), tid(&v[1]))
	);
	for (i, acc, n) in [(0, a, -1250), (1, b, 1250)] {
		assert_eq!(v[i]["transaction"]["fxRateSource"], "identity");
		assert_eq!(v[i]["transaction"]["amountMinor"], n);
		assert_eq!(v[i]["transaction"]["baseAmountMinor"], n);
		assert!(v[i]["lines"][0]["envelopeId"].is_null());
		f.balance(acc, n).await
	}
	assert_eq!(
		f.events(),
		[
			Change(k, Some(a), Some(202603)),
			Change(k, Some(b), Some(202603))
		]
	);
	f.check().await;
}
#[tokio::test]
async fn a_same_entity_transfer_nets_to_exactly_zero_in_base() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let eur = f.account("EUR").await;
	f.rate("GBP", "0.8").await;
	let v = f.pair(receipt(usd, eur, 800, 700)).await;
	zero_sum(&v);
	assert_eq!(v[0]["transaction"]["fxRateSource"], "market");
	assert_eq!(v[0]["transaction"]["baseAmountMinor"], -640);
	assert_eq!(v[1]["transaction"]["fxRateSource"], "implied");
	assert_eq!(
		v[1]["transaction"]["fxRateDate"],
		json!(dt(DATE).to_rfc3339())
	);
	f.check().await;
}
#[tokio::test]
async fn a_base_currency_leg_is_identity_and_the_other_is_implied() {
	let f = Fixture::new().await;
	let a = f.a;
	let usd = f.account("USD").await;
	for (input, i, j) in [
		(receipt(a, usd, 1000, 800), 0, 1),
		(receipt(usd, a, 800, 1000), 1, 0),
	] {
		let v = f.pair(input).await;
		zero_sum(&v);
		assert_eq!(v[i]["transaction"]["fxRateSource"], "identity");
		assert_eq!(v[i]["transaction"]["fxRate"], "1");
		assert_eq!(v[j]["transaction"]["fxRateSource"], "implied");
		assert_eq!(v[j]["transaction"]["fxRate"], "1.25");
		assert_eq!(v[0]["transaction"]["baseAmountMinor"], -1000)
	}
	f.check().await;
}
#[tokio::test]
async fn market_conversion_fills_a_missing_destination_amount() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let eur = f.account("EUR").await;
	f.rate("EUR", "0.9").await;
	f.rate("GBP", "0.8").await;
	let v = f
		.pair(with(
			movement(usd, eur, 1000),
			json!({"useMarketRate":true}),
		))
		.await;
	zero_sum(&v);
	assert_eq!(v[1]["transaction"]["amountMinor"], 900);
	f.check().await;
}
#[tokio::test]
async fn jpy_and_kwd_keep_their_minor_unit_exponents_exact() {
	let f = Fixture::new().await;
	let yen = f.account("JPY").await;
	let kwd = f.account("KWD").await;
	f.rate("JPY", "150").await;
	f.rate("GBP", "0.8").await;
	let v = f.pair(receipt(yen, kwd, 10000, 1000)).await;
	zero_sum(&v);
	assert_eq!(v[0]["transaction"]["baseAmountMinor"], -5333);
	assert_eq!(v[1]["transaction"]["fxRate"], "53.33");
	f.check().await;
}
#[tokio::test]
async fn different_entities_convert_each_leg_into_its_own_base() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let other = entity(f.db(), f.user, "USD").await;
	let eur = bank(f.db(), other, "EUR", true).await;
	f.rate("EUR", "0.5").await;
	let v = f.pair(receipt(a, eur, 700, 500)).await;
	for (i, book, base, source) in [(0, k, -700, "identity"), (1, other, 1000, "market")] {
		assert_eq!(v[i]["transaction"]["entityId"], json!(book));
		assert_eq!(v[i]["transaction"]["baseAmountMinor"], base);
		assert_eq!(v[i]["transaction"]["fxRateSource"], source)
	}
	f.balance(a, -700).await;
	f.balance(eur, 500).await;
	f.check().await;
}
#[tokio::test]
async fn missing_market_data_rolls_the_whole_write_back() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let eur = f.account("EUR").await;
	f.err(
		T,
		"createTransfer",
		with(movement(usd, eur, 1000), json!({"useMarketRate":true})),
		FX,
	)
	.await;
	assert!(Transaction::query().all(f.db()).await.unwrap().is_empty());
	assert!(Transfer::query().all(f.db()).await.unwrap().is_empty());
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn positive_safe_source_and_destination_amounts_are_required() {
	let f = Fixture::new().await;
	let a = f.a;
	let usd = f.account("USD").await;
	for n in [0, -1, -MAX, MAX + 1] {
		f.bad("createTransfer", receipt(a, usd, n, 100)).await;
		f.bad("createTransfer", receipt(a, usd, 100, n)).await
	}
	assert!(Transfer::query().all(f.db()).await.unwrap().is_empty());
	f.balance(a, 0).await;
	f.check().await;
}
#[tokio::test]
async fn the_same_account_foreign_owners_and_valuations_are_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	f.bad("createTransfer", movement(a, a, 100)).await;
	let other = entity(f.db(), owner(f.db()).await, "GBP").await;
	let foreign = bank(f.db(), other, "GBP", true).await;
	f.err(T, "createTransfer", movement(a, foreign, 100), DENIED)
		.await;
	let mut val = f.acc(b).await;
	val.balance_source = "valuations".into();
	val.save(f.db()).await.unwrap();
	f.err(T, "createTransfer", movement(b, a, 100), "StateError")
		.await;
	f.check().await;
}
#[tokio::test]
async fn closed_accounts_and_archived_entities_reject_transfers() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let mut closed = f.acc(b).await;
	closed.closed_at = Some(dt("2026-01-01"));
	closed.save(f.db()).await.unwrap();
	for v in [movement(a, b, 100), movement(b, a, 100)] {
		f.bad("createTransfer", v).await
	}
	// A live source cannot send into an account of an archived budget.
	let (_, archived) = f.archived_book().await;
	f.bad("createTransfer", movement(a, archived, 100)).await;
	assert!(f.rows(a).await.is_empty());
	f.check().await;
}
#[tokio::test]
async fn an_envelope_is_allowed_only_when_money_leaves_the_plan() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let env = f.env;
	let off = bank(f.db(), k, "GBP", false).await;
	let off_from = bank(f.db(), k, "GBP", false).await;
	let other = entity(f.db(), f.user, "USD").await;
	let foreign = bank(f.db(), other, "USD", true).await;
	for input in [movement(a, off, 400), receipt(a, foreign, 400, 500)] {
		let v = f.pair(with(input, json!({"envelopeId":env}))).await;
		for i in 0..2 {
			assert_eq!(v[i]["lines"].as_array().unwrap().len(), 1);
		}
		assert_eq!(v[0]["lines"][0]["envelopeId"], json!(env));
		assert!(v[1]["lines"][0]["envelopeId"].is_null())
	}
	// On-budget to on-budget, and off-budget to off-budget.
	for input in [movement(a, b, 400), movement(off_from, off, 400)] {
		f.bad("createTransfer", with(input, json!({"envelopeId":env})))
			.await
	}
	f.err(
		T,
		"createTransfer",
		with(
			movement(a, off, 400),
			json!({"envelopeId":envelope(f.db(),other).await}),
		),
		DENIED,
	)
	.await;
	f.check().await;
}
#[tokio::test]
async fn a_transfer_dated_after_both_entities_today_is_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let other = entity(f.db(), f.user, "GBP").await;
	let far = bank(f.db(), other, "GBP", true).await;
	for (book, zone) in [(k, "Pacific/Kiritimati"), (other, "Pacific/Honolulu")] {
		let mut e = Entity::query()
			.filter(|e| e.id.eq(book))
			.one(f.db())
			.await
			.unwrap();
		e.time_zone = zone.into();
		e.save(f.db()).await.unwrap()
	}
	let east = dt(&jiff::Timestamp::now()
		.in_tz("Pacific/Kiritimati")
		.unwrap()
		.date()
		.to_string());
	let west = dt(&jiff::Timestamp::now()
		.in_tz("Pacific/Honolulu")
		.unwrap()
		.date()
		.to_string());
	assert!(east > west);
	f.bad(
		"createTransfer",
		with(movement(a, far, 100), json!({"date":east+Days::new(1)})),
	)
	.await;
	f.check().await;
}
#[tokio::test]
async fn a_caller_transaction_publishes_only_after_it_commits() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	f.rollback("createTransfer", movement(a, b, 1000)).await;
	assert!(f.rows(a).await.is_empty());
	assert!(f.rows(b).await.is_empty());
	assert!(Transfer::query().all(f.db()).await.unwrap().is_empty());
	f.balance(a, 0).await;
	f.balance(b, 0).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn twenty_sequential_creates_leave_the_exact_balances() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	join_all((0..20).map(|_| f.pair(movement(a, b, 100)))).await;
	assert_eq!(f.rows(a).await.len(), 20);
	assert_eq!(f.rows(b).await.len(), 20);
	assert_eq!(Transfer::query().all(f.db()).await.unwrap().len(), 20);
	f.balance(a, -2000).await;
	f.balance(b, 2000).await;
	f.check().await;
}
#[tokio::test]
async fn a_metadata_edit_keeps_stored_fx_and_stable_row_ids() {
	let f = Fixture::new().await;
	let x = f.account("USD").await;
	let y = f.account("USD").await;
	f.rate("GBP", "0.8").await;
	let input = movement(x, y, 1000);
	let p = f.pair(input.clone()).await;
	f.clear_rates().await;
	let v = f
		.tx(
			"updateTransfer",
			change(&p, with(input, json!({"memo":"Edited memo"}))),
		)
		.await;
	zero_sum(&v);
	for i in 0..2 {
		same_money(&p[i], &v[i]);
		assert_eq!(v[i]["transaction"]["memo"], "Edited memo")
	}
	assert_eq!(v[0]["transaction"]["fxRateSource"], "market");
	assert_eq!(v[1]["transaction"]["fxRateSource"], "implied");
	assert_eq!(v[0]["transaction"]["baseAmountMinor"], -800);
	f.balance(x, -1000).await;
	f.balance(y, 1000).await;
	f.check().await;
}
#[tokio::test]
async fn an_amount_change_re_prices_both_legs_coherently() {
	let f = Fixture::new().await;
	let x = f.account("USD").await;
	let y = f.account("USD").await;
	f.rate("GBP", "0.8").await;
	let p = f.pair(movement(x, y, 1000)).await;
	f.clear_rates().await;
	f.rate("GBP", "0.9").await;
	let v = f
		.tx("updateTransfer", change(&p, movement(x, y, 2000)))
		.await;
	zero_sum(&v);
	assert_eq!(v[0]["transaction"]["baseAmountMinor"], -1800);
	assert_eq!(v[0]["transaction"]["fxRate"], "0.9");
	assert_eq!(v[0]["transaction"]["fxRateSource"], "market");
	assert_eq!(v[1]["transaction"]["fxRateSource"], "implied");
	f.balance(x, -2000).await;
	f.balance(y, 2000).await;
	f.check().await;
}
#[tokio::test]
async fn a_source_destination_swap_keeps_the_leg_and_link_ids() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 1000)).await;
	f.events();
	let v = f
		.tx("updateTransfer", change(&p, movement(b, a, 1000)))
		.await;
	assert_eq!(transfer(&p), transfer(&v));
	for (i, acc, n) in [(0, b, -1000), (1, a, 1000)] {
		assert_eq!(tid(&p[i]), tid(&v[i]));
		assert_eq!(v[i]["transaction"]["accountId"], json!(acc));
		assert_eq!(v[i]["transaction"]["amountMinor"], n);
		f.balance(acc, n).await
	}
	assert_eq!(f.events().len(), 4);
	f.check().await;
}
#[tokio::test]
async fn moving_the_legs_changes_entity_balances_and_events() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let p = f.pair(movement(a, b, 700)).await;
	let other = entity(f.db(), f.user, "USD").await;
	let x = bank(f.db(), other, "USD", true).await;
	let y = bank(f.db(), other, "USD", true).await;
	let mut rx = CHANGES.subscribe();
	let v = f
		.tx("updateTransfer", change(&p, movement(x, y, 900)))
		.await;
	zero_sum(&v);
	for (i, n) in [(0, -900), (1, 900)] {
		assert_eq!(v[i]["transaction"]["entityId"], json!(other));
		assert_eq!(v[i]["transaction"]["amountMinor"], n);
		assert_eq!(v[i]["transaction"]["baseAmountMinor"], n);
	}
	for (acc, n) in [(a, 0), (b, 0), (x, -900), (y, 900)] {
		f.balance(acc, n).await
	}
	let mut books = HashSet::new();
	let mut seen = HashSet::new();
	while let Ok(c) = rx.try_recv() {
		if [k, other].contains(&c.0) {
			books.insert(c.0);
			seen.insert(c.1.unwrap());
		}
	}
	assert_eq!(books, HashSet::from([k, other]));
	assert_eq!(seen, HashSet::from([a, b, x, y]));
	f.check().await;
}
#[tokio::test]
async fn an_envelope_only_edit_keeps_the_stored_fx_and_updates_one_line() {
	let f = Fixture::new().await;
	let k = f.k;
	let env = f.env;
	let x = f.account("USD").await;
	let y = bank(f.db(), k, "EUR", false).await;
	f.rate("GBP", "0.8").await;
	let p = f.pair(receipt(x, y, 1000, 900)).await;
	f.clear_rates().await;
	let v = f
		.tx(
			"updateTransfer",
			change(&p, with(movement(x, y, 1000), json!({"envelopeId":env}))),
		)
		.await;
	zero_sum(&v);
	for i in 0..2 {
		assert_eq!(v[i]["lines"].as_array().unwrap().len(), 1);
	}
	assert_eq!(v[0]["lines"][0]["envelopeId"], json!(env));
	assert!(v[1]["lines"][0]["envelopeId"].is_null());
	assert_eq!(v[0]["transaction"]["baseAmountMinor"], -800);
	assert_eq!(v[0]["transaction"]["fxRate"], "0.8");
	assert_eq!(v[0]["transaction"]["fxRateSource"], "market");
	assert_eq!(v[1]["transaction"]["baseAmountMinor"], 800);
	assert_eq!(v[1]["transaction"]["fxRateSource"], "implied");
	for i in 0..2 {
		assert_eq!(v[i]["transaction"]["fxRate"], p[i]["transaction"]["fxRate"]);
		assert_eq!(
			v[i]["transaction"]["fxRateSource"],
			p[i]["transaction"]["fxRateSource"]
		)
	}
	f.balance(x, -1000).await;
	f.balance(y, 900).await;
	f.check().await;
}
#[tokio::test]
async fn a_date_edit_notifies_both_old_and_new_months_for_both_legs() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let p = f.pair(movement(a, b, 1000)).await;
	f.events();
	f.tx(
		"updateTransfer",
		change(&p, with(movement(a, b, 1000), json!({"date":"2026-04-02"}))),
	)
	.await;
	let events = f.events();
	assert_eq!(events.len(), 4);
	for acc in [a, b] {
		for month in [202603, 202604] {
			assert!(events.contains(&Change(k, Some(acc), Some(month))))
		}
	}
	f.check().await;
}
#[tokio::test]
async fn same_currency_destination_must_match_the_source() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 1000)).await;
	f.bad("updateTransfer", change(&p, receipt(a, b, 1000, 900)))
		.await;
	f.check().await;
}
#[tokio::test]
async fn reconciled_legs_protect_money_and_allow_metadata_or_unlocking() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 1000)).await;
	let input = with(movement(a, b, 1000), json!({"status":"reconciled"}));
	f.bad("updateTransfer", change(&p, input.clone())).await;
	for (i, acc, n) in [(0, a, -1000), (1, b, 1000)] {
		f.tx(
			"update",
			edit(
				tid(&p[i]),
				with(entry(acc, n), json!({"status":"reconciled"})),
			),
		)
		.await;
	}
	f.bad(
		"updateTransfer",
		change(&p, with(input.clone(), json!({"fromAmountMinor":2000}))),
	)
	.await;
	let v = f
		.tx(
			"updateTransfer",
			change(&p, with(input, json!({"memo":"Still reconciled"}))),
		)
		.await;
	assert_eq!(v[0]["transaction"]["memo"], "Still reconciled");
	assert_eq!(v[0]["transaction"]["status"], "reconciled");
	let v = f
		.tx(
			"updateTransfer",
			change(&p, with(movement(a, b, 1000), json!({"status":"cleared"}))),
		)
		.await;
	for i in 0..2 {
		assert_eq!(v[i]["transaction"]["status"], "cleared")
	}
	f.balance(a, -1000).await;
	f.balance(b, 1000).await;
	f.check().await;
}
#[tokio::test]
async fn ledger_material_edits_bump_both_revisions_and_audit_both_legs() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	f.ledger().await;
	let p = f.pair(movement(a, b, 1000)).await;
	let v = f
		.tx("updateTransfer", change(&p, movement(a, b, 2000)))
		.await;
	let audits = f.audits().await;
	assert_eq!(audits.len(), 2);
	for i in 0..2 {
		assert_eq!(p[i]["transaction"]["revision"], 0);
		assert_eq!(v[i]["transaction"]["revision"], 1);
		let audit = audits
			.iter()
			.find(|x| x.subject_id == Some(tid(&p[i]).uuid()))
			.unwrap();
		assert_eq!(audit.action, "transactionEdited");
		let payload: Value = serde_json::from_str(&audit.payload_json).unwrap();
		assert_eq!(
			payload["before"]["transaction"]["amountMinor"],
			p[i]["transaction"]["amountMinor"]
		)
	}
	f.check().await;
}
#[tokio::test]
async fn a_period_lock_protects_material_transfer_edits() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	f.ledger().await;
	let feb = |n| with(movement(a, b, n), json!({"date":"2026-02-01"}));
	let p = f.pair(feb(1000)).await;
	// The lock falls strictly after the row's date.
	f.lock_on("2026-02-28").await;
	f.bad("updateTransfer", change(&p, feb(2000))).await;
	let v = f
		.tx(
			"updateTransfer",
			change(&p, with(feb(1000), json!({"memo":"Metadata is allowed"}))),
		)
		.await;
	assert_eq!(v[0]["transaction"]["memo"], "Metadata is allowed");
	assert_eq!(v[0]["transaction"]["revision"], 0);
	f.balance(a, -1000).await;
	f.balance(b, 1000).await;
	f.bad(
		"createTransfer",
		with(movement(a, b, 1000), json!({"date":"2026-02-20"})),
	)
	.await;
	f.check().await;
}
#[tokio::test]
async fn a_missing_rate_on_a_material_edit_rolls_the_old_legs_back() {
	let f = Fixture::new().await;
	let x = f.account("USD").await;
	let y = f.account("EUR").await;
	f.rate("GBP", "0.8").await;
	let p = f.pair(receipt(x, y, 1000, 900)).await;
	f.clear_rates().await;
	f.events();
	f.err(
		T,
		"updateTransfer",
		change(&p, receipt(x, y, 2000, 1800)),
		FX,
	)
	.await;
	for i in 0..2 {
		assert_eq!(f.get(tid(&p[i])).await, p[i])
	}
	f.balance(x, -1000).await;
	f.balance(y, 900).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_caller_rollback_keeps_the_old_legs_and_emits_nothing() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 1000)).await;
	f.rollback("updateTransfer", change(&p, movement(a, b, 2000)))
		.await;
	for i in 0..2 {
		assert_eq!(f.get(tid(&p[i])).await, p[i])
	}
	f.balance(a, -1000).await;
	f.balance(b, 1000).await;
	f.check().await;
}
#[tokio::test]
async fn sequential_edits_keep_one_coherent_pair_and_balance() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 1000)).await;
	let update = |n, s: &str| {
		f.call_as(
			f.user,
			T,
			"updateTransfer",
			change(&p, with(movement(a, b, n), json!({"memo":s}))),
		)
	};
	let (one, two) = tokio::join!(update(1100, "one"), update(1200, "two"));
	assert!(one.is_ok() && two.is_ok());
	let x = f.get(tid(&p[0])).await["transaction"].clone();
	let y = f.get(tid(&p[1])).await["transaction"].clone();
	assert_eq!(x["amountMinor"], -y["amountMinor"].as_i64().unwrap());
	assert_eq!(x["memo"], y["memo"]);
	assert_eq!(Transfer::query().all(f.db()).await.unwrap().len(), 1);
	f.balance(a, x["amountMinor"].as_i64().unwrap()).await;
	f.balance(b, y["amountMinor"].as_i64().unwrap()).await;
	f.check().await;
}
#[tokio::test]
async fn an_update_and_a_delete_of_one_transfer_in_either_order_leave_no_orphan_leg() {
	for delete_first in [false, true] {
		let f = Fixture::new().await;
		let a = f.a;
		let b = f.b;
		let p = f.pair(movement(a, b, 1000)).await;
		let update = || {
			f.call_as(
				f.user,
				T,
				"updateTransfer",
				change(&p, movement(a, b, 1100)),
			)
		};
		let delete = || f.call_as(f.user, T, "delete", txid(tid(&p[1])));
		let (x, y) = if delete_first {
			let y = delete().await;
			(update().await, y)
		} else {
			let x = update().await;
			(x, delete().await)
		};
		assert!(y.is_ok());
		if delete_first {
			// The update lost: its transfer is gone.
			assert_eq!(x.unwrap_err().code, GONE);
		} else {
			assert!(x.is_ok());
		}
		assert!(Transaction::query().all(f.db()).await.unwrap().is_empty());
		assert!(Transfer::query().all(f.db()).await.unwrap().is_empty());
		f.balance(a, 0).await;
		f.balance(b, 0).await;
		f.check().await;
	}
}
