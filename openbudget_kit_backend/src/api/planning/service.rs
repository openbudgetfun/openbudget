use chrono::DateTime;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;

use super::ApiError;
use super::BackendState;
use super::RoleLevel;
use super::goals;
use super::imagine;
use super::notices;
use super::parse_id;
use super::preferences;
use super::prices;
use super::purchase;

pub(super) type User = Id<leptoskit_auth::Account>;
pub(super) type Result<T> = std::result::Result<T, ApiError>;
pub(super) type Time = DateTime<Utc>;
pub(super) fn midnight(d: NaiveDate) -> Time {
	d.and_hms_opt(0, 0, 0).unwrap().and_utc()
}
pub(super) fn local(e: &Entity, now: Time) -> Result<(NaiveDate, i8)> {
	let z = jiff::Timestamp::from_second(now.timestamp())
		.and_then(|t| t.in_tz(&e.time_zone))
		.map_err(|_| ApiError::validation("Unknown IANA time zone"))?;
	Ok((
		NaiveDate::from_ymd_opt(z.year().into(), z.month() as u32, z.day() as u32).unwrap(),
		z.hour(),
	))
}
pub(super) fn today(e: &Entity) -> Result<NaiveDate> {
	Ok(local(e, Utc::now())?.0)
}
pub(super) fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
	v[key]
		.as_str()
		.ok_or_else(|| ApiError::validation(format!("{key} is required.")))
}
pub(super) fn decode<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T> {
	serde_json::from_value(v.clone()).map_err(|e| ApiError::validation(e.to_string()))
}
/// One argument, decoded; what is wrong with it is said with its name.
pub(super) fn field<T: serde::de::DeserializeOwned>(v: &Value, key: &str) -> Result<T> {
	serde_json::from_value(v[key].clone()).map_err(|e| {
		ApiError::validation(if v[key].is_null() {
			format!("{key} is required.")
		} else {
			format!("{key} is not valid: {e}.")
		})
	})
}
pub(super) fn range(n: i64, k: &str, min: i64, max: i64) -> Result<i64> {
	if !(min..=max).contains(&n) {
		return Err(ApiError::validation(format!(
			"{k} must be between {min} and {max}."
		)));
	}
	Ok(n)
}
pub(super) fn number(v: &Value, k: &str, default: i64) -> Result<i64> {
	if v[k].is_null() {
		Ok(default)
	} else {
		field(v, k)
	}
}
/// The country whose tax rules a plan may use, empty until someone has said
/// where the budget pays tax. Pay figures and sources that are not about tax
/// go by the budget's own country instead.
pub(super) fn tax_country(e: &Entity) -> &str {
	e.tax_country().unwrap_or_default()
}
pub(super) fn disclaimer(e: &Entity) -> &'static str {
	match tax_country(e) {
		"GB" => "gb",
		"US" => "us",
		"DE" => "de",
		"NG" => "ng",
		_ => "universal",
	}
}

/// The planning endpoints for callers outside the router (MCP and applied
/// proposals), with a user and entity scope they have already verified.
pub(crate) async fn call(
	s: &BackendState,
	user: User,
	endpoint: &str,
	m: &str,
	v: &Value,
) -> Result<Value> {
	if endpoint == "purchase" && m == "housePriceTrend" {
		return prices::latest(s, text(v, "regionSlug")?).await;
	}
	if endpoint == "notice" && matches!(m, "update" | "delete") {
		return notices::edit(s, user, m, v).await;
	}
	let role = if matches!(
		m,
		"save"
			| "create"
			| "delete"
			| "answer"
			| "setSector"
			| "savePreference"
			| "deletePreference"
	) || (endpoint == "notice" && m == "review")
	{
		RoleLevel::Editor
	} else {
		RoleLevel::Viewer
	};
	let (e, _) = s
		.require_entity(user, parse_id(text(v, "entityId")?, "entityId")?, role)
		.await?;
	match endpoint {
		"notice" => notices::handle(s, &e, m, v).await,
		"goal" if matches!(m, "answer" | "setSector" | "incomeIdeas") => {
			preferences::handle(s, &e, m, v).await
		}
		"goal" => goals::handle(s, &e, m, v).await,
		"purchase" if matches!(m, "listPreferences" | "savePreference" | "deletePreference") => {
			preferences::handle(s, &e, m, v).await
		}
		"purchase" => purchase::handle(s, &e, m, v).await,
		"imagine" => imagine::handle(s, &e, m, v).await,
		_ => Err(ApiError::not_found("Unknown endpoint")),
	}
}
