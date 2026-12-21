//! Typed reads of one RPC's JSON arguments.
//!
//! A JSON `null` counts as absent, the way the retired server treated a
//! named argument it was not given. A present value of the wrong type is a
//! `ValidationException`, never a silent default.

use chrono::Timelike;
use openbudget_db::Id;
use openbudget_db::Timestamp;
use serde_json::Value;

use crate::api::budget::parse_timestamp;
use crate::api::codec::ApiError;
use crate::api::state::parse_id;

pub(super) struct Args<'a>(pub(super) &'a Value);

impl Args<'_> {
	fn raw(&self, key: &str) -> Option<&Value> {
		self.0.get(key).filter(|value| !value.is_null())
	}

	fn missing(key: &str) -> ApiError {
		ApiError::validation(format!("{key} is required"))
	}

	fn wrong(key: &str) -> ApiError {
		ApiError::validation(format!("{key} has the wrong type"))
	}

	pub(super) fn has(&self, key: &str) -> bool {
		self.raw(key).is_some()
	}

	pub(super) fn opt_str(&self, key: &str) -> Result<Option<&str>, ApiError> {
		match self.raw(key) {
			None => Ok(None),
			Some(Value::String(text)) => Ok(Some(text.as_str())),
			Some(_) => Err(Self::wrong(key)),
		}
	}

	pub(super) fn str(&self, key: &str) -> Result<&str, ApiError> {
		self.opt_str(key)?.ok_or_else(|| Self::missing(key))
	}

	pub(super) fn opt_id<T>(&self, key: &str) -> Result<Option<Id<T>>, ApiError> {
		self.opt_str(key)?
			.map(|raw| parse_id::<T>(raw, key))
			.transpose()
	}

	pub(super) fn id<T>(&self, key: &str) -> Result<Id<T>, ApiError> {
		self.opt_id(key)?.ok_or_else(|| Self::missing(key))
	}

	pub(super) fn ids<T>(&self, key: &str) -> Result<Vec<Id<T>>, ApiError> {
		match self.raw(key) {
			None => Err(Self::missing(key)),
			Some(Value::Array(items)) => items
				.iter()
				.map(|item| match item {
					Value::String(raw) => parse_id::<T>(raw, key),
					_ => Err(Self::wrong(key)),
				})
				.collect(),
			Some(_) => Err(Self::wrong(key)),
		}
	}

	pub(super) fn opt_i64(&self, key: &str) -> Result<Option<i64>, ApiError> {
		match self.raw(key) {
			None => Ok(None),
			Some(value) => value.as_i64().map(Some).ok_or_else(|| Self::wrong(key)),
		}
	}

	pub(super) fn i64(&self, key: &str) -> Result<i64, ApiError> {
		self.opt_i64(key)?.ok_or_else(|| Self::missing(key))
	}

	pub(super) fn opt_i32(&self, key: &str) -> Result<Option<i32>, ApiError> {
		self.opt_i64(key)?
			.map(|value| i32::try_from(value).map_err(|_| Self::wrong(key)))
			.transpose()
	}

	pub(super) fn i32(&self, key: &str) -> Result<i32, ApiError> {
		self.opt_i32(key)?.ok_or_else(|| Self::missing(key))
	}

	pub(super) fn opt_bool(&self, key: &str) -> Result<Option<bool>, ApiError> {
		match self.raw(key) {
			None => Ok(None),
			Some(Value::Bool(flag)) => Ok(Some(*flag)),
			Some(_) => Err(Self::wrong(key)),
		}
	}

	/// A `clear…` flag: absent means `false`.
	pub(super) fn flag(&self, key: &str) -> Result<bool, ApiError> {
		Ok(self.opt_bool(key)?.unwrap_or(false))
	}

	/// A civil date: UTC midnight, as the retired server stored every
	/// calendar date. A time of day is a `ValidationException`.
	pub(super) fn opt_date(&self, key: &str) -> Result<Option<Timestamp>, ApiError> {
		self.opt_str(key)?
			.map(|raw| civil_date(raw, key))
			.transpose()
	}

	/// The raw value, for nested inputs such as allocation lists.
	pub(super) fn value(&self, key: &str) -> Option<&Value> {
		self.raw(key)
	}
}

/// Parses `raw` and requires it to be a UTC calendar date: a bare
/// `YYYY-MM-DD`, or midnight written in UTC (`Z` or `+00:00`), as the
/// register reads dates. `01:00+01:00` names the same instant but not a UTC
/// date, so it is refused rather than normalised.
pub(super) fn civil_date(raw: &str, key: &str) -> Result<Timestamp, ApiError> {
	if raw.len() != 10 && !raw.ends_with('Z') && !raw.ends_with("+00:00") {
		return Err(ApiError::validation(format!("{key} must be a UTC calendar date")));
	}
	let parsed = parse_timestamp(raw)
		.map_err(|_| ApiError::validation(format!("{key} must be a UTC calendar date")))?;
	if !is_civil(parsed) {
		return Err(ApiError::validation(format!(
			"{key} must be a UTC calendar date"
		)));
	}
	Ok(parsed)
}

/// True for UTC midnight.
pub(super) fn is_civil(at: Timestamp) -> bool {
	at.num_seconds_from_midnight() == 0 && at.nanosecond() == 0
}

/// Trims `raw` and maps blank to `None`, the old notes and memos rule.
pub(super) fn trimmed(raw: Option<&str>) -> Option<String> {
	raw.map(str::trim)
		.filter(|text| !text.is_empty())
		.map(str::to_owned)
}
