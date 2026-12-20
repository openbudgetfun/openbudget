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
const SUMS: &str = "CAST(SUM(CASE WHEN @amount<0 THEN @amount ELSE 0 END) AS BIGINT),
 CAST(SUM(CASE WHEN @amount>0 THEN @amount ELSE 0 END) AS BIGINT)";

fn statement(tx: &Tx, sql: String, args: Vec<Sql>) -> Statement {
	let sql = sql.replace("@amount", AMOUNT);
	let sql = match tx.dialect() {
		Dialect::Postgres => {
			sql.replace(
				"@month",
				"CAST(to_char(t.date AT TIME ZONE 'UTC','YYYYMM') AS BIGINT)",
			)
		}
		Dialect::Sqlite => {
			sql.replace("@month", "CAST(strftime('%Y%m',t.date) AS INTEGER)")
				.replace('$', "?")
		}
	};
	Statement { sql, args }
}
fn invalid() -> ApiError {
	ApiError::internal("Invalid report row")
}
pub(super) fn id(v: &Sql) -> Result<Option<String>> {
	match v {
		Sql::Uuid(u) => Ok(Some(u.to_string())),
		Sql::Bytes(b) => {
			Ok(Some(
				Uuid::from_slice(b).map_err(|_| invalid())?.to_string(),
			))
		}
		Sql::Null => Ok(None),
		_ => Err(invalid()),
	}
}
pub(super) fn int(v: &Sql) -> Result<i64> {
	match v {
		Sql::Int(n) => Ok(*n),
		_ => Err(invalid()),
	}
}

pub(super) async fn spending(tx: &Tx, eid: Id<Entity>, args: &Value) -> Result<Value> {
	let (_, _, start, end) = months(args)?;
	let (join, fallback) = match args["grouping"].as_str() {
		Some("category") => {
			(
				"LEFT JOIN envelope e ON e.id=l.envelope_id AND e.entity_id=t.entity_id LEFT JOIN category g ON g.id=e.category_id AND g.entity_id=t.entity_id",
				"No category",
			)
		}
		Some("envelope") => {
			(
				"LEFT JOIN envelope g ON g.id=l.envelope_id AND g.entity_id=t.entity_id",
				"No envelope",
			)
		}
		Some("payee") => {
			(
				"LEFT JOIN payee g ON g.id=t.payee_id AND g.entity_id=t.entity_id",
				"No payee",
			)
		}
		_ => return Err(ApiError::validation("Invalid report grouping")),
	};
	let month = if args["byMonth"] == true {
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
		.await?;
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
	let mut flows = BTreeMap::new();
	let mut details: BTreeMap<i32, [i64; 3]> = BTreeMap::new();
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
	let sql = format!(
		"SELECT l.envelope_id,@month,t.kind,{SUMS} {LINES} WHERE t.entity_id=$1 AND t.date<$2 AND (l.envelope_id IS NOT NULL OR ({COUNTED})) GROUP BY 1,2,3"
	);
	for r in tx
		.fetch(statement(
			tx,
			sql,
			vec![Sql::Uuid(eid.uuid()), Sql::Timestamp(midnight(end))],
		))
		.await?
	{
		let m = int(&r[1])? as i32;
		let out = int(&r[3])?;
		let income = int(&r[4])?;
		let net = add(out, income, "Activity")?;
		if let Some(key) = id(&r[0])? {
			let a = sparse.entry(key).or_default().entry(m).or_default();
			a.activity_minor = add(a.activity_minor, net, "Envelope activity")?;
		} else {
			let flow = flows.entry(m).or_default();
			*flow = add(*flow, net, "Uncategorised flow")?;
			let d = details.entry(m).or_default();
			if matches!(&r[2],Sql::Text(k) if k == "fxRevaluation") {
				d[2] = add(d[2], net, "FX difference")?
			} else {
				d[0] = add(d[0], income, "Income")?;
				d[1] = add(d[1], out, "Uncategorised outflow")?;
			}
		}
	}
	let folded =
		fold_envelope_month_range(from, to, &sparse, &flows).map_err(ApiError::validation)?;
	let mut rows = vec![];
	for (m, t) in folded.months {
		let [income, out, fx] = details.remove(&m).unwrap_or_default();
		for n in [
			t.allocated_minor,
			t.activity_minor,
			t.overspent_last_month_minor,
			t.assigned_in_future_minor,
			t.ready_to_assign_minor,
			t.available_minor,
		] {
			safe(n.into(), "Month summary")?;
		}
		rows.push(BudgetSummary {
			month: m,
			income_minor: income,
			uncategorized_minor: out,
			fx_difference_minor: fx,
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
