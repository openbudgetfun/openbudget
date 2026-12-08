//! Serverpod configuration and per-application session.

use chrono::NaiveDate;
use jiff::Timestamp;

pub(crate) mod appearance;
pub(crate) mod books;
pub(crate) mod import_csv;
pub(crate) mod intake;
pub(crate) mod notices;
pub(crate) mod private_ai;
pub(crate) mod reader;
pub(crate) mod register;

pub(crate) mod budget_accounts;
pub mod session;
pub(crate) mod setup;
pub mod tasks;
pub(crate) mod wallet_address;

/// Gets the current civil date in the entity's time zone.
pub(crate) fn entity_today(zone: &str) -> Option<NaiveDate> {
	entity_date_at(current_unix_ms()?, zone)
}

/// Reads the current wall clock, if the host has supplied one.
pub(crate) fn current_unix_ms() -> Option<i64> {
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	let now = {
		// Zero means the native host has never supplied time.
		let now = leptoskit::query::now_ms();
		if now == 0 {
			return None;
		}
		i64::try_from(now).ok()?
	};
	#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
	let now = chrono::Utc::now().timestamp_millis();
	Some(now)
}

/// Interprets a host timestamp in the entity's time zone.
pub(crate) fn entity_date_at(unix_ms: i64, zone: &str) -> Option<NaiveDate> {
	let day = Timestamp::from_millisecond(unix_ms)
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

/// Today in UTC as `YYYY-MM-DD`, read from the host clock on every platform so
/// a new form opens on the same date natively and on the web. Empty only while
/// a native host has not supplied the time.
pub(crate) fn initial_date() -> String {
	entity_today("UTC")
		.map(|day| day.to_string())
		.unwrap_or_default()
}

/// Creates a client for the current platform and configured API origin.
pub fn client() -> Result<openbudget_serverpod_client::Client, openbudget_serverpod_client::Error> {
	let url = configured_serverpod_api_url();
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	return openbudget_serverpod_client::Client::new_guest(
		openbudget_serverpod_client::Environment::Prod,
		Some(&url),
	);
	#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
	openbudget_serverpod_client::Client::new(
		openbudget_serverpod_client::Environment::Prod,
		Some(&url),
	)
}

/// The production Serverpod origin used by the existing app.
pub const PRODUCTION_API_URL: &str = "https://api.openbudget.app/";
/// The development Serverpod origin used by the existing app.
pub const STAGING_API_URL: &str = "https://api-staging.openbudget.app/";

/// Resolves the same URL precedence as the Flutter client. Overrides are
/// trimmed and normalized with a trailing slash. No network calls are made.
pub fn serverpod_api_url(api_override: &str, environment_url: &str) -> String {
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

/// Compile-time configuration for the future Serverpod client. Set
/// `OPENBUDGET_API_URL` or `API_URL` when building; the former wins, matching
/// the Flutter client. Without an override, the production URL is used.
pub fn configured_serverpod_api_url() -> String {
	let environment_url = option_env!("API_URL").unwrap_or(PRODUCTION_API_URL);
	serverpod_api_url(
		option_env!("OPENBUDGET_API_URL").unwrap_or(""),
		environment_url,
	)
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
			serverpod_api_url(" https://example.test/api ", STAGING_API_URL),
			"https://example.test/api/"
		);
		assert_eq!(
			serverpod_api_url("  ", PRODUCTION_API_URL),
			PRODUCTION_API_URL
		);
	}
}
