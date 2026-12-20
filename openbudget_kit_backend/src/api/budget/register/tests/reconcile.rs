use super::*;
#[tokio::test]
async fn the_endpoint_requires_login_and_rejects_a_foreign_owner() {
	let f = Fixture::new().await;
	let a = f.a;
	anonymous(T, &["reconcile"]).await;
	assert_eq!(
		f.call_as(owner(f.db()).await, T, "reconcile", rec(a, 0, false))
			.await
			.unwrap_err()
			.code,
		DENIED
	);
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	f.check().await;
}
#[tokio::test]
async fn a_valuation_account_is_a_domain_validation_error() {
	let f = Fixture::new().await;
	let a = f.a;
	let mut val = f.acc(a).await;
	val.balance_source = "valuations".into();
	val.save(f.db()).await.unwrap();
	f.bad("reconcile", rec(a, 0, false)).await;
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	f.check().await;
}
#[tokio::test]
async fn each_entity_local_today_is_accepted_and_its_tomorrow_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	for zone in ["Pacific/Kiritimati", "Pacific/Honolulu"] {
		let mut e = f.book().await;
		e.time_zone = zone.into();
		e.save(f.db()).await.unwrap();
		let today = dt(&jiff::Timestamp::now()
			.in_tz(zone)
			.unwrap()
			.date()
			.to_string());
		let request = |d: Day| with(rec(a, 0, false), json!({"statementDate":d}));
		assert_eq!(
			f.tx("reconcile", request(today)).await["clearedBalanceMinor"],
			0
		);
		assert_eq!(f.acc(a).await.reconciled_through_date, Some(today));
		f.bad("reconcile", request(today + Days::new(1))).await;
	}
	f.check().await;
}
#[tokio::test]
async fn non_civil_and_pre_1900_statement_dates_are_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	for d in ["2026-03-10T00:00:00", "1899-12-31"] {
		f.bad(
			"reconcile",
			with(rec(a, 0, false), json!({"statementDate":d})),
		)
		.await;
	}
	f.check().await;
}
#[tokio::test]
async fn an_archived_entity_allows_a_preview_but_rejects_a_write() {
	let f = Fixture::new().await;
	let a = f.a;
	f.archive().await;
	let v = f.tx("reconcile", rec(a, 100, false)).await;
	assert_eq!(
		v,
		json!({"clearedBalanceMinor":0,"differenceMinor":100,"reconciledCount":0,"adjustmentTransactionId":null})
	);
	for args in [rec(a, 100, true), rec(a, 0, false)] {
		f.bad("reconcile", args).await
	}
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn cleared_and_reconciled_rows_through_the_inclusive_date_count() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let mut ids = vec![];
	for (d, n, s) in [
		(8, 500, "reconciled"),
		(9, -1000, "cleared"),
		(10, -2000, "cleared"),
		(11, -3000, "cleared"),
		(10, -4000, "uncleared"),
	] {
		ids.push(tid(&f
			.add(with(
				entry(a, n),
				json!({"date":format!("2026-03-{d:02}"),"status":s}),
			))
			.await))
	}
	f.events();
	let v = f.tx("reconcile", rec(a, -2500, false)).await;
	assert_eq!(
		v,
		json!({"clearedBalanceMinor":-2500,"differenceMinor":0,"adjustmentTransactionId":null,"reconciledCount":2})
	);
	for (t, status) in ids.into_iter().zip([
		"reconciled",
		"reconciled",
		"reconciled",
		"cleared",
		"uncleared",
	]) {
		assert_eq!(f.get(t).await["transaction"]["status"], status)
	}
	assert_eq!(f.events(), [Change(k, Some(a), Some(202603))]);
	assert_eq!(f.acc(a).await.reconciled_through_date, Some(dt(DATE)));
	f.check().await;
}
#[tokio::test]
async fn a_matching_statement_writes_no_adjustment_header() {
	let f = Fixture::new().await;
	let a = f.a;
	f.posted(a, -1000).await;
	let v = f.tx("reconcile", rec(a, -1000, true)).await;
	assert_eq!(
		v,
		json!({"clearedBalanceMinor":-1000,"differenceMinor":0,"adjustmentTransactionId":null,"reconciledCount":1})
	);
	assert_eq!(f.rows(a).await.len(), 1);
	assert_eq!(f.acc(a).await.reconciled_through_date, Some(dt(DATE)));
	f.balance(a, -1000).await;
	f.check().await;
}
#[tokio::test]
async fn a_non_zero_difference_without_an_adjustment_changes_nothing() {
	let f = Fixture::new().await;
	let a = f.a;
	let id = f.posted(a, -1000).await;
	let mut acc = f.acc(a).await;
	acc.reported_balance_minor = Some(-5000);
	acc.reported_balance_at = Some(dt(DATE));
	acc.save(f.db()).await.unwrap();
	let before = f.get(id).await;
	let acc = f.acc(a).await;
	f.events();
	assert_eq!(
		f.tx("reconcile", rec(a, -1200, false)).await,
		json!({"clearedBalanceMinor":-1000,"differenceMinor":-200,"adjustmentTransactionId":null,"reconciledCount":0})
	);
	assert_eq!(f.get(id).await, before);
	let after = f.acc(a).await;
	assert_eq!(acc.updated_at, after.updated_at);
	assert_eq!(after.reported_balance_minor, Some(-5000));
	assert_eq!(after.reconciled_through_date, None);
	assert_eq!(f.rows(a).await.len(), 1);
	assert!(f.events().is_empty());
	assert!(f.audits().await.is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_caller_rollback_leaves_rows_through_date_and_events_untouched() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f.posted(a, -1000).await;
	f.rollback("reconcile", rec(a, -500, true)).await;
	assert_eq!(f.rows(a).await.len(), 1);
	assert_eq!(f.get(t).await["transaction"]["status"], "cleared");
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	assert!(f.audits().await.is_empty());
	f.balance(a, -1000).await;
	f.check().await;
}
#[tokio::test]
async fn a_positive_difference_increases_the_cache_on_one_uncategorized_line() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let t = f.posted(a, -1000).await;
	f.events();
	let v = f.tx("reconcile", rec(a, 500, true)).await;
	assert_eq!(v["clearedBalanceMinor"], -1000);
	assert_eq!(v["differenceMinor"], 1500);
	assert_eq!(v["reconciledCount"], 2);
	assert_eq!(f.rows(a).await.len(), 2);
	let adj = f.get(id(&v, "adjustmentTransactionId").unwrap()).await;
	assert_eq!(adj["transaction"]["date"], dt(DATE).to_rfc3339());
	for (key,value) in json!({"kind":"balanceAdjustment","entityId":k,"accountId":a,"amountMinor":1500,"baseAmountMinor":1500,"fxRate":"1","fxRateSource":"identity","status":"reconciled","revision":0,"description":"Reconciliation adjustment"}).as_object().unwrap(){assert_eq!(&adj["transaction"][key],value)}
	assert_eq!(adj["lines"].as_array().unwrap().len(), 1);
	let l = &adj["lines"][0];
	assert_eq!(l["amountMinor"], 1500);
	assert_eq!(l["baseAmountMinor"], 1500);
	assert_eq!(l["sortOrder"], 0);
	assert!(l["envelopeId"].is_null());
	assert_eq!(f.get(t).await["transaction"]["status"], "reconciled");
	f.balance(a, 500).await;
	assert_eq!(f.acc(a).await.reconciled_through_date, Some(dt(DATE)));
	assert_eq!(f.events(), [Change(k, Some(a), Some(202603))]);
	f.check().await;
}
#[tokio::test]
async fn a_negative_difference_decreases_the_cache() {
	let f = Fixture::new().await;
	let a = f.a;
	f.posted(a, -1000).await;
	let v = f.tx("reconcile", rec(a, -2500, true)).await;
	assert_eq!(v["clearedBalanceMinor"], -1000);
	assert_eq!(v["differenceMinor"], -1500);
	assert_eq!(v["reconciledCount"], 2);
	let adj = f.get(id(&v, "adjustmentTransactionId").unwrap()).await;
	assert_eq!(adj["lines"].as_array().unwrap().len(), 1);
	assert_eq!(adj["lines"][0]["amountMinor"], -1500);
	assert_eq!(adj["transaction"]["amountMinor"], -1500);
	f.balance(a, -2500).await;
	f.check().await;
}
#[tokio::test]
async fn a_foreign_adjustment_uses_the_real_rate_and_keeps_old_fx_history() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	f.rate("GBP", "0.8").await;
	let t = f
		.add(with(
			entry(usd, -10000),
			json!({"fxRate":"0.75","status":"cleared"}),
		))
		.await;
	let v = f.tx("reconcile", rec(usd, -9000, true)).await;
	assert_eq!(v["differenceMinor"], 1000);
	let adj = f.get(id(&v, "adjustmentTransactionId").unwrap()).await;
	assert_eq!(adj["transaction"]["fxRate"], "0.8");
	assert_eq!(adj["transaction"]["fxRateDate"], dt(DATE).to_rfc3339());
	assert_eq!(adj["transaction"]["fxRateSource"], "market");
	assert_eq!(adj["transaction"]["baseAmountMinor"], 800);
	assert_eq!(adj["lines"].as_array().unwrap().len(), 1);
	assert_eq!(adj["lines"][0]["baseAmountMinor"], 800);
	let old = f.get(tid(&t)).await;
	same_money(&t, &old);
	assert_eq!(old["transaction"]["amountMinor"], -10000);
	assert_eq!(old["transaction"]["fxRate"], "0.75");
	assert_eq!(old["transaction"]["fxRateSource"], "manual");
	assert_eq!(old["transaction"]["baseAmountMinor"], -7500);
	f.balance(usd, -9000).await;
	f.check().await;
}
#[tokio::test]
async fn a_missing_rate_rolls_back_the_adjustment_and_every_status() {
	let f = Fixture::new().await;
	let usd = f.account("USD").await;
	let t = f
		.add(with(
			entry(usd, -10000),
			json!({"fxRate":"0.9","status":"cleared"}),
		))
		.await;
	f.events();
	f.err(T, "reconcile", rec(usd, -9000, true), FX).await;
	assert_eq!(f.get(tid(&t)).await, t);
	assert!(f.acc(usd).await.reconciled_through_date.is_none());
	f.balance(usd, -10000).await;
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_closed_account_rejects_only_the_adjustment_it_would_create() {
	let f = Fixture::new().await;
	let a = f.a;
	let t = f.posted(a, -1000).await;
	// Closed after the statement date: the adjustment is refused all the same.
	let mut acc = f.acc(a).await;
	acc.closed_at = Some(dt("2026-03-11"));
	acc.save(f.db()).await.unwrap();
	f.events();
	f.bad("reconcile", rec(a, -500, true)).await;
	assert_eq!(f.get(t).await["transaction"]["status"], "cleared");
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	assert!(f.events().is_empty());
	assert_eq!(
		f.tx("reconcile", rec(a, -1000, false)).await["reconciledCount"],
		1
	);
	f.check().await;
}
#[tokio::test]
async fn a_period_lock_rejects_the_dated_adjustment_but_allows_the_match() {
	let f = Fixture::new().await;
	let a = f.a;
	f.ledger().await;
	let t = f.posted(a, -1000).await;
	f.lock().await;
	f.bad("reconcile", rec(a, -500, true)).await;
	assert_eq!(f.rows(a).await.len(), 1);
	assert_eq!(f.get(t).await["transaction"]["status"], "cleared");
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	assert_eq!(
		f.tx("reconcile", rec(a, -1000, false)).await["reconciledCount"],
		1
	);
	assert_eq!(f.get(t).await["transaction"]["status"], "reconciled");
	f.check().await;
}
#[tokio::test]
async fn a_safe_difference_cannot_overflow_the_cached_balance() {
	let f = Fixture::new().await;
	let a = f.a;
	f.posted(a, MAX / 2).await;
	f.posted(a, -(MAX / 2)).await;
	f.add(entry(a, MAX)).await;
	f.events();
	f.bad("reconcile", rec(a, MAX, true)).await;
	assert_eq!(f.rows(a).await.len(), 3);
	f.balance(a, MAX).await;
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn a_statement_or_difference_beyond_the_safe_range_is_rejected() {
	let f = Fixture::new().await;
	let a = f.a;
	f.bad("reconcile", rec(a, MAX + 1, true)).await;
	let t = f.posted(a, MAX).await;
	f.bad("reconcile", rec(a, -MAX, true)).await;
	assert_eq!(f.get(t).await["transaction"]["status"], "cleared");
	assert!(f.acc(a).await.reconciled_through_date.is_none());
	f.balance(a, MAX).await;
	f.check().await;
}
#[tokio::test]
async fn only_the_selected_transfer_leg_becomes_reconciled() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let p = f
		.pair(with(movement(a, b, 500), json!({"status":"cleared"})))
		.await;
	f.events();
	assert_eq!(
		f.tx("reconcile", rec(a, -500, false)).await,
		json!({"clearedBalanceMinor":-500,"differenceMinor":0,"adjustmentTransactionId":null,"reconciledCount":1})
	);
	assert_eq!(
		f.get(tid(&p[0])).await["transaction"]["status"],
		"reconciled"
	);
	assert_eq!(f.get(tid(&p[1])).await["transaction"]["status"], "cleared");
	assert_eq!(f.acc(a).await.reconciled_through_date, Some(dt(DATE)));
	assert!(f.acc(b).await.reconciled_through_date.is_none());
	assert_eq!(f.events(), [Change(k, Some(a), Some(202603))]);
	f.check().await;
}
#[tokio::test]
async fn a_repeated_reconciliation_never_duplicates_the_adjustment() {
	let f = Fixture::new().await;
	let a = f.a;
	f.posted(a, -1000).await;
	assert_eq!(
		f.tx("reconcile", rec(a, -500, true)).await["reconciledCount"],
		2
	);
	assert_eq!(f.rows(a).await.len(), 2);
	f.events();
	assert_eq!(
		f.tx("reconcile", rec(a, -500, true)).await,
		json!({"clearedBalanceMinor":-500,"differenceMinor":0,"adjustmentTransactionId":null,"reconciledCount":0})
	);
	assert_eq!(f.rows(a).await.len(), 2);
	assert_eq!(f.acc(a).await.reconciled_through_date, Some(dt(DATE)));
	assert_eq!(
		f.rows(a)
			.await
			.iter()
			.filter(|t| t.kind == "balanceAdjustment")
			.count(),
		1
	);
	assert!(f.events().is_empty());
	f.check().await;
}
#[tokio::test]
async fn sequential_reconciles_write_one_adjustment() {
	let f = Fixture::new().await;
	let a = f.a;
	f.posted(a, -1000).await;
	let (x, y) = tokio::join!(
		f.tx("reconcile", rec(a, -500, true)),
		f.tx("reconcile", rec(a, -500, true))
	);
	assert_ne!(
		x["adjustmentTransactionId"].is_null(),
		y["adjustmentTransactionId"].is_null()
	);
	assert_eq!(
		f.rows(a)
			.await
			.iter()
			.filter(|t| t.kind == "balanceAdjustment")
			.count(),
		1
	);
	assert_eq!(f.rows(a).await.len(), 2);
	f.balance(a, -500).await;
	assert_eq!(f.acc(a).await.reconciled_through_date, Some(dt(DATE)));
	f.check().await;
}
#[tokio::test]
async fn a_reconcile_then_cleared_writers_keep_one_adjustment_and_a_true_cache() {
	let f = Fixture::new().await;
	let a = f.a;
	f.posted(a, -1000).await;
	tokio::join!(
		f.tx("reconcile", rec(a, -500, true)),
		join_all((0..5).map(|_| f.posted(a, -100)))
	);
	assert_eq!(
		f.rows(a)
			.await
			.iter()
			.filter(|t| t.kind == "balanceAdjustment")
			.count(),
		1
	);
	f.check().await;
}
#[tokio::test]
async fn status_changes_keep_revisions_and_write_no_audit() {
	let f = Fixture::new().await;
	let a = f.a;
	f.ledger().await;
	f.posted(a, -1000).await;
	f.tx("reconcile", rec(a, -500, true)).await;
	let rows = f.rows(a).await;
	assert_eq!(rows.len(), 2);
	assert!(rows.iter().all(|t| t.revision == 0));
	assert!(f.audits().await.is_empty());
	f.check().await;
}
