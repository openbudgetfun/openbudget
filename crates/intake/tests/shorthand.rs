//! The reader service's sentence path, moved here from the service so the
//! app and the service share one reader.

use chrono::NaiveDate;
use openbudget_intake::CurrencyCode;
use openbudget_intake::Direction;
use openbudget_intake::sentence;
use openbudget_intake::sentence::AccountName;
use openbudget_intake::sentence::Name;
use openbudget_intake::shorthand;

fn code(currency: &str) -> CurrencyCode {
	serde_json::from_value(serde_json::json!(currency)).unwrap()
}

fn read(text: &str, currency: &str) -> Option<openbudget_intake::Intake> {
	read_with(text, currency, &[], &[])
}

fn read_with(
	text: &str,
	currency: &str,
	categories: &[Name],
	accounts: &[AccountName],
) -> Option<openbudget_intake::Intake> {
	let context = sentence::Context {
		today: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
		currency,
		categories,
		accounts,
		payees: &[],
	};
	shorthand::read(text, code(currency), &context)
}

#[test]
fn sentence_amounts_and_dates_are_exact() {
	for (sentence, minor, date) in [
		("coffee 4.50", 450, "2026-01-01"),
		("coffee £4.50", 450, "2026-01-01"),
		("coffee £ 4.50", 450, "2026-01-01"),
		("coffee 4,50 today", 450, "2026-01-01"),
		("paid rent 900 yesterday", 90_000, "2025-12-31"),
		("coffee 4.5", 450, "2026-01-01"),
	] {
		let result = read(sentence, "GBP").unwrap_or_else(|| panic!("{sentence}"));
		assert_eq!(result.total.unwrap().minor, minor, "{sentence}");
		assert_eq!(serde_json::to_value(result.date).unwrap(), date);
		assert_eq!(result.rows[0].direction, Direction::Outflow);
		result.validate().unwrap();
	}
	assert_eq!(
		read("coffee ¥450", "JPY").unwrap().total.unwrap().minor,
		450
	);
}

#[test]
fn sentence_parser_defers_ambiguous_amounts_dates_and_intent() {
	for sentence in [
		"perhaps the plumber will charge 50 or 60",
		"refund 4.50",
		"coffee $4.50",
		"paid rent USD 900",
		"credit 20",
		"maybe 20",
		"coffee 1,234",
		"coffee 1,234.56",
		"coffee 09.00 tomorrow",
		"coffee 4.50 and tea 2",
		"coffee 0",
		"paid invoice 20",
		"paid 2",
		"coffee 90071992547410",
		"coffee -2.50",
		"coffee 4.50\n",
	] {
		assert!(read(sentence, "GBP").is_none(), "{sentence}");
	}
}

#[test]
fn the_shared_reader_names_the_category_and_account_it_was_given() {
	let categories = [Name::new("c1", "Eating out")];
	let accounts = [AccountName {
		id: "a1".into(),
		name: "Everyday".into(),
		currency: "GBP".into(),
	}];
	let result = read_with(
		"coffee 4.50 eating out from everyday",
		"GBP",
		&categories,
		&accounts,
	)
	.unwrap();
	assert_eq!(result.category_hint.as_deref(), Some("Eating out"));
	assert_eq!(
		result.actions[0].change,
		openbudget_intake::Change::AddTransactions {
			source: openbudget_intake::TransactionSource::DocumentTotal,
			account_hint: Some("Everyday".into()),
		}
	);
	// Money in is the model's to read.
	assert!(read("salary 2840 got", "GBP").is_none());
}
