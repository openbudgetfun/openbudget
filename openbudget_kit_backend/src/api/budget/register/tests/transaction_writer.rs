use super::*;
#[tokio::test]
async fn writes_the_header_lines_and_cached_balance_exactly() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let t = f
		.add(with(
			split(a, -1250, &[-500, -750]),
			json!({"description":"Groceries"}),
		))
		.await;
	assert_eq!(t["transaction"]["amountMinor"], -1250);
	assert_eq!(t["transaction"]["baseAmountMinor"], -1250);
	assert_eq!(t["transaction"]["fxRate"], "1");
	assert_eq!(t["transaction"]["fxRateSource"], "identity");
	assert_eq!(t["accountCurrencyCode"], "GBP");
	assert_eq!(bases(&t), [-500, -750]);
	for (i, n) in [-500, -750].into_iter().enumerate() {
		assert_eq!(t["lines"][i]["amountMinor"], n);
		assert_eq!(t["lines"][i]["sortOrder"], i)
	}
	f.balance(a, -1250).await;
	assert_eq!(f.events(), [Change(k, Some(a), Some(202603))]);
	f.check().await;
}
#[tokio::test]
async fn empty_lines_become_one_line_for_the_whole_amount() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f.add(entry(a, 4200)).await;
	assert_eq!(bases(&t), [4200]);
	assert_eq!(t["lines"][0]["amountMinor"], 4200);
	assert!(t["lines"][0]["envelopeId"].is_null());
	f.check().await;
}
#[tokio::test]
async fn a_manual_rate_is_stored_as_manual_with_its_exact_base() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let t = f.add(priced(usd, 3333, "0.8")).await;
	assert_eq!(t["transaction"]["fxRate"], "0.8");
	assert_eq!(t["transaction"]["fxRateSource"], "manual");
	assert_eq!(t["transaction"]["fxRateDate"], dt(DATE).to_rfc3339());
	assert_eq!(t["transaction"]["baseAmountMinor"], 2666);
	f.balance(usd, 3333).await;
	f.check().await;
}
#[tokio::test]
async fn a_missing_market_rate_throws_with_every_field_and_writes_nothing() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let e = f
		.call_as(f.user, T, "create", entry(usd, 1000))
		.await
		.unwrap_err();
	assert_eq!(e.code, FX);
	let details = e.details.as_ref().unwrap();
	assert_eq!(details["fromCurrencyCode"], "USD");
	assert_eq!(details["toCurrencyCode"], "GBP");
	assert_eq!(details["date"], "2026-03-10T00:00:00.000Z");
	assert!(!e.message.is_empty());
	// The body carries the earlier server's exception fields at top level.
	let body = axum::response::IntoResponse::into_response(e.clone()).into_body();
	let body: Value =
		serde_json::from_slice(&axum::body::to_bytes(body, usize::MAX).await.unwrap()).unwrap();
	assert_eq!(
		body,
		json!({"className":FX,"code":FX,"message":"Exchange rate not available","fromCurrencyCode":"USD","toCurrencyCode":"GBP","date":"2026-03-10T00:00:00.000Z"})
	);
	assert!(f.rows(usd).await.is_empty());
	f.balance(usd, 0).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_missing_market_rate_asks_for_that_day_to_be_filled() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	f.err(T, "create", entry(usd, 1000), FX).await;
	let key = ("backfill".to_owned(), "2026-03-10".to_owned());
	assert!(f.state.fx_cache.read().unwrap().contains_key(&key));
	// A rejected import row asks too, while the rest of the import commits.
	let day = "2026-03-09";
	let imported = f
		.tx(
			"importRows",
			import(usd, json!([with(row(-100), json!({"date":day}))])),
		)
		.await;
	assert_eq!(imported["errors"].as_array().unwrap().len(), 1);
	let key = ("backfill".to_owned(), day.to_owned());
	assert!(f.state.fx_cache.read().unwrap().contains_key(&key));
	f.check().await;
}
#[tokio::test]
async fn same_currency_identity_wins_even_when_a_manual_rate_is_supplied() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f.add(priced(a, 100, "2")).await;
	assert_eq!(t["transaction"]["fxRate"], "1");
	assert_eq!(t["transaction"]["fxRateSource"], "identity");
	assert_eq!(t["transaction"]["baseAmountMinor"], 100);
	f.check().await;
}
#[tokio::test]
async fn a_caller_transaction_resolves_rates_in_its_own_snapshot() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let v = entry(usd, 5000);
	let mut r = Register::start(&f.state, f.user, T, "create", &v)
		.await
		.unwrap();
	rate(&r.tx, "USD", "1").await;
	rate(&r.tx, "GBP", "0.8").await;
	let t = r.write("create", &v).await.unwrap();
	assert_eq!(t["transaction"]["fxRate"], "0.8");
	assert_eq!(t["transaction"]["baseAmountMinor"], 4000);
	r.finish().await.unwrap();
	assert_eq!(f.events().len(), 1);
	f.check().await;
}
#[tokio::test]
async fn the_payee_rule_fills_only_the_no_envelope_single_outflow() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let env = f.env;
	let p = f.payee("Shop").await;
	f.rule(&p).await;
	let other = envelope(f.db(), k).await;
	for (n, lines, want) in [
		(-500, json!([]), json!(env)),
		(-500, json!([coded(-500, other)]), json!(other)),
		(500, json!([]), Value::Null),
		(
			-500,
			json!([{"amountMinor":-100},{"amountMinor":-400}]),
			Value::Null,
		),
	] {
		let t = f.add(with(paid(a, &p, n), json!({"lines":lines}))).await;
		assert_eq!(t["lines"][0]["envelopeId"], want)
	}
	f.check().await;
}
#[tokio::test]
async fn sequential_payee_names_upsert_on_entity_and_name_without_duplicates() {
	let f = Fixture::new().await;
	let a = f.a;
	join_all((0..10).map(|_| f.add(with(entry(a, 100), json!({"payeeName":"Cafe"}))))).await;
	let v = f.payees().await;
	let [p] = v.as_array().unwrap().as_slice() else {
		panic!("one payee: {v}")
	};
	assert_eq!(p["name"], "Cafe");
	assert_eq!(f.rows(a).await.len(), 10);
	f.check().await;
}
#[tokio::test]
async fn split_residue_lands_on_the_largest_absolute_line() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let t = f
		.add(with(
			split(usd, -100, &[-33, -33, -34]),
			json!({"fxRate":"0.8"}),
		))
		.await;
	assert_eq!(bases(&t), [-26, -26, -28]);
	assert_eq!(t["transaction"]["baseAmountMinor"], -80);
	f.check().await;
}
#[tokio::test]
async fn jpy_and_kwd_splits_keep_the_base_sum_exact() {
	let f = Fixture::new().await;
	for (ccy, rate, total) in [("JPY", "0.005", 500), ("KWD", "2.555", 256)] {
		let acc = f.account(ccy).await;
		let t = f
			.add(with(
				split(acc, 1000, &[333, 333, 334]),
				json!({"fxRate":rate}),
			))
			.await;
		assert_eq!(t["transaction"]["baseAmountMinor"], total);
		assert_eq!(bases(&t).iter().sum::<i64>(), total);
		if ccy == "KWD" {
			assert_eq!(bases(&t), [85, 85, 86])
		}
	}
	f.check().await;
}
#[tokio::test]
async fn a_wrong_line_sum_is_rejected_before_any_row_is_written() {
	let f = Fixture::new().await;
	let a = f.a;
	f.bad("create", split(a, -200, &[-100, -101])).await;
	assert!(f.rows(a).await.is_empty());
	f.balance(a, 0).await;
	f.check().await;
}
#[tokio::test]
async fn cross_entity_envelopes_ledger_accounts_and_accounts_are_forbidden() {
	let f = Fixture::new().await;
	let a = f.a;
	let other = entity(f.db(), owner(f.db()).await, "GBP").await;
	let foreign = envelope(f.db(), other).await;
	let p = NewPayee {
		entity_id: other,
		name: "Other".into(),
	}
	.insert(f.db())
	.await
	.unwrap();
	f.ledger().await;
	let ledger = ledger_account(&f, other, "6100", false).await;
	for input in [
		with(entry(a, -100), json!({"lines":[coded(-100,foreign)]})),
		with(
			entry(a, -100),
			json!({"lines":[{"amountMinor":-100,"ledgerAccountId":ledger}]}),
		),
		paid(a, &json!(p.id), -100),
		entry(bank(f.db(), other, "GBP", true).await, -100),
	] {
		f.err(T, "create", input, DENIED).await
	}
	f.check().await;
}
#[tokio::test]
async fn off_budget_envelopes_and_envelope_mode_ledger_coding_are_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let env = f.env;
	let off = bank(f.db(), k, "GBP", false).await;
	f.bad(
		"create",
		with(entry(off, -100), json!({"lines":[coded(-100,env)]})),
	)
	.await;
	let ledger = ledger_account(&f, k, "6100", false).await;
	f.bad(
		"create",
		with(
			entry(a, -100),
			json!({"lines":[{"amountMinor":-100,"ledgerAccountId":ledger}]}),
		),
	)
	.await;
	let mut val = f.acc(b).await;
	val.balance_source = "valuations".into();
	val.save(f.db()).await.unwrap();
	f.err(T, "create", entry(b, 100), "StateError").await;
	f.check().await;
}
#[tokio::test]
async fn tax_business_use_and_sales_tax_line_rules_are_enforced() {
	let f = Fixture::new().await;
	let a = f.a;
	let env = f.env;
	for data in [
		json!({"businessUsePercent":101}),
		json!({"businessUsePercent":-1}),
		json!({"salesTaxMinor":20}),
		json!({"salesTaxMinor":-101}),
		json!({"taxCategoryCode":"not.a.code"}),
	] {
		f.bad(
			"create",
			with(
				entry(a, -100),
				json!({"lines":[with(coded(-100,env),data)]}),
			),
		)
		.await
	}
	let l = with(
		coded(-120, env),
		json!({"salesTaxMinor":-20,"businessUsePercent":100,"taxCategoryCode":"gb.ind.out_of_scope"}),
	);
	let t = f.add(with(entry(a, -120), json!({"lines":[l]}))).await;
	assert_eq!(t["lines"][0]["salesTaxMinor"], -20);
	assert_eq!(t["lines"][0]["taxCategoryCode"], "gb.ind.out_of_scope");
	f.check().await;
}
#[tokio::test]
async fn invalid_civil_dates_and_dates_beyond_tomorrow_are_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	let after_tomorrow = f.today_plus(2).await;
	for date in ["2026-03-10T00:00:00", after_tomorrow.as_str()] {
		f.bad("create", with(entry(a, 1), json!({"date":date})))
			.await
	}
	// Tomorrow in the entity's own zone is the last day it accepts.
	let tomorrow = f.today_plus(1).await;
	f.add(with(entry(a, 1), json!({"date":tomorrow}))).await;
	f.check().await;
}
#[tokio::test]
async fn closed_accounts_reject_new_transactions() {
	let f = Fixture::new().await;
	let a = f.a;
	let mut acc = f.acc(a).await;
	acc.closed_at = Some(dt(DATE));
	acc.save(f.db()).await.unwrap();
	f.bad("create", entry(a, 100)).await;
	f.check().await;
}
#[tokio::test]
async fn a_ledger_account_cannot_code_to_itself_or_be_archived() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	f.ledger().await;
	let own = ledger_account(&f, k, "6100", false).await;
	let archived = ledger_account(&f, k, "6200", true).await;
	let mut acc = f.acc(a).await;
	acc.ledger_account_id = Some(own);
	acc.save(f.db()).await.unwrap();
	for code in [own, archived] {
		f.bad(
			"create",
			with(
				entry(a, -100),
				json!({"lines":[{"amountMinor":-100,"ledgerAccountId":code}]}),
			),
		)
		.await
	}
	f.check().await;
}
#[tokio::test]
async fn amounts_outside_the_safe_minor_unit_range_are_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	f.bad("create", entry(a, MAX + 1)).await;
	f.bad("create", split(a, MAX, &[MAX + 1, -1])).await;
	f.check().await;
}
#[tokio::test]
async fn the_ledger_period_lock_rejects_entries_on_or_before_the_lock() {
	let f = Fixture::new().await;
	let a = f.a;
	f.lock().await;
	f.bad("create", entry(a, 100)).await;
	let t = f
		.add(with(entry(a, 100), json!({"date":"2026-03-11"})))
		.await;
	assert_eq!(t["transaction"]["date"], dt("2026-03-11").to_rfc3339());
	f.check().await;
}
#[tokio::test]
async fn a_memo_only_edit_preserves_the_stored_market_rate() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	f.rate("GBP", "0.8").await;
	let t = f.add(entry(usd, 10000)).await;
	f.clear_rates().await;
	f.rate("GBP", "0.9").await;
	let v = f
		.tx(
			"update",
			edit(
				tid(&t),
				with(entry(usd, 10000), json!({"memo":"Edited memo"})),
			),
		)
		.await;
	same_money(&t, &v);
	assert_eq!(v["transaction"]["memo"], "Edited memo");
	assert_eq!(v["transaction"]["baseAmountMinor"], 8000);
	f.balance(usd, 10000).await;
	f.check().await;
}
#[tokio::test]
async fn a_money_edit_re_resolves_the_market_rate() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	f.rate("GBP", "0.8").await;
	let t = f.add(entry(usd, 10000)).await;
	assert_eq!(t["transaction"]["baseAmountMinor"], 8000);
	f.clear_rates().await;
	f.rate("GBP", "0.9").await;
	let v = f.tx("update", edit(tid(&t), entry(usd, 11000))).await;
	assert_eq!(v["transaction"]["fxRate"], "0.9");
	assert_eq!(v["transaction"]["fxRateSource"], "market");
	assert_eq!(v["transaction"]["baseAmountMinor"], 9900);
	f.balance(usd, 11000).await;
	f.check().await;
}
#[tokio::test]
async fn moves_the_exact_old_and_new_deltas_between_accounts() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let t = tid(&f.add(entry(a, -300)).await);
	let v = f.tx("update", edit(t, entry(b, -300))).await;
	assert_eq!(v["transaction"]["accountId"], json!(b));
	let mut closed = f.acc(a).await;
	closed.closed_at = Some(dt(DATE));
	closed.save(f.db()).await.unwrap();
	f.bad("update", edit(t, entry(a, -300))).await;
	f.balance(a, 0).await;
	f.balance(b, -300).await;
	f.check().await;
}
#[tokio::test]
async fn cannot_move_to_an_account_in_another_entity() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = tid(&f.add(entry(a, -300)).await);
	for (u, code) in [(owner(f.db()).await, DENIED), (f.user, BAD)] {
		let other = entity(f.db(), u, "GBP").await;
		let target = bank(f.db(), other, "GBP", true).await;
		f.err(T, "update", edit(t, entry(target, -300)), code).await;
		f.balance(target, 0).await
	}
	f.check().await;
}
#[tokio::test]
async fn a_reconciled_row_permits_metadata_and_protects_money() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let t = tid(&f.add(entry(a, -500)).await);
	let r = f
		.tx(
			"update",
			edit(t, with(entry(a, -500), json!({"status":"reconciled"}))),
		)
		.await;
	assert_eq!(r["transaction"]["status"], "reconciled");
	for v in [
		entry(a, -600),
		entry(b, -500),
		with(entry(a, -500), json!({"date":"2026-03-11"})),
		split(a, -500, &[-250, -250]),
	] {
		f.bad("update", edit(t, v)).await
	}
	let v = f
		.tx(
			"update",
			edit(
				t,
				with(
					entry(a, -500),
					json!({"status":"cleared","flag":"blue","memo":"Checked","description":"Updated"}),
				),
			),
		)
		.await;
	for (key, s) in [
		("status", "cleared"),
		("flag", "blue"),
		("memo", "Checked"),
		("description", "Updated"),
	] {
		assert_eq!(v["transaction"][key], s)
	}
	f.balance(a, -500).await;
	f.check().await;
}
#[tokio::test]
async fn a_transfer_leg_rejects_account_and_amount_changes() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 400)).await;
	let t = tid(&p[0]);
	for v in [
		entry(a, -500),
		entry(b, -400),
		split(a, -400, &[-100, -300]),
	] {
		f.bad("update", edit(t, v)).await
	}
	let v = f
		.tx(
			"update",
			edit(t, with(entry(a, -400), json!({"memo":"metadata ok"}))),
		)
		.await;
	assert_eq!(v["transaction"]["memo"], "metadata ok");
	f.check().await;
}
#[tokio::test]
async fn ledger_mode_revisions_and_audit_events_follow_material_edits() {
	let f = Fixture::new().await;
	let a = f.a;
	f.ledger().await;
	let t = f.add(entry(a, -100)).await;
	assert_eq!(t["transaction"]["revision"], 0);
	let key = tid(&t);
	// A lock strictly before the row leaves it editable.
	f.lock_on("2026-01-31").await;
	for (input, rev) in [
		(entry(a, -200), 1),
		(with(entry(a, -200), json!({"memo":"No revision"})), 1),
		(split(a, -200, &[-80, -120]), 2),
	] {
		let v = f.tx("update", edit(key, input)).await;
		assert_eq!(v["transaction"]["revision"], rev);
		let audits = f.audits().await;
		assert_eq!(audits.len(), rev);
		assert!(audits.iter().all(|x| x.action == "transactionEdited"));
		assert!(
			audits
				.iter()
				.any(|x| x.payload_json.contains("\"amountMinor\":-100")
					&& x.payload_json.contains("\"before\""))
		)
	}
	f.tx("delete", txid(key)).await;
	assert_eq!(
		f.audits()
			.await
			.iter()
			.filter(|x| x.action == "transactionDeleted")
			.count(),
		1
	);
	assert!(f.rows(a).await.is_empty());
	f.check().await;
}
#[tokio::test]
async fn the_period_lock_protects_updates_and_deletes_not_metadata() {
	let f = Fixture::new().await;
	let a = f.a;
	f.ledger().await;
	let key = tid(&f.add(entry(a, -100)).await);
	f.lock().await;
	f.bad("update", edit(key, entry(a, -200))).await;
	f.bad("delete", txid(key)).await;
	let v = f
		.tx(
			"update",
			edit(key, with(entry(a, -100), json!({"memo":"Allowed"}))),
		)
		.await;
	assert_eq!(v["transaction"]["memo"], "Allowed");
	f.check().await;
}
#[tokio::test]
async fn a_line_only_edit_keeps_the_stored_market_rate_when_history_disappears() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	f.rate("GBP", "0.8").await;
	let t = f.add(entry(usd, -10000)).await;
	f.clear_rates().await;
	let v = f
		.tx("update", edit(tid(&t), split(usd, -10000, &[-4000, -6000])))
		.await;
	assert_eq!(v["transaction"]["fxRate"], "0.8");
	assert_eq!(v["transaction"]["fxRateDate"], dt(DATE).to_rfc3339());
	assert_eq!(v["transaction"]["fxRateSource"], "market");
	assert_eq!(v["transaction"]["baseAmountMinor"], -8000);
	assert_eq!(bases(&v), [-3200, -4800]);
	f.check().await;
}
#[tokio::test]
async fn a_line_only_edit_keeps_an_existing_manual_rate() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let t = f.add(priced(usd, -10000, "0.8")).await;
	assert_eq!(t["transaction"]["fxRateSource"], "manual");
	assert_eq!(t["transaction"]["baseAmountMinor"], -8000);
	let v = f
		.tx("update", edit(tid(&t), split(usd, -10000, &[-4000, -6000])))
		.await;
	assert_eq!(v["transaction"]["fxRate"], "0.8");
	assert_eq!(v["transaction"]["fxRateDate"], dt(DATE).to_rfc3339());
	assert_eq!(v["transaction"]["fxRateSource"], "manual");
	assert_eq!(v["transaction"]["baseAmountMinor"], -8000);
	assert_eq!(bases(&v), [-3200, -4800]);
	f.check().await;
}
#[tokio::test]
async fn equal_rate_representations_are_not_a_money_change_even_reconciled() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let t = f
		.add(with(
			priced(usd, -10000, "0.8"),
			json!({"status":"reconciled"}),
		))
		.await;
	let v = f
		.tx(
			"update",
			edit(
				tid(&t),
				with(
					priced(usd, -10000, "0.80"),
					json!({"status":"reconciled","memo":"Equal rate"}),
				),
			),
		)
		.await;
	same_money(&t, &v);
	assert_eq!(v["transaction"]["memo"], "Equal rate");
	f.check().await;
}
#[tokio::test]
async fn a_metadata_only_edit_survives_a_max_safe_balance_with_an_old_negative_row() {
	let f = Fixture::new().await;
	let a = f.a;
	f.add(entry(a, MAX)).await;
	let key = tid(&f.add(entry(a, -MAX)).await);
	f.add(entry(a, MAX)).await;
	let v = f
		.tx(
			"update",
			edit(key, with(entry(a, -MAX), json!({"memo":"Metadata"}))),
		)
		.await;
	assert_eq!(v["transaction"]["memo"], "Metadata");
	f.balance(a, MAX).await;
	f.check().await;
}
#[tokio::test]
async fn a_valid_money_edit_near_the_boundary_applies_one_net_delta() {
	let f = Fixture::new().await;
	let a = f.a;
	f.add(entry(a, MAX)).await;
	let key = tid(&f.add(entry(a, -1000)).await);
	f.add(entry(a, 990)).await;
	f.balance(a, MAX - 10).await;
	let v = f.tx("update", edit(key, entry(a, -990))).await;
	assert_eq!(v["transaction"]["amountMinor"], -990);
	f.balance(a, MAX).await;
	f.check().await;
}
#[tokio::test]
async fn a_net_delta_beyond_the_single_amount_bound_lands_on_a_valid_balance() {
	let f = Fixture::new().await;
	let a = f.a;
	let key = tid(&f.add(entry(a, -MAX)).await);
	f.balance(a, -MAX).await;
	f.tx("update", edit(key, entry(a, MAX))).await;
	f.balance(a, MAX).await;
	f.check().await;
}
#[tokio::test]
async fn a_true_overflow_rolls_back_the_header_lines_and_balance() {
	let f = Fixture::new().await;
	let a = f.a;
	f.add(entry(a, MAX)).await;
	let t = f.add(split(a, -1000, &[-400, -600])).await;
	f.events();
	f.bad("update", edit(tid(&t), entry(a, MAX))).await;
	assert_eq!(f.get(tid(&t)).await, t);
	f.balance(a, MAX - 1000).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_transfer_leg_rejects_date_and_line_changes_but_allows_metadata() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 400)).await;
	for (i, acc, n) in [(0, a, -400), (1, b, 400)] {
		f.bad(
			"update",
			edit(
				tid(&p[i]),
				with(entry(acc, n), json!({"date":"2026-03-11"})),
			),
		)
		.await;
		f.bad("update", edit(tid(&p[i]), split(acc, n, &[n / 2, n / 2])))
			.await;
		let v = f
			.tx(
				"update",
				edit(tid(&p[i]), with(entry(acc, n), json!({"memo":"Allowed"}))),
			)
			.await;
		same_money(&p[i], &v);
		assert_eq!(v["transaction"]["memo"], "Allowed");
		f.balance(acc, n).await
	}
	f.check().await;
}
#[tokio::test]
async fn a_date_changing_edit_notifies_both_the_old_and_new_month() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let t = tid(&f.add(entry(a, -250)).await);
	f.events();
	f.tx(
		"update",
		edit(t, with(entry(a, -250), json!({"date":"2026-04-02"}))),
	)
	.await;
	assert_eq!(
		f.events(),
		[
			Change(k, Some(a), Some(202604)),
			Change(k, Some(a), Some(202603))
		]
	);
	f.check().await;
}
#[tokio::test]
async fn a_rolled_back_date_changing_edit_emits_nothing() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f.add(entry(a, -250)).await;
	f.rollback(
		"update",
		edit(tid(&t), with(entry(a, -250), json!({"date":"2026-04-02"}))),
	)
	.await;
	assert_eq!(f.get(tid(&t)).await, t);
	f.check().await;
}
#[tokio::test]
async fn replaces_the_split_with_the_same_validation_and_no_balance_move() {
	let f = Fixture::new().await;
	let a = f.a;
	let env = f.env;
	let key = tid(&f.add(entry(a, -1000)).await);
	let v = f
		.tx(
			"update",
			edit(
				key,
				with(
					entry(a, -1000),
					json!({"lines":[coded(-400,env),{"amountMinor":-600}]}),
				),
			),
		)
		.await;
	assert_eq!(v["lines"][0]["envelopeId"], json!(env));
	assert_eq!(bases(&v), [-400, -600]);
	f.balance(a, -1000).await;
	f.bad("update", edit(key, split(a, -1000, &[-400, -599])))
		.await;
	assert_eq!(f.get(key).await, v);
	f.check().await;
}
#[tokio::test]
async fn reverses_the_balance_and_cascades_lines() {
	let f = Fixture::new().await;
	let a = f.a;
	let key = tid(&f.add(split(a, -700, &[-300, -400])).await);
	f.tx("delete", txid(key)).await;
	f.balance(a, 0).await;
	assert!(f.rows(a).await.is_empty());
	assert!(
		TransactionLine::query()
			.all(f.db())
			.await
			.unwrap()
			.is_empty()
	);
	f.check().await;
}
#[tokio::test]
async fn deleting_a_seeded_transfer_leg_removes_both_legs_and_the_link() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let x = tid(&f.add(entry(a, -400)).await);
	let y = tid(&f.add(entry(b, 400)).await);
	NewTransfer {
		from_transaction_id: x,
		to_transaction_id: y,
	}
	.insert(f.db())
	.await
	.unwrap();
	f.tx("delete", txid(x)).await;
	assert!(Transfer::query().all(f.db()).await.unwrap().is_empty());
	assert!(Transaction::query().all(f.db()).await.unwrap().is_empty());
	f.balance(a, 0).await;
	f.balance(b, 0).await;
	assert_eq!(f.events().len(), 4);
	f.check().await;
}
#[tokio::test]
async fn a_reconciled_second_leg_rejects_deleting_the_pair() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let p = f.pair(movement(a, b, 400)).await;
	f.tx(
		"update",
		edit(
			tid(&p[1]),
			with(entry(b, 400), json!({"status":"reconciled"})),
		),
	)
	.await;
	f.bad("delete", txid(tid(&p[0]))).await;
	f.balance(a, -400).await;
	f.balance(b, 400).await;
	f.check().await;
}
#[tokio::test]
async fn a_reconciled_row_must_unlock_before_deletion() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f
		.add(with(entry(a, -100), json!({"status":"reconciled"})))
		.await;
	f.bad("delete", txid(tid(&t))).await;
	f.balance(a, -100).await;
	f.check().await;
}
#[tokio::test]
async fn an_overflow_rolls_back_the_header_lines_and_balance() {
	let f = Fixture::new().await;
	let a = f.a;
	f.add(entry(a, MAX - 10)).await;
	f.events();
	f.bad("create", entry(a, 100)).await;
	assert_eq!(f.rows(a).await.len(), 1);
	f.balance(a, MAX - 10).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_caller_transaction_only_emits_after_its_own_commit() {
	let f = Fixture::new().await;
	let a = f.a;
	let v = entry(a, 250);
	let mut r = Register::start(&f.state, f.user, T, "create", &v)
		.await
		.unwrap();
	r.write("create", &v).await.unwrap();
	assert!(f.events().is_empty());
	r.finish().await.unwrap();
	assert_eq!(f.events().len(), 1);
	f.balance(a, 250).await;
	f.check().await;
}
#[tokio::test]
async fn a_rolled_back_caller_transaction_writes_and_emits_nothing() {
	let f = Fixture::new().await;
	let a = f.a;
	f.rollback("create", entry(a, 250)).await;
	assert!(f.rows(a).await.is_empty());
	f.balance(a, 0).await;
	f.check().await;
}
#[tokio::test]
async fn twenty_sequential_creates_leave_the_exact_balance() {
	let f = Fixture::new().await;
	let a = f.a;
	join_all((0..20).map(|i| f.add(with(entry(a, 137), json!({"description":format!("Row {i}")}))))).await;
	assert_eq!(f.rows(a).await.len(), 20);
	f.balance(a, 2740).await;
	assert_eq!(f.events().len(), 20);
	f.check().await;
}
#[tokio::test]
async fn get_returns_the_view_and_rejects_another_user() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f.add(entry(a, -100)).await;
	assert_eq!(f.get(tid(&t)).await, t);
	assert_eq!(
		f.call_as(owner(f.db()).await, T, "get", txid(tid(&t)))
			.await
			.unwrap_err()
			.code,
		DENIED
	);
	f.check().await;
}
#[tokio::test]
async fn an_account_the_reports_value_rejects_posting_importing_and_reconciling() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	// Net worth values a manually kept property account; the register keeps
	// it out of movements, as the earlier server did for valuation accounts.
	let mut house = f.acc(b).await;
	house.kind = "property".into();
	house.balance_source = "manual".into();
	house.save(f.db()).await.unwrap();
	f.err(T, "create", entry(b, 100), "StateError").await;
	f.err(T, "createTransfer", movement(a, b, 100), "StateError")
		.await;
	f.err(T, "importRows", import(b, json!([row(1)])), "StateError")
		.await;
	f.bad("reconcile", rec(b, 0, false)).await;
	assert!(f.rows(b).await.is_empty());
	assert!(f.acc(b).await.reconciled_through_date.is_none());
	// A manually kept everyday account still takes movements.
	let mut cash = f.acc(a).await;
	cash.balance_source = "manual".into();
	cash.save(f.db()).await.unwrap();
	f.add(entry(a, 100)).await;
	f.check().await;
}
