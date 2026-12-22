use std::collections::BTreeSet;

use chrono::Datelike;
use chrono::Months;
use openbudget_core::what_if::WhatIfBaseline;
use openbudget_db::Account;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;
use openbudget_money::MAX_SAFE_MINOR;
use serde_json::Value;
use serde_json::json;

use super::ApiError;
use super::BackendState;
use super::parse_id;
use super::service::*;

#[derive(Debug)]
pub(super) struct Line {
	pub id: Option<String>,
	pub name: String,
	pub monthly: i64,
	pub essential: bool,
	pub rent: bool,
	pub travel: bool,
}
#[derive(Default)]
pub(super) struct Baseline {
	pub cash: i64,
	pub assets: i64,
	pub debt: i64,
	pub income: i64,
	pub lines: Vec<Line>,
	pub notes: Vec<String>,
}
impl Baseline {
	pub fn spending(&self) -> i64 {
		self.lines.iter().map(|l| l.monthly).sum()
	}

	pub fn needs(&self) -> i64 {
		self.lines
			.iter()
			.filter(|l| l.essential)
			.map(|l| l.monthly)
			.sum()
	}

	pub fn rent(&self) -> i64 {
		self.lines
			.iter()
			.filter(|l| l.rent)
			.map(|l| l.monthly)
			.sum()
	}

	pub fn spare(&self) -> i64 {
		self.income - self.spending()
	}
}
/// Today's money for a what-if forecast, and how each figure was worked out.
/// `cash` and `income` replace the account balances and the average income.
pub(crate) async fn what_if(
	s: &BackendState,
	e: &Entity,
	cash: Option<i64>,
	income: Option<i64>,
) -> Result<(WhatIfBaseline, Vec<String>)> {
	let given = json!({ "cashMinor": cash, "monthlyTakeHomeMinor": income });
	let base = read(s, e, &given).await?;
	let baseline = WhatIfBaseline {
		cash_minor: base.cash,
		monthly_income_minor: base.income,
		monthly_spending_minor: base.spending(),
		other_assets_minor: base.assets,
		debt_minor: base.debt,
	};
	Ok((baseline, base.notes))
}
fn classify(name: &str) -> (bool, bool, bool) {
	let lower = name.to_lowercase();
	let rent = lower
		.split(|c: char| !c.is_alphanumeric() && c != '_')
		.any(|s| s == "rent");
	let mut need = false;
	let mut travel = false;
	for (i, _) in lower.char_indices().filter(|(i, _)| {
		*i == 0 || lower[..*i].ends_with(|c: char| !c.is_alphanumeric() && c != '_')
	}) {
		let s = &lower[i..];
		need |= [
			"rent",
			"mortgage",
			"council tax",
			"utilit",
			"energy",
			"electric",
			"gas",
			"water",
			"grocer",
			"food shop",
			"supermarket",
			"insurance",
			"phone",
			"mobile",
			"broadband",
			"internet",
			"transport",
			"travel card",
			"commute",
			"fuel",
			"petrol",
			"childcare",
			"nursery",
			"school",
			"medic",
			"prescription",
			"loan",
			"card payment",
			"debt",
			"tax",
			"pension",
			"tv licen",
		]
		.iter()
		.any(|p| s.starts_with(p));
		travel |= ["holiday", "travel", "flight", "trip", "vacation", "hotel"]
			.iter()
			.any(|p| s.starts_with(p))
			&& !s.starts_with("travel card")
			&& !s.starts_with("travelcard");
	}
	(need, rent, travel)
}
pub(super) async fn read(s: &BackendState, e: &Entity, v: &Value) -> Result<Baseline> {
	let db = &s.db;
	let mut b = Baseline::default();
	let mut skipped = BTreeSet::new();
	// Bound the totals too. Monthly projections multiply them by the horizon.
	let add = |a: i64, b: i64| range(a + b, "balance", -MAX_SAFE_MINOR, MAX_SAFE_MINOR);
	let overrides = |k: &str| decode::<Option<Vec<String>>>(&v[k]).map(Option::unwrap_or_default);
	let essential = overrides("essentialEnvelopeIds")?;
	let flexible = overrides("flexibleEnvelopeIds")?;
	let envs = Envelope::query()
		.filter(|x| x.entity_id.eq(e.id))
		.all(db)
		.await?;
	// An override naming another budget's envelope reads as not found.
	for key in essential.iter().chain(&flexible) {
		let id = parse_id::<Envelope>(key, "envelopeId")?;
		if !envs.iter().any(|a| a.id == id) {
			return Err(ApiError::not_found("Envelope not found"));
		}
	}
	for a in Account::query()
		.filter(|a| a.entity_id.eq(e.id))
		.all(db)
		.await?
	{
		if a.closed_at.is_some() {
			continue;
		}
		if a.currency_code != e.base_currency_code {
			if a.balance_minor != 0 {
				skipped.insert(a.currency_code);
			}
			continue;
		}
		let n = range(a.balance_minor, "balance", -MAX_SAFE_MINOR, MAX_SAFE_MINOR)?;
		match a.kind.as_str() {
			"creditCard" | "loan" | "mortgage" | "otherLiability" => {
				b.debt = add(b.debt, (-n).max(0))?
			}
			"cash" | "checking" | "savings" if a.on_budget => b.cash = add(b.cash, n)?,
			_ => b.assets = add(b.assets, n)?,
		}
	}
	if !skipped.is_empty() {
		b.notes.push(format!(
			"Accounts in {} are left out: the plan works in {} only.",
			skipped.into_iter().collect::<Vec<_>>().join(", "),
			e.base_currency_code
		))
	}
	if !v["cashMinor"].is_null() {
		b.cash = range(
			field(v, "cashMinor")?,
			"cashMinor",
			-MAX_SAFE_MINOR,
			MAX_SAFE_MINOR,
		)?;
		b.notes
			.push("Cash is the figure given, not the account balances.".into())
	} else {
		b.notes
			.push("Cash is the balance of on-budget cash and bank accounts.".into())
	}
	let end = today(e)?.with_day(1).unwrap();
	let start = end - Months::new(3);
	// Same scoped transfer and split treatment as reports. A header-only import
	// contributes once. Only unassigned inflows count as new income.
	let sql = r#"SELECT g.id,g.name,
CAST(SUM(CASE WHEN COALESCE(l.base_amount_minor,t.base_amount_minor)<0 THEN -COALESCE(l.base_amount_minor,t.base_amount_minor) ELSE 0 END) AS BIGINT),
CAST(SUM(CASE WHEN l.envelope_id IS NULL AND t.kind<>'fxRevaluation' AND COALESCE(l.base_amount_minor,t.base_amount_minor)>0 THEN COALESCE(l.base_amount_minor,t.base_amount_minor) ELSE 0 END) AS BIGINT)
FROM "transaction" t JOIN account a ON a.id=t.account_id AND a.entity_id=t.entity_id
LEFT JOIN transaction_line l ON l.transaction_id=t.id
LEFT JOIN envelope g ON g.id=l.envelope_id AND g.entity_id=t.entity_id
LEFT JOIN transfer tf ON t.id IN (tf.from_transaction_id,tf.to_transaction_id)
LEFT JOIN "transaction" peer ON peer.entity_id=t.entity_id AND peer.id=CASE WHEN tf.from_transaction_id=t.id THEN tf.to_transaction_id ELSE tf.from_transaction_id END
LEFT JOIN account pa ON pa.id=peer.account_id AND pa.entity_id=t.entity_id
WHERE t.entity_id=$1 AND t.date >= $2 AND t.date < $3 AND a.on_budget AND NOT COALESCE(pa.on_budget,false)
GROUP BY 1,2 ORDER BY 3 DESC,2,1"#;
	let sql = if matches!(db.dialect(), Dialect::Sqlite) {
		sql.replace('$', "?")
	} else {
		sql.into()
	};
	let mut spending = 0;
	for r in db
		.fetch(Statement {
			sql,
			args: vec![
				Sql::Uuid(e.id.uuid()),
				Sql::Timestamp(midnight(start)),
				Sql::Timestamp(midnight(end)),
			],
		})
		.await?
	{
		let id = match &r[0] {
			Sql::Uuid(id) => Some(id.to_string()),
			Sql::Bytes(raw) => uuid::Uuid::from_slice(raw).ok().map(|i| i.to_string()),
			_ => None,
		};
		let name = match &r[1] {
			Sql::Text(t) => t.clone(),
			_ => "No envelope".into(),
		};
		let (Sql::Int(out), Sql::Int(income)) = (&r[2], &r[3]) else {
			return Err(ApiError::internal("Invalid spending total"));
		};
		b.income = add(b.income, range(*income, "income", 0, MAX_SAFE_MINOR)?)?;
		let monthly = range(*out, "outflow", 0, MAX_SAFE_MINOR)? / 3;
		if monthly > 0 {
			spending = add(spending, monthly)?;
			let (guess, rent, travel) = classify(&name);
			let essential = id.as_ref().is_some_and(|i| essential.contains(i))
				|| guess && !id.as_ref().is_some_and(|i| flexible.contains(i));
			b.lines.push(Line {
				id,
				name,
				monthly,
				essential,
				rent,
				travel,
			});
		}
	}
	b.income /= 3;
	if !v["monthlyTakeHomeMinor"].is_null() {
		b.income = range(
			field(v, "monthlyTakeHomeMinor")?,
			"monthlyTakeHomeMinor",
			0,
			MAX_SAFE_MINOR,
		)?;
		b.notes.push("Take-home pay is the figure given.".into())
	} else {
		b.notes
			.push("Income is the average money in over the last 3 complete months.".into())
	}
	b.notes.push("Spending is the average of each envelope over the last 3 complete months. Bills and needs are guessed from envelope names.".into());
	Ok(b)
}
