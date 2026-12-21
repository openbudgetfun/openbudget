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
//!
//! Every query is bound to the entity ids the caller was authorised for,
//! and reads through the connection it is given, so a caller can run all
//! of them in one snapshot.

use std::collections::BTreeMap;
use std::collections::HashMap;

use openbudget_db::Dialect;
use openbudget_db::Entity;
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
	/// Unassigned outflows (negative), excluding FX revaluation.
	pub(in crate::api::budget) uncategorized_minor: i64,
	/// Net FX revaluation.
	pub(in crate::api::budget) fx_difference_minor: i64,
}

impl MonthFlows {
	/// The net amount the fold treats as money arriving to assign.
	pub(in crate::api::budget) fn net(self) -> i64 {
		self.income_minor + self.uncategorized_minor + self.fx_difference_minor
	}
}

/// Envelope activity keyed `entity -> envelope -> month`.
pub(in crate::api::budget) type Activity = HashMap<Uuid, HashMap<Uuid, BTreeMap<i32, i64>>>;

/// Flows keyed `entity -> month`.
pub(in crate::api::budget) type Flows = HashMap<Uuid, BTreeMap<i32, MonthFlows>>;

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

// PostgreSQL sums bigint columns as arbitrary-precision numerics. Read
// their decimal text before narrowing. SQLite signals overflow inside SUM.
fn minor_amount(value: &Value, field: &str) -> Result<i64, ApiError> {
	let n = match value {
		Value::Text(text) => text.parse::<i128>().ok(),
		Value::Int(n) => Some(i128::from(*n)),
		_ => None,
	};
	n.filter(|v| v.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR as u128)
		.map(|v| v as i64)
		.ok_or_else(|| ApiError::validation(format!("{field} exceeds the safe minor-unit range")))
}

pub(in crate::api::budget) fn aggregate_error(error: openbudget_db::DbError) -> ApiError {
	if std::error::Error::source(&error).is_some_and(|e| e.to_string().contains("integer overflow")) {
		return ApiError::validation("Total exceeds the safe minor-unit range");
	}
	error.into()
}

fn uuid(value: &Value) -> Option<Uuid> {
	match value {
		Value::Uuid(id) => Some(*id),
		Value::Bytes(bytes) => Uuid::from_slice(bytes).ok(),
		Value::Text(text) => Uuid::parse_str(text).ok(),
		_ => None,
	}
}

fn month(value: &Value) -> Option<i32> {
	match value {
		Value::Text(text) => parse_ym(text),
		_ => None,
	}
}

/// `IN (…)` placeholders for `ids`, numbered from `start`.
fn id_list(dialect: Dialect, start: usize, ids: &[Id<Entity>]) -> (String, Vec<Value>) {
	let marks: Vec<String> = (0..ids.len()).map(|i| ph(dialect, start + i)).collect();
	let args = ids.iter().map(|id| Value::Uuid(id.uuid())).collect();
	(marks.join(", "), args)
}

fn checked_add(total: i64, amount: i64, context: &str) -> Result<i64, ApiError> {
	let sum = total
		.checked_add(amount)
		.filter(|sum| sum.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR as u64);
	sum.ok_or_else(|| ApiError::validation(format!("{context} exceeds the safe minor-unit range")))
}

/// Envelope activity for `entities` dated before `cutoff`.
pub(in crate::api::budget) async fn envelope_activity(
	conn: &impl Read,
	entities: &[Id<Entity>],
	cutoff: Timestamp,
) -> Result<Activity, ApiError> {
	if entities.is_empty() {
		return Ok(HashMap::new());
	}
	let dialect = conn.dialect();
	let ym = ym_expr(dialect, "tx.\"date\"");
	let cutoff_mark = ph(dialect, 1);
	let (ids, mut args) = id_list(dialect, 2, entities);
	args.insert(0, Value::Timestamp(cutoff));
	let sql = format!(
		"SELECT tx.\"entity_id\", tl.\"envelope_id\", {ym} AS ym, \
		 CAST(COALESCE(SUM(tl.\"base_amount_minor\"), 0) AS TEXT) \
		 FROM \"transaction\" tx \
		 JOIN \"transaction_line\" tl ON tl.\"transaction_id\" = tx.\"id\" \
		 JOIN account a ON a.id = tx.account_id AND a.entity_id = tx.entity_id \
		 WHERE tx.\"entity_id\" IN ({ids}) AND tx.\"date\" < {cutoff_mark} \
		 AND tl.\"envelope_id\" IS NOT NULL \
		 GROUP BY tx.\"entity_id\", tl.\"envelope_id\", ym"
	);
	let rows = conn.fetch(Statement { sql, args }).await.map_err(aggregate_error)?;
	let mut out: Activity = HashMap::new();
	for row in rows {
		let (Some(entity), Some(envelope), Some(m)) = (uuid(&row[0]), uuid(&row[1]), month(&row[2]))
		else {
			continue;
		};
		let slot = out
			.entry(entity)
			.or_default()
			.entry(envelope)
			.or_default()
			.entry(m)
			.or_insert(0);
		*slot = checked_add(*slot, minor_amount(&row[3], "Envelope activity")?, "Envelope activity")?;
	}
	Ok(out)
}

/// The shared `FROM … WHERE` of the unassigned-flow statements: on-budget
/// accounts, no envelope, not an internal on-budget transfer.
fn unassigned_from(dialect: Dialect, ids: &str, cutoff_mark: &str, true_mark: &str) -> String {
	let _ = dialect;
	format!(
		"FROM \"transaction\" tx \
		 JOIN \"account\" a ON a.\"id\" = tx.\"account_id\" AND a.\"entity_id\" = tx.\"entity_id\" AND a.\"on_budget\" = {true_mark} \
		 LEFT JOIN \"transaction_line\" tl ON tl.\"transaction_id\" = tx.\"id\" \
		 LEFT JOIN \"transfer\" tf ON tf.\"from_transaction_id\" = tx.\"id\" OR tf.\"to_transaction_id\" = tx.\"id\" \
		 LEFT JOIN \"transaction\" peer ON peer.\"id\" = CASE WHEN tf.\"from_transaction_id\" = tx.\"id\" \
		 THEN tf.\"to_transaction_id\" ELSE tf.\"from_transaction_id\" END \
		 LEFT JOIN \"account\" pa ON pa.\"id\" = peer.\"account_id\" \
		 WHERE tx.\"entity_id\" IN ({ids}) AND tx.\"date\" < {cutoff_mark} \
		 AND (tl.\"id\" IS NULL OR tl.\"envelope_id\" IS NULL) \
		 AND (CASE WHEN pa.\"id\" IS NOT NULL AND pa.\"on_budget\" = {true_mark} \
		 AND peer.\"entity_id\" = tx.\"entity_id\" THEN 1 ELSE 0 END) = 0"
	)
}

/// Unassigned flows for `entities` dated before `cutoff`.
pub(in crate::api::budget) async fn flows(
	conn: &impl Read,
	entities: &[Id<Entity>],
	cutoff: Timestamp,
) -> Result<Flows, ApiError> {
	if entities.is_empty() {
		return Ok(HashMap::new());
	}
	let dialect = conn.dialect();
	let ym = ym_expr(dialect, "tx.\"date\"");
	let cutoff_mark = ph(dialect, 1);
	let true_mark = ph(dialect, 2);
	let (ids, ids_args) = id_list(dialect, 3, entities);
	let mut args = vec![Value::Timestamp(cutoff), Value::Bool(true)];
	args.extend(ids_args);
	let amount = "CASE WHEN tl.\"id\" IS NULL THEN tx.\"base_amount_minor\" ELSE tl.\"base_amount_minor\" END";
	let sql = format!(
		"SELECT tx.\"entity_id\", {ym} AS ym, tx.\"kind\", \
		 CAST(COALESCE(SUM(CASE WHEN {amount} > 0 THEN {amount} ELSE 0 END), 0) AS TEXT), \
		 CAST(COALESCE(SUM(CASE WHEN {amount} < 0 THEN {amount} ELSE 0 END), 0) AS TEXT) \
		 {} \
		 GROUP BY tx.\"entity_id\", ym, tx.\"kind\"",
		unassigned_from(dialect, &ids, &cutoff_mark, &true_mark)
	);
	let rows = conn.fetch(Statement { sql, args }).await.map_err(aggregate_error)?;
	let mut out: Flows = HashMap::new();
	for row in rows {
		let (Some(entity), Some(m)) = (uuid(&row[0]), month(&row[1])) else {
			continue;
		};
		let kind = match &row[2] {
			Value::Text(kind) => kind.as_str(),
			_ => "",
		};
		let inflow = minor_amount(&row[3], "Uncategorised inflow")?;
		let outflow = minor_amount(&row[4], "Uncategorised outflow")?;
		let slot = out.entry(entity).or_default().entry(m).or_default();
		if kind == "fxRevaluation" {
			let net = checked_add(inflow, outflow, "FX difference")?;
			slot.fx_difference_minor = checked_add(slot.fx_difference_minor, net, "FX difference")?;
		} else {
			slot.income_minor = checked_add(slot.income_minor, inflow, "Income")?;
			slot.uncategorized_minor =
				checked_add(slot.uncategorized_minor, outflow, "Uncategorised flow")?;
		}
	}
	Ok(out)
}

/// Headers with an unassigned outflow on budget, counted per entity and
/// month.
pub(super) async fn uncategorized_counts(
	conn: &impl Read,
	entities: &[Id<Entity>],
	cutoff: Timestamp,
) -> Result<HashMap<Uuid, BTreeMap<i32, i64>>, ApiError> {
	if entities.is_empty() {
		return Ok(HashMap::new());
	}
	let dialect = conn.dialect();
	let ym = ym_expr(dialect, "tx.\"date\"");
	let cutoff_mark = ph(dialect, 1);
	let true_mark = ph(dialect, 2);
	let (ids, ids_args) = id_list(dialect, 3, entities);
	let mut args = vec![Value::Timestamp(cutoff), Value::Bool(true)];
	args.extend(ids_args);
	let sql = format!(
		"SELECT tx.\"entity_id\", {ym} AS ym, CAST(COUNT(DISTINCT tx.\"id\") AS TEXT) \
		 {} \
		 AND (CASE WHEN tl.\"id\" IS NULL THEN tx.\"base_amount_minor\" ELSE tl.\"base_amount_minor\" END) < 0 \
		 GROUP BY tx.\"entity_id\", ym",
		unassigned_from(dialect, &ids, &cutoff_mark, &true_mark)
	);
	let rows = conn.fetch(Statement { sql, args }).await.map_err(aggregate_error)?;
	let mut out: HashMap<Uuid, BTreeMap<i32, i64>> = HashMap::new();
	for row in rows {
		if let (Some(entity), Some(m)) = (uuid(&row[0]), month(&row[1])) {
			out.entry(entity).or_default().insert(m, minor_amount(&row[2], "Uncategorised count")?);
		}
	}
	Ok(out)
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
		};
		assert_eq!(flows.net(), 75);
	}
}
