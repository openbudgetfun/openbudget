//! A typed sentence read as an [`Intake`], for a reader with no one watching
//! it as it is typed.
//!
//! Jot reads a sentence with [`sentence::read`] on every keystroke, and the
//! person corrects what it got wrong before anything is added. The reader
//! service gets a sentence once, with nobody there to correct it, so
//! [`read`] uses the same reader and then holds back: it keeps only one
//! confident outflow, and leaves anything that hints at another intent
//! (a refund, an invoice, a transfer, a maybe) to the model.

use crate::Action;
use crate::Change;
use crate::Confidence;
use crate::CurrencyCode;
use crate::Date;
use crate::Direction;
use crate::Intake;
use crate::Kind;
use crate::Money;
use crate::Row;
use crate::RowStatus;
use crate::TransactionSource;
use crate::sentence;
use crate::sentence::Flow;
use crate::sentence::Reading;
use crate::sentence::Unsure;

/// The longest sentence read without the model.
pub const MAX_BYTES: usize = 160;

/// Reads `text` as one spending, or `None` when the model should read it.
/// `currency` is the budget's, and every amount must be in it.
pub fn read(text: &str, currency: CurrencyCode, context: &sentence::Context<'_>) -> Option<Intake> {
	if text.len() > MAX_BYTES || text.contains(['\n', '\r']) {
		return None;
	}
	let mut words = text.split_whitespace().peekable();
	// "paid rent 900" says only that it was spending.
	words.next_if(|word| word.eq_ignore_ascii_case("paid"));
	if words.any(|word| hints_at_more(word) || grouped(word)) {
		return None;
	}
	let Reading::Entry(entry) = sentence::read(text, context) else {
		return None;
	};
	// A date that reads two ways needs a person to choose it.
	if entry.flow != Flow::Out
		|| matches!(entry.unsure, Some(Unsure::Date(_)))
		|| entry.currency != currency.as_str()
	{
		return None;
	}
	let category = entry.category.as_ref().and_then(|id| {
		context
			.categories
			.iter()
			.find(|category| &category.id == id)
			.map(|category| category.name.clone())
	});
	let description = entry
		.payee
		.as_ref()
		.map(|payee| payee.name().to_owned())
		.or_else(|| category.clone())?;
	let account = entry.account.as_ref().and_then(|id| {
		context
			.accounts
			.iter()
			.find(|account| &account.id == id)
			.map(|account| account.name.clone())
	});
	let date = Date::new(entry.date)?;
	let money = Money {
		minor: entry.minor,
		currency,
	};
	let intake = Intake {
		kind: Kind::PaymentConfirmation,
		confidence: Confidence::Medium,
		parties: Vec::new(),
		date: Some(date),
		due_date: None,
		total: Some(money),
		receipt: None,
		balances: Vec::new(),
		rows: vec![Row {
			date: Some(date),
			description,
			amount: Some(money),
			direction: Direction::Outflow,
			status: RowStatus::Posted,
			running_balance: None,
			original_amount: None,
			own_transfer: false,
		}],
		actions: vec![Action {
			summary: "Review this expense".into(),
			change: Change::AddTransactions {
				source: TransactionSource::DocumentTotal,
				account_hint: account,
			},
		}],
		category_hint: category,
		question: None,
		notice: None,
	};
	intake.validate().ok()?;
	Some(intake)
}

/// An amount with a thousands separator, such as `1,234` or `1,234.56`,
/// which the budget's locale may group the other way round.
fn grouped(word: &str) -> bool {
	let amount = word.trim_start_matches(|c: char| !c.is_ascii_digit());
	if amount.is_empty()
		|| !amount
			.bytes()
			.all(|b| b.is_ascii_digit() || b == b',' || b == b'.')
	{
		return false;
	}
	let separators = amount.bytes().filter(|b| matches!(b, b',' | b'.')).count();
	separators > 1
		|| amount
			.split_once([',', '.'])
			.is_some_and(|(_, fraction)| fraction.len() == 3)
}

/// Words that say a sentence may be something other than one plain
/// spending, which only the model, or a person, can tell.
fn hints_at_more(word: &str) -> bool {
	let word = word
		.trim_matches(|c: char| !c.is_alphanumeric())
		.to_ascii_lowercase();
	matches!(
		word.as_str(),
		"and"
			| "bill"
			| "cancel"
			| "credit"
			| "deposit"
			| "due"
			| "earned"
			| "give"
			| "income"
			| "invoice"
			| "loan"
			| "maybe"
			| "owe"
			| "owed"
			| "pay"
			| "paid"
			| "pending"
			| "perhaps"
			| "received"
			| "refund"
			| "refunded"
			| "reimburse"
			| "send"
			| "sold"
			| "split"
			| "tomorrow"
			| "transfer"
			| "will"
	)
}
