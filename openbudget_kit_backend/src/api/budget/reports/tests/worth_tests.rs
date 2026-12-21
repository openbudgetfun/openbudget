use super::*;

const TODAY: &str = "2026-06-15";
pub(super) async fn history(b: &Book, a: &str, z: &str, g: &str) -> Value {
	let v = b
		.read(
			"netWorthHistory",
			json!({"fromDate":a,"toDate":z,"granularity":g,"currencyCode":"USD"}),
		)
		.await;
	serde_json::from_value::<openbudget_api::NetWorthHistory>(v.clone()).unwrap();
	assert_eq!(v["currencyCode"], "USD");
	assert_eq!(v["granularity"], g);
	v["points"].clone()
}
fn find<'a>(rows: &'a Value, k: &str, v: &str) -> &'a Value {
	let mut found = rows.as_array().unwrap().iter().filter(|r| r[k] == v);
	let row = found.next().unwrap();
	assert!(found.next().is_none());
	row
}
pub(super) async fn property(b: &Book, c: &str, n: i64) -> Account {
	b.account(&b.e, "property", c, n).await
}

#[tokio::test]
async fn current_converts_every_exponent_once() {
	let b = Book::new().await;
	let mut accounts = vec![];
	for (kind, c, n, want, liability) in [
		("checking", "USD", 10000, 10000, false),
		("checking", "EUR", 5000, 5556, false),
		("checking", "JPY", 100000, 66667, false),
		("checking", "KWD", 500, 163, false),
		("creditCard", "USD", -20000, -20000, true),
		("loan", "USD", -50000, -50000, true),
	] {
		let a = b.account(&b.e, kind, c, n).await;
		accounts.push((a.id.to_string(), want, liability));
	}
	b.rates(TODAY, &[("EUR", "0.9"), ("JPY", "150"), ("KWD", "0.307")])
		.await;
	let v = measured(b.current(), &["scope", "accounts", "fx"]).await;
	let view: openbudget_api::NetWorthView = serde_json::from_value(v.clone()).unwrap();
	assert_eq!(view.currency_code, "USD");
	assert_eq!(view.as_of, TODAY);
	assert_eq!(view.assets_minor, 82386);
	assert_eq!(view.liabilities_minor, -70000);
	assert_eq!(view.net_worth_minor, 12386);
	assert!(view.is_complete && !view.has_stale_rates && view.missing_currency_codes.is_empty());
	assert_eq!(
		values(&v["currencies"], "currencyCode"),
		json!(["EUR", "JPY", "KWD", "USD"])
	);
	for (i, n, c, rate, source, count) in [
		(0, 5000, 5556, "1.11111111111", "market", 1),
		(3, -60000, -60000, "1", "identity", 3),
	] {
		let r = &view.currencies[i];
		assert_eq!(r.native_minor, n);
		assert_eq!(r.converted_minor, Some(c));
		assert_eq!(r.fx_rate.as_deref(), Some(rate));
		assert_eq!(r.fx_rate_date.as_deref(), Some(TODAY));
		assert_eq!(r.fx_rate_source.as_deref(), Some(source));
		assert!(!r.is_stale);
		assert_eq!(r.account_count, count);
	}
	assert_eq!(view.accounts.len(), 6);
	for (id, n, l) in accounts {
		let r = find(&v["accounts"], "accountId", &id);
		assert_eq!(r["convertedMinor"], n);
		assert_eq!(r["isLiability"], l);
	}
	assert_eq!(
		view.accounts
			.iter()
			.map(|a| a.converted_minor.unwrap())
			.sum::<i64>(),
		view.net_worth_minor
	);
	assert_eq!(
		view.currencies
			.iter()
			.map(|a| a.converted_minor.unwrap())
			.sum::<i64>(),
		view.net_worth_minor
	);
	assert_eq!(view.entities.len(), 1);
	for k in [
		"assetsMinor",
		"liabilitiesMinor",
		"netWorthMinor",
		"isComplete",
	] {
		assert_eq!(single(&v["entities"])[k], v[k])
	}
}
#[tokio::test]
async fn per_account_rounding_residue() {
	let b = Book::new().await;
	let first = b.cash("GBP", 3333).await;
	let second = b.cash("GBP", 3333).await;
	b.rates(TODAY, &[("GBP", "0.8")]).await;
	let v = b.current().await;
	for id in [first.id, second.id] {
		assert_eq!(
			find(&v["accounts"], "accountId", &id.to_string())["convertedMinor"],
			4166
		);
	}
	assert_eq!(
		values(&v["accounts"], "convertedMinor"),
		json!([4166, 4166])
	);
	assert_eq!(
		openbudget_money::convert_minor_units(6666, "1.25", 2, 2),
		Some(8333)
	);
	assert_eq!(v["netWorthMinor"], 8332);
	let r = single(&v["currencies"]);
	assert_eq!(r["nativeMinor"], 6666);
	assert_eq!(r["convertedMinor"], 8332);
	assert_eq!(r["accountCount"], 2);
}
#[tokio::test]
async fn kind_decides_side_overpaid_and_negative() {
	let b = Book::new().await;
	b.account(&b.e, "creditCard", "USD", 1500).await;
	b.cash("USD", -800).await;
	let v = b.current().await;
	assert_eq!(v["assetsMinor"], -800);
	assert_eq!(v["liabilitiesMinor"], 1500);
	assert_eq!(v["netWorthMinor"], 700);
	assert_eq!(single(&v["entities"])["liabilitiesMinor"], 1500);
	assert_eq!(single(&v["currencies"])["nativeMinor"], 700);
	assert_eq!(
		find(&v["accounts"], "kind", "creditCard")["isLiability"],
		true
	);
	assert_eq!(
		find(&v["accounts"], "kind", "checking")["isLiability"],
		false
	);
}
#[tokio::test]
async fn default_explicit_archived_duplicates_and_ownership() {
	let b = Book::new().await;
	let second = entity(b.db(), b.user, 1).await;
	let mut excluded = entity(b.db(), b.user, 2).await;
	excluded.include_in_net_worth = false;
	excluded.kind = "company".into();
	excluded.save(b.db()).await.unwrap();
	let mut archived = entity(b.db(), b.user, 3).await;
	archived.archived_at = Some(now());

	let foreign = b.foreign().await;
	let mut ids = vec![];
	for (e, n) in [
		(&b.e, 100),
		(&second, 200),
		(&excluded, 400),
		(&archived, 800),
		(&foreign, 1600),
	] {
		ids.push(b.account(e, "checking", "USD", n).await.id.to_string());
	}
	archived.save(b.db()).await.unwrap();
	let v = b.current().await;
	let first = b.e.id.to_string();
	assert_eq!(
		values(&v["entities"], "entityId"),
		json!([first, second.id.to_string()])
	);
	assert_eq!(v["netWorthMinor"], 300);
	assert_eq!(v["accounts"].as_array().unwrap().len(), 2);
	let v=b.read("netWorth",json!({"entityIds":[archived.id.to_string(),excluded.id.to_string(),first,first],"currencyCode":"USD"})).await;
	assert_eq!(
		values(&v["entities"], "entityId"),
		json!([first, excluded.id.to_string(), archived.id.to_string()])
	);
	assert_eq!(v["netWorthMinor"], 1300);
	assert_eq!(
		values(&v["accounts"], "accountId"),
		json!([ids[0], ids[2], ids[3]])
	);
	for (id, code) in [
		(foreign.id.to_string(), "ForbiddenException"),
		(Uuid::new_v4().to_string(), "NotFoundException"),
	] {
		for m in ["netWorth", "netWorthHistory"] {
			assert_eq!(
				b.rpc(
					m,
					json!({"entityIds":[first,id],"fromDate":TODAY,"toDate":TODAY,"granularity":"day"})
				)
				.await
				.unwrap_err()
				.code,
				code
			)
		}
	}
	let v = b
		.read("netWorth", json!({"entityIds":[],"currencyCode":"USD"}))
		.await;
	for k in ["accounts", "entities", "currencies"] {
		assert_eq!(v[k], json!([]))
	}
	for k in ["netWorthMinor", "assetsMinor", "liabilitiesMinor"] {
		assert_eq!(v[k], 0)
	}
	assert_eq!(v["isComplete"], true);
	assert_eq!(v["hasStaleRates"], false);
}
#[tokio::test]
async fn settings_explicit_override() {
	let b = Book::new().await;
	b.settings("EUR").await;
	for (c, w) in [(None, "EUR"), (Some("jpy"), "JPY")] {
		assert_eq!(
			b.read("netWorth", json!({"entityIds":[],"currencyCode":c}))
				.await["currencyCode"],
			w
		)
	}
	assert_eq!(
		b.rpc("netWorth", json!({"entityIds":[],"currencyCode":"ZZZ"}))
			.await
			.unwrap_err()
			.code,
		"ValidationException"
	);
}
#[tokio::test]
async fn closed_nonzero_only() {
	let b = Book::new().await;
	let mut a = b.cash("USD", 500).await;
	let mut zero = b.cash("USD", 0).await;
	for x in [&mut a, &mut zero] {
		x.closed_at = Some(now());
		x.save(b.db()).await.unwrap();
	}
	b.cash("USD", 0).await;
	let v = b.current().await;
	assert_eq!(
		values(&v["accounts"], "accountId"),
		json!([a.id.to_string()])
	);
	assert_eq!(single(&v["accounts"])["balanceMinor"], 500);
	assert_eq!(single(&v["currencies"])["accountCount"], 1);
	assert_eq!(v["netWorthMinor"], 500);
	assert_eq!(single(&v["entities"])["isComplete"], true);
}
#[tokio::test]
async fn corrected_valuations_today_cache_past_facts() {
	let b = Book::new().await;
	let a = property(&b, "USD", 0).await;
	b.value(&a, "2026-06-10", 100000).await;
	b.value(&a, "2026-06-12", 120000).await;
	let v = b.current().await;
	assert_eq!(v["netWorthMinor"], 120000);
	assert_eq!(single(&v["accounts"])["valuationDate"], "2026-06-12");
	b.value(&a, "2026-06-10", 110000).await;
	let v = b
		.read(
			"netWorth",
			json!({"asOf":"2026-06-11","currencyCode":"USD"}),
		)
		.await;
	assert_eq!(v["asOf"], "2026-06-11");
	assert_eq!(v["netWorthMinor"], 110000);
	assert_eq!(single(&v["accounts"])["valuationDate"], "2026-06-10");
	assert_eq!(single(&v["accounts"])["balanceMinor"], 110000);
	assert_eq!(single(&v["currencies"])["convertedMinor"], 110000);
	assert_eq!(single(&v["entities"])["netWorthMinor"], 110000);
}
#[tokio::test]
async fn missing_rate_nulls_and_excluded() {
	let b = Book::new().await;
	b.cash("USD", 5000).await;
	b.cash("EUR", 1000).await;
	let v = b.current().await;
	assert_eq!(v["netWorthMinor"], 5000);
	assert_eq!(v["assetsMinor"], 5000);
	assert_eq!(v["liabilitiesMinor"], 0);
	assert_eq!(v["isComplete"], false);
	assert_eq!(v["hasStaleRates"], false);
	assert_eq!(v["missingCurrencyCodes"], json!(["EUR"]));
	assert_eq!(
		find(&v["currencies"], "currencyCode", "EUR"),
		&json!({"currencyCode":"EUR","nativeMinor":1000,"convertedMinor":null,"fxRate":null,"fxRateDate":null,"fxRateSource":null,"isStale":false,"accountCount":1})
	);
	assert!(find(&v["accounts"], "currencyCode", "EUR")["convertedMinor"].is_null());
	assert_eq!(single(&v["entities"])["isComplete"], false);
	assert_eq!(single(&v["entities"])["netWorthMinor"], 5000);
	assert_eq!(fx::pending(&b.state), [day(TODAY)]);
}
#[tokio::test]
async fn sorted_missing_one_backfill() {
	let b = Book::new().await;
	for c in ["JPY", "EUR"] {
		b.cash(c, 1000).await;
	}
	let v = b.current().await;
	assert_eq!(v["missingCurrencyCodes"], json!(["EUR", "JPY"]));
	assert_eq!(v["isComplete"], false);
	assert_eq!(fx::pending(&b.state), [day(TODAY)]);
}
#[tokio::test]
async fn stale_date_and_old_fetch_still_convert() {
	let b = Book::new().await;
	b.cash("GBP", 1000).await;
	for d in ["2026-06-12", TODAY] {
		for (c, r) in [("USD", "1"), ("GBP", "0.8")] {
			seed(b.db(), d, c, r, now() - Duration::hours(73)).await;
		}
		let v = b.current().await;
		assert_eq!(v["netWorthMinor"], 1250);
		assert_eq!(v["hasStaleRates"], true);
		assert_eq!(v["isComplete"], true);
		assert_eq!(single(&v["currencies"])["isStale"], true);
		assert_eq!(single(&v["currencies"])["fxRateDate"], d);
	}
}
#[tokio::test]
async fn identity_no_fx_or_backfill() {
	let b = Book::new().await;
	b.cash("GBP", 1000).await;
	let v = measured(
		b.read("netWorth", json!({"currencyCode":"GBP"})),
		&["scope", "accounts"],
	)
	.await;
	assert_eq!(v["isComplete"], true);
	assert_eq!(v["netWorthMinor"], 1000);
	let c = single(&v["currencies"]);
	assert_eq!(c["fxRate"], "1");
	assert_eq!(c["fxRateDate"], TODAY);
	assert_eq!(c["fxRateSource"], "identity");
	assert_eq!(c["isStale"], false);
	assert!(fx::pending(&b.state).is_empty());
}
#[tokio::test]
async fn current_bad_dates_unsupported_and_anonymous() {
	anonymous("report", "netWorth").await;
	let b = Book::new().await;
	for d in ["2026-06-15T12:00:00Z", "2026-06-16"] {
		assert_eq!(
			b.rpc("netWorth", json!({"currencyCode":"USD","asOf":d}))
				.await
				.unwrap_err()
				.code,
			"ValidationException"
		)
	}
	// The account RPC rejects unknown currencies. Simulate a corrupt legacy row.
	let mut bad = b.cash("USD", 100).await;
	bad.currency_code = "ZZZ".into();
	bad.save(b.db()).await.unwrap();
	assert_eq!(
		b.rpc("netWorth", json!({"currencyCode":"USD"}))
			.await
			.unwrap_err()
			.code,
		"ValidationException"
	);
}
#[tokio::test]
async fn first_entity_civil_today() {
	let b = Book::new().await;
	assert_eq!(b.current().await["asOf"], TODAY);
	let v = worth::read(
		&b.state,
		b.user,
		&json!({"currencyCode":"USD"}),
		false,
		"2026-06-15T23:30:00Z".parse().unwrap(),
	)
	.await
	.unwrap();
	assert_eq!(v["asOf"], "2026-06-16");
}

#[tokio::test]
async fn endpoint_current_and_history() {
	let b = Book::new().await;
	let a = b.cash("USD", 0).await;
	b.movement(&a, TODAY, 1000).await;
	b.rates(TODAY, &[("EUR", "0.9")]).await;
	let v = b
		.read("netWorth", json!({"currencyCode":"USD","asOf":TODAY}))
		.await;
	assert_eq!(v["netWorthMinor"], 1000);
	assert_eq!(single(&v["accounts"])["accountId"], a.id.to_string());
	assert_eq!(
		single(&history(&b, TODAY, TODAY, "day").await)["netWorthMinor"],
		1000
	);
}
#[tokio::test]
async fn endpoint_no_login() {
	anonymous("report", "netWorth").await
}

#[tokio::test]
async fn combined_reads_batch_memberships_and_every_report_refuses_a_cached_revoked_role() {
	let b = Book::new().await;
	let shared = b.foreign().await;
	let other = b.foreign().await;
	let mut members = vec![];
	for e in [&shared, &other] {
		members.push(
			NewEntityMember {
				entity_id: e.id,
				user_id: b.user,
				role: "viewer".into(),
				invited_by_id: Some(e.owner_id),
			}
			.insert(b.db())
			.await
			.unwrap(),
		);
		b.state
			.require_entity(b.user, e.id, RoleLevel::Viewer)
			.await
			.unwrap();
	}
	let args = json!({"entityIds":[b.e.id.to_string(),shared.id.to_string(),other.id.to_string(),shared.id.to_string()],"entityId":shared.id.to_string(),"currencyCode":"USD","fromDate":TODAY,"toDate":TODAY,"granularity":"day","fromMonth":202606,"toMonth":202606,"grouping":"envelope","byMonth":false});
	let v = measured(
		b.read("netWorth", args.clone()),
		&["scope", "memberships", "accounts"],
	)
	.await;
	assert_eq!(v["entities"].as_array().unwrap().len(), 3);
	members.remove(0).destroy(b.db()).await.unwrap();
	for m in [
		"netWorth",
		"netWorthHistory",
		"spending",
		"ageOfMoney",
		"monthSummaries",
		"cryptoBreakdown",
	] {
		let mut a = args.clone();
		if m == "cryptoBreakdown" {
			a["grouping"] = json!("byChain");
		}
		assert_eq!(
			b.rpc(m, a).await.unwrap_err().code,
			"ForbiddenException",
			"{m}"
		);
	}
}
