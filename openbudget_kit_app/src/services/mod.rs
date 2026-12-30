//! API configuration and per-application session.

use chrono::NaiveDate;

pub(crate) mod appearance;
pub(crate) mod bank_link;
pub(crate) mod display;
pub(crate) mod books;
// Only native hosts hand the app links; the browser opens them as pages.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
pub(crate) mod deep_link;
pub(crate) mod foreground;
pub(crate) mod import_csv;
pub(crate) mod intake;
pub(crate) mod live;
pub(crate) mod notices;
pub(crate) mod private_ai;
pub(crate) mod reader;
pub(crate) mod register;

pub(crate) mod budget_accounts;
pub mod session;
pub(crate) mod setup;
// Only the phone apps open with an animation.
#[cfg(all(
	target_arch = "wasm32",
	any(feature = "ios", feature = "android"),
	not(feature = "web")
))]
pub(crate) mod splash;
pub mod tasks;
pub(crate) mod unread;
pub(crate) mod wallet_address;

/// Gets the current civil date in the entity's time zone.
pub(crate) fn entity_today(zone: &str) -> Option<NaiveDate> {
	entity_date_at(current_unix_ms()?, zone)
}

/// Reads the current wall clock, if the host has supplied one.
pub(crate) fn current_unix_ms() -> Option<i64> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		let now = js_sys::Date::now();
		now.is_finite().then_some(now as i64)
	}
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	{
		// Zero means the native host has never supplied time.
		let now = leptoskit::query::now_ms();
		if now == 0 {
			return None;
		}
		i64::try_from(now).ok()
	}
	#[cfg(not(target_arch = "wasm32"))]
	{
		Some(chrono::Utc::now().timestamp_millis())
	}
	#[cfg(all(target_arch = "wasm32", not(feature = "web"), not(feature = "native")))]
	{
		None
	}
}

/// Whether `zone` names an IANA time zone (for example `Europe/London` or `UTC`).
pub(crate) fn is_valid_iana_zone(zone: &str) -> bool {
	if zone == "UTC" || zone == "Etc/UTC" {
		return true;
	}
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		web_tz::is_valid_iana_zone(zone)
	}
	#[cfg(any(
		not(target_arch = "wasm32"),
		all(feature = "native", not(feature = "web"))
	))]
	{
		jiff::tz::TimeZone::get(zone).is_ok()
	}
	#[cfg(all(target_arch = "wasm32", not(feature = "web"), not(feature = "native")))]
	{
		false
	}
}

/// Interprets a host timestamp in the entity's time zone.
pub(crate) fn entity_date_at(unix_ms: i64, zone: &str) -> Option<NaiveDate> {
	if zone == "UTC" || zone == "Etc/UTC" {
		return chrono::DateTime::from_timestamp_millis(unix_ms).map(|dt| dt.date_naive());
	}
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		web_tz::date_at(unix_ms, zone)
	}
	#[cfg(any(
		not(target_arch = "wasm32"),
		all(feature = "native", not(feature = "web"))
	))]
	{
		let day = jiff::Timestamp::from_millisecond(unix_ms)
			.ok()?
			.in_tz(zone)
			.ok()?
			.date();
		NaiveDate::from_ymd_opt(
			day.year().into(),
			day.month().try_into().ok()?,
			day.day().try_into().ok()?,
		)
	}
	#[cfg(all(target_arch = "wasm32", not(feature = "web"), not(feature = "native")))]
	{
		let _ = unix_ms;
		None
	}
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "web")))]
fn parse_iso_ymd(text: &str) -> Option<NaiveDate> {
	let mut parts = text.split('-');
	let year: i32 = parts.next()?.parse().ok()?;
	let month: u32 = parts.next()?.parse().ok()?;
	let day: u32 = parts.next()?.parse().ok()?;
	if parts.next().is_some() {
		return None;
	}
	NaiveDate::from_ymd_opt(year, month, day)
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "web")))]
fn looks_like_iana_zone_name(zone: &str) -> bool {
	// Reject empty strings, whitespace, and bare numeric offsets such as
	// "+01:00" that modern ECMA-402 accepts but IANA zone names do not use.
	zone.as_bytes()
		.first()
		.is_some_and(u8::is_ascii_alphabetic)
		&& !zone.bytes().any(|byte| byte.is_ascii_whitespace())
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod web_tz {
	use std::cell::RefCell;

	use chrono::NaiveDate;
	use js_sys::Array;
	use js_sys::Date;
	use js_sys::Function;
	use js_sys::Object;
	use js_sys::Reflect;
	use wasm_bindgen::JsCast;
	use wasm_bindgen::JsValue;

	use super::looks_like_iana_zone_name;
	use super::parse_iso_ymd;

	thread_local! {
		static LAST_FORMATTER: RefCell<Option<(String, JsValue, Function)>> =
			const { RefCell::new(None) };
	}

	fn make_formatter(zone: &str, with_date_fields: bool) -> Option<JsValue> {
		let intl = Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
		let ctor = Reflect::get(&intl, &"DateTimeFormat".into())
			.ok()?
			.dyn_into::<Function>()
			.ok()?;
		let options = Object::new();
		let _ = Reflect::set(&options, &"timeZone".into(), &JsValue::from_str(zone)).ok()?;
		if with_date_fields {
			let _ = Reflect::set(&options, &"year".into(), &"numeric".into()).ok()?;
			let _ = Reflect::set(&options, &"month".into(), &"2-digit".into()).ok()?;
			let _ = Reflect::set(&options, &"day".into(), &"2-digit".into()).ok()?;
		}
		let args = Array::of2(&JsValue::from_str("en-CA"), &JsValue::from(options));
		Reflect::construct(&ctor, &args).ok()
	}

	pub(super) fn is_valid_iana_zone(zone: &str) -> bool {
		looks_like_iana_zone_name(zone) && make_formatter(zone, false).is_some()
	}

	pub(super) fn date_at(unix_ms: i64, zone: &str) -> Option<NaiveDate> {
		if !looks_like_iana_zone_name(zone) {
			return None;
		}
		let (formatter, format_fn) = LAST_FORMATTER.with(|slot| {
			let mut slot = slot.borrow_mut();
			if let Some((cached_zone, formatter, format_fn)) = slot.as_ref()
				&& cached_zone == zone
			{
				return Some((formatter.clone(), format_fn.clone()));
			}
			let formatter = make_formatter(zone, true)?;
			let format_fn = Reflect::get(&formatter, &"format".into())
				.ok()?
				.dyn_into::<Function>()
				.ok()?;
			*slot = Some((zone.to_owned(), formatter.clone(), format_fn.clone()));
			Some((formatter, format_fn))
		})?;
		let date = Date::new(&JsValue::from_f64(unix_ms as f64));
		let formatted = format_fn
			.call1(&formatter, &JsValue::from(date))
			.ok()?
			.as_string()?;
		parse_iso_ymd(&formatted)
	}
}

/// Today in UTC as `YYYY-MM-DD`, read from the host clock on every platform so
/// a new form opens on the same date natively and on the web. Empty only while
/// a native host has not supplied the time.
pub(crate) fn initial_date() -> String {
	entity_today("UTC")
		.map(|day| day.to_string())
		.unwrap_or_default()
}

/// Creates a client for the current platform and configured API origin.
pub fn client() -> Result<openbudget_api::Client, openbudget_api::Error> {
	let url = configured_api_url();
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	let client = openbudget_api::Client::new_guest(
		openbudget_api::Environment::Prod,
		Some(&url),
	);
	#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
	let client = openbudget_api::Client::new(
		openbudget_api::Environment::Prod,
		Some(&url),
	);
	client.map(|client| client.keeping_reads(current_unix_ms))
}

/// The production API origin.
pub const PRODUCTION_API_URL: &str = openbudget_api::PRODUCTION_API_URL;
/// The API of a server running on this machine.
pub const LOCAL_API_URL: &str = openbudget_api::LOCAL_API_URL;

/// Resolves the API URL. Overrides are
/// trimmed and normalized with a trailing slash. No network calls are made.
pub fn api_url(api_override: &str, environment_url: &str) -> String {
	let override_url = api_override.trim();
	let url = if override_url.is_empty() {
		environment_url.trim()
	} else {
		override_url
	};
	if url.is_empty() || url.ends_with('/') {
		url.to_owned()
	} else {
		format!("{url}/")
	}
}

/// The API URL the app calls. Set `OPENBUDGET_API_URL` or `API_URL` when
/// building; the former wins. Without either, the web app calls the origin
/// that served it, so every domain it is served from reaches its own server.
/// Server, native and browser extension builds use the production URL.
pub fn configured_api_url() -> String {
	resolve_api_url(
		option_env!("OPENBUDGET_API_URL").unwrap_or(""),
		option_env!("API_URL").unwrap_or(""),
		page_origin().as_deref(),
	)
}

/// Picks the override, then the environment URL, then the web page's origin,
/// then production. Only an HTTP(S) origin can serve the API.
fn resolve_api_url(api_override: &str, environment_url: &str, page_origin: Option<&str>) -> String {
	let environment_url = environment_url.trim();
	let fallback = if environment_url.is_empty() {
		page_origin
			.filter(|origin| origin.starts_with("https://") || origin.starts_with("http://"))
			.unwrap_or(PRODUCTION_API_URL)
	} else {
		environment_url
	};
	api_url(api_override, fallback)
}

/// The web address of a build that no web page is running: the one it was
/// configured with, or OpenBudget's own. Links that carry secrets start with
/// it, so a build with no setting falls back to nothing else.
#[cfg(any(test, not(all(target_arch = "wasm32", feature = "web"))))]
pub(crate) fn web_origin(configured: Option<&str>) -> String {
	configured
		.map(|url| url.trim().trim_end_matches('/'))
		.filter(|url| !url.is_empty())
		.unwrap_or(openbudget_api::WEB_ORIGIN)
		.to_owned()
}

/// The origin of the page running the web app. An extension page's origin has
/// no API behind it, and server and native builds have no page.
fn page_origin() -> Option<String> {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		web_sys::window().and_then(|window| window.location().origin().ok())
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	{
		None
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// New forms open on the host clock's date through the same path on
	/// every platform, rather than empty on the native guest.
	#[test]
	fn new_forms_open_on_today_in_utc() {
		let today = entity_today("UTC").unwrap();
		assert_eq!(initial_date(), today.to_string());
	}

	#[test]
	fn override_takes_precedence_and_is_normalized() {
		assert_eq!(
			api_url(" https://example.test/api ", LOCAL_API_URL),
			"https://example.test/api/"
		);
		assert_eq!(
			api_url("  ", PRODUCTION_API_URL),
			PRODUCTION_API_URL
		);
		assert_eq!(
			api_url("  ", LOCAL_API_URL),
			LOCAL_API_URL
		);
		assert_eq!(PRODUCTION_API_URL, openbudget_api::PRODUCTION_API_URL);
		assert_eq!(LOCAL_API_URL, openbudget_api::LOCAL_API_URL);
	}

	#[test]
	fn builds_without_a_web_address_use_openbudgets_own() {
		for missing in [None, Some(""), Some("  "), Some("/")] {
			assert_eq!(web_origin(missing), "https://openbudget.fun");
		}
		assert_eq!(
			web_origin(Some(" https://budget.example.com/ ")),
			"https://budget.example.com"
		);
	}

	#[test]
	fn web_defaults_to_the_origin_that_served_the_page() {
		for origin in [
			"https://openbudget.fun",
			"https://www.openbudget.fun",
			"https://openbudget-ifiok.leptoskit.dev",
			"http://localhost:3000",
		] {
			assert_eq!(
				resolve_api_url("", "  ", Some(origin)),
				format!("{origin}/")
			);
		}
	}

	#[test]
	fn build_time_urls_win_over_the_page_origin() {
		let page = Some("https://openbudget.fun");
		assert_eq!(
			resolve_api_url(" https://override.test/api ", LOCAL_API_URL, page),
			"https://override.test/api/"
		);
		assert_eq!(
			resolve_api_url("  ", "https://environment.test", page),
			"https://environment.test/"
		);
		assert_eq!(
			resolve_api_url(PRODUCTION_API_URL, "", page),
			PRODUCTION_API_URL
		);
	}

	#[test]
	fn builds_without_a_web_origin_use_production() {
		for origin in [None, Some(""), Some("null"), Some("chrome-extension://abc")] {
			assert_eq!(resolve_api_url("", "", origin), PRODUCTION_API_URL);
		}
		// This build is not a web page, as server and native builds are not.
		assert_eq!(page_origin(), None);
		assert_eq!(
			configured_api_url(),
			resolve_api_url(
				option_env!("OPENBUDGET_API_URL").unwrap_or(""),
				option_env!("API_URL").unwrap_or(""),
				None,
			)
		);
	}

	/// Registration and sign-in go to the page's own server when the build
	/// names no API URL.
	#[tokio::test]
	async fn registration_and_sign_in_call_the_page_origin() {
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let origin = format!("http://{}", listener.local_addr().unwrap());
		let url = resolve_api_url("", "", Some(&origin));
		let client =
			openbudget_api::Client::new_json(openbudget_api::Environment::Prod, Some(&url))
				.unwrap();
		let server = tokio::spawn(async move {
			let mut lines = Vec::new();
			for _ in 0..2 {
				lines.push(refuse(&listener).await);
			}
			lines
		});

		assert!(
			client
				.start_registration("person@example.test")
				.await
				.is_err()
		);
		assert!(
			client
				.sign_in("person@example.test", "not-a-password")
				.await
				.is_err()
		);

		assert_eq!(
			server.await.unwrap(),
			[
				"POST /emailIdp/startRegistration HTTP/1.1",
				"POST /emailIdp/login HTTP/1.1",
			]
		);
	}

	/// Reads one request, refuses it, and returns its request line.
	async fn refuse(listener: &tokio::net::TcpListener) -> String {
		use tokio::io::AsyncBufReadExt;
		use tokio::io::AsyncReadExt;
		use tokio::io::AsyncWriteExt;

		let (stream, _) = listener.accept().await.unwrap();
		let mut stream = tokio::io::BufReader::new(stream);
		let mut request_line = String::new();
		stream.read_line(&mut request_line).await.unwrap();
		let mut length = 0;
		loop {
			let mut header = String::new();
			stream.read_line(&mut header).await.unwrap();
			if header == "\r\n" {
				break;
			}
			if let Some((name, value)) = header.split_once(':')
				&& name.eq_ignore_ascii_case("content-length")
			{
				length = value.trim().parse().unwrap();
			}
		}
		stream.read_exact(&mut vec![0; length]).await.unwrap();
		stream
			.write_all(b"HTTP/1.1 400 refused\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
			.await
			.unwrap();
		request_line.trim_end().to_owned()
	}

	#[test]
	fn entity_date_and_iana_zone_helpers_cover_utc_and_named_zones() {
		// 2026-12-12T22:00:00Z is Dec 12 in UTC/London/New York and Dec 13 in Tokyo.
		let ms = 1_797_112_800_000;
		assert_eq!(
			entity_date_at(ms, "UTC"),
			NaiveDate::from_ymd_opt(2026, 12, 12)
		);
		assert_eq!(
			entity_date_at(ms, "Etc/UTC"),
			NaiveDate::from_ymd_opt(2026, 12, 12)
		);
		assert_eq!(
			entity_date_at(ms, "Asia/Tokyo"),
			NaiveDate::from_ymd_opt(2026, 12, 13)
		);
		assert_eq!(entity_date_at(ms, "Invalid/Zone"), None);

		assert!(is_valid_iana_zone("UTC"));
		assert!(is_valid_iana_zone("Etc/UTC"));
		assert!(is_valid_iana_zone("Europe/London"));
		assert!(!is_valid_iana_zone(""));
		assert!(!is_valid_iana_zone("+01:00"));
		assert!(!is_valid_iana_zone(" Europe/London "));
		assert!(!is_valid_iana_zone("Invalid/Zone"));

		assert!(looks_like_iana_zone_name("Europe/London"));
		assert!(!looks_like_iana_zone_name("+01:00"));
		assert!(!looks_like_iana_zone_name("-05:00"));
		assert!(!looks_like_iana_zone_name(""));
		assert!(!looks_like_iana_zone_name("Europe/London "));

		assert_eq!(
			parse_iso_ymd("2026-12-03"),
			NaiveDate::from_ymd_opt(2026, 12, 3)
		);
		assert_eq!(parse_iso_ymd("2026-13-01"), None);
		assert_eq!(parse_iso_ymd("2026-12-03-01"), None);
		assert_eq!(parse_iso_ymd("not-a-date"), None);
	}
}
