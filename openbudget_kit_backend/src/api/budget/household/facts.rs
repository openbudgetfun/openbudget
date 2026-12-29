//! The budget facts one month's fold needs, pushed down to SQL and batched
//! by entity, ported from the retired `BudgetMonthService` and
//! `EntitySummaryService` statements.
//!
//! * Envelope activity: every line that names an envelope, on any account of
//!   the entity, dated before the cutoff.
//! * Flows: lines with no envelope on an on-budget account, minus internal
//!   transfers whose other leg is also on budget in the same entity. A
//!   header without lines counts as one unassigned line of its base amount.
//!   `fxRevaluation` rows are kept apart, because the month view reports
//!   them as an FX difference rather than income or spending.
//! * Allocations: what each envelope was given, in every month.
//!
//! Transactions of kind `history`, from before an account's opening balance,
//! are in none of these: the opening balance already holds what they did. They
//! are added up apart, for the averages and reports that look back.
//!
//! Every query is bound to the entity ids the caller was authorised for,
//! and reads through the connection it is given, so a caller can run all
//! of them in one snapshot. Readers go through [`kept`], which adds up a
//! budget's history once and afterwards counts again only the months that
//! changed.

pub(in crate::api) mod kept;

use std::collections::BTreeMap;
use std::collections::HashMap;

use openbudget_core::budgeting::EnvelopeMonthAmounts;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::HISTORY;
use openbudget_db::Id;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Timestamp;
use openbudget_db::Value;
use uuid::Uuid;

use crate::api::codec::ApiError;

/// Flows for one entity and month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::api::budget) struct MonthFlows {
	/// Unassigned inflows, excluding FX revaluation.
	pub(in crate::api::budget) income_minor: i64,
	/// The part of `income_minor` that was already in an account when it was
	/// added.
	pub(in crate::api::budget) starting_minor: i64,
	/// Unassigned outflows (negative), excluding FX revaluation.
	pub(in crate::api::budget) uncategorized_minor: i64,
	/// Net FX revaluation.
	pub(in crate::api::budget) fx_difference_minor: i64,
	/// Transactions with an unassigned outflow.
	pub(in crate::api::budget) uncategorized_count: i64,
	/// Unassigned inflows from before the account's opening balance. A
	/// record only: in none of the figures above, and not in [`Self::net`].
	pub(in crate::api::budget) history_income_minor: i64,
}

impl MonthFlows {
	/// The net amount the fold treats as money arriving to assign.
	pub(in crate::api::budget) fn net(self) -> i64 {
		self.income_minor + self.uncategorized_minor + self.fx_difference_minor
	}
}

/// An amount per envelope and month (`YYYYMM`).
type ByEnvelope = HashMap<Uuid, BTreeMap<i32, i64>>;

/// One budget's facts, added up by month.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::api::budget) struct Totals {
	activity: ByEnvelope,
	/// Activity from before an account's opening balance, which no plan
	/// figure includes.
	history: ByEnvelope,
	allocations: ByEnvelope,
	flows: BTreeMap<i32, MonthFlows>,
}

impl Totals {
	/// Each envelope's allocations, and its activity before the month `end`,
	/// as the fold takes them. An envelope with neither is absent.
	pub(in crate::api::budget) fn envelopes(&self, end: i32) -> HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> {
		let mut out: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> = HashMap::with_capacity(self.activity.len());
		for (envelope, months) in &self.activity {
			let months: BTreeMap<_, _> = months
				.range(..end)
				.map(|(month, amount)| {
					(*month, EnvelopeMonthAmounts {
						activity_minor: *amount,
						..Default::default()
					})
				})
				.collect();
			if !months.is_empty() {
				out.insert(envelope.to_string(), months);
			}
		}
		for (envelope, months) in &self.allocations {
			let slot = out.entry(envelope.to_string()).or_default();
			for (month, amount) in months {
				slot.entry(*month).or_default().allocated_minor = *amount;
			}
		}
		out
	}

	/// Each envelope's activity in `month` from before an account's opening
	/// balance. An envelope without any is absent.
	pub(in crate::api::budget) fn history(&self, month: i32) -> HashMap<String, i64> {
		self.history
			.iter()
			.filter_map(|(envelope, months)| Some((envelope.to_string(), *months.get(&month)?)))
			.collect()
	}

	/// The flows of each month before `end`.
	pub(in crate::api::budget) fn flows(&self, end: i32) -> std::collections::btree_map::Range<'_, i32, MonthFlows> {
		self.flows.range(..end)
	}

	/// The flows of `month`.
	pub(in crate::api::budget) fn flow(&self, month: i32) -> MonthFlows {
		self.flows.get(&month).copied().unwrap_or_default()
	}
}

fn ph(dialect: Dialect, index: usize) -> String {
	match dialect {
		Dialect::Postgres => format!("${index}"),
		Dialect::Sqlite => format!("?{index}"),
	}
}

fn ym_expr(dialect: Dialect, column: &str) -> String {
	match dialect {
		Dialect::Postgres => format!("to_char({column} AT TIME ZONE 'UTC', 'YYYY-MM')"),
		Dialect::Sqlite => format!("substr({column}, 1, 7)"),
	}
}

fn parse_ym(raw: &str) -> Option<i32> {
	let bytes = raw.as_bytes();
	if bytes.len() < 7 || bytes[4] != b'-' {
		return None;
	}
	let year = raw[0..4].parse::<i32>().ok()?;
	let month = raw[5..7].parse::<i32>().ok()?;
	(1..=12).contains(&month).then_some(year * 100 + month)
}

// A fact that does not decode is a server fault, never a zero, a dropped
// row or an amount out of range: each would print a total the rows do not
// explain.
fn undecodable(what: &str, value: &Value) -> ApiError {
	ApiError::internal(format!("Budget fact {what} did not decode: {value:?}"))
}

// PostgreSQL sums bigint columns as arbitrary-precision numerics. Read
// their decimal text before narrowing. SQLite signals overflow inside SUM.
fn minor_amount(value: &Value, field: &str) -> Result<i64, ApiError> {
	let n = match value {
		Value::Text(text) => text.parse::<i128>().map_err(|_| undecodable(field, value))?,
		Value::Int(n) => i128::from(*n),
		_ => return Err(undecodable(field, value)),
	};
	if n.unsigned_abs() > openbudget_money::MAX_SAFE_MINOR as u128 {
		return Err(ApiError::validation(format!("{field} exceeds the safe minor-unit range")));
	}
	Ok(n as i64)
}

pub(in crate::api::budget) fn aggregate_error(error: openbudget_db::DbError) -> ApiError {
	if std::error::Error::source(&error).is_some_and(|e| e.to_string().contains("integer overflow")) {
		return ApiError::validation("Total exceeds the safe minor-unit range");
	}
	error.into()
}

pub(super) fn uuid(value: &Value) -> Result<Uuid, ApiError> {
	let parsed = match value {
		Value::Uuid(id) => Some(*id),
		Value::Bytes(bytes) => Uuid::from_slice(bytes).ok(),
		Value::Text(text) => Uuid::parse_str(text).ok(),
		_ => None,
	};
	parsed.ok_or_else(|| undecodable("id", value))
}

fn month(value: &Value) -> Result<i32, ApiError> {
	let parsed = match value {
		Value::Text(text) => parse_ym(text),
		_ => None,
	};
	parsed.ok_or_else(|| undecodable("month", value))
}

/// Which transactions a statement adds up.
#[derive(Clone, Copy)]
pub(super) enum Rows<'a> {
	/// Everything these budgets dated before a moment.
	Before(&'a [Id<Entity>], Timestamp),
	/// Every transaction of the first budgets, and only these months
	/// (`YYYYMM`, UTC) of the second.
	Of(&'a [Uuid], &'a [(Uuid, i32)]),
}

/// A statement's arguments, numbered as they are bound.
struct Args {
	dialect: Dialect,
	values: Vec<Value>,
}

impl Args {
	fn bind(&mut self, value: Value) -> String {
		self.values.push(value);
		ph(self.dialect, self.values.len())
	}

	/// The condition on `tx` that selects `rows`.
	fn select(&mut self, rows: Rows<'_>) -> Result<String, ApiError> {
		let mut any = Vec::new();
		let whole: Vec<Uuid> = match rows {
			Rows::Before(ids, _) => ids.iter().map(|id| id.uuid()).collect(),
			Rows::Of(ids, _) => ids.to_vec(),
		};
		if !whole.is_empty() {
			let marks: Vec<String> = whole.into_iter().map(|id| self.bind(Value::Uuid(id))).collect();
			any.push(format!("tx.\"entity_id\" IN ({})", marks.join(", ")));
		}
		match rows {
			Rows::Before(_, cutoff) => {
				let cutoff = self.bind(Value::Timestamp(cutoff));
				any = vec![format!("{} AND tx.\"date\" < {cutoff}", any.join(" OR "))];
			}
			Rows::Of(_, months) => {
				for (id, month) in months {
					let first = super::plan::first_day_of(*month)?;
					let next = super::plan::first_day_of_next_month(*month)?;
					let (id, first, next) = (
						self.bind(Value::Uuid(*id)),
						self.bind(Value::Timestamp(first)),
						self.bind(Value::Timestamp(next)),
					);
					any.push(format!("(tx.\"entity_id\" = {id} AND tx.\"date\" >= {first} AND tx.\"date\" < {next})"));
				}
			}
		}
		Ok(format!("({})", any.join(" OR ")))
	}
}

pub(super) fn checked_add(total: i64, amount: i64, context: &str) -> Result<i64, ApiError> {
	let sum = total
		.checked_add(amount)
		.filter(|sum| sum.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR as u64);
	sum.ok_or_else(|| ApiError::validation(format!("{context} exceeds the safe minor-unit range")))
}

/// The totals of `rows` by budget. A budget with no such rows is absent.
/// The statements do not depend on each other, so they leave together.
async fn totals(conn: &impl Read, rows: Rows<'_>) -> Result<HashMap<Uuid, Totals>, ApiError> {
	let dialect = conn.dialect();
	let read = async |statement: Result<Statement, ApiError>| conn.fetch(statement?).await.map_err(aggregate_error);
	let (activity, flows, allocations) = tokio::try_join!(
		read(activity_statement(dialect, rows)),
		read(flows_statement(dialect, rows)),
		read(allocations_statement(dialect, rows)),
	)?;
	let mut out: HashMap<Uuid, Totals> = HashMap::new();
	for row in activity {
		let (entity, envelope, m) = (uuid(&row[0])?, uuid(&row[1])?, month(&row[2])?);
		let amount = minor_amount(&row[3], "Envelope activity")?;
		let totals = out.entry(entity).or_default();
		let by_envelope = match &row[4] {
			Value::Int(0) => &mut totals.activity,
			Value::Int(1) => &mut totals.history,
			other => return Err(undecodable("kind", other)),
		};
		let slot = by_envelope
			.entry(envelope)
			.or_default()
			.entry(m)
			.or_insert(0);
		*slot = checked_add(*slot, amount, "Envelope activity")?;
	}
	for row in flows {
		let (entity, m) = (uuid(&row[0])?, month(&row[1])?);
		let kind = match &row[2] {
			Value::Text(kind) => kind.as_str(),
			other => return Err(undecodable("kind", other)),
		};
		let inflow = minor_amount(&row[3], "Uncategorised inflow")?;
		let outflow = minor_amount(&row[4], "Uncategorised outflow")?;
		let slot = out.entry(entity).or_default().flows.entry(m).or_default();
		if kind == HISTORY {
			slot.history_income_minor = checked_add(slot.history_income_minor, inflow, "Income")?;
			continue;
		}
		// A transaction has one kind, so the kinds' counts never overlap.
		slot.uncategorized_count =
			checked_add(slot.uncategorized_count, minor_amount(&row[5], "Uncategorised count")?, "Uncategorised count")?;
		if kind == "fxRevaluation" {
			let net = checked_add(inflow, outflow, "FX difference")?;
			slot.fx_difference_minor = checked_add(slot.fx_difference_minor, net, "FX difference")?;
		} else {
			slot.income_minor = checked_add(slot.income_minor, inflow, "Income")?;
			if kind == "openingBalance" {
				slot.starting_minor = checked_add(slot.starting_minor, inflow, "Starting balances")?;
			}
			slot.uncategorized_minor =
				checked_add(slot.uncategorized_minor, outflow, "Uncategorised flow")?;
		}
	}
	for row in allocations {
		let Value::Int(m) = row[2] else {
			return Err(undecodable("month", &row[2]));
		};
		let m = i32::try_from(m).map_err(|_| undecodable("month", &row[2]))?;
		out.entry(uuid(&row[0])?)
			.or_default()
			.allocations
			.entry(uuid(&row[1])?)
			.or_default()
			.insert(m, minor_amount(&row[3], "Monthly allocation")?);
	}
	Ok(out)
}

/// The envelope-activity statement, apart so the PostgreSQL tests can
/// `EXPLAIN` exactly what runs.
pub(super) fn activity_statement(dialect: Dialect, rows: Rows<'_>) -> Result<Statement, ApiError> {
	let ym = ym_expr(dialect, "tx.\"date\"");
	let mut args = Args { dialect, values: vec![] };
	let rows = args.select(rows)?;
	let sql = format!(
		"SELECT tx.\"entity_id\", tl.\"envelope_id\", {ym} AS ym, \
		 CAST(COALESCE(SUM(tl.\"base_amount_minor\"), 0) AS TEXT), \
		 CASE WHEN tx.\"kind\" = '{HISTORY}' THEN 1 ELSE 0 END AS past \
		 FROM \"transaction\" tx \
		 JOIN \"transaction_line\" tl ON tl.\"transaction_id\" = tx.\"id\" \
		 JOIN account a ON a.id = tx.account_id AND a.entity_id = tx.entity_id \
		 WHERE {rows} \
		 AND tl.\"envelope_id\" IS NOT NULL \
		 GROUP BY tx.\"entity_id\", tl.\"envelope_id\", ym, past"
	);
	Ok(Statement { sql, args: args.values })
}

/// The unassigned-flow statement, apart so the PostgreSQL tests can
/// `EXPLAIN` exactly what runs.
pub(super) fn flows_statement(dialect: Dialect, rows: Rows<'_>) -> Result<Statement, ApiError> {
	let ym = ym_expr(dialect, "tx.\"date\"");
	let mut args = Args { dialect, values: vec![] };
	let on = args.bind(Value::Bool(true));
	let rows = args.select(rows)?;
	let amount = "CASE WHEN tl.\"id\" IS NULL THEN tx.\"base_amount_minor\" ELSE tl.\"base_amount_minor\" END";
	// On-budget accounts, no envelope, not an internal on-budget transfer.
	let sql = format!(
		"SELECT tx.\"entity_id\", {ym} AS ym, tx.\"kind\", \
		 CAST(COALESCE(SUM(CASE WHEN {amount} > 0 THEN {amount} ELSE 0 END), 0) AS TEXT), \
		 CAST(COALESCE(SUM(CASE WHEN {amount} < 0 THEN {amount} ELSE 0 END), 0) AS TEXT), \
		 CAST(COUNT(DISTINCT CASE WHEN {amount} < 0 THEN tx.\"id\" END) AS TEXT) \
		 FROM \"transaction\" tx \
		 JOIN \"account\" a ON a.\"id\" = tx.\"account_id\" AND a.\"entity_id\" = tx.\"entity_id\" AND a.\"on_budget\" = {on} \
		 LEFT JOIN \"transaction_line\" tl ON tl.\"transaction_id\" = tx.\"id\" \
		 LEFT JOIN \"transfer\" tf ON tf.\"from_transaction_id\" = tx.\"id\" OR tf.\"to_transaction_id\" = tx.\"id\" \
		 LEFT JOIN \"transaction\" peer ON peer.\"id\" = CASE WHEN tf.\"from_transaction_id\" = tx.\"id\" \
		 THEN tf.\"to_transaction_id\" ELSE tf.\"from_transaction_id\" END \
		 LEFT JOIN \"account\" pa ON pa.\"id\" = peer.\"account_id\" \
		 WHERE {rows} \
		 AND (tl.\"id\" IS NULL OR tl.\"envelope_id\" IS NULL) \
		 AND (CASE WHEN pa.\"id\" IS NOT NULL AND pa.\"on_budget\" = {on} \
		 AND peer.\"entity_id\" = tx.\"entity_id\" THEN 1 ELSE 0 END) = 0 \
		 GROUP BY tx.\"entity_id\", ym, tx.\"kind\""
	);
	Ok(Statement { sql, args: args.values })
}

/// Every allocation: money set aside for a later month counts too, so a
/// cutoff does not limit it. One row per envelope and month.
fn allocations_statement(dialect: Dialect, rows: Rows<'_>) -> Result<Statement, ApiError> {
	let mut args = Args { dialect, values: vec![] };
	let whole: Vec<Uuid> = match rows {
		Rows::Before(ids, _) => ids.iter().map(|id| id.uuid()).collect(),
		Rows::Of(ids, _) => ids.to_vec(),
	};
	let mut any = Vec::new();
	if !whole.is_empty() {
		let marks: Vec<String> = whole.into_iter().map(|id| args.bind(Value::Uuid(id))).collect();
		any.push(format!("entity_id IN ({})", marks.join(", ")));
	}
	if let Rows::Of(_, months) = rows {
		for (id, month) in months {
			let (id, month) = (args.bind(Value::Uuid(*id)), args.bind(Value::Int((*month).into())));
			any.push(format!("(entity_id = {id} AND month = {month})"));
		}
	}
	Ok(Statement {
		sql: format!(
			"SELECT entity_id, envelope_id, month, allocated_minor FROM monthly_allocation WHERE {}",
			any.join(" OR ")
		),
		args: args.values,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn month_keys_parse_from_both_dialects() {
		assert_eq!(parse_ym("2026-06"), Some(202606));
		assert_eq!(parse_ym("2026-06-01T00:00:00Z"), Some(202606));
		assert_eq!(parse_ym("2026-13"), None);
		assert_eq!(parse_ym("bad"), None);
	}

	#[test]
	fn flows_net_includes_fx_difference() {
		let flows = MonthFlows {
			income_minor: 100,
			uncategorized_minor: -30,
			fx_difference_minor: 5,
			..MonthFlows::default()
		};
		assert_eq!(flows.net(), 75);
		// The parts are each safe and their sum fits an `i64`; the fold
		// refuses a net past the safe range.
		let huge = MonthFlows {
			income_minor: openbudget_money::MAX_SAFE_MINOR,
			uncategorized_minor: 0,
			fx_difference_minor: 1,
			..MonthFlows::default()
		};
		let net = BTreeMap::from([(202606, huge.net())]);
		assert!(openbudget_core::budgeting::fold_envelope_months(202606, &HashMap::new(), &net).is_err());
	}

	#[test]
	fn a_fact_of_the_wrong_type_is_an_error_not_zero() {
		assert_eq!(minor_amount(&Value::Int(7), "Amount").unwrap(), 7);
		assert_eq!(minor_amount(&Value::Text("7".into()), "Amount").unwrap(), 7);
		assert_eq!(minor_amount(&Value::Text("seven".into()), "Amount").unwrap_err().code, "InternalError");
		assert_eq!(minor_amount(&Value::Bool(true), "Amount").unwrap_err().code, "InternalError");
		let past = (i128::from(openbudget_money::MAX_SAFE_MINOR) + 1).to_string();
		assert_eq!(minor_amount(&Value::Text(past), "Amount").unwrap_err().code, "ValidationException");
		assert!(uuid(&Value::Text("nope".into())).is_err());
		assert!(month(&Value::Int(202606)).is_err());
	}
}
