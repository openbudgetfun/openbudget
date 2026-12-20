//! The coded transaction lines a tax year reads, and the entries built from
//! them.
//!
//! Lines come back in the earlier server's order (date, transaction, line
//! sort order, line id) so every count and conversion note is stable.

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::NaiveDate;
use openbudget_core::tax::model::TaxEntry;
use openbudget_db::Account;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::Payee;
use openbudget_db::Read;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;

use super::Result;
use super::fx::Rates;
use super::fx::Request;
use super::midnight;
use super::profile::normalise;

/// Keeps every `IN (...)` list well under SQLite's bound-variable limit.
const CHUNK: usize = 500;

/// One transaction line with what tax reads from its header and envelope.
#[derive(Clone, Debug)]
pub(super) struct SourceLine {
	pub id: Id<TransactionLine>,
	pub date: NaiveDate,
	pub description: String,
	pub currency_code: String,
	pub amount_minor: i64,
	pub sales_tax_minor: Option<i64>,
	pub business_use_percent: Option<i32>,
	pub tax_category_code: Option<String>,
	pub envelope_tax_category_code: Option<String>,
	pub is_transfer: bool,
	pub envelope_name: Option<String>,
	pub payee_name: Option<String>,
}

impl SourceLine {
	pub fn category_code(&self) -> Option<String> {
		normalise(self.tax_category_code.as_deref())
			.or_else(|| normalise(self.envelope_tax_category_code.as_deref()))
	}

	fn in_period(&self, start: NaiveDate, end: NaiveDate) -> bool {
		!self.is_transfer && self.date >= start && self.date < end
	}
}

/// The lines of `entities` dated in `[start, end)`, grouped by entity. Every
/// requested entity has an entry, even with no lines.
pub(super) async fn load(
	db: &impl Read,
	entities: &[Id<Entity>],
	start: NaiveDate,
	end: NaiveDate,
) -> Result<HashMap<Id<Entity>, Vec<SourceLine>>> {
	let mut grouped: HashMap<_, Vec<SourceLine>> =
		entities.iter().map(|id| (*id, vec![])).collect();
	if entities.is_empty() {
		return Ok(grouped);
	}
	let headers = Transaction::query()
		.filter(|t| {
			t.entity_id.in_list(entities.to_vec())
				& t.date.gte(midnight(start))
				& t.date.lt(midnight(end))
		})
		.order_by(|t| t.date.asc())
		.order_by(|t| t.id.asc())
		.all(db)
		.await?;
	if headers.is_empty() {
		return Ok(grouped);
	}
	let ids = headers.iter().map(|t| t.id).collect::<Vec<_>>();
	let mut lines: HashMap<Id<Transaction>, Vec<TransactionLine>> = HashMap::new();
	let mut transfers = HashSet::new();
	for chunk in ids.chunks(CHUNK) {
		for line in TransactionLine::query()
			.filter(|l| l.transaction_id.in_list(chunk.to_vec()))
			.all(db)
			.await?
		{
			lines.entry(line.transaction_id).or_default().push(line);
		}
		for link in Transfer::query()
			.filter(|p| {
				p.from_transaction_id.in_list(chunk.to_vec())
					| p.to_transaction_id.in_list(chunk.to_vec())
			})
			.all(db)
			.await?
		{
			transfers.insert(link.from_transaction_id);
			transfers.insert(link.to_transaction_id);
		}
	}
	let accounts = by_id(
		Account::query()
			.filter(|a| a.entity_id.in_list(entities.to_vec()))
			.all(db)
			.await?,
		|a| a.id,
	);
	let envelopes = by_id(
		Envelope::query()
			.filter(|e| e.entity_id.in_list(entities.to_vec()))
			.all(db)
			.await?,
		|e| e.id,
	);
	let payees = by_id(
		Payee::query()
			.filter(|p| p.entity_id.in_list(entities.to_vec()))
			.all(db)
			.await?,
		|p| p.id,
	);
	for header in headers {
		let Some(account) = accounts.get(&header.account_id) else {
			continue;
		};
		let mut rows = lines.remove(&header.id).unwrap_or_default();
		rows.sort_by(|a, b| {
			a.sort_order
				.cmp(&b.sort_order)
				.then(a.id.uuid().cmp(&b.id.uuid()))
		});
		for line in rows {
			let envelope = line.envelope_id.and_then(|id| envelopes.get(&id));
			grouped
				.entry(header.entity_id)
				.or_default()
				.push(SourceLine {
					id: line.id,
					date: header.date.date_naive(),
					description: header.description.clone(),
					currency_code: account.currency_code.clone(),
					amount_minor: line.amount_minor,
					sales_tax_minor: line.sales_tax_minor,
					business_use_percent: line.business_use_percent,
					tax_category_code: line.tax_category_code,
					envelope_tax_category_code: envelope.and_then(|e| e.tax_category_code.clone()),
					is_transfer: transfers.contains(&header.id),
					envelope_name: envelope.map(|e| e.name.clone()),
					payee_name: header
						.payee_id
						.and_then(|id| payees.get(&id))
						.map(|p| p.name.clone()),
				});
		}
	}
	Ok(grouped)
}

fn by_id<K: std::hash::Hash + Eq, T>(rows: Vec<T>, key: impl Fn(&T) -> K) -> HashMap<K, T> {
	rows.into_iter().map(|row| (key(&row), row)).collect()
}

/// The conversions the coded lines inside the period need.
pub(super) fn requests(
	lines: &[&SourceLine],
	start: NaiveDate,
	end: NaiveDate,
	target: &str,
) -> Vec<Request> {
	lines
		.iter()
		.filter(|line| line.in_period(start, end) && line.category_code().is_some())
		.map(|line| Request {
			from: line.currency_code.clone(),
			to: target.into(),
			date: line.date,
		})
		.collect()
}

#[derive(Debug, Default)]
pub(super) struct Built {
	pub entries: Vec<TaxEntry>,
	pub uncategorized_count: i64,
	pub converted_count: i64,
}

/// Coded lines become magnitudes in the target currency. An uncoded line is
/// counted, never guessed.
pub(super) fn build(
	lines: &[SourceLine],
	start: NaiveDate,
	end: NaiveDate,
	rates: &Rates,
	target: &str,
) -> Result<Built> {
	let mut built = Built::default();
	for line in lines {
		if !line.in_period(start, end) {
			continue;
		}
		let Some(code) = line.category_code() else {
			built.uncategorized_count += 1;
			continue;
		};
		let amount = rates.convert(
			line.amount_minor.abs(),
			&line.currency_code,
			target,
			line.date,
		)?;
		let sales_tax = match line.sales_tax_minor {
			None | Some(0) => 0,
			Some(n) => rates.convert(n.abs(), &line.currency_code, target, line.date)?,
		};
		built.entries.push(TaxEntry {
			date: line.date,
			amount_minor: amount,
			category_code: code,
			business_use_percent: line.business_use_percent.map_or(100, i64::from),
			sales_tax_minor: sales_tax,
			source_id: Some(line.id.to_string()),
			note: Some(line.description.clone()),
		});
		if line.currency_code != target {
			built.converted_count += 1;
		}
	}
	Ok(built)
}
