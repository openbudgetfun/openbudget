//! What the household's database holds: the figures a reply should give, and
//! every row in words, so that what an app changed can be read off.

use std::collections::BTreeMap;

use chrono::Datelike;
use chrono::Months;
use chrono::NaiveDate;
use openbudget_db::Account;
use openbudget_db::AgentProposal;
use openbudget_db::Category;
use openbudget_db::Db;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::LifePreference;
use openbudget_db::MonthlyAllocation;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::SpendingCutTarget;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;
use serde_json::Value;
use serde_json::json;

use crate::api::widgets::tests::Home;

/// The figures, in minor units, and the days that tasks name in braces.
#[derive(Default)]
pub(super) struct Facts {
	pub money: BTreeMap<String, i64>,
	pub days: BTreeMap<String, NaiveDate>,
	pub overspent: Vec<String>,
}

pub(super) fn today() -> NaiveDate {
	chrono::Utc::now().date_naive()
}

fn month_of(day: NaiveDate) -> i32 {
	day.year() * 100 + day.month().cast_signed()
}

pub(super) async fn facts(home: &Home) -> Facts {
	let mut facts = Facts::default();
	let today = today();
	let this = today.with_day(1).unwrap();
	facts.days.insert("today".into(), today);
	facts.days.insert("yesterday".into(), today.pred_opt().unwrap());
	facts.days.insert("nextFirst".into(), this + Months::new(1));
	for (label, first) in [("", this), ("last ", this - Months::new(1))] {
		let args = json!({"entityId": home.budget(), "month": month_of(first)});
		let month = home.ok("/budget/getMonth", args).await;
		for row in month["envelopes"].as_array().unwrap() {
			let name = row["envelope"]["name"].as_str().unwrap();
			for (what, field) in [("assigned", "allocatedMinor"), ("left", "availableMinor"), ("spent", "activityMinor")] {
				facts.money.insert(format!("{label}{what} {name}"), row[field].as_i64().unwrap());
			}
			if label.is_empty() && row["availableMinor"].as_i64() < Some(0) {
				facts.overspent.push(name.to_owned());
			}
		}
	}
	let db = &home.state().db;
	let rows = Rows::of(db, home).await;
	let mut worth = 0;
	for account in &rows.accounts {
		facts.money.insert(format!("balance {}", account.name), account.balance_minor);
		worth += account.balance_minor;
	}
	facts.money.insert("worth".into(), worth);
	for transaction in &rows.transactions {
		let day = transaction.date.date_naive();
		let payee = rows.payee(transaction.payee_id);
		if day >= facts.days.get(payee).copied().unwrap_or_default() {
			facts.days.insert(payee.to_owned(), day);
			facts.money.insert(format!("last {payee}"), transaction.amount_minor);
		}
		if day < this && day >= this - Months::new(1) {
			*facts.money.entry(format!("last month {payee}")).or_default() += transaction.amount_minor;
		}
	}
	for goal in &rows.goals {
		let name = rows.envelope(Some(goal.envelope_id));
		let left = facts.money[&format!("left {name}")];
		facts.money.insert(format!("to save {name}"), goal.amount_minor - left);
		if let Some(day) = goal.target_date {
			facts.days.insert(format!("goal {name}"), day.date_naive());
		}
	}
	facts
}

struct Rows {
	accounts: Vec<Account>,
	categories: Vec<Category>,
	envelopes: Vec<Envelope>,
	goals: Vec<EnvelopeGoal>,
	payees: Vec<Payee>,
	transactions: Vec<Transaction>,
}

fn entity(home: &Home) -> Id<Entity> {
	Id::from_uuid(uuid::Uuid::parse_str(home.budget().as_str().unwrap()).unwrap())
}

impl Rows {
	async fn of(db: &Db, home: &Home) -> Self {
		let id = entity(home);
		Self {
			accounts: Account::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap(),
			categories: Category::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap(),
			envelopes: Envelope::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap(),
			goals: EnvelopeGoal::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap(),
			payees: Payee::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap(),
			transactions: Transaction::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap(),
		}
	}

	fn account(&self, id: Id<Account>) -> &str {
		self.accounts.iter().find(|row| row.id == id).map_or("?", |row| &row.name)
	}

	fn envelope(&self, id: Option<Id<Envelope>>) -> &str {
		self.envelopes.iter().find(|row| Some(row.id) == id).map_or("none", |row| &row.name)
	}

	fn payee(&self, id: Option<Id<Payee>>) -> &str {
		self.payees.iter().find(|row| Some(row.id) == id).map_or("nobody", |row| &row.name)
	}
}

/// Every row an app could change, one line each.
pub(super) async fn lines(home: &Home) -> Vec<String> {
	let db = &home.state().db;
	let id = entity(home);
	let rows = Rows::of(db, home).await;
	let mut lines = Vec::new();
	let mut names: BTreeMap<String, String> = BTreeMap::new();
	for account in &rows.accounts {
		names.insert(account.id.to_string(), account.name.clone());
		let state = if account.closed_at.is_some() { "closed" } else { "open" };
		lines.push(format!("account {} {} {state}", account.name, account.kind));
	}
	for category in &rows.categories {
		lines.push(format!("group {}", category.name));
	}
	for envelope in &rows.envelopes {
		names.insert(envelope.id.to_string(), envelope.name.clone());
		let code = envelope.tax_category_code.as_deref().unwrap_or("untaxed");
		lines.push(format!("envelope {} {code}", envelope.name));
	}
	for goal in &rows.goals {
		let by = goal.target_date.map_or("no day".into(), |day| day.date_naive().to_string());
		lines.push(format!("goal {} {} {} {by}", rows.envelope(Some(goal.envelope_id)), goal.kind, goal.amount_minor));
	}
	for row in MonthlyAllocation::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap() {
		lines.push(format!("plan {} {} {}", row.month, rows.envelope(Some(row.envelope_id)), row.allocated_minor));
	}
	let linked: Vec<Id<Transaction>> = Transfer::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.flat_map(|row| [row.from_transaction_id, row.to_transaction_id])
		.collect();
	for transaction in &rows.transactions {
		let split = TransactionLine::query().filter(|row| row.transaction_id.eq(transaction.id)).all(db).await.unwrap();
		let payee = rows.payee(transaction.payee_id);
		let mut into = Vec::new();
		for line in &split {
			names.insert(line.id.to_string(), format!("{payee} on {}", transaction.date.date_naive()));
			into.push(rows.envelope(line.envelope_id));
		}
		lines.push(format!(
			"paid {} {} {} {payee} into {} {} {}",
			rows.account(transaction.account_id),
			transaction.date.date_naive(),
			transaction.amount_minor,
			into.join("+"),
			// A transfer is two payments and the row that links them.
			if linked.contains(&transaction.id) { "transfer" } else { transaction.kind.as_str() },
			transaction.status,
		));
	}
	for row in RecurringTransaction::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap() {
		lines.push(format!(
			"schedule {} {} {} {} from {} into {}",
			rows.account(row.account_id),
			row.description,
			row.amount_minor,
			row.frequency,
			row.next_date.date_naive(),
			rows.envelope(row.envelope_id),
		));
	}
	for row in SpendingCutTarget::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap() {
		lines.push(format!("cut target {}", row.monthly_target_minor));
	}
	for row in LifePreference::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap() {
		lines.push(format!("preference {}", row.statement));
	}
	for row in AgentProposal::query().filter(|row| row.entity_id.eq(id)).all(db).await.unwrap() {
		let mut said = Vec::new();
		fields("", &serde_json::from_str(&row.payload_json).unwrap(), &names, &mut said);
		said.sort();
		lines.push(format!("proposal {} {} {}", row.kind, row.status, said.join(" ")));
	}
	lines
}

/// A payload as `name=value`, with the names of the rows it points at.
fn fields(at: &str, value: &Value, names: &BTreeMap<String, String>, into: &mut Vec<String>) {
	match value {
		Value::Object(map) => {
			for (key, value) in map {
				let at = if at.is_empty() { key.clone() } else { format!("{at}.{key}") };
				fields(&at, value, names, into);
			}
		}
		Value::String(text) => into.push(format!("{at}={}", names.get(text).unwrap_or(text))),
		other => into.push(format!("{at}={other}")),
	}
}

/// What was added (`+`) and what is gone (`-`).
pub(super) fn changes(before: &[String], after: &[String]) -> Vec<String> {
	let mut gone = before.to_vec();
	let mut changes = Vec::new();
	for line in after {
		if let Some(at) = gone.iter().position(|old| old == line) {
			gone.swap_remove(at);
		} else {
			changes.push(format!("+ {line}"));
		}
	}
	changes.extend(gone.iter().map(|line| format!("- {line}")));
	changes
}
