//! Small defensive readers for third-party webhook JSON.

use chrono::DateTime;
use chrono::Utc;
use serde_json::Value;
use uuid::Uuid;

/// A non-empty string, or `None`.
pub(super) fn string(value: Option<&Value>) -> Option<&str> {
	value
		.and_then(Value::as_str)
		.filter(|text| !text.is_empty())
}

/// An integer from a JSON number or a numeric string. Fractions truncate,
/// as the old reader's `num.toInt()` did.
pub(super) fn int(value: Option<&Value>) -> Option<i64> {
	match value? {
		Value::Number(number) => number
			.as_i64()
			.or_else(|| number.as_f64().map(|f| f as i64)),
		Value::String(text) => text.parse().ok(),
		_ => None,
	}
}

/// A time from whole Unix seconds.
pub(super) fn unix_seconds(value: Option<&Value>) -> Option<DateTime<Utc>> {
	DateTime::from_timestamp(int(value)?, 0)
}

/// A time from Unix milliseconds.
pub(super) fn unix_millis(value: Option<&Value>) -> Option<DateTime<Utc>> {
	DateTime::from_timestamp_millis(int(value)?)
}

/// Whether `value` is a hyphenated UUID, as OpenBudget user ids are.
pub(super) fn uuid(value: Option<&str>) -> Option<Uuid> {
	let text = value?;
	if text.len() != 36 {
		return None;
	}
	Uuid::parse_str(text).ok()
}
