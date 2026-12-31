//! Authenticated reports and global daily rates.

mod assets;
mod crypto;
pub(super) mod fx;
mod plan;
mod provider;
#[cfg(test)]
mod tests;
mod worth;

pub(crate) use fx::backfill as request_rate_backfill;
pub(super) use plan::MonthFigures;
pub(super) use plan::single_month;
pub(super) use worth::valuation as valuation_account;

use axum::response::Response;
use chrono::DateTime;
use chrono::Datelike;
use chrono::NaiveDate as Day;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Tx;
use openbudget_db::UserSettings;
use openbudget_money::MAX_SAFE_MINOR;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::encode_response;
use crate::api::reads;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

type User = Id<AuthAccount>;
type Time = DateTime<Utc>;
type Result<T> = std::result::Result<T, ApiError>;

pub(super) fn midnight(date: Day) -> Time {
	date.and_hms_opt(0, 0, 0).unwrap().and_utc()
}

fn date(args: &Value, key: &str) -> Result<Day> {
	let raw = args[key].as_str().unwrap_or_default();
	let error = || {
		ApiError::validation(if key == "date" {
			"FX rate date must be a UTC calendar date".into()
		} else {
			format!("{key} must be a UTC calendar date between 1900 and 9999")
		})
	};
	let d = super::parse_timestamp(raw).map_err(|_| error())?;
	if d != midnight(d.date_naive()) || !(1900..=9999).contains(&d.year()) {
		return Err(error());
	}
	Ok(d.date_naive())
}

fn today(entity: Option<&Entity>, now: Time) -> Result<Day> {
	let Some(e) = entity else {
		return Ok(now.date_naive());
	};
	let z = jiff::Timestamp::from_second(now.timestamp())
		.and_then(|t| t.in_tz(&e.time_zone))
		.map_err(|_| ApiError::validation("Unknown IANA time zone"))?;
	Ok(Day::from_ymd_opt(z.year().into(), z.month() as u32, z.day() as u32).unwrap())
}

pub(super) fn currency(raw: &str) -> Result<&'static openbudget_money::Currency> {
	openbudget_money::currency_for_code(raw)
		.ok_or_else(|| ApiError::validation(format!("Unsupported currency: {}", raw.trim())))
}

/// Authorize before creating settings. A serializable snapshot cannot see
/// a concurrent first insert even after waiting for the settings lock.
/// Only on first use, close it, initialize separately, then read access,
/// currency and all the figures together in a fresh read-only snapshot.
async fn reporting_snapshot<T, F>(
	state: &BackendState,
	user: User,
	args: &Value,
	prepare: impl Fn() -> F,
) -> Result<(Tx, T, &'static str)>
where
	F: Future<Output = Result<(Tx, T)>>,
{
	let (tx, scope) = prepare().await?;
	if !args["currencyCode"].is_null() {
		let code = currency(args["currencyCode"].as_str().unwrap_or_default())?.code;
		return Ok((tx, scope, code));
	}
	let settings = || UserSettings::query().filter(|s| s.user_id.eq(user));
	if let Some(row) = settings().first(&tx).await? {
		return Ok((tx, scope, currency(&row.reporting_currency_code)?.code));
	}
	tx.commit().await?;
	super::household::load_settings(state, user).await?;
	let (tx, scope) = prepare().await?;
	let row = settings().one(&tx).await?;
	Ok((tx, scope, currency(&row.reporting_currency_code)?.code))
}

fn safe(amount: i128, context: &str) -> Result<i64> {
	if amount.unsigned_abs() > MAX_SAFE_MINOR as u128 {
		return Err(ApiError::validation(format!(
			"{context} exceeds the safe minor-unit range"
		)));
	}
	Ok(amount as i64)
}
fn add(a: i64, b: i64, context: &str) -> Result<i64> {
	safe(i128::from(a) + i128::from(b), context)
}

/// `report/netWorth` for a caller outside the router, the MCP tool: the
/// route's own scope, conversion and completeness, as of today.
pub(crate) async fn net_worth(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	Box::pin(worth::read(state, user, args, false, Utc::now())).await
}

pub(super) async fn dispatch(
	state: &BackendState,
	user: User,
	endpoint: &str,
	method: &str,
	fmt: WireFormat,
	args: &Value,
) -> Result<Option<Response>> {
	Box::pin(call(state, user, endpoint, method, fmt, args, Utc::now())).await
}

async fn call(
	state: &BackendState,
	user: User,
	endpoint: &str,
	method: &str,
	fmt: WireFormat,
	args: &Value,
	now: Time,
) -> Result<Option<Response>> {
	let result = match (endpoint, method) {
		("fxRate", "latest" | "refresh" | "quote" | "getRate" | "list") => {
			fx::handle(state, method, args, now, &provider::CurrencyApi).await?
		}
		("report", "netWorth" | "netWorthHistory") => {
			worth::read(state, user, args, method == "netWorthHistory", now).await?
		}
		("report", "cryptoBreakdown") => {
			let id = parse_id(args["entityId"].as_str().unwrap_or_default(), "entityId")?;
			let (tx, entity, report) = reporting_snapshot(state, user, args, || async {
				let tx = state.db.begin_serializable().await?;
				let entity = worth::authorized(&tx, user, vec![id]).await?.remove(0);
				Ok((tx, entity))
			})
			.await?;
			let day = today(Some(&entity), now)?;
			let view = crypto::read(&tx, id, args, report, day, now).await?;
			reads::finish(tx).await?;
			if view["isComplete"] == false {
				fx::enqueue(state, day, now)
			}
			view
		}
		("report", "spending" | "monthSummaries" | "ageOfMoney") => {
			let id = parse_id(args["entityId"].as_str().unwrap_or_default(), "entityId")?;
			let facts = state.month_facts.reader();
			let tx = state.db.begin_serializable().await?;
			let entity = worth::authorized(&tx, user, vec![id]).await?.remove(0);
			let view = match method {
				"spending" => plan::spending(&tx, id, args).await?,
				"monthSummaries" => plan::summaries(&tx, &facts, id, args).await?,
				_ => plan::age(&tx, id, today(Some(&entity), now)?).await?,
			};
			reads::finish(tx).await?;
			view
		}
		_ => return Ok(None),
	};
	Ok(Some(encode_response(fmt, &result)))
}

/// `report.spending` for an in-process reader such as the Money guide: the
/// same role check, snapshot and rows, without the RPC's encoding.
///
/// # Errors
///
/// Whatever `report.spending` answers for the same arguments.
pub(in crate::api) async fn spending(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	let id = parse_id(args["entityId"].as_str().unwrap_or_default(), "entityId")?;
	state.require_entity(user, id, RoleLevel::Viewer).await?;
	let tx = state.db.begin_serializable().await?;
	let view = plan::spending(&tx, id, args).await?;
	reads::finish(tx).await?;
	Ok(view)
}

/// The figures a widget reads, for a caller whose access to the budget is
/// already checked, in one snapshot.
pub(in crate::api) mod widgets {
	use std::collections::HashMap;

	use openbudget_core::budgeting::EnvelopeMonthBalance;
	use openbudget_core::budgeting::month_key_of;
	use openbudget_db::Envelope;
	use openbudget_db::MonthlyAllocation;
	use openbudget_db::Transaction;

	use super::*;

	/// What was spent on each day, as positive amounts.
	pub(in crate::api) async fn daily(
		state: &BackendState,
		entity: Id<Entity>,
		from: Day,
		to: Day,
		envelope: Option<Id<Envelope>>,
	) -> Result<HashMap<Day, i64>> {
		let tx = state.db.begin_serializable().await?;
		let days = plan::daily(&tx, entity, from, to, envelope).await?;
		reads::finish(tx).await?;
		Ok(days)
	}

	/// The plan's totals for each month from `from` to `to`.
	pub(in crate::api) async fn months(
		state: &BackendState,
		entity: Id<Entity>,
		from: i32,
		to: i32,
	) -> Result<Vec<openbudget_api::BudgetSummary>> {
		let facts = state.month_facts.reader();
		let tx = state.db.begin_serializable().await?;
		let rows = plan::range(&tx, &facts, entity, from, to).await?;
		reads::finish(tx).await?;
		Ok(rows)
	}

	/// One envelope's figures in each of `months`, and its activity then from
	/// before an account's opening balance.
	pub(in crate::api) async fn envelope(
		state: &BackendState,
		entity: Id<Entity>,
		envelope: Id<Envelope>,
		months: &[i32],
	) -> Result<Vec<(EnvelopeMonthBalance, i64)>> {
		let facts = state.month_facts.reader();
		let tx = state.db.begin_serializable().await?;
		let key = envelope.to_string();
		let mut out = Vec::with_capacity(months.len());
		for month in months {
			let figures = plan::single_month(&tx, &facts, entity, *month).await?;
			out.push((
				figures.balances.get(&key).copied().unwrap_or_default(),
				figures.history.get(&key).copied().unwrap_or_default(),
			));
		}
		reads::finish(tx).await?;
		Ok(out)
	}

	/// The first month a budget was used in: with a payment, or money given to
	/// an envelope. What an account held when it was added is neither.
	pub(in crate::api) async fn first_month(state: &BackendState, entity: Id<Entity>) -> Result<Option<i32>> {
		let paid = Transaction::query()
			.filter(|t| t.entity_id.eq(entity) & t.kind.ne("openingBalance".to_owned()))
			.order_by(|t| t.date.asc())
			.limit(1)
			.all(&state.db)
			.await?;
		let given = MonthlyAllocation::query()
			.filter(|a| a.entity_id.eq(entity))
			.order_by(|a| a.month.asc())
			.limit(1)
			.all(&state.db)
			.await?;
		let paid = paid.first().map(|t| month_key_of(t.date.date_naive()));
		Ok(paid.into_iter().chain(given.first().map(|a| a.month)).min())
	}

	/// The first month in which an account held anything, as net worth counts
	/// it: from its opening balance, not from the history before that.
	pub(in crate::api) async fn first_balance(state: &BackendState, entity: Id<Entity>) -> Result<Option<i32>> {
		let first = Transaction::query()
			.filter(|t| t.entity_id.eq(entity) & t.kind.ne(openbudget_db::HISTORY.to_owned()))
			.order_by(|t| t.date.asc())
			.limit(1)
			.all(&state.db)
			.await?;
		Ok(first.first().map(|t| month_key_of(t.date.date_naive())))
	}

	/// What one budget is worth on the last day of each month from `from`.
	pub(in crate::api) async fn worth(state: &BackendState, user: User, entity: &Entity, from: Day, to: Day) -> Result<Value> {
		let args = json!({
			"entityIds": [entity.id.to_string()],
			"granularity": "month",
			"fromDate": from.to_string(),
			"toDate": to.to_string(),
			"currencyCode": entity.base_currency_code,
		});
		Box::pin(worth::read(state, user, &args, true, Utc::now())).await
	}
}

/// Starts the hourly rate refresh and queued historical backfills. See
/// [`crate::background::spawn`].
pub fn spawn_background(state: &BackendState) {
	provider::spawn(state)
}
