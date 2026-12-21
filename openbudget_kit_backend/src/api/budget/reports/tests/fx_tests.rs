use std::sync::Mutex;

use url::Url;

use super::*;

const FIRST: &str = "2026-03-01";
const D: &str = "2026-03-09";
const TODAY: &str = "2026-03-10";
fn clock() -> Time {
	midnight(day(TODAY)) + Duration::hours(12)
}
struct Fake {
	body: &'static str,
	calls: Mutex<Vec<Url>>,
}
impl Fake {
	fn new(body: &'static str) -> Self {
		Self {
			body,
			calls: Mutex::default(),
		}
	}

	fn valid() -> Self {
		Self::new(r#"{"data":{"GBP":"0.8","EUR":0.9}}"#)
	}
}
impl provider::Source for Fake {
	async fn fetch(&self, url: Url) -> Result<String> {
		assert_eq!(url.host_str(), Some("example.test"));
		self.calls.lock().unwrap().push(url);
		if self.body.is_empty() {
			return Err(ApiError::validation("upstream unavailable"));
		}
		Ok(self.body.into())
	}
}
async fn quote(s: &BackendState, f: &str, t: &str, d: &str) -> Result<Value> {
	fx::handle(
		s,
		"quote",
		&json!({"fromCurrencyCode":f,"toCurrencyCode":t,"date":d}),
		clock(),
		&Fake::new(""),
	)
	.await
}
async fn rows(s: &BackendState, d: &str, rates: &[(&str, &str)]) {
	for (code, rate) in rates {
		seed(&s.db, d, code, rate, midnight(day(d)) + Duration::hours(2)).await;
	}
}
async fn latest(s: &BackendState) -> Value {
	fx::handle(s, "latest", &json!({}), clock(), &Fake::new(""))
		.await
		.unwrap()
}
async fn stored(s: &BackendState) -> Vec<FxRate> {
	FxRate::query()
		.order_by(|r| r.currency_code.asc())
		.all(&s.db)
		.await
		.unwrap()
}

#[test]
fn positive_and_exponents() {
	let (_, rates) = provider::parse(r#"{"data":{"AUD":1,"GBP":0.9,"EUR":1e-7,"KWD":"0.307","JPY":"150","CHF":"1e-7","CAD":" 123456.789 "}}"#, clock()).unwrap();
	assert_eq!(
		json!(rates),
		json!({"USD":"1","AUD":"1","GBP":"0.9","EUR":"0.0000001","KWD":"0.307","JPY":"150","CHF":"0.0000001","CAD":"123456.789"})
	);
	for (s, want) in [
		("1", "1"),
		("0.9", "0.9"),
		("1e-7", "0.0000001"),
		("0.307", "0.307"),
		("150", "150"),
		(" 123456.789 ", "123456.789"),
	] {
		assert_eq!(fx::decimal(s).unwrap(), want)
	}
	let (_, r) = provider::parse(
		r#"{"data":{"EUR":1e-7,"JPY":"1e-7","GBP":1.0000000000000000001}}"#,
		clock(),
	)
	.unwrap();
	assert_eq!(r["EUR"], "0.0000001");
	assert_eq!(r["EUR"], r["JPY"]);
	assert_eq!(r["GBP"], "1.0000000000000000001");
}
#[test]
fn rejects_nonpositive_and_malformed() {
	for raw in [
		r#"null"#,
		"true",
		"0",
		"0.0",
		"-1",
		"-0.5",
		r#""NaN""#,
		r#""Infinity""#,
		r#""-Infinity""#,
	] {
		let body = format!(r#"{{"data":{{"EUR":{raw},"GBP":{{"value":{raw}}},"JPY":150}}}}"#);
		assert_eq!(
			json!(provider::parse(&body, clock()).unwrap().1),
			json!({"USD":"1","JPY":"150"})
		);
	}
	for s in [
		"null",
		"0",
		"0.0",
		"-1",
		"-0.5",
		"NaN",
		"Infinity",
		"-Infinity",
		"",
		"   ",
		"abc",
		"true",
		"1e999999999",
	] {
		assert!(fx::decimal(s).is_none())
	}
}
#[test]
fn keeps_supported_valid_rates() {
	let (at,r)=provider::parse(r#"{"meta":{"last_updated_at":"2026-03-09T10:00:00Z"},"data":{"USD":{"value":1},"EUR":{"value":0.9},"GBP":{"value":"0.8"},"JPY":{"value":0},"KWD":{"value":-0.3},"CHF":{"value":"not-a-rate"},"ZZZ":{"value":4}}}"#,clock()).unwrap();
	assert_eq!(at, midnight(day(D)) + Duration::hours(10));
	assert_eq!(json!(r), json!({"USD":"1","EUR":"0.9","GBP":"0.8"}));
}
#[test]
fn no_usable_rate() {
	assert!(
		provider::parse(
			r#"{"data":{"USD":{"value":1},"EUR":{"value":0},"GBP":{"value":-1}}}"#,
			clock()
		)
		.unwrap_err()
		.message
		.contains("no usable rates")
	)
}
#[test]
fn invalid_payload() {
	for raw in [r#"["nope"]"#, r#"{"data":[]}"#] {
		assert_eq!(
			provider::parse(raw, clock()).unwrap_err().code,
			"ValidationException"
		)
	}
}
#[test]
fn historical_url() {
	let u = provider::url(
		"https://example.test/v3/",
		"key",
		Some(day(D)),
		&["USD", "GBP"],
	)
	.unwrap();
	assert_eq!(u.path(), "/v3/historical");
	assert_eq!(
		json!(u.query_pairs().collect::<std::collections::HashMap<_, _>>()),
		json!({"date":D,"base_currency":"USD","apikey":"key","currencies":"USD,GBP"})
	);
}
#[test]
fn latest_without_filter() {
	let u = provider::url("https://example.test/v3", "key", None, &[]).unwrap();
	assert_eq!(u.path(), "/v3/latest");
	assert!(!u.query_pairs().any(|(k, _)| k == "currencies"));
}

#[tokio::test]
async fn identity_only_for_same_currency() {
	let s = state(true).await;
	assert_eq!(
		quote(&s, " gbp ", "GBP", FIRST).await.unwrap(),
		json!({"fromCurrencyCode":"GBP","toCurrencyCode":"GBP","rate":"1","rateDate":FIRST,"source":"identity","fetchedAt":null,"isStale":false})
	);
}
#[tokio::test]
async fn cross_rates_include_usd_twelve_digits() {
	let s = state(false).await;
	rows(&s, D, &[("USD", "1"), ("EUR", "0.9"), ("GBP", "0.8")]).await;
	for (a, b, r) in [
		("EUR", "GBP", "0.888888888889"),
		("GBP", "EUR", "1.125"),
		("EUR", "USD", "1.11111111111"),
		("USD", "EUR", "0.9"),
	] {
		let q = quote(&s, a, b, D).await.unwrap();
		assert_eq!(q["rate"], r);
		assert_eq!(q["source"], "market");
		assert_eq!(q["rateDate"], D);
		assert_eq!(q["fetchedAt"], "2026-03-09T02:00:00Z");
	}
}
#[tokio::test]
async fn jpy_kwd_real_exponents() {
	let s = state(false).await;
	rows(&s, D, &[("USD", "1"), ("JPY", "150"), ("KWD", "0.307")]).await;
	for (a, b, r, n, want) in [
		("JPY", "KWD", "0.00204666666667", 100000, 204667),
		("KWD", "JPY", "488.599348534", 500, 244),
	] {
		let q = quote(&s, a, b, D).await.unwrap();
		assert_eq!(q["rate"], r);
		assert_eq!(
			openbudget_money::convert_minor_units(
				n,
				r,
				currency(a).unwrap().decimals,
				currency(b).unwrap().decimals
			),
			Some(want)
		);
	}
}
#[tokio::test]
async fn negative_half_away_from_zero() {
	let s = state(false).await;
	rows(&s, D, &[("USD", "1"), ("GBP", "0.8"), ("JPY", "0.5")]).await;
	for (c, n, p, w) in [("GBP", -3333, 2, -2666), ("JPY", -5, 0, -3)] {
		let q = quote(&s, "USD", c, D).await.unwrap();
		assert_eq!(
			openbudget_money::convert_minor_units(n, q["rate"].as_str().unwrap(), p, p),
			Some(w)
		);
	}
}
#[tokio::test]
async fn latest_on_or_before() {
	let s = state(false).await;
	for (d, r) in [("2026-02-01", "0.8"), ("2026-02-03", "0.81")] {
		rows(&s, d, &[("USD", "1"), ("GBP", r)]).await
	}
	for (d, r, date) in [
		("2026-02-02", "0.8", "2026-02-01"),
		("2026-02-04", "0.81", "2026-02-03"),
	] {
		let q = quote(&s, "USD", "GBP", d).await.unwrap();
		assert_eq!(q["rateDate"], date);
		assert_eq!(q["rate"], r);
		assert_eq!(q["isStale"], false);
	}
}
#[tokio::test]
async fn exclusive_cutoff() {
	let s = state(false).await;
	rows(&s, "2026-02-01", &[("USD", "1"), ("GBP", "0.8")]).await;
	assert_eq!(
		quote(&s, "USD", "GBP", "2026-02-07").await.unwrap()["rate"],
		"0.8"
	);
	assert_eq!(
		quote(&s, "USD", "GBP", "2026-02-08")
			.await
			.unwrap_err()
			.code,
		"FxRateUnavailableException"
	);
	assert_eq!(fx::pending(&s), [day("2026-02-08")]);
}
#[tokio::test]
async fn stale_after_two_days_or_48_hours() {
	for (d, minutes, old) in [
		("2026-03-08", 3480, false),
		("2026-03-07", 4920, true),
		(TODAY, 2881, true),
		(TODAY, 2880, false),
		(TODAY, 2879, false),
	] {
		let s = state(false).await;
		for (c, r) in [("USD", "1"), ("GBP", "0.8")] {
			seed(&s.db, d, c, r, clock() - Duration::minutes(minutes)).await
		}
		let q = quote(&s, "USD", "GBP", TODAY).await.unwrap();
		assert_eq!(q["rateDate"], d);
		assert_eq!(q["isStale"], old);
	}
}
#[tokio::test]
async fn missing_side_requests_backfill() {
	let s = state(true).await;
	rows(&s, FIRST, &[("EUR", "0.9")]).await;
	assert_eq!(
		quote(&s, "EUR", "JPY", FIRST).await.unwrap_err().code,
		"FxRateUnavailableException"
	);
	assert_eq!(fx::pending(&s), [day(FIRST)]);
	assert!(stored(&s).await.iter().all(|x| x.currency_code != "JPY"));
}
#[tokio::test]
async fn backfill_exact_day() {
	let s = state(true).await;
	rows(&s, FIRST, &[("EUR", "0.9")]).await;
	let fake = Fake::new(
		r#"{"meta":{"last_updated_at":"2026-03-10T09:00:00Z"},"data":{"USD":"1","EUR":"0.9","JPY":"150"}}"#,
	);
	provider::refresh(&s, &fake, Some(day(FIRST)), clock())
		.await
		.unwrap();
	let q = quote(&s, "EUR", "JPY", FIRST).await.unwrap();
	assert_eq!(q["rate"], "166.666666667");
	assert_eq!(q["rateDate"], FIRST);
	let calls = fake.calls.lock().unwrap();
	assert_eq!(calls.len(), 1);
	assert!(
		calls[0]
			.query_pairs()
			.any(|(k, v)| k == "date" && v == FIRST)
	);
}
#[tokio::test]
async fn failed_history_writes_nothing() {
	let s = state(true).await;
	let err = provider::refresh(&s, &Fake::new(""), Some(day(FIRST)), clock())
		.await
		.unwrap_err();
	assert_eq!(err.code, "ValidationException");
	assert_eq!(err.message, "upstream unavailable");
	assert!(stored(&s).await.is_empty());
}
#[tokio::test]
async fn unusable_backfill_never_fabricates() {
	let s = state(true).await;
	let fake = Fake::new(
		r#"{"meta":{"last_updated_at":"2026-03-10T09:00:00Z"},"data":{"USD":"1","JPY":"0","EUR":"not-a-rate"}}"#,
	);
	provider::refresh(&s, &fake, Some(day(FIRST)), clock())
		.await
		.unwrap();
	assert!(stored(&s).await.is_empty());
}
#[tokio::test]
async fn malformed_rates_skipped() {
	let s = state(true).await;
	let fake = Fake::new(
		r#"{"data":{"USD":"1","EUR":"0","GBP":"-1","JPY":"NaN","KWD":"0.0000001","CHF":"1.1"}}"#,
	);
	let view = provider::refresh(&s, &fake, None, clock()).await.unwrap();
	assert_eq!(
		values(&view["rates"], "currencyCode"),
		json!(["CHF", "KWD", "USD"])
	);
	let rows = stored(&s).await;
	assert_eq!(
		rows.iter()
			.map(|r| r.currency_code.as_str())
			.collect::<Vec<_>>(),
		["CHF", "KWD", "USD"]
	);
	assert!(rows.iter().all(|r| r.rate_date == midnight(day(TODAY))));
	assert!(rows.iter().all(|r| fx::decimal(&r.rate).is_some()));
}
#[tokio::test]
async fn refresh_upserts_per_day() {
	let s = state(true).await;
	for (h, body) in [
		(10, r#"{"data":{"EUR":0.9}}"#),
		(11, r#"{"data":{"EUR":0.91}}"#),
	] {
		provider::refresh(
			&s,
			&Fake::new(body),
			None,
			midnight(day(TODAY)) + Duration::hours(h),
		)
		.await
		.unwrap();
	}
	let rows = stored(&s).await;
	assert_eq!(rows.len(), 2);
	assert!(rows.iter().all(|r| r.rate_date == midnight(day(TODAY))));
	assert_eq!(rows.iter().filter(|r| r.currency_code == "EUR").count(), 1);
	assert_eq!(rows[0].currency_code, "EUR");
	assert_eq!(rows[0].rate, "0.91");
	assert_eq!(rows[0].fetched_at, clock() - Duration::hours(1));
}
#[tokio::test]
async fn cached_by_pair_and_day() {
	let s = state(false).await;
	rows(&s, D, &[("USD", "1"), ("EUR", "0.9")]).await;
	let q = quote(&s, "EUR", "USD", D).await.unwrap();
	assert_eq!(q["rate"], "1.11111111111");
	stored(&s).await.remove(0).destroy(&s.db).await.unwrap();
	assert_eq!(q, quote(&s, "EUR", "USD", D).await.unwrap());
	assert_eq!(
		fx::handle(
			&s,
			"quote",
			&json!({"fromCurrencyCode":"EUR","toCurrencyCode":"USD","date":D}),
			clock() + Duration::minutes(10),
			&Fake::new("")
		)
		.await
		.unwrap_err()
		.code,
		"FxRateUnavailableException"
	);
}
#[tokio::test]
async fn unsupported_and_non_civil() {
	let s = state(false).await;
	for (c, t, d) in [("ZZZ", "USD", D), ("USD", "GBP", "2026-03-09T12:00:00Z")] {
		assert_eq!(
			quote(&s, c, t, d).await.unwrap_err().code,
			"ValidationException"
		)
	}
}
#[tokio::test]
async fn empty_latest_stale_usd() {
	let v = latest(&state(false).await).await;
	assert_eq!(v["baseCurrencyCode"], "USD");
	assert_eq!(v["rateDate"], TODAY);
	assert_eq!(v["isStale"], true);
	assert_eq!(v["rates"], json!([{"currencyCode":"USD","rate":"1"}]));
}
#[tokio::test]
async fn newest_daily_set_flags_old() {
	let s = state(false).await;
	rows(&s, "2026-03-01", &[("USD", "1"), ("EUR", "0.9")]).await;
	rows(&s, "2026-03-11", &[("JPY", "150")]).await;
	let v = latest(&s).await;
	assert_eq!(v["rateDate"], "2026-03-01");
	assert_eq!(v["isStale"], true);
	assert_eq!(values(&v["rates"], "currencyCode"), json!(["EUR", "USD"]));
}
#[tokio::test]
async fn scheduled_refresh_needs_credentials() {
	let fake = Fake::new(r#"{"data":{"EUR":"0.9"}}"#);
	let missing = state(false).await;
	provider::scheduled(&missing, &fake, None, clock())
		.await
		.unwrap();
	assert_eq!(
		provider::refresh(&missing, &fake, None, clock())
			.await
			.unwrap_err()
			.code,
		"ValidationException"
	);
	assert!(fake.calls.lock().unwrap().is_empty());
	assert!(stored(&missing).await.is_empty());
	let s = state(true).await;
	provider::scheduled(&s, &fake, None, clock()).await.unwrap();
	assert_eq!(fake.calls.lock().unwrap().len(), 1);
	assert_eq!(stored(&s).await.len(), 2);
	assert!(
		stored(&s)
			.await
			.iter()
			.all(|r| r.rate_date == midnight(day(TODAY)))
	);
}
#[tokio::test]
async fn scheduled_backfill_requested_day() {
	let s = state(true).await;
	let fake = Fake::new(
		r#"{"meta":{"last_updated_at":"2026-03-10T09:00:00Z"},"data":{"USD":"1","GBP":"0.8"}}"#,
	);
	provider::scheduled(&s, &fake, Some(day(FIRST)), clock())
		.await
		.unwrap();
	let rows = stored(&s).await;
	assert_eq!(rows.len(), 2);
	assert!(rows.iter().all(|r| r.rate_date == midnight(day(FIRST))));
	let calls = fake.calls.lock().unwrap();
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].path(), "/v3/historical");
	assert!(
		calls[0]
			.query_pairs()
			.any(|(k, v)| k == "date" && v == FIRST)
	);
}
#[tokio::test]
async fn endpoint_refresh_latest_quote() {
	for m in ["refresh", "latest", "quote"] {
		anonymous("fxRate", m).await
	}
	let s = state(true).await;
	let v = fx::handle(&s, "refresh", &json!({}), clock(), &Fake::valid())
		.await
		.unwrap();
	assert_eq!(v["rates"].as_array().unwrap().len(), 3);
	assert_eq!(latest(&s).await["rateDate"], TODAY);
	let q = quote(&s, "GBP", "EUR", TODAY).await.unwrap();
	assert_eq!(q["rate"], "1.125");
	assert_eq!(q["source"], "market");
}
#[tokio::test]
async fn endpoint_unavailable_exception() {
	let s = state(true).await;
	let e = quote(&s, " eur ", "JPY", FIRST).await.unwrap_err();
	assert_eq!(e.code, "FxRateUnavailableException");
	assert_eq!(e.message, "Exchange rate not available");
	let response = axum::response::IntoResponse::into_response(e);
	assert_eq!(response.status(), 400);
	let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(
		serde_json::from_slice::<Value>(&bytes).unwrap(),
		json!({
		"code":"FxRateUnavailableException","className":"FxRateUnavailableException","message":"Exchange rate not available",
		"fromCurrencyCode":"EUR","toCurrencyCode":"JPY","date":"2026-03-01T00:00:00.000Z"
		})
	);
	assert_eq!(fx::pending(&s), [day(FIRST)]);
}

#[tokio::test]
async fn malformed_stored_leg_falls_back_to_previous_plain_rate() {
	let s = state(false).await;
	rows(&s, D, &[("EUR", "0.9")]).await;
	rows(&s, TODAY, &[("EUR", "8e-1"), ("GBP", "0.8")]).await;
	let q = quote(&s, "GBP", "EUR", TODAY).await.unwrap();
	assert_eq!(q["rate"], "1.125");
	assert_eq!(q["rateDate"], D);
	assert_eq!(q["fetchedAt"], "2026-03-09T02:00:00Z");
	assert_eq!(
		values(&latest(&s).await["rates"], "currencyCode"),
		json!(["GBP"])
	);
}

#[tokio::test]
async fn refresh_window_counts_failures_and_serves_the_stored_snapshot() {
	let state = state(true).await;
	let fake = Fake::valid();
	let refresh = |at| fx::handle(&state, "refresh", &Value::Null, at, &fake);
	let first = refresh(clock()).await.unwrap();
	assert_eq!(
		refresh(clock() + Duration::seconds(599)).await.unwrap(),
		first
	);
	assert_eq!(fake.calls.lock().unwrap().len(), 1);
	refresh(clock() + Duration::minutes(10)).await.unwrap();
	assert_eq!(fake.calls.lock().unwrap().len(), 2);
	let error = provider::refresh(
		&state,
		&Fake::new(""),
		None,
		clock() + Duration::minutes(20),
	)
	.await
	.unwrap_err();
	assert_eq!(error.code, "ValidationException");
	assert_eq!(
		refresh(clock() + Duration::minutes(21)).await.unwrap()["rates"],
		first["rates"]
	);
	assert_eq!(fake.calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn queue_never_admits_future_dates() {
	let s = state(true).await;
	assert_eq!(
		quote(&s, "GBP", "EUR", "2026-03-11")
			.await
			.unwrap_err()
			.code,
		"FxRateUnavailableException"
	);
	assert_eq!(fx::next(&s), None);
}
#[tokio::test]
async fn backfill_queue_is_bounded() {
	let s = state(true).await;
	for i in 0..=fx::QUEUE_LIMIT {
		fx::enqueue(&s, day(TODAY) - Duration::days(i as i64), clock());
	}
	let actual: Vec<_> = fx::pending(&s);
	let expected: Vec<_> = (0..400)
		.rev()
		.map(|i| day(TODAY) - Duration::days(i))
		.collect();
	assert_eq!(actual, expected);
}

#[derive(Default)]
pub(super) struct Paused {
	pub(super) entered: tokio::sync::Notify,
	pub(super) release: tokio::sync::Notify,
}
impl provider::Source for Paused {
	async fn fetch(&self, _url: Url) -> Result<String> {
		self.entered.notify_one();
		self.release.notified().await;
		Ok(r#"{"data":{"EUR":"0.9"}}"#.to_owned())
	}
}

pub(super) async fn one_fetch(a: &BackendState, b: &BackendState) {
	let paused = Paused::default();
	let other = Fake::valid();
	fx::enqueue(a, day(D), clock());
	let fetch = provider::scheduled(a, &paused, fx::next(a), clock());
	let attempt = async {
		paused.entered.notified().await;
		fx::enqueue(a, day(D), clock());
		assert_eq!(fx::next(a), None);
		provider::scheduled(b, &other, Some(day(D)), clock())
			.await
			.unwrap();
		assert!(other.calls.lock().unwrap().is_empty());
		paused.release.notify_one();
	};
	let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
		tokio::join!(fetch, attempt)
	})
	.await
	.unwrap();
	result.unwrap();
	assert_eq!(fx::next(a), None);
	assert_eq!(
		stored(a)
			.await
			.iter()
			.filter(|r| r.rate_date == midnight(day(D)))
			.count(),
		2
	);
}
#[tokio::test]
async fn queue_keeps_the_day_claimed_during_a_fetch() {
	let s = state(true).await;
	one_fetch(&s, &s).await;
}
