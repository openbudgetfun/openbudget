//! Draft fields and the ledger's exact minor-unit validation.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use openbudget_money::Currency;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_units;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::ledger::DraftJournalSource;
use openbudget_serverpod_client::ledger::Journal;
use openbudget_serverpod_client::ledger::JournalLine;
use openbudget_serverpod_client::ledger::JournalLineInput;
use openbudget_serverpod_client::ledger::LedgerAccount;

use crate::services::books::stored_date;
use crate::services::books::wire_date;

pub(super) struct Chart {
	pub currency: &'static Currency,
	pub accounts: Vec<LedgerAccount>,
	pub lock: Option<NaiveDate>,
}

pub(super) fn usable(account: &LedgerAccount) -> bool {
	account.id.is_some()
		&& account.archived_at.is_none()
		&& !matches!(
			account.system_role.as_deref(),
			Some("accountsReceivable" | "accountsPayable" | "vatControl" | "payrollLiabilities")
		)
}

pub(super) fn source(journal: &Journal) -> Option<DraftJournalSource> {
	match journal.source.as_str() {
		"manual" => Some(DraftJournalSource::Manual),
		"opening" => Some(DraftJournalSource::Opening),
		"imported" => Some(DraftJournalSource::Imported),
		_ => None,
	}
}

#[derive(Clone)]
pub(super) struct Draft {
	pub id: Option<String>,
	pub date: NaiveDate,
	pub reference: String,
	pub narration: String,
	pub lines: Vec<Line>,
	pub saved: bool,
	pub picking: Option<usize>,
	pub source: DraftJournalSource,
	next_key: usize,
}

#[derive(Clone)]
pub(super) struct Line {
	pub key: usize,
	pub content: LineContent,
}

#[derive(Clone, Default)]
pub(super) struct LineDetails {
	pub description: Option<String>,
	pub tax_code: Option<String>,
	rate_date: Option<String>,
}

#[derive(Clone)]
pub(super) enum LineContent {
	Functional {
		account: String,
		debit: bool,
		amount: String,
		details: LineDetails,
	},
	Preserved(JournalLine),
}

#[derive(Default)]
pub(super) struct Totals {
	pub debit: i128,
	pub credit: i128,
}

impl Totals {
	fn add(&mut self, debit: i64, credit: i64) {
		self.debit += i128::from(debit);
		self.credit += i128::from(credit);
	}
}

pub(super) struct Prepared {
	pub date: NaiveDate,
	pub reference: String,
	pub narration: Option<String>,
	pub lines: Vec<JournalLineInput>,
	pub source: DraftJournalSource,
}

impl Draft {
	pub fn new(date: NaiveDate) -> Self {
		let mut draft = Self {
			id: None,
			date,
			reference: String::new(),
			narration: String::new(),
			lines: Vec::new(),
			saved: false,
			picking: None,
			source: DraftJournalSource::Manual,
			next_key: 0,
		};
		draft.add_line(true);
		draft.add_line(false);
		draft
	}

	pub fn edit(
		journal: Journal,
		date: NaiveDate,
		source: DraftJournalSource,
		mut lines: Vec<JournalLine>,
		currency: &Currency,
	) -> Self {
		lines.sort_by_key(|line| line.line_number);
		let next_key = lines.len();
		Self {
			id: journal.id,
			date,
			reference: journal.reference,
			narration: journal.narration.unwrap_or_default(),
			lines: lines
				.into_iter()
				.enumerate()
				.map(|(key, line)| {
					Line {
						key,
						content: LineContent::from_stored(line, currency),
					}
				})
				.collect(),
			saved: true,
			picking: None,
			source,
			next_key,
		}
	}

	pub fn add_line(&mut self, debit: bool) {
		self.lines.push(Line {
			key: self.next_key,
			content: LineContent::Functional {
				account: String::new(),
				debit,
				amount: String::new(),
				details: LineDetails::default(),
			},
		});
		self.next_key += 1;
	}

	/// Moves the line with `key` one place up or down, keeping it in the
	/// list when it is already first or last. Returns whether it moved.
	pub fn move_line(&mut self, key: usize, up: bool) -> bool {
		let Some(index) = self.lines.iter().position(|line| line.key == key) else {
			return false;
		};
		let Some(target) = (if up {
			index.checked_sub(1)
		} else {
			Some(index + 1)
		})
		.filter(|&target| target < self.lines.len()) else {
			return false;
		};
		self.lines.swap(index, target);
		true
	}

	/// Removes the line with `key` while more than two lines remain, as a
	/// journal needs at least two. Returns whether it was removed.
	pub fn remove_line(&mut self, key: usize) -> bool {
		if self.lines.len() <= 2 {
			return false;
		}
		let before = self.lines.len();
		self.lines.retain(|line| line.key != key);
		if self.picking == Some(key) {
			self.picking = None;
		}
		self.lines.len() < before
	}

	pub fn record_save(&mut self, id: String, date: NaiveDate) {
		self.id = Some(id);
		self.saved = true;

		for line in &mut self.lines {
			if let LineContent::Functional { details, .. } = &mut line.content {
				details.rate_date.get_or_insert_with(|| wire_date(date));
			}
		}
	}

	pub fn totals(&self, chart: &Chart) -> Totals {
		let mut totals = Totals::default();
		for line in &self.lines {
			let (debit, credit) = match &line.content {
				LineContent::Functional { amount, debit, .. } => {
					let amount = amount_minor(amount, chart.currency).unwrap_or(0);
					on_side(*debit, amount)
				}
				LineContent::Preserved(line) => (line.base_debit_minor, line.base_credit_minor),
			};
			totals.add(debit, credit);
		}
		totals
	}

	pub fn prepare(&self, chart: &Chart) -> Result<Prepared, String> {
		let date = self.date;
		if let Some(lock) = chart.lock.filter(|&lock| date <= lock) {
			return Err(format!(
				"The period is locked through {}. Choose a later date.",
				lock.format("%-d %b %Y")
			));
		}

		if self.lines.len() < 2 {
			return Err("A journal needs at least two lines.".into());
		}

		let mut transaction_totals = BTreeMap::<&str, Totals>::new();
		let mut functional = Totals::default();
		let lines = self
			.lines
			.iter()
			.enumerate()
			.map(|(index, line)| {
				line.content
					.input(chart, date)
					.map_err(|message| format!("Line {} · {message}", index + 1))
			})
			.collect::<Result<Vec<_>, _>>()?;

		for line in &lines {
			functional.add(line.base_debit_minor, line.base_credit_minor);
			transaction_totals
				.entry(&line.currency_code)
				.or_default()
				.add(line.debit_minor, line.credit_minor);
		}

		if functional.debit != functional.credit {
			return Err(format!(
				"Debits and credits must balance in {}.",
				chart.currency.code
			));
		}

		for (code, amounts) in &transaction_totals {
			let single_foreign = transaction_totals.len() == 1 && *code != chart.currency.code;
			if (single_foreign || (amounts.debit > 0 && amounts.credit > 0))
				&& amounts.debit != amounts.credit
			{
				return Err(format!("Debits and credits must also balance in {code}."));
			}
		}

		let narration = self.narration.trim();
		Ok(Prepared {
			date,
			reference: self.reference.trim().to_owned(),
			narration: (!narration.is_empty()).then(|| narration.to_owned()),
			lines,
			source: self.source,
		})
	}
}

impl LineContent {
	/// The amount typed on the debit side, or on the credit side.
	pub fn side_text(&self, debit_side: bool) -> &str {
		match self {
			Self::Functional { debit, amount, .. } if *debit == debit_side => amount,
			_ => "",
		}
	}

	/// Types `text` on one side. A line has one side: typing an amount on
	/// the other clears the side it was on. Clearing the side the line is
	/// not on changes nothing.
	pub fn set_side(&mut self, debit_side: bool, text: &str) {
		if let Self::Functional { debit, amount, .. } = self
			&& (*debit == debit_side || !text.is_empty())
		{
			*debit = debit_side;
			text.clone_into(amount);
		}
	}

	fn from_stored(line: JournalLine, currency: &Currency) -> Self {
		let debit = line.debit_minor > 0;
		let amount = if debit {
			line.debit_minor
		} else {
			line.credit_minor
		};
		let sides = on_side(debit, amount);
		if line.currency_code == currency.code
			&& line.fx_rate == "1"
			&& line.fx_rate_source == "identity"
			&& amount > 0
			&& sides == (line.debit_minor, line.credit_minor)
			&& sides == (line.base_debit_minor, line.base_credit_minor)
		{
			Self::Functional {
				account: line.ledger_account_id.clone(),
				debit,
				amount: format_minor_units(amount, currency.decimals),
				details: LineDetails {
					description: line.description,
					tax_code: line.tax_code,
					rate_date: Some(line.fx_rate_date),
				},
			}
		} else {
			Self::Preserved(line)
		}
	}

	fn input(&self, chart: &Chart, date: NaiveDate) -> Result<JournalLineInput, &'static str> {
		let input = match self {
			Self::Functional {
				account,
				debit,
				amount,
				details,
			} => {
				if account.is_empty() {
					return Err("Choose an account.");
				}

				let amount = amount_minor(amount, chart.currency).ok_or(
					"Enter a positive amount within the currency’s precision and allowed range.",
				)?;
				let (debit, credit) = on_side(*debit, amount);
				JournalLineInput {
					class_name: "JournalLineInput",
					ledger_account_id: account.clone(),
					description: details.description.clone(),
					debit_minor: debit,
					credit_minor: credit,
					currency_code: chart.currency.code.into(),
					base_debit_minor: debit,
					base_credit_minor: credit,
					fx_rate: "1".into(),
					fx_rate_date: details.rate_date.clone(),
					fx_rate_source: "identity".into(),
					tax_code: details.tax_code.clone(),
				}
			}
			Self::Preserved(line) => {
				JournalLineInput {
					class_name: "JournalLineInput",
					ledger_account_id: line.ledger_account_id.clone(),
					description: line.description.clone(),
					debit_minor: line.debit_minor,
					credit_minor: line.credit_minor,
					currency_code: line.currency_code.clone(),
					base_debit_minor: line.base_debit_minor,
					base_credit_minor: line.base_credit_minor,
					fx_rate: line.fx_rate.clone(),
					fx_rate_date: Some(line.fx_rate_date.clone()),
					fx_rate_source: line.fx_rate_source.clone(),
					tax_code: line.tax_code.clone(),
				}
			}
		};

		if !chart.accounts.iter().any(|account| {
			usable(account) && account.id.as_deref() == Some(&input.ledger_account_id)
		}) {
			return Err("Choose an active account that accepts manual journal lines.");
		}

		if let Some(rate_date) = &input.fx_rate_date {
			let rate_date = stored_date(rate_date).ok_or("The stored rate date is unsupported.")?;
			if rate_date > date {
				return Err("The journal date must be on or after the stored rate date.");
			}
		}

		if matches!(self, Self::Preserved(_)) {
			validate_preserved(&input, chart.currency)?;
		}

		Ok(input)
	}
}

fn on_side(debit: bool, amount: i64) -> (i64, i64) {
	if debit { (amount, 0) } else { (0, amount) }
}

fn amount_minor(text: &str, currency: &Currency) -> Option<i64> {
	parse_minor_units(text, currency.decimals)
		.filter(|amount| (1..=MAX_SAFE_MINOR).contains(amount))
}

fn validate_preserved(input: &JournalLineInput, base: &Currency) -> Result<(), &'static str> {
	let Some(currency) = currency_for_code(&input.currency_code) else {
		return Err("The stored currency is unsupported.");
	};

	let debit = input.debit_minor > 0;
	let (amount, converted) = if debit {
		(input.debit_minor, input.base_debit_minor)
	} else {
		(input.credit_minor, input.base_credit_minor)
	};

	if amount <= 0
		|| converted <= 0
		|| on_side(debit, amount) != (input.debit_minor, input.credit_minor)
		|| on_side(debit, converted) != (input.base_debit_minor, input.base_credit_minor)
	{
		return Err("The stored amounts do not have a single matching debit or credit side.");
	}

	let source_valid = if currency.code == base.code {
		input.fx_rate_source == "identity" && input.fx_rate == "1"
	} else {
		matches!(
			input.fx_rate_source.as_str(),
			"market" | "implied" | "manual"
		)
	};

	if !source_valid
		|| convert_minor_units(amount, &input.fx_rate, currency.decimals, base.decimals)
			!= Some(converted)
	{
		return Err("The stored exchange rate does not reproduce the functional amount.");
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn chart() -> Chart {
		let account = |id: &str, kind: &str| -> LedgerAccount {
			serde_json::from_value(serde_json::json!({
				"id": id, "entityId": "book", "code": id, "name": id, "type": kind,
			}))
			.unwrap()
		};
		Chart {
			currency: currency_for_code("GBP").unwrap(),
			accounts: vec![account("cash", "asset"), account("sales", "income")],
			lock: NaiveDate::from_ymd_opt(2026, 10, 31),
		}
	}

	/// A two-line draft dated `day` of November 2026, each line as
	/// (account, debit side, amount typed).
	fn draft(day: u32, lines: &[(&str, bool, &str)]) -> Draft {
		let mut draft = Draft::new(NaiveDate::from_ymd_opt(2026, 11, day).unwrap());
		draft.lines.clear();
		for (account, debit, amount) in lines {
			draft.add_line(*debit);
			if let Some(Line {
				content:
					LineContent::Functional {
						account: chosen,
						amount: typed,
						..
					},
				..
			}) = draft.lines.last_mut()
			{
				*chosen = (*account).to_owned();
				*typed = (*amount).to_owned();
			}
		}
		draft
	}

	#[test]
	fn each_reason_post_is_blocked_is_the_first_one_that_applies() {
		let balanced = [("cash", true, "12.50"), ("sales", false, "12.50")];
		for (case, entry, reason) in [
			(
				"inside the locked period",
				{
					let mut locked = draft(1, &balanced);
					locked.date = NaiveDate::from_ymd_opt(2026, 10, 31).unwrap();
					locked
				},
				"The period is locked through 31 Oct 2026. Choose a later date.",
			),
			(
				"one line",
				draft(2, &[("cash", true, "12.50")]),
				"A journal needs at least two lines.",
			),
			(
				"a line without an account",
				draft(2, &[("", true, "12.50"), ("sales", false, "12.50")]),
				"Line 1 · Choose an account.",
			),
			(
				"an amount that is not money",
				draft(2, &[("cash", true, "12.50"), ("sales", false, "12.505")]),
				"Line 2 · Enter a positive amount within the currency’s precision and allowed range.",
			),
			(
				"sides that differ",
				draft(2, &[("cash", true, "12.50"), ("sales", false, "12.00")]),
				"Debits and credits must balance in GBP.",
			),
		] {
			assert_eq!(
				entry.prepare(&chart()).err().as_deref(),
				Some(reason),
				"{case}"
			);
		}
		let prepared = draft(2, &balanced).prepare(&chart()).unwrap();
		let sides: Vec<_> = prepared
			.lines
			.iter()
			.map(|line| (line.debit_minor, line.credit_minor))
			.collect();
		assert_eq!(sides, [(1250, 0), (0, 1250)]);
	}
}
