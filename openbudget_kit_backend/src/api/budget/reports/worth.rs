use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::VecDeque;

use chrono::Duration;
use chrono::Months;
use chrono::Weekday;
use openbudget_db::Account;
use openbudget_db::Dialect;
use openbudget_db::EntityMember;
use openbudget_db::HISTORY;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::*;

pub(super) fn periods(args: &Value) -> Result<Vec<Day>> {
	let start = date(args, "fromDate")?;
	let end = date(args, "toDate")?;
	if start > end {
		return Err(ApiError::validation("fromDate must be on or before toDate"));
	}
	let mut days = vec![];
	match args["granularity"].as_str() {
		Some("day") => {
			if (end - start).num_days() > 92 {
				return Err(ApiError::validation("Day history is limited to 92 days"));
			}
			days.extend(start.iter_days().take_while(|d| *d <= end));
		}
		Some("week") => {
			if end > start + Months::new(24) {
				return Err(ApiError::validation("Week history is limited to 2 years"));
			}
			days.extend(
				start
					.iter_days()
					.take_while(|d| *d <= end)
					.filter(|d| d.weekday() == Weekday::Sun),
			);
		}
		Some("month") => {
			let mut first = start.with_day(1).unwrap();
			while first <= end {
				if days.len() == 400 {
					return Err(ApiError::validation(
						"Month history is limited to 400 months",
					));
				}
				first = first + Months::new(1);
				days.push(end.min(first.pred_opt().unwrap()));
			}
		}
		_ => return Err(ApiError::validation("Invalid net worth granularity")),
	}
	if days.last() != Some(&end) {
		days.push(end)
	}
	Ok(days)
}

/// Look up the requested books and all non-owner roles in two batched
/// reads on the facts transaction. Preserve the first refusal in input order.
pub(super) async fn authorized(tx: &Tx, user: User, ids: Vec<Id<Entity>>) -> Result<Vec<Entity>> {
	if ids.is_empty() {
		return Ok(vec![]);
	}
	let mut books: HashMap<_, _> = Entity::query()
		.filter(|e| e.id.in_list(ids.clone()))
		.all(tx)
		.await?
		.into_iter()
		.map(|e| (e.id, e))
		.collect();
	let shared: Vec<_> = books
		.values()
		.filter(|e| e.owner_id != user)
		.map(|e| e.id)
		.collect();
	let mut roles = HashMap::new();
	if !shared.is_empty() {
		#[cfg(test)]
		super::tests::record("memberships");
		for member in EntityMember::query()
			.filter(|m| m.user_id.eq(user) & m.entity_id.in_list(shared))
			.all(tx)
			.await?
		{
			roles.insert(member.entity_id, member.role);
		}
	}
	ids.into_iter()
		.map(|id| {
			let book = books
				.remove(&id)
				.ok_or_else(|| ApiError::not_found("Budget not found."))?;
			if !crate::api::state::budget_granted(id) {
				return Err(crate::api::state::outside_reach());
			}
			if book.owner_id != user {
				let role = roles
					.get(&id)
					.ok_or_else(|| ApiError::forbidden("You do not have access to this budget."))?;
				if !RoleLevel::Viewer.granted_to_member(role) {
					return Err(ApiError::forbidden(
						"Your role on this budget does not allow this action.",
					));
				}
			}
			Ok(book)
		})
		.collect()
}

async fn scope(tx: &Tx, user: User, args: &Value) -> Result<Vec<Entity>> {
	#[cfg(test)]
	super::tests::record("scope");
	let mut entities = if args["entityIds"].is_null() {
		Entity::query()
			.filter(|e| {
				e.owner_id.eq(user) & e.include_in_net_worth.eq(true) & e.archived_at.is_null()
			})
			.all(tx)
			.await?
	} else {
		let mut seen = HashSet::new();
		let mut ids = vec![];
		for raw in args["entityIds"]
			.as_array()
			.ok_or_else(|| ApiError::validation("Invalid entityIds"))?
		{
			let id = parse_id(raw.as_str().unwrap_or_default(), "entityId")?;
			if seen.insert(id) {
				ids.push(id);
			}
		}
		authorized(tx, user, ids).await?
	};
	entities.retain(|e| crate::api::state::budget_granted(e.id));
	entities.sort_by_key(|e| (e.sort_order, e.id.uuid()));
	Ok(entities)
}

struct Balance {
	account: Account,
	code: &'static str,
	valuation: bool,
	amount: i64,
	valued: Option<Day>,
	facts: VecDeque<(Day, i64)>,
}

/// Accounts whose balance comes from valuations rather than movements.
pub(in crate::api::budget) fn valuation(a: &Account) -> bool {
	a.balance_source == "valuations"
		|| (a.balance_source == "manual"
			&& matches!(
				a.kind.as_str(),
				"investment" | "property" | "crypto" | "vehicle" | "otherAsset"
			))
}

// Collapse everything before the first point into an opening balance.
// Valuations replace the balance, so only the last prior observation matters.
// An account is worth nothing here before its opening balance, which already
// holds everything its history did.
pub(super) fn facts_sql(
	dialect: Dialect,
	ids: Vec<Id<Account>>,
	first: Day,
	end: Day,
	valuation: bool,
) -> Statement {
	let mut args = vec![
		Sql::Timestamp(midnight(first)),
		Sql::Timestamp(midnight(end) + Duration::days(1)),
	];
	let list = ids
		.into_iter()
		.map(|id| {
			args.push(Sql::Uuid(id.uuid()));
			format!("${}", args.len())
		})
		.collect::<Vec<_>>()
		.join(",");
	let day = match dialect {
		Dialect::Postgres => "to_char(t.date AT TIME ZONE 'UTC','YYYY-MM-DD')",
		Dialect::Sqlite => "substr(t.date,1,10)",
	};
	let sql = if valuation {
		format!("SELECT v.account_id,v.valuation_date,v.value_minor FROM account_valuation v
 WHERE v.account_id IN ({list}) AND v.valuation_date<$2 AND
 (v.valuation_date>=$1 OR v.valuation_date=(SELECT MAX(x.valuation_date) FROM account_valuation x WHERE x.account_id=v.account_id AND x.valuation_date<$1))
 ORDER BY 1,2")
	} else {
		format!(
			r#"SELECT t.account_id,CASE WHEN t.date<$1 THEN NULL ELSE {day} END, CAST(SUM(t.amount_minor) AS TEXT)
 FROM "transaction" t JOIN account a ON a.id=t.account_id AND a.entity_id=t.entity_id
 WHERE t.account_id IN ({list}) AND t.date<$2 AND t.kind<>'{HISTORY}' GROUP BY 1,2 ORDER BY 1,2 NULLS FIRST"#
		)
	};
	Statement {
		sql: if dialect == Dialect::Sqlite {
			sql.replace('$', "?")
		} else {
			sql
		},
		args,
	}
}

async fn balances(
	tx: &Tx,
	entities: &[Entity],
	first: Day,
	end: Day,
	cached: bool,
) -> Result<Vec<Balance>> {
	if entities.is_empty() {
		return Ok(vec![]);
	}
	let order: HashMap<_, _> = entities
		.iter()
		.enumerate()
		.map(|(i, e)| (e.id, i))
		.collect();
	let ids = entities.iter().map(|e| e.id).collect::<Vec<_>>();
	#[cfg(test)]
	super::tests::record("accounts");
	let mut accounts = Account::query()
		.filter(|a| a.entity_id.in_list(ids))
		.all(tx)
		.await?;
	accounts.sort_by_key(|a| (order[&a.entity_id], a.sort_order, a.id.uuid()));
	let mut balances = vec![];
	let mut index = HashMap::new();
	for a in accounts {
		let code = currency(&a.currency_code)?.code;
		if cached && a.balance_minor == 0 {
			continue;
		}
		index.insert(a.id.to_string(), balances.len());
		balances.push(Balance {
			code,
			valuation: valuation(&a),
			amount: if cached { a.balance_minor } else { 0 },
			account: a,
			valued: None,
			facts: VecDeque::new(),
		});
	}
	for is_value in [false, true] {
		if cached && !is_value {
			continue;
		}
		let ids: Vec<_> = balances
			.iter()
			.filter(|b| b.valuation == is_value)
			.map(|b| b.account.id)
			.collect();
		if ids.is_empty() {
			continue;
		}
		#[cfg(test)]
		super::tests::record(if is_value {
			"valuations"
		} else {
			"transactions"
		});
		let rows = tx
			.fetch(facts_sql(tx.dialect(), ids, first, end, is_value))
			.await
			.map_err(super::super::household::facts::aggregate_error)?;
		#[cfg(test)]
		if !is_value {
			super::tests::competing_write().await;
		}
		for r in rows {
			let id = plan::id(&r[0])?.ok_or_else(|| ApiError::internal("Missing account"))?;
			let b = &mut balances[index[&id]];
			let day = match &r[1] {
				Sql::Null => first.pred_opt().unwrap(),
				Sql::Timestamp(t) => t.date_naive(),
				Sql::Text(s) => super::super::parse_timestamp(s)?.date_naive(),
				_ => return Err(ApiError::internal("Invalid balance date")),
			};
			let n = safe(
				plan::int(&r[2])?.into(),
				if is_value {
					"Account valuation"
				} else {
					"Transaction history"
				},
			)?;
			if cached {
				b.valued = Some(day)
			} else {
				b.facts.push_back((day, n))
			}
		}
	}
	Ok(balances)
}

#[derive(Default)]
struct Total {
	assets: i64,
	debts: i64,
	missing: bool,
}
impl Total {
	fn push(&mut self, liability: bool, amount: Option<i64>) -> Result<()> {
		match amount {
			None => self.missing = true,
			Some(n) if liability => self.debts = add(self.debts, n, "Liability total")?,
			Some(n) => self.assets = add(self.assets, n, "Asset total")?,
		}
		Ok(())
	}

	fn net(&self) -> Result<i64> {
		add(self.assets, self.debts, "Net worth total")
	}
}

struct CurrencyTotal {
	quote: Option<fx::Quote>,
	native: i64,
	converted: i64,
	count: usize,
}

fn point(
	day: Day,
	now: Time,
	report: &'static str,
	entities: &[Entity],
	balances: &mut [Balance],
	rates: &fx::Rates,
	history: bool,
) -> Result<Value> {
	let mut by_entity: HashMap<_, Total> = HashMap::new();
	let mut by_code = BTreeMap::new();
	let mut accounts = vec![];
	let mut total = Total::default();
	for b in balances {
		while let Some(&(d, n)) = b.facts.front()
			&& d <= day
		{
			b.facts.pop_front();
			if b.valuation {
				b.amount = n;
				b.valued = Some(d)
			} else {
				b.amount = add(b.amount, n, "Running balance")?
			}
		}
		if b.amount == 0 {
			continue;
		}
		let a = &b.account;
		let liability = matches!(
			a.kind.as_str(),
			"creditCard" | "mortgage" | "loan" | "otherLiability"
		);
		let c = by_code.entry(b.code).or_insert_with(|| CurrencyTotal {
			quote: rates.select(b.code, report, day, now),
			native: 0,
			converted: 0,
			count: 0,
		});
		let converted = c
			.quote
			.as_ref()
			.map(|q| q.convert(b.amount, &format!("Converted balance for account {}", a.id)))
			.transpose()?;
		total.push(liability, converted)?;
		if history {
			continue;
		}
		by_entity
			.entry(a.entity_id)
			.or_default()
			.push(liability, converted)?;
		c.count += 1;
		c.native = add(c.native, b.amount, &format!("Native {} total", b.code))?;
		c.converted = add(
			c.converted,
			converted.unwrap_or(0),
			&format!("Converted {} total", b.code),
		)?;
		accounts.push(json!({
			"accountId": a.id.to_string(),
			"entityId": a.entity_id.to_string(),
			"name": a.name,
			"kind": a.kind,
			"isLiability": liability,
			"currencyCode": b.code,
			"balanceMinor": b.amount,
			"convertedMinor": converted,
			"valuationDate": b.valued,
		}));
	}
	let mut view = json!({
		"assetsMinor": total.assets,
		"liabilitiesMinor": total.debts,
		"netWorthMinor": total.net()?,
		"isComplete": !total.missing,
	});
	if history {
		view["date"] = json!(day);
		return Ok(view);
	}
	let mut missing = vec![];
	let mut stale = false;
	let mut currencies = vec![];
	for (code, c) in by_code {
		let q = c.quote;
		if q.is_none() {
			missing.push(code)
		}
		let old = q.as_ref().is_some_and(|q| q.is_stale);
		stale |= old;
		currencies.push(json!({
			"currencyCode": code,
			"nativeMinor": c.native,
			"convertedMinor": q.as_ref().map(|_|c.converted),
			"fxRate": q.as_ref().map(|q|&q.rate),
			"fxRateDate": q.as_ref().map(|q|q.rate_date),
			"fxRateSource": q.as_ref().map(|q|q.source),
			"isStale": old,
			"accountCount": c.count,
		}));
	}
	let mut rows = vec![];
	for e in entities {
		let t = by_entity.remove(&e.id).unwrap_or_default();
		rows.push(json!({
			"entityId": e.id.to_string(),
			"name": e.name,
			"kind": e.kind,
			"assetsMinor": t.assets,
			"liabilitiesMinor": t.debts,
			"netWorthMinor": t.net()?,
			"isComplete": !t.missing,
		}));
	}
	view["currencyCode"] = json!(report);
	view["asOf"] = json!(day);
	view["accounts"] = Value::Array(accounts);
	view["entities"] = Value::Array(rows);
	view["currencies"] = Value::Array(currencies);
	view["missingCurrencyCodes"] = json!(missing);
	view["hasStaleRates"] = json!(stale);
	Ok(view)
}

pub(super) async fn read(
	state: &BackendState,
	user: User,
	args: &Value,
	history: bool,
	now: Time,
) -> Result<Value> {
	let (tx, (entities, today, dates), report) = reporting_snapshot(state, user, args, || {
		async {
			let tx = state.db.begin_serializable().await?;
			let entities = scope(&tx, user, args).await?;
			let today = today(entities.first(), now)?;
			let dates = if history {
				periods(args)?
			} else {
				let d = if args["asOf"].is_null() {
					today
				} else {
					date(args, "asOf")?
				};
				if d > today {
					return Err(ApiError::validation("asOf cannot be in the future"));
				}
				vec![d]
			};
			Ok((tx, (entities, today, dates)))
		}
	})
	.await?;
	let start = dates[0];
	let end = *dates.last().unwrap();
	let mut balances = balances(&tx, &entities, start, end, !history && start == today).await?;
	let mut codes = BTreeSet::from([report.to_owned()]);
	codes.extend(balances.iter().map(|b| b.code.to_owned()));
	let rates = fx::Rates::load(&tx, codes.into_iter().collect(), start, end).await?;
	crate::api::reads::finish(tx).await?;
	let mut points = vec![];
	let mut missing = vec![];
	for d in dates {
		let value = point(d, now, report, &entities, &mut balances, &rates, history)?;
		if value["isComplete"] == false && d <= today {
			missing.push(d)
		}
		points.push(value);
	}
	for d in missing {
		fx::enqueue(state, d, now)
	}
	Ok(if history {
		json!({"currencyCode":report,"granularity":args["granularity"],"points":points})
	} else {
		points.pop().unwrap()
	})
}
