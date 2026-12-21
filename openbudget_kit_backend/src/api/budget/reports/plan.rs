use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::VecDeque;

use chrono::Duration;
use chrono::Months;
use openbudget_api::BudgetSummary;
use openbudget_core::budgeting::EnvelopeMonthAmounts;
use openbudget_core::budgeting::EnvelopeMonthBalance;
use openbudget_core::budgeting::fold_envelope_month_range;
use openbudget_core::budgeting::validate_month_key;
use openbudget_db::Dialect;
use openbudget_db::MonthlyAllocation;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;
use uuid::Uuid;

use super::super::household::facts;
use super::*;

fn months(args: &Value) -> Result<(i32, i32, Day, Day)> {
	let month = |field: &str| {
		let m = args[field]
			.as_i64()
			.and_then(|i| i32::try_from(i).ok())
			.unwrap_or(0);
		let (y, n) = validate_month_key(m)
			.map_err(|_| ApiError::validation("Month must be a valid yyyymm calendar month"))?;
		Ok::<_, ApiError>((m, Day::from_ymd_opt(y, n, 1).unwrap()))
	};
	let (a, start) = month("fromMonth")?;
	let (b, end) = month("toMonth")?;
	if a > b {
		return Err(ApiError::validation(
			"toMonth must be on or after fromMonth",
		));
	}
	Ok((a, b, start, end + Months::new(1)))
}

// A missing peer, an off-budget peer and a cross-entity peer all count.
// Older native imports may have only a header, so use its base amount once.
const LINES: &str = r#"
 FROM "transaction" t
 JOIN account a ON a.id=t.account_id AND a.entity_id=t.entity_id
 LEFT JOIN transaction_line l ON l.transaction_id=t.id
 LEFT JOIN transfer tf ON t.id IN (tf.from_transaction_id,tf.to_transaction_id)
 LEFT JOIN "transaction" peer ON peer.entity_id=t.entity_id AND peer.id=CASE WHEN tf.from_transaction_id=t.id THEN tf.to_transaction_id ELSE tf.from_transaction_id END
 LEFT JOIN account pa ON pa.id=peer.account_id AND pa.entity_id=peer.entity_id
 "#;
const COUNTED: &str =
	"a.on_budget AND NOT COALESCE(pa.on_budget AND peer.entity_id=t.entity_id,false)";
const AMOUNT: &str = "COALESCE(l.base_amount_minor,t.base_amount_minor)";
const SUMS: &str = "CAST(SUM(CASE WHEN @amount<0 THEN @amount ELSE 0 END) AS TEXT),
 CAST(SUM(CASE WHEN @amount>0 THEN @amount ELSE 0 END) AS TEXT)";

fn statement(tx: &Tx, sql: String, args: Vec<Sql>) -> Statement {
	let sql = sql.replace("@amount", AMOUNT);
	let sql = match tx.dialect() {
		Dialect::Postgres => sql.replace(
			"@month",
			"CAST(to_char(t.date AT TIME ZONE 'UTC','YYYYMM') AS BIGINT)",
		),
		Dialect::Sqlite => sql
			.replace("@month", "CAST(strftime('%Y%m',t.date) AS INTEGER)")
			.replace('$', "?"),
	};
	Statement { sql, args }
}
fn invalid() -> ApiError {
	ApiError::internal("Invalid report row")
}
pub(super) fn id(v: &Sql) -> Result<Option<String>> {
	match v {
		Sql::Uuid(u) => Ok(Some(u.to_string())),
		Sql::Bytes(b) => Ok(Some(
			Uuid::from_slice(b).map_err(|_| invalid())?.to_string(),
		)),
		Sql::Null => Ok(None),
		_ => Err(invalid()),
	}
}
pub(super) fn int(v: &Sql) -> Result<i64> {
	match v {
		Sql::Int(n) => Ok(*n),
		Sql::Text(s) => s
			.parse()
			.map_err(|_| ApiError::validation("Total exceeds the safe minor-unit range")),
		_ => Err(invalid()),
	}
}

pub(super) async fn spending(tx: &Tx, eid: Id<Entity>, args: &Value) -> Result<Value> {
	let (_, _, start, end) = months(args)?;
	let (join, fallback) = match args["grouping"].as_str() {
		Some("category") => (
			"LEFT JOIN envelope e ON e.id=l.envelope_id AND e.entity_id=t.entity_id LEFT JOIN category g ON g.id=e.category_id AND g.entity_id=t.entity_id",
			"No category",
		),
		Some("envelope") => (
			"LEFT JOIN envelope g ON g.id=l.envelope_id AND g.entity_id=t.entity_id",
			"No envelope",
		),
		Some("payee") => (
			"LEFT JOIN payee g ON g.id=t.payee_id AND g.entity_id=t.entity_id",
			"No payee",
		),
		_ => return Err(ApiError::validation("Invalid report grouping")),
	};
	let month = if args["byMonth"]
		.as_bool()
		.ok_or_else(|| ApiError::validation("byMonth must be a boolean"))?
	{
		"@month"
	} else {
		"CAST(NULL AS BIGINT)"
	};
	let sql = format!(
		"SELECT g.id,g.name,{month},{SUMS},COUNT(DISTINCT t.id) {LINES} {join}
 WHERE t.entity_id=$1 AND t.date >= $2 AND t.date < $3 AND {COUNTED} GROUP BY 1,2,3"
	);
	let rows = tx
		.fetch(statement(
			tx,
			sql,
			vec![
				Sql::Uuid(eid.uuid()),
				Sql::Timestamp(midnight(start)),
				Sql::Timestamp(midnight(end)),
			],
		))
		.await
		.map_err(facts::aggregate_error)?;
	let mut out = Vec::new();
	for r in rows {
		let name = match &r[1] {
			Sql::Text(s) => s.as_str(),
			_ => fallback,
		};
		let month = match &r[2] {
			Sql::Null => None,
			v => Some(int(v)?),
		};
		out.push(json!({
			"groupId": id(&r[0])?,
			"name": name,
			"month": month,
			"outflowMinor": safe(int(&r[3])?.into(),"Spending outflow")?,
			"inflowMinor": safe(int(&r[4])?.into(),"Spending inflow")?,
			"transactionCount": int(&r[5])?,
		}));
	}
	out.sort_by(|a, b| {
		fn key(v: &Value) -> (Option<i64>, Option<i64>, Option<&str>, Option<&str>) {
			(
				v["month"].as_i64(),
				v["outflowMinor"].as_i64(),
				v["name"].as_str(),
				v["groupId"].as_str(),
			)
		}
		key(a).cmp(&key(b))
	});
	Ok(Value::Array(out))
}

pub(super) async fn summaries(tx: &Tx, eid: Id<Entity>, args: &Value) -> Result<Value> {
	let (from, to, _, end) = months(args)?;
	let (rows, _) = monthly_plan(tx, eid, from, to, end).await?;
	Ok(json!(rows))
}

pub(in crate::api::budget) async fn single_month(
	tx: &Tx,
	eid: Id<Entity>,
	month: i32,
) -> Result<(BudgetSummary, HashMap<String, EnvelopeMonthBalance>)> {
	let (year, number) = validate_month_key(month).map_err(ApiError::validation)?;
	let end = Day::from_ymd_opt(year, number, 1).ok_or_else(invalid)? + Months::new(1);
	let (mut rows, balances) = monthly_plan(tx, eid, month, month, end).await?;
	Ok((rows.pop().ok_or_else(invalid)?, balances))
}

async fn monthly_plan(
	tx: &Tx,
	eid: Id<Entity>,
	from: i32,
	to: i32,
	end: Day,
) -> Result<(Vec<BudgetSummary>, HashMap<String, EnvelopeMonthBalance>)> {
	let mut sparse: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> = HashMap::new();
	let cutoff = midnight(end);
	let mut activity = facts::envelope_activity(tx, &[eid], cutoff).await?;
	let mut flows = facts::flows(tx, &[eid], cutoff).await?;
	let mut details = flows.remove(&eid.uuid()).unwrap_or_default();
	let net = details.iter().map(|(&m, flow)| (m, flow.net())).collect();
	for (id, months) in activity.remove(&eid.uuid()).unwrap_or_default() {
		let row = sparse.entry(id.to_string()).or_default();
		for (month, value) in months {
			row.entry(month).or_default().activity_minor = value;
		}
	}
	for a in MonthlyAllocation::query()
		.filter(|a| a.entity_id.eq(eid))
		.all(tx)
		.await?
	{
		sparse
			.entry(a.envelope_id.to_string())
			.or_default()
			.entry(a.month)
			.or_default()
			.allocated_minor = safe(a.allocated_minor.into(), "Allocation")?;
	}
	let folded =
		fold_envelope_month_range(from, to, &sparse, &net).map_err(ApiError::validation)?;
	let mut rows = vec![];
	for (m, t) in folded.months {
		let flow = details.remove(&m).unwrap_or_default();
		rows.push(BudgetSummary {
			month: m,
			income_minor: flow.income_minor,
			uncategorized_minor: flow.uncategorized_minor,
			fx_difference_minor: flow.fx_difference_minor,
			allocated_minor: t.allocated_minor,
			activity_minor: t.activity_minor,
			overspent_last_month_minor: t.overspent_last_month_minor,
			assigned_in_future_minor: t.assigned_in_future_minor,
			ready_to_assign_minor: t.ready_to_assign_minor,
			available_minor: t.available_minor,
		});
	}
	Ok((rows, folded.envelopes))
}

pub(super) async fn age(tx: &Tx, eid: Id<Entity>, today: Day) -> Result<Value> {
	let sql = format!("SELECT t.date,@amount {LINES} WHERE t.entity_id=$1 AND t.date>=$2 AND t.date<$3 AND {COUNTED}
 AND ((l.envelope_id IS NULL AND @amount>0) OR (l.envelope_id IS NOT NULL AND @amount<0))
 ORDER BY t.date,t.id,l.sort_order,l.id");
	let mut inflows = VecDeque::new();
	let mut outflows = vec![];
	for r in tx
		.fetch(statement(
			tx,
			sql,
			vec![
				Sql::Uuid(eid.uuid()),
				Sql::Timestamp(midnight(today - Duration::days(365))),
				Sql::Timestamp(midnight(today.succ_opt().unwrap())),
			],
		))
		.await?
	{
		let day = match &r[0] {
			Sql::Timestamp(d) => d.date_naive(),
			Sql::Text(s) => super::super::parse_timestamp(s)?.date_naive(),
			_ => return Err(invalid()),
		};
		let n = safe(int(&r[1])?.into(), "Age of money line")?;
		if n > 0 {
			inflows.push_back((day, n))
		} else {
			outflows.push((day, -n))
		}
	}
	let mut ages = VecDeque::new();
	for (date, mut amount) in outflows {
		while amount > 0
			&& let Some((d, balance)) = inflows.front_mut()
			&& *d <= date
		{
			let used = amount.min(*balance);
			amount -= used;
			*balance -= used;
			ages.push_back((date - *d).num_days());
			if ages.len() > 10 {
				ages.pop_front();
			}
			if *balance == 0 {
				inflows.pop_front();
			}
		}
	}
	let n = ages.len() as i64;
	Ok(if n == 0 {
		Value::Null
	} else {
		json!((ages.iter().sum::<i64>() + n / 2) / n)
	})
}
