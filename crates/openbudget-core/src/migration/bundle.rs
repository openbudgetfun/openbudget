use std::collections::HashSet;

use chrono::NaiveDate;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

/// The immutable, normalized input to every apply step. It never contains credentials.
#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Bundle {
	pub scope: String,
	pub currency: String,
	pub title: String,
	pub accounts: Vec<Bank>,
	pub groups: Vec<Label>,
	pub envelopes: Vec<Label>,
	pub goals: Vec<Goal>,
	pub allocations: Vec<Allocation>,
	pub transactions: Vec<Entry>,
	pub transfers: Vec<Entry>,
	pub contacts: Vec<Value>,
	pub invoices: Vec<Value>,
	pub notes: Vec<Value>,
	pub chart: Vec<Value>,
	pub balances: Vec<Value>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Bank {
	pub id: String,
	pub name: String,
	pub kind: String,
	pub currency: String,
	pub on_budget: bool,
	pub closed: bool,
	pub note: Option<String>,
	pub balance: Option<i64>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Label {
	pub id: String,
	pub name: String,
	pub group: String,
	pub hidden: bool,
	pub note: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Goal {
	pub envelope: String,
	pub kind: String,
	pub amount: i64,
	pub date: Option<NaiveDate>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Allocation {
	pub envelope: String,
	pub month: i32,
	pub amount: i64,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Part {
	pub amount: i64,
	pub envelope: Option<String>,
	pub memo: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Entry {
	pub id: String,
	pub account: String,
	pub date: NaiveDate,
	pub amount: i64,
	pub payee: Option<String>,
	pub memo: Option<String>,
	pub status: String,
	pub lines: Vec<Part>,
	pub to: Option<String>,
	#[serde(default)]
	pub to_status: Option<String>,
}
pub fn fold(s: &str) -> String {
	s.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
		.to_lowercase()
}
pub(super) fn opt(s: &str) -> Option<String> {
	(!s.trim().is_empty()).then(|| s.trim().to_owned())
}
pub(super) fn decimals(code: &str) -> Result<u8, String> {
	openbudget_money::currency_for_code(code).ok_or("Unsupported currency")?;
	Ok(openbudget_money::currency_decimals_for_code(code))
}
pub(super) fn budgetable(kind: &str) -> bool {
	matches!(kind, "cash" | "checking" | "savings" | "creditCard")
}
impl Bundle {
	pub(super) fn note(&mut self, code: &str, message: &str) {
		if let Some(n) = self.notes.iter_mut().find(|n| n["code"] == code) {
			n["count"] = json!(n["count"].as_u64().unwrap_or(0) + 1)
		} else {
			self.notes
				.push(json!({"code":code,"message":message,"count":1}))
		}
	}

	pub(super) fn finish(mut self) -> Result<Self, String> {
		for ids in [
			self.accounts.iter().map(|a| &a.id).collect::<Vec<_>>(),
			self.transactions.iter().map(|a| &a.id).collect(),
			self.transfers.iter().map(|a| &a.id).collect(),
			self.groups.iter().map(|a| &a.id).collect(),
			self.envelopes.iter().map(|a| &a.id).collect(),
		] {
			let mut seen = HashSet::new();
			if ids
				.into_iter()
				.any(|id| id.is_empty() || id.len() > 1024 || !seen.insert(id))
			{
				return Err("Invalid or duplicate source identifier".into());
			}
		}
		self.transactions.sort_by_key(|r| r.date);
		self.transfers.sort_by_key(|r| r.date);
		Ok(self)
	}
}
