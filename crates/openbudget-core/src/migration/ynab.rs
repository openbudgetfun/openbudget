use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Datelike;
use chrono::NaiveDate;
use serde_json::Value;
use serde_json::json;

use super::bundle::*;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
	v[k].as_str().unwrap_or("").trim()
}
fn live<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
	v[k].as_array()
		.into_iter()
		.flatten()
		.filter(|x| x["deleted"] != true)
}
pub fn plan_choices(response: &Value) -> Result<Vec<Value>, String> {
	let data = response.get("data").unwrap_or(response);
	let plans = data
		.get("plans")
		.or_else(|| data.get("budgets"))
		.and_then(Value::as_array)
		.ok_or("YNAB sent something unexpected.")?;
	let mut out = Vec::new();
	for p in plans {
		if s(p, "id").is_empty() {
			return Err("Invalid YNAB plan identifier".into());
		}
		out.push(json!({"id":s(p,"id"),"name":s(p,"name"),"lastModifiedOn":p["last_modified_on"]}));
	}
	out.sort_by(|a, b| {
		s(b, "lastModifiedOn")
			.cmp(s(a, "lastModifiedOn"))
			.then_with(|| s(a, "name").cmp(s(b, "name")))
	});
	Ok(out)
}
pub fn read_plan(response: &Value) -> Result<Bundle, String> {
	let data = response.get("data").unwrap_or(response);
	let p = data
		.get("plan")
		.or_else(|| data.get("budget"))
		.unwrap_or(data);
	if !p["accounts"].is_array() || s(p, "id").is_empty() {
		return Err("This isn't a YNAB plan. Choose a plan and try again.".into());
	}
	let f = &p["currency_format"];
	let currency = s(f, "iso_code").to_uppercase();
	let places = decimals(&currency)?;
	if places > 3 || f["decimal_digits"].as_u64() != Some(places.into()) {
		return Err("YNAB currency precision does not match".into());
	}
	let factor = 10i64.pow(3 - places as u32);
	let minor = |x: &Value| {
		x.as_i64()
			.filter(|n| n % factor == 0)
			.map(|n| n / factor)
			.filter(|n| n.unsigned_abs() <= 9007199254740991)
	};
	let mut b = Bundle {
		scope: format!("ynab:{}", s(p, "id")),
		currency,
		title: s(p, "name").into(),
		..Default::default()
	};
	for a in live(p, "accounts") {
		let on = a["on_budget"] == true;
		let kind = match s(a, "type") {
			k @ ("checking" | "savings" | "cash" | "creditCard" | "mortgage") => k,
			"lineOfCredit" if on => "creditCard",
			"autoLoan" | "studentLoan" | "personalLoan" | "medicalDebt" => "loan",
			"otherDebt" | "lineOfCredit" | "otherLiability" => "otherLiability",
			"otherAsset" => "otherAsset",
			_ if on => "checking",
			_ => "otherAsset",
		};
		if on && !budgetable(kind) {
			b.note(
				"accountOffBudget",
				"Loans and assets come over as tracking accounts.",
			)
		}
		b.accounts.push(Bank {
			id: s(a, "id").into(),
			name: s(a, "name").into(),
			kind: kind.into(),
			currency: b.currency.clone(),
			on_budget: on && budgetable(kind),
			closed: a["closed"] == true,
			note: opt(s(a, "note")),
			balance: minor(&a["balance"]),
		});
	}
	let mut groups = HashSet::new();
	for g in live(p, "category_groups") {
		if g["internal"] == true || s(g, "name") == "Internal Master Category" {
			continue;
		}
		if s(g, "name") == "Credit Card Payments" {
			b.note("cardPayments", "Card payments come over as transfers.");
			continue;
		}
		groups.insert(s(g, "id"));
		b.groups.push(Label {
			id: s(g, "id").into(),
			name: s(g, "name").into(),
			group: String::new(),
			hidden: g["hidden"] == true,
			note: None,
		});
	}
	let mut envelopes = HashSet::new();
	for c in live(p, "categories") {
		let group = s(c, "category_group_id");
		if c["internal"] == true || !groups.contains(group) {
			continue;
		}
		let id = s(c, "id");
		envelopes.insert(id);
		b.envelopes.push(Label {
			id: id.into(),
			name: s(c, "name").into(),
			group: group.into(),
			hidden: c["hidden"] == true,
			note: opt(s(c, "note")),
		});
		if c["goal_type"] == "DEBT" {
			b.note("debtGoal", "Debt payoff targets stay in YNAB.");
			continue;
		}
		let Some(amount) = minor(&c["goal_target"]).filter(|n| *n > 0) else {
			continue;
		};
		let date = opt(s(c, "goal_target_date"))
			.or_else(|| opt(s(c, "goal_target_month")))
			.and_then(|x| x.parse().ok());
		let kind = match s(c, "goal_type") {
			"TB" => "targetBalance",
			"TBD" => {
				if date.is_some() {
					"targetByDate"
				} else {
					"targetBalance"
				}
			}
			"MF" => "monthlyFunding",
			"NEED" => {
				match c["goal_cadence"].as_i64() {
					Some(0) if date.is_some() => "targetByDate",
					None | Some(0) => "monthlyFunding",
					Some(1) if c["goal_cadence_frequency"].as_i64().unwrap_or(1) == 1 => {
						"monthlyFunding"
					}
					_ => {
						b.note(
							"goalApproximated",
							"Non-monthly targets became target balances.",
						);
						"targetBalance"
					}
				}
			}
			_ => continue,
		};
		b.goals.push(Goal {
			envelope: id.into(),
			kind: kind.into(),
			amount,
			date: if kind == "targetByDate" { date } else { None },
		});
	}
	for m in live(p, "months") {
		let d = s(m, "month")
			.parse::<NaiveDate>()
			.map_err(|_| "Invalid YNAB month")?;
		for c in live(m, "categories") {
			let id = s(c, "id");
			let amount = minor(&c["budgeted"]).ok_or("Invalid YNAB allocation")?;
			if amount == 0 {
				continue;
			}
			if !envelopes.contains(id) {
				b.note(
					"allocationsSkipped",
					"Card assignments stay in Ready to Assign.",
				);
				continue;
			}
			b.allocations.push(Allocation {
				envelope: id.into(),
				month: d.year() * 100 + d.month() as i32,
				amount,
			});
		}
	}
	let payees: HashMap<_, _> = live(p, "payees")
		.map(|v| (s(v, "id"), s(v, "name")))
		.collect();
	let mut subs = HashMap::new();
	for v in live(p, "subtransactions") {
		subs.entry(s(v, "transaction_id"))
			.or_insert_with(Vec::new)
			.push(v)
	}
	let rows: HashMap<_, _> = live(p, "transactions").map(|v| (s(v, "id"), v)).collect();
	if rows.len() != live(p, "transactions").count() {
		return Err("Duplicate YNAB transaction".into());
	}
	let accounts: HashSet<_> = live(p, "accounts").map(|v| s(v, "id")).collect();
	let env = |v: &Value| envelopes.get(s(v, "category_id")).map(|x| x.to_string());
	for v in live(p, "transactions") {
		let id = s(v, "id");
		let account = s(v, "account_id");
		if !accounts.contains(account) {
			continue;
		}
		let (Ok(date), Some(amount)) = (s(v, "date").parse(), minor(&v["amount"])) else {
			b.note(
				"rowUnreadable",
				"A date or amount could not be read exactly.",
			);
			continue;
		};
		if amount == 0 {
			b.note("zeroAmount", "Zero transactions were left out.");
			continue;
		}
		let status = match s(v, "cleared") {
			x @ ("cleared" | "reconciled") => x,
			_ => "uncleared",
		};
		let mut row = Entry {
			id: id.into(),
			account: account.into(),
			date,
			amount,
			payee: payees.get(s(v, "payee_id")).and_then(|x| opt(x)),
			memo: opt(s(v, "memo")),
			status: status.into(),
			lines: vec![],
			to: None,
			to_status: None,
		};
		let other = s(v, "transfer_transaction_id");
		if !subs.contains_key(id)
			&& accounts.contains(s(v, "transfer_account_id"))
			&& let Some(peer) = rows.get(other)
		{
			if s(peer, "transfer_transaction_id") != id
				|| s(peer, "account_id") != s(v, "transfer_account_id")
				|| s(peer, "transfer_account_id") != account
				|| minor(&peer["amount"]) != Some(-amount)
				|| subs.contains_key(other)
				|| account == s(peer, "account_id")
			{
				return Err("Inconsistent YNAB transfer".into());
			}
			if amount > 0 {
				continue;
			}
			let mut ids = [id, other];
			ids.sort();
			row.id = format!("transfer:{}", ids.join("+"));
			row.to = opt(s(peer, "account_id"));
			row.to_status = Some(
				match s(peer, "cleared") {
					x @ ("cleared" | "reconciled") => x,
					_ => "uncleared",
				}
				.into(),
			);
			row.lines.push(Part {
				amount,
				envelope: env(v).or_else(|| env(peer)),
				memo: None,
			});
			b.transfers.push(row);
			continue;
		}
		if let Some(parts) = subs.get(id) {
			for part in parts {
				let n = minor(&part["amount"]).ok_or("Invalid split amount")?;
				if n == 0 {
					continue;
				}
				if !part["transfer_account_id"].is_null() {
					b.note(
						"splitTransfer",
						"Split transfers remain separate transactions.",
					)
				}
				row.lines.push(Part {
					amount: n,
					envelope: env(part),
					memo: opt(s(part, "memo")),
				});
			}
			if row.lines.iter().map(|l| i128::from(l.amount)).sum::<i128>() != amount as i128 {
				return Err("Split amounts do not add up".into());
			}
		} else {
			row.lines.push(Part {
				amount,
				envelope: env(v),
				memo: None,
			})
		}
		b.transactions.push(row);
	}
	if live(p, "scheduled_transactions").next().is_some() {
		b.note("scheduledSkipped", "Scheduled transactions stay in YNAB.")
	}
	b.finish()
}

#[cfg(test)]
mod tests {
	use super::*;
	fn response() -> Value {
		serde_json::from_str(include_str!("fixtures/plan.json")).unwrap()
	}
	fn plan() -> Bundle {
		read_plan(&response()).unwrap()
	}
	fn one<T>(items: &[T]) -> &T {
		assert_eq!(items.len(), 1);
		&items[0]
	}
	#[test]
	fn accounts_envelopes_goals_and_assigned_money() {
		let b = plan();
		assert_eq!(b.scope, "ynab:plan-1");
		assert_eq!(b.currency, "USD");
		assert_eq!(
			b.accounts
				.iter()
				.map(|a| a.name.as_str())
				.collect::<Vec<_>>(),
			["Checking", "Visa", "Mortgage"]
		);
		let mortgage = &b.accounts[2];
		assert_eq!(mortgage.kind, "mortgage");
		assert!(!mortgage.on_budget);
		assert_eq!(mortgage.balance, Some(-20000000));
		assert_eq!(b.accounts[1].kind, "creditCard");
		assert!(b.accounts[1].on_budget);
		assert_eq!(one(&b.groups).name, "Bills");
		assert_eq!(
			b.envelopes
				.iter()
				.map(|a| a.name.as_str())
				.collect::<Vec<_>>(),
			["Rent", "Groceries", "Mortgage payment"]
		);
		assert_eq!(b.envelopes[1].note.as_deref(), Some("Weekly shop"));
		assert!(b.envelopes[2].hidden);
		assert_eq!(b.goals.len(), 2);
		assert_eq!(b.goals[0].kind, "monthlyFunding");
		assert_eq!(b.goals[0].amount, 100000);
		assert_eq!(b.goals[1].kind, "targetByDate");
		assert_eq!(b.goals[1].date.unwrap().to_string(), "2027-03-01");
		assert_eq!(one(&b.allocations).month, 202611);
		assert_eq!(one(&b.allocations).amount, 100000);
		for code in [
			"cardPayments",
			"allocationsSkipped",
			"debtGoal",
			"scheduledSkipped",
			"zeroAmount",
		] {
			assert!(b.notes.iter().any(|n| n["code"] == code))
		}
	}
	#[test]
	fn ready_to_assign_and_splits() {
		let b = plan();
		let pay = b.transactions.iter().find(|r| r.id == "t-pay").unwrap();
		assert_eq!(pay.amount, 300000);
		assert!(one(&pay.lines).envelope.is_none());
		assert_eq!(pay.payee.as_deref(), Some("Employer"));
		assert_eq!(pay.status, "reconciled");
		let split = b.transactions.iter().find(|r| r.id == "t-split").unwrap();
		assert_eq!(
			split.lines.iter().map(|p| p.amount).collect::<Vec<_>>(),
			[-5050, -2500]
		);
		assert_eq!(
			split
				.lines
				.iter()
				.map(|p| p.envelope.as_deref().unwrap())
				.collect::<Vec<_>>(),
			["c-food", "c-rent"]
		);
		assert_eq!(split.lines[1].memo.as_deref(), Some("Key cut"));
		assert!(
			!b.transactions
				.iter()
				.any(|r| matches!(r.id.as_str(), "t-zero" | "t-deleted"))
		);
	}
	#[test]
	fn pairs_transfers_once_with_outgoing_envelope() {
		let b = plan();
		assert_eq!(b.transfers.len(), 2);
		let card = &b.transfers[0];
		assert_eq!(card.account, "chk");
		assert_eq!(card.to.as_deref(), Some("card"));
		assert_eq!(-card.amount, 5000);
		assert!(one(&card.lines).envelope.is_none());
		let loan = &b.transfers[1];
		assert_eq!(loan.to.as_deref(), Some("home"));
		assert_eq!(one(&loan.lines).envelope.as_deref(), Some("c-home"));
		assert_eq!(loan.id, "transfer:t-mortgage+t-mortgage-in");
	}
	#[test]
	fn milliunits_without_rounding() {
		let mut v = response();
		v["data"]["plan"]["currency_format"] = json!({"decimal_digits":0,"iso_code":"JPY"});
		let b = read_plan(&v).unwrap();
		assert!(!b.transactions.iter().any(|t| t.id == "t-split"));
		assert_eq!(
			b.transactions
				.iter()
				.find(|r| r.id == "t-pay")
				.unwrap()
				.amount,
			3000
		);
		assert!(b.notes.iter().any(|r| r["code"] == "rowUnreadable"))
	}
	#[test]
	fn round_trip() {
		let b = plan();
		let copy: Bundle = serde_json::from_value(json!(b)).unwrap();
		assert_eq!(json!(copy), json!(b));
		assert_eq!(
			copy.transactions[0]
				.date
				.and_time(chrono::NaiveTime::MIN)
				.and_utc()
				.to_rfc3339(),
			"2026-11-01T00:00:00+00:00"
		)
	}
	#[test]
	fn plans_and_not_a_plan() {
		let rows = plan_choices(
			&json!({"data":{"plans":[{"id":"a","name":"Home","last_modified_on":"2026-12-01"}]}}),
		)
		.unwrap();
		assert_eq!(one(&rows)["name"], "Home");
		assert!(read_plan(&json!({"data":{}})).is_err())
	}
}
