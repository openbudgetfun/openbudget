//! The notes for a read by the model: the first-time disclosure, the
//! reading, what was found, and each reason it could not be read.
//!
//! What the model sends back is data. It reaches the screen only through
//! these fixed shapes: its amounts and dates as the add note's blanks, its
//! names and clarifying questions as plain words, its rows as a CSV for the
//! import review.
//! Its proposed actions are a closed set, each matched here; nothing it
//! writes becomes markup, a link or an action of its own.

use openbudget_intake::Change;
use openbudget_intake::Direction;
use openbudget_intake::Kind as Found;
use openbudget_intake::PartyRole;
use openbudget_intake::RowStatus;
use openbudget_intake::TransactionSource;
use openbudget_intake::sentence::Entry;
use openbudget_intake::sentence::Flow;
use openbudget_intake::sentence::Payee;
use openbudget_intake::sentence::Unsure;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_for_code;

use super::Act;
use super::Budget;
use super::Button;
use super::Edits;
use super::Kind;
use super::Note;
use crate::components::jot::ReadState;
use crate::components::jot::Tracked;
use crate::routes::Plans;
use crate::services::reader::Intake;
use crate::services::reader::Material;
use crate::services::reader::MediaType;
use crate::services::reader::Refusal;

/// The longest name from a read that is shown, in characters.
const MAX_NAME: usize = 60;

const MAX_QUESTION: usize = 512;

/// The note for a read of `material` that stands at `state`.
pub(crate) fn note(
	material: &Material,
	state: &ReadState,
	tracked: &Tracked,
	edits: &Edits,
	budget: &Budget<'_>,
) -> Note {
	match state {
		ReadState::Checking | ReadState::Reading => reading(material),
		ReadState::Asking => disclosure(material),
		ReadState::Read(intake) => read(material, intake, tracked, edits, budget),
		ReadState::Refused(refusal) => refused(*refusal, budget.entity_id),
	}
}

fn disclosure(material: &Material) -> Note {
	let (label, words) = if material.has_receipt_codes() {
		(En.jot_receipt_qr_label(), En.jot_receipt_qr_disclosure())
	} else {
		(En.jot_label_disclosure(), En.jot_disclosure())
	};
	Note::new(Kind::Consent, label)
		.words(words)
		.line(En.jot_disclosure_model())
		.line(En.jot_disclosure_typed())
		.primary(Button::new(En.jot_read_it(), Act::Consent))
		.quiet(Button::new(En.jot_add_it_by_hand(), Act::Form(None)))
		.quiet(Button::new(En.jot_not_now(), Act::StopRead))
}

fn reading(material: &Material) -> Note {
	let (words, wait) = match material {
		Material::Text(_) => (En.jot_reading_text(), En.jot_reading_wait()),
		Material::File {
			mime: MediaType::Pdf,
			..
		} => (En.jot_reading_pdf(), En.jot_reading_wait_long()),
		Material::File { .. } | Material::Receipt { .. } => {
			(En.jot_reading_photo(), En.jot_reading_wait())
		}
	};
	Note::new(Kind::Working, En.jot_label_reading())
		.words(words)
		.line(wait)
		.primary(Button::new(En.jot_carry_on(), Act::Close))
		.quiet(Button::new(En.jot_stop(), Act::StopRead))
}

fn refused(refusal: Refusal, entity_id: &str) -> Note {
	let note = Note::new(Kind::Cant, En.jot_label_not_read());
	let by_hand = Button::new(En.jot_add_it_by_hand(), Act::Form(None));
	let again = Button::new(En.jot_try_again(), Act::ReadAgain);
	match refusal {
		Refusal::NotOn => {
			note.words(En.jot_refused_not_on())
				.line(En.jot_refused_local_still_works())
				.quiet(by_hand)
		}
		Refusal::NoPlan => {
			// The server refused; the plans page says what a plan adds.
			let plans = Act::Go {
				to: Plans::new(entity_id).into(),
				said: En.plan_title().to_owned(),
				other: None,
			};
			note.words(En.jot_refused_no_plan())
				.line(En.jot_refused_local_still_works())
				.primary(Button::new(En.plan_see_plans(), plans))
				.quiet(by_hand)
		}
		Refusal::OwnKey => {
			note.words(En.jot_refused_own_key())
				.line(En.jot_refused_local_still_works())
				.quiet(by_hand)
		}
		Refusal::UsedUp => {
			note.words(En.jot_refused_used_up())
				.line(En.jot_refused_used_up_then())
				.quiet(by_hand)
		}
		Refusal::TooLarge => {
			note.words(En.jot_refused_too_large())
				.line(En.jot_refused_too_large_then())
				.quiet(by_hand)
		}
		Refusal::CantRead => {
			note.words(En.jot_refused_cant_read())
				.line(En.jot_refused_cant_read_then())
				.quiet(by_hand)
		}
		Refusal::Busy => {
			note.words(En.jot_refused_busy())
				.line(En.jot_refused_try_later())
				.quiet(again)
				.quiet(by_hand)
		}
		Refusal::Expired => {
			note.words(En.jot_refused_expired())
				.line(En.jot_refused_expired_then())
				.quiet(again)
				.quiet(by_hand)
		}
		Refusal::SignedOut => note.words(En.jot_refused_signed_out()).quiet(by_hand),
		Refusal::Failed => {
			note.words(En.jot_refused_failed())
				.line(En.jot_refused_try_later())
				.quiet(again)
				.quiet(by_hand)
		}
	}
}

/// Only an explicit transaction proposal opens a transaction review.
fn read(
	material: &Material,
	intake: &Intake,
	tracked: &Tracked,
	edits: &Edits,
	budget: &Budget<'_>,
) -> Note {
	if let Some(question) = &intake.question {
		return Note::new(Kind::Question, En.jot_label_question())
			.words(plain(question, MAX_QUESTION))
			.quiet(Button::new(En.jot_add_it_by_hand(), Act::Form(None)));
	}

	if intake.kind == Found::PenaltyNotice
		&& let Some(notice) = &intake.notice
	{
		return super::notice::note(material, intake, notice, tracked, budget);
	}

	let mut also = None;
	let mut rows = false;
	let mut total = None;

	for action in &intake.actions {
		let line = match &action.change {
			Change::AddTransactions {
				source: TransactionSource::PostedRows,
				..
			} => {
				rows = true;
				None
			}
			Change::AddTransactions {
				source: TransactionSource::DocumentTotal,
				..
			} => {
				total = total.or(Some(if intake.kind == Found::Payslip {
					Flow::In
				} else {
					Flow::Out
				}));
				None
			}
			Change::AddTransactions {
				source: TransactionSource::RefundTotal,
				..
			} => {
				total = Some(Flow::In);
				None
			}
			Change::CreateRecurringBill { .. } => Some(En.jot_read_bill()),
			Change::AddTaxDeadlineReminder { .. } => Some(En.jot_read_reminder()),
			Change::AddAccountOrWallet { .. } => Some(En.jot_read_account()),
			Change::TrackNotice {} | Change::Nothing {} => None,
		};
		also = also.or(line);
	}

	if rows {
		return match statement(intake) {
			Ok(statement) => review(statement),
			Err(problem) => manual_review(problem.message()),
		};
	}

	if let Some(flow) = total
		&& let Some(entry) = spending(intake, flow, budget)
	{
		let mut note = super::entry(&entry, edits, budget);
		if matches!(note.kind, Kind::Add | Kind::Question) {
			note.label = match material {
				Material::Text(_) => En.jot_label_read_text(),
				Material::File {
					mime: MediaType::Pdf | MediaType::Text,
					..
				} => En.jot_label_read_file(),
				Material::File { .. } | Material::Receipt { .. } => {
					En.jot_label_read_photo()
				}
			}
			.into();
		}
		return note;
	}

	let mut note = manual_review(if intake.kind == Found::NotFinancial {
		En.jot_read_not_financial()
	} else {
		En.jot_read_no_transaction()
	});

	if let Some(line) = also {
		note = note.line(line);
	}

	note
}

fn manual_review(words: &str) -> Note {
	Note::new(Kind::Cant, En.jot_label_read_nothing())
		.words(words)
		.quiet(Button::new(En.jot_add_it_by_hand(), Act::Form(None)))
}

/// Rows from a statement, written as a CSV for the import review.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Statement {
	csv: String,
	currency: &'static str,
	count: usize,
	/// Pending rows and rows whose status was unknown.
	skipped: usize,
	first: chrono::NaiveDate,
	last: chrono::NaiveDate,
}

#[derive(Debug, PartialEq, Eq)]
enum StatementProblem {
	NoPostedRows,
	UnclearPostedRow,
	MixedCurrencies,
}

impl StatementProblem {
	fn message(self) -> &'static str {
		match self {
			Self::NoPostedRows => En.jot_statement_no_posted_rows(),
			Self::UnclearPostedRow => En.jot_statement_unclear_posted_row(),
			Self::MixedCurrencies => En.jot_statement_mixed_currencies(),
		}
	}
}

/// Keep every posted movement together in its ledger currency. The code in
/// each amount also lets the CSV importer reject a mismatched destination.
fn statement(intake: &Intake) -> Result<Statement, StatementProblem> {
	let mut csv = String::from("Date,Description,Amount\n");
	let mut skipped = 0;
	let mut ledger_currency = None;
	let mut dates = Vec::new();

	for row in &intake.rows {
		if row.status != RowStatus::Posted {
			skipped += 1;
			continue;
		}

		let (Some(date), Some(amount)) = (row.date, row.amount.filter(|amount| amount.minor > 0))
		else {
			return Err(StatementProblem::UnclearPostedRow);
		};

		let sign = match row.direction {
			Direction::Inflow => "",
			Direction::Outflow => "-",
			Direction::Unknown => return Err(StatementProblem::UnclearPostedRow),
		};

		let Some(currency) = currency_for_code(amount.currency.as_str()) else {
			return Err(StatementProblem::UnclearPostedRow);
		};
		if *ledger_currency.get_or_insert(currency.code) != currency.code {
			return Err(StatementProblem::MixedCurrencies);
		}

		let figure = decimal(amount.minor.unsigned_abs(), currency.decimals);
		csv.push_str(&format!(
			"{},{},{} {sign}{figure}\n",
			date.naive(),
			quoted(&plain(&row.description, 120)),
			currency.code,
		));
		dates.push(date.naive());
	}

	let (Some(currency), Some(first), Some(last)) =
		(ledger_currency, dates.iter().min(), dates.iter().max())
	else {
		return Err(StatementProblem::NoPostedRows);
	};

	Ok(Statement {
		csv,
		currency,
		count: dates.len(),
		skipped,
		first: *first,
		last: *last,
	})
}

fn review(statement: Statement) -> Note {
	let count = statement.count as i64;
	let words = En.jot_statement_rows(
		count,
		&statement.first.format("%-d %B %Y").to_string(),
		&statement.last.format("%-d %B %Y").to_string(),
	);
	let mut note = Note::new(Kind::Review, En.jot_label_read_file()).words(words);

	if statement.skipped > 0 {
		note = note.line(En.jot_statement_skipped(statement.skipped as i64));
	}

	note.line(En.jot_statement_check())
		.primary(Button::new(
			En.jot_check_rows(count),
			Act::Review {
				csv: statement.csv,
				currency: statement.currency,
			},
		))
		.quiet(Button::new(En.jot_not_now(), Act::StopRead))
}

/// A proposed document total uses the same editable blanks as a typed entry.
fn spending(intake: &Intake, flow: Flow, budget: &Budget<'_>) -> Option<Entry> {
	let single = match intake.rows.as_slice() {
		[row] => Some(row),
		_ => None,
	};
	let money = intake.total.filter(|money| money.minor > 0)?;
	let payee = intake
		.receipt
		.as_ref()
		.map(|receipt| receipt.merchant.as_str())
		.or_else(|| {
			let role = if flow == Flow::In {
				[PartyRole::Payer, PartyRole::Employer]
			} else {
				[PartyRole::Merchant, PartyRole::Payee]
			};
			intake
				.parties
				.iter()
				.find(|party| role.contains(&party.role))
				.map(|party| party.name.as_str())
		})
		.or_else(|| single.map(|row| row.description.as_str()))
		.map(|name| plain(name, MAX_NAME))
		.filter(|name| !name.is_empty());
	let category = intake.category_hint.as_ref().and_then(|hint| {
		let mut named = budget
			.categories
			.iter()
			.filter(|category| &category.name == hint);
		let first = named.next()?;
		named.next().is_none().then(|| first.id.clone())
	});
	let date = intake.date.map(|date| date.naive());
	Some(Entry {
		minor: money.minor,
		currency: money.currency.as_str().to_owned(),
		flow,
		category,
		payee: payee.map(Payee::Text),
		account: None,
		date: date.unwrap_or(budget.today),
		dated: date.is_some(),
		unsure: (flow == Flow::Out && intake.category_hint.is_none()).then_some(Unsure::Purpose),
	})
}

/// A name from a read as plain words: no control characters, no line
/// breaks, at most `limit` characters.
fn plain(text: &str, limit: usize) -> String {
	text.chars()
		.map(|c| if c.is_control() { ' ' } else { c })
		.collect::<String>()
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
		.chars()
		.take(limit)
		.collect()
}

fn quoted(text: &str) -> String {
	format!("\"{}\"", text.replace('"', "\"\""))
}

fn decimal(minor: u64, decimals: u8) -> String {
	if decimals == 0 {
		return minor.to_string();
	}
	let scale = 10u64.pow(decimals.into());
	format!(
		"{}.{:0width$}",
		minor / scale,
		minor % scale,
		width = decimals.into()
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn intake(json: serde_json::Value) -> Intake {
		serde_json::from_value(json).unwrap()
	}

	#[test]
	fn statement_rows_keep_their_sign_and_ledger_currency_through_csv_review() {
		let read = intake(serde_json::json!({
			"kind": "bank_statement", "confidence": "high", "actions": [],
			"rows": [
				{"date": "2026-11-03", "description": "Hollow Oak \"Grocers\"", "direction": "outflow",
				 "status": "posted", "amount": {"minor": 2380, "currency": "GBP"},
				 "running_balance": null, "original_amount": {"minor": 2900, "currency": "USD"}},
				{"date": "2026-11-04", "description": "Salary\n=cmd", "direction": "inflow",
				 "status": "posted", "amount": {"minor": 284000, "currency": "GBP"},
				 "running_balance": null, "original_amount": null},
				{"date": "2026-11-05", "description": "Card hold", "direction": "outflow",
				 "status": "pending", "amount": {"minor": 500, "currency": "GBP"},
				 "running_balance": null, "original_amount": null},
				{"date": "2026-11-06", "description": "Card payment", "direction": "outflow",
				 "status": "unknown", "amount": {"minor": 700, "currency": "GBP"},
				 "running_balance": null, "original_amount": null}
			]
		}));
		let statement = statement(&read).unwrap();
		assert_eq!(
			statement.csv,
			"Date,Description,Amount\n2026-11-03,\"Hollow Oak \"\"Grocers\"\"\",GBP -23.80\n2026-11-04,\"Salary =cmd\",GBP 2840.00\n"
		);
		assert_eq!((statement.count, statement.skipped), (2, 2));
		assert_eq!(statement.currency, "GBP");

		let preview =
			crate::services::import_csv::parse(&statement.csv, currency_for_code("GBP").unwrap());
		assert!(preview.errors.is_empty(), "{:?}", preview.errors);
		assert_eq!(
			preview
				.rows
				.iter()
				.map(|row| row.input.amount_minor)
				.collect::<Vec<_>>(),
			[-2380, 284000],
		);

		for currency in openbudget_money::CURRENCIES
			.iter()
			.filter(|currency| currency.code != "GBP")
		{
			let preview = crate::services::import_csv::parse(&statement.csv, currency);
			assert!(
				preview.rows.is_empty(),
				"accepted GBP into {}",
				currency.code
			);
			assert_eq!(preview.errors.len(), 2);
		}
	}

	#[test]
	fn a_statement_with_mixed_posted_currencies_cannot_be_reviewed_as_one_account() {
		let read = intake(serde_json::json!({
			"kind": "bank_statement", "confidence": "high", "actions": [],
			"rows": [
				{"date":"2026-11-03","description":"Train","direction":"outflow",
				 "status":"posted","amount":{"minor":700,"currency":"GBP"}},
				{"date":"2026-11-04","description":"Taxi","direction":"outflow",
				 "status":"posted","amount":{"minor":900,"currency":"JPY"}}
			]
		}));
		assert_eq!(statement(&read), Err(StatementProblem::MixedCurrencies));
	}

	#[test]
	fn one_unclear_posted_row_keeps_the_whole_statement_out_of_import() {
		let read = intake(serde_json::json!({
			"kind": "bank_statement", "confidence": "high", "actions": [],
			"rows": [
				{"date":"2026-11-03","description":"Train","direction":"outflow",
				 "status":"posted","amount":{"minor":700,"currency":"GBP"}},
				{"date":null,"description":"Taxi","direction":"outflow",
				 "status":"posted","amount":{"minor":900,"currency":"GBP"}}
			]
		}));
		assert_eq!(statement(&read), Err(StatementProblem::UnclearPostedRow));
	}
}
