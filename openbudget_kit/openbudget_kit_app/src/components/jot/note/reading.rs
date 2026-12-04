//! The notes for a read by the model: the first-time disclosure, the
//! reading, what was found, and each reason it could not be read.
//!
//! What the model sends back is data. It reaches the screen only through
//! these fixed shapes: its amounts and dates as the add note's blanks, its
//! names as plain words in them, its rows as a CSV for the import review.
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
use crate::services::reader::Intake;
use crate::services::reader::Material;
use crate::services::reader::MediaType;
use crate::services::reader::Refusal;

/// The longest name from a read that is shown, in characters.
const MAX_NAME: usize = 60;

/// The note for a read of `material` that stands at `state`.
pub(crate) fn note(
	material: &Material,
	state: &ReadState,
	edits: &Edits,
	budget: &Budget<'_>,
) -> Note {
	match state {
		ReadState::Checking | ReadState::Reading => reading(material),
		ReadState::Asking => disclosure(),
		ReadState::Read(intake) => read(material, intake, edits, budget),
		ReadState::Refused(refusal) => refused(*refusal),
	}
}

fn disclosure() -> Note {
	Note::new(Kind::Consent, En.jot_label_disclosure())
		.words(En.jot_disclosure())
		.line(En.jot_disclosure_model())
		.line(En.jot_disclosure_typed())
		.primary(Button::new(En.jot_read_it(), Act::Consent))
		.quiet(Button::new(En.jot_add_it_by_hand(), Act::Form(None)))
		.quiet(Button::new(En.jot_not_now(), Act::StopRead))
}

/// The disclosure before the first spoken note is sent to be written down.
pub(crate) fn speech_disclosure() -> Note {
	Note::new(Kind::Consent, En.speech_label_disclosure())
		.words(En.speech_disclosure())
		.line(En.speech_disclosure_model())
		.line(En.speech_disclosure_uses())
		.primary(Button::new(En.speech_record(), Act::Record))
		.quiet(Button::new(En.speech_not_now(), Act::NotNow))
}

fn reading(material: &Material) -> Note {
	let (words, wait) = match material {
		Material::Text(_) => (En.jot_reading_text(), En.jot_reading_wait()),
		Material::File {
			mime: MediaType::Pdf,
			..
		} => (En.jot_reading_pdf(), En.jot_reading_wait_long()),
		Material::File { .. } => (En.jot_reading_photo(), En.jot_reading_wait()),
	};
	Note::new(Kind::Working, En.jot_label_reading())
		.words(words)
		.line(wait)
		.primary(Button::new(En.jot_carry_on(), Act::Close))
		.quiet(Button::new(En.jot_stop(), Act::StopRead))
}

fn refused(refusal: Refusal) -> Note {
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
			note.words(En.jot_refused_no_plan())
				.line(En.jot_refused_local_still_works())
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

/// What the read means here, by the one action it proposes that the app
/// can take. The match over [`Change`] is the closed set.
fn read(material: &Material, intake: &Intake, edits: &Edits, budget: &Budget<'_>) -> Note {
	let mut also = Vec::new();
	let mut rows = false;
	let mut total = None;
	for action in &intake.actions {
		match &action.change {
			Change::AddTransactions {
				source: TransactionSource::PostedRows,
				..
			} => rows = true,
			Change::AddTransactions {
				source: TransactionSource::DocumentTotal,
				..
			} => total = total.or(Some(Flow::Out)),
			Change::AddTransactions {
				source: TransactionSource::RefundTotal,
				..
			} => total = Some(Flow::In),
			Change::CreateRecurringBill { .. } => also.push(En.jot_read_bill()),
			Change::AddTaxDeadlineReminder { .. } => also.push(En.jot_read_reminder()),
			Change::AddAccountOrWallet { .. } => also.push(En.jot_read_account()),
			Change::Nothing {} => {}
		}
	}
	also.dedup();
	if (rows || intake.kind.has_statement_rows())
		&& let Some(statement) = statement(intake)
	{
		return review(statement);
	}
	if let Some(entry) = spending(intake, total, budget) {
		let mut note = super::entry(&entry, edits, budget);
		if matches!(note.kind, Kind::Add | Kind::Question) {
			note.label = match material {
				Material::Text(_) => En.jot_label_read_text(),
				Material::File {
					mime: MediaType::Pdf | MediaType::Text,
					..
				} => En.jot_label_read_file(),
				Material::File { .. } => En.jot_label_read_photo(),
			}
			.into();
		}
		return note;
	}
	let mut note = Note::new(Kind::Cant, En.jot_label_read_nothing()).words(
		if intake.kind == Found::NotFinancial {
			En.jot_read_not_financial()
		} else {
			En.jot_read_no_amount()
		},
	);
	for line in also.into_iter().take(1) {
		note = note.line(line);
	}
	note.quiet(Button::new(En.jot_add_it_by_hand(), Act::Form(None)))
}

/// Rows from a statement, written as a CSV for the import review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Statement {
	pub(crate) csv: String,
	pub(crate) count: usize,
	/// Pending rows, and rows whose direction or amount was unclear.
	pub(crate) skipped: usize,
	pub(crate) first: Option<chrono::NaiveDate>,
	pub(crate) last: Option<chrono::NaiveDate>,
}

/// The statement's posted rows with an amount and a direction, as a CSV the
/// import review reads like any bank's: a date, words, a signed amount.
pub(crate) fn statement(intake: &Intake) -> Option<Statement> {
	let mut csv = String::from("Date,Description,Amount\n");
	let mut count = 0;
	let mut skipped = 0;
	let mut dates = Vec::new();
	for row in &intake.rows {
		let (Some(date), Some(amount)) = (row.date, row.amount) else {
			skipped += 1;
			continue;
		};
		let sign = match row.direction {
			Direction::Inflow => "",
			Direction::Outflow => "-",
			Direction::Unknown => {
				skipped += 1;
				continue;
			}
		};
		if row.status == RowStatus::Pending {
			skipped += 1;
			continue;
		}
		let Some(currency) = currency_for_code(amount.currency.as_str()) else {
			skipped += 1;
			continue;
		};
		let figure = decimal(amount.minor.unsigned_abs(), currency.decimals);
		csv.push_str(&format!(
			"{},{},{sign}{figure}\n",
			date.naive(),
			quoted(&plain(&row.description, 120)),
		));
		dates.push(date.naive());
		count += 1;
	}
	(count > 0).then(|| {
		Statement {
			csv,
			count,
			skipped,
			first: dates.iter().min().copied(),
			last: dates.iter().max().copied(),
		}
	})
}

fn review(statement: Statement) -> Note {
	let count = statement.count as i64;
	let words = match (statement.first, statement.last) {
		(Some(first), Some(last)) => {
			En.jot_statement_rows(
				count,
				&first.format("%-d %B %Y").to_string(),
				&last.format("%-d %B %Y").to_string(),
			)
		}
		_ => En.jot_statement_rows_undated(count),
	};
	let mut note = Note::new(Kind::Review, En.jot_label_read_file()).words(words);
	if statement.skipped > 0 {
		note = note.line(En.jot_statement_skipped(statement.skipped as i64));
	}
	note.line(En.jot_statement_check())
		.primary(Button::new(
			En.jot_check_rows(count),
			Act::Review(statement.csv),
		))
		.quiet(Button::new(En.jot_not_now(), Act::StopRead))
}

/// One spending or money in from a receipt, a bill or a payment, as the
/// sentence reader would have read it, so its facts are the add note's
/// blanks. `None` when there is no single amount in the budget's terms.
fn spending(intake: &Intake, total: Option<Flow>, budget: &Budget<'_>) -> Option<Entry> {
	let single = match intake.rows.as_slice() {
		[row] => Some(row),
		_ => None,
	};
	let money = intake.total.or_else(|| single.and_then(|row| row.amount))?;
	if money.minor == 0 {
		return None;
	}
	let flow = match (total, single.map(|row| row.direction), intake.kind) {
		(Some(flow), ..) => flow,
		(None, Some(Direction::Inflow), _) | (None, _, Found::Payslip) => Flow::In,
		_ => Flow::Out,
	};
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
		minor: money.minor.abs(),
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
	fn statement_rows_become_a_csv_with_signed_amounts_and_quoted_words() {
		let read = intake(serde_json::json!({
			"kind": "bank_statement", "confidence": "high", "actions": [],
			"rows": [
				{"date": "2026-11-03", "description": "Hollow Oak \"Grocers\"", "direction": "outflow",
				 "status": "posted", "amount": {"minor": 2380, "currency": "GBP"},
				 "running_balance": null, "original_amount": null},
				{"date": "2026-11-04", "description": "Salary\n=cmd", "direction": "inflow",
				 "status": "posted", "amount": {"minor": 284000, "currency": "GBP"},
				 "running_balance": null, "original_amount": null},
				{"date": "2026-11-05", "description": "Card hold", "direction": "outflow",
				 "status": "pending", "amount": {"minor": 500, "currency": "GBP"},
				 "running_balance": null, "original_amount": null}
			]
		}));
		let statement = statement(&read).unwrap();
		assert_eq!(
			statement.csv,
			"Date,Description,Amount\n2026-11-03,\"Hollow Oak \"\"Grocers\"\"\",-23.80\n2026-11-04,\"Salary =cmd\",2840.00\n"
		);
		assert_eq!((statement.count, statement.skipped), (2, 1));
	}
}
