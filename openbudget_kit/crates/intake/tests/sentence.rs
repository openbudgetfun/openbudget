//! The sentence reader: every reading it gives, and every one it refuses.

use chrono::NaiveDate;
use openbudget_intake::sentence::AccountName;
use openbudget_intake::sentence::Cant;
use openbudget_intake::sentence::Context;
use openbudget_intake::sentence::Cover;
use openbudget_intake::sentence::Entry;
use openbudget_intake::sentence::Flow;
use openbudget_intake::sentence::Go;
use openbudget_intake::sentence::Move;
use openbudget_intake::sentence::Name;
use openbudget_intake::sentence::Payee;
use openbudget_intake::sentence::Place;
use openbudget_intake::sentence::Reading;
use openbudget_intake::sentence::Source;
use openbudget_intake::sentence::Unclear;
use openbudget_intake::sentence::Unsure;
use openbudget_intake::sentence::read;

/// Thursday 3 December 2026.
fn today() -> NaiveDate {
	NaiveDate::from_ymd_opt(2026, 12, 3).unwrap()
}

fn day(month: u32, day: u32) -> NaiveDate {
	NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

struct Budget {
	currency: &'static str,
	categories: Vec<Name>,
	accounts: Vec<AccountName>,
	payees: Vec<Name>,
}

impl Budget {
	fn household() -> Self {
		let names = |pairs: &[(&str, &str)]| {
			pairs
				.iter()
				.map(|(id, name)| Name::new(*id, *name))
				.collect::<Vec<_>>()
		};
		let account = |id: &str, name: &str, currency: &str| {
			AccountName {
				id: id.into(),
				name: name.into(),
				currency: currency.into(),
			}
		};
		Self {
			currency: "GBP",
			categories: names(&[
				("groceries", "Groceries"),
				("coffee", "Coffee"),
				("eating", "Eating out"),
				("transport", "Transport"),
				("clothes", "Clothes"),
				("rent", "Rent"),
				("gifts", "Gifts"),
				("home", "Home repairs"),
			]),
			accounts: vec![
				account("everyday", "Everyday", "GBP"),
				account("saver", "Rainy day saver", "GBP"),
				account("travel", "Travel card", "USD"),
			],
			payees: names(&[("tesco", "Tesco"), ("hollow", "Hollow Oak Grocers")]),
		}
	}

	fn in_currency(currency: &'static str) -> Self {
		Self {
			currency,
			accounts: vec![AccountName {
				id: "main".into(),
				name: "Main".into(),
				currency: currency.into(),
			}],
			..Self::household()
		}
	}

	fn read(&self, text: &str) -> Reading {
		read(
			text,
			&Context {
				today: today(),
				currency: self.currency,
				categories: &self.categories,
				accounts: &self.accounts,
				payees: &self.payees,
			},
		)
	}

	fn entry(&self, text: &str) -> Entry {
		match self.read(text) {
			Reading::Entry(entry) => entry,
			other => panic!("{text}: {other:?}"),
		}
	}
}

#[test]
fn amounts_with_and_without_a_symbol_and_either_decimal_mark() {
	let budget = Budget::household();
	for (text, minor) in [
		("coffee 4.50", 450),
		("coffee £4.50", 450),
		("coffee £ 4.50", 450),
		("coffee 4,50", 450),
		("coffee 4.5", 450),
		("coffee 4", 400),
		("£4.50 coffee", 450),
		("coffee 4.50.", 450),
		("coffee 4.50 gbp", 450),
		("coffee GBP 4.50", 450),
		("rent 1,234.56", 123_456),
		("rent 1.234,56", 123_456),
		("rent 1,234,567", 123_456_700),
		("rent 12345", 1_234_500),
	] {
		let entry = budget.entry(text);
		assert_eq!(entry.minor, minor, "{text}");
		assert_eq!(entry.currency, "GBP", "{text}");
	}
}

#[test]
fn amounts_that_could_be_two_things_are_refused() {
	let budget = Budget::household();
	for (text, token) in [
		("coffee 1,234", "1,234"),
		("coffee 1.234", "1.234"),
		("coffee 4.505", "4.505"),
		("coffee 1,23,4", "1,23,4"),
		("coffee 1,234.5.6", "1,234.5.6"),
		("coffee -2.50", "-2.50"),
		("coffee +2.50", "+2.50"),
		("coffee £4x", "£4x"),
		("coffee 0", "0"),
		("coffee £0.00", "£0.00"),
		("coffee 90071992547410", "90071992547410"),
	] {
		assert_eq!(
			budget.read(text),
			Reading::Unclear(Unclear::Amount(token.into())),
			"{text}"
		);
	}
	assert_eq!(
		budget.read("coffee 4.50 and tea 2"),
		Reading::Unclear(Unclear::Several)
	);
}

#[test]
fn a_currency_follows_the_accounts_that_hold_it() {
	let budget = Budget::household();
	// The travel card holds dollars, so a dollar amount is read as one.
	let entry = budget.entry("taxi $20 from travel card");
	assert_eq!((entry.minor, entry.currency.as_str()), (2000, "USD"));
	assert_eq!(entry.account.as_deref(), Some("travel"));
	let entry = budget.entry("taxi 20 usd");
	assert_eq!(entry.currency, "USD");
	// No account holds euros: the currency is named, so the note
	// can say there is no account for it.
	assert_eq!(
		budget.read("coffee €4.50"),
		Reading::Unclear(Unclear::Unheld("EUR".into()))
	);
	assert_eq!(
		budget.read("coffee 4.50 eur"),
		Reading::Unclear(Unclear::Unheld("EUR".into()))
	);
	assert_eq!(
		budget.read("coffee € 4.50"),
		Reading::Unclear(Unclear::Unheld("EUR".into()))
	);
	assert_eq!(
		budget.read("coffee ¥500"),
		Reading::Unclear(Unclear::Unheld("JPY".into()))
	);
	// A bare dollar in a Canadian budget is the budget's dollar.
	let canada = Budget::in_currency("CAD");
	let entry = canada.entry("coffee $4.50");
	assert_eq!((entry.minor, entry.currency.as_str()), (450, "CAD"));
	// Yen has no minor units: 4.50 is not an amount of yen.
	let japan = Budget::in_currency("JPY");
	assert_eq!(japan.entry("coffee ¥450").minor, 450);
	assert_eq!(japan.entry("coffee 450").minor, 450);
	assert_eq!(
		japan.read("coffee 4.50"),
		Reading::Unclear(Unclear::Amount("4.50".into()))
	);
	// An ordinary word that is also a currency code stays a word.
	let entry = budget.entry("all groceries 30");
	assert_eq!(entry.category.as_deref(), Some("groceries"));
}

#[test]
fn coffee_is_read_as_spending_on_the_category_it_names() {
	let budget = Budget::household();
	assert_eq!(
		budget.entry("coffee 4.50"),
		Entry {
			minor: 450,
			currency: "GBP".into(),
			flow: Flow::Out,
			category: Some("coffee".into()),
			payee: None,
			account: None,
			date: today(),
			dated: false,
			unsure: None,
		}
	);
	for text in [
		"Coffee 4.50",
		"COFFEE 4.50",
		"coffees 4.50",
		"4.50 on coffee",
		"spent 4.50 on coffee",
		"bought a coffee for £4.50",
		"coffee, 4.50",
		"\"coffee\" 4.50",
	] {
		let entry = budget.entry(text);
		assert_eq!(entry.category.as_deref(), Some("coffee"), "{text}");
		assert_eq!(entry.flow, Flow::Out, "{text}");
		assert_eq!(entry.payee, None, "{text}");
	}
	let entry = budget.entry("£12 eating out");
	assert_eq!(entry.category.as_deref(), Some("eating"));
	let entry = budget.entry("grocery 23.80");
	assert_eq!(entry.category.as_deref(), Some("groceries"));
}

#[test]
fn a_payee_and_an_account_are_taken_from_the_budgets_own_names() {
	let budget = Budget::household();
	let entry = budget.entry("tesco groceries 23.80 from everyday");
	assert_eq!(entry.category.as_deref(), Some("groceries"));
	assert_eq!(entry.payee, Some(Payee::Known(Name::new("tesco", "Tesco"))));
	assert_eq!(entry.account.as_deref(), Some("everyday"));
	let entry = budget.entry("hollow oak grocers 23.80");
	assert_eq!(
		entry.payee,
		Some(Payee::Known(Name::new("hollow", "Hollow Oak Grocers")))
	);
	assert_eq!(entry.unsure, Some(Unsure::Purpose));
	let entry = budget.entry("4.50 coffee on rainy day saver");
	assert_eq!(entry.account.as_deref(), Some("saver"));
	// Words that name nothing here are kept as the payee, as typed.
	let entry = budget.entry("lunch with Sam 23");
	assert_eq!(entry.payee, Some(Payee::Text("Lunch Sam".into())));
	assert_eq!(entry.unsure, Some(Unsure::Purpose));
	let entry = budget.entry("Corner Café coffee 3.20");
	assert_eq!(entry.payee, Some(Payee::Text("Corner Café".into())));
	assert_eq!(entry.category.as_deref(), Some("coffee"));
}

#[test]
fn money_in_is_read_from_its_words_and_has_no_category() {
	let budget = Budget::household();
	for (text, payee) in [
		("salary 2840 got", Some("Salary")),
		("got 2840", None),
		("received 2840 from work", Some("Work")),
		("earned 120 tutoring", Some("Tutoring")),
		("Sam paid me back 23", Some("Sam")),
		("payday 2840", Some("Payday")),
	] {
		let entry = budget.entry(text);
		assert_eq!(entry.flow, Flow::In, "{text}");
		assert_eq!(entry.category, None, "{text}");
		assert_eq!(entry.unsure, None, "money in needs no category: {text}");
		assert_eq!(entry.payee.as_ref().map(Payee::name), payee, "{text}");
	}
	// "pay" on its own is paying, not being paid.
	assert_eq!(budget.entry("paid rent 900").flow, Flow::Out);
	assert_eq!(budget.entry("pay rent 900").flow, Flow::Out);
	assert_eq!(
		budget.read("refund 4.50"),
		Reading::Unclear(Unclear::Refund)
	);
}

#[test]
fn an_amount_with_nothing_to_say_what_it_was_for_asks() {
	let budget = Budget::household();
	let entry = budget.entry("4.50");
	assert_eq!(entry.unsure, Some(Unsure::Purpose));
	assert_eq!(entry.category, None);
	assert_eq!(entry.payee, None);
	let entry = budget.entry("lunch 12");
	assert_eq!(entry.unsure, Some(Unsure::Purpose));
	// Two categories in one sentence are not guessed between.
	let entry = budget.entry("coffee groceries 30");
	assert_eq!(entry.category, None);
	assert_eq!(entry.unsure, Some(Unsure::Purpose));
	// Without categories there is nothing to ask.
	let bare = Budget {
		categories: Vec::new(),
		..Budget::household()
	};
	assert_eq!(bare.entry("lunch 12").unsure, None);
}

#[test]
fn dates_from_words_weekdays_and_numbers() {
	let budget = Budget::household();
	for (text, date) in [
		("coffee 4.50 today", today()),
		("coffee 4.50 yesterday", day(12, 2)),
		("yesterday coffee 4.50", day(12, 2)),
		// Today is a Thursday.
		("coffee 4.50 thursday", today()),
		("coffee 4.50 last thursday", day(11, 26)),
		("coffee 4.50 on monday", day(11, 30)),
		("coffee 4.50 mon", day(11, 30)),
		("coffee 4.50 friday", day(11, 27)),
		("coffee 4.50 sunday", day(11, 29)),
		("coffee 4.50 15/11", day(11, 15)),
		("coffee 4.50 30/11/2026", day(11, 30)),
		("coffee 4.50 3 dec", today()),
		("coffee 4.50 1st november", day(11, 1)),
		("coffee 4.50 nov 2", day(11, 2)),
		// A day that has not come yet this year was last year's.
		(
			"coffee 4.50 25 dec",
			NaiveDate::from_ymd_opt(2025, 12, 25).unwrap(),
		),
	] {
		let entry = budget.entry(text);
		assert_eq!(entry.date, date, "{text}");
		assert!(entry.dated, "{text}");
		assert_eq!(entry.minor, 450, "{text}");
		assert_eq!(entry.category.as_deref(), Some("coffee"), "{text}");
	}
	assert!(!budget.entry("coffee 4.50").dated);
	// "sun" and "sat" are words, not days.
	let entry = budget.entry("sun cream 6");
	assert_eq!(entry.date, today());
	assert_eq!(entry.payee, Some(Payee::Text("Sun cream".into())));
}

#[test]
fn a_date_that_reads_both_ways_is_asked_and_a_future_one_refused() {
	let budget = Budget::household();
	let entry = budget.entry("coffee 4.50 03/04");
	assert_eq!(entry.unsure, Some(Unsure::Date([day(4, 3), day(3, 4)])));
	// Only one way round is a date at all.
	assert_eq!(budget.entry("coffee 4.50 13/04").unsure, None);
	// The same either way is not a question.
	assert_eq!(budget.entry("coffee 4.50 4/4").unsure, None);
	// One reading is still to come, so the other is meant.
	let entry = budget.entry("coffee 4.50 5/12/2026");
	assert_eq!(entry.date, day(5, 12));
	assert_eq!(entry.unsure, None);
	for text in ["coffee 4.50 tomorrow", "coffee 4.50 25/12/2026"] {
		assert_eq!(
			budget.read(text),
			Reading::Unclear(Unclear::Future),
			"{text}"
		);
	}
}

#[test]
fn places_months_categories_and_accounts_are_places_to_go() {
	let budget = Budget::household();
	for (text, place) in [
		("go to plan", Place::Plan),
		("plan", Place::Plan),
		("open accounts", Place::Accounts),
		("taxes", Place::Taxes),
		("go to my taxes", Place::Taxes),
		("show me reflect", Place::Reflect),
		("recurring", Place::Recurring),
		("books", Place::Books),
		("money guide", Place::Guide),
		("settings", Place::Settings),
	] {
		assert_eq!(budget.read(text), Reading::Go(Go::Place(place)), "{text}");
	}
	// The most recent March, with next March as the other reading.
	assert_eq!(
		budget.read("go to March"),
		Reading::Go(Go::Month {
			month: day(3, 1),
			other: Some(NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()),
		})
	);
	assert_eq!(
		budget.read("december"),
		Reading::Go(Go::Month {
			month: day(12, 1),
			other: None,
		})
	);
	for (text, month) in [
		("march 2027", NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()),
		(
			"go to 2025-07",
			NaiveDate::from_ymd_opt(2025, 7, 1).unwrap(),
		),
		("next month", NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()),
		("last month", day(11, 1)),
		("this month", day(12, 1)),
	] {
		assert_eq!(
			budget.read(text),
			Reading::Go(Go::Month { month, other: None }),
			"{text}"
		);
	}
	assert_eq!(
		budget.read("sept"),
		Reading::Go(Go::Month {
			month: day(9, 1),
			other: Some(NaiveDate::from_ymd_opt(2027, 9, 1).unwrap()),
		})
	);
	assert_eq!(
		budget.read("eating out"),
		Reading::Go(Go::Category(Name::new("eating", "Eating out")))
	);
	assert_eq!(
		budget.read("go to everyday"),
		Reading::Go(Go::Account(Name::new("everyday", "Everyday")))
	);
	assert_eq!(budget.read("go to"), Reading::Unknown);
}

#[test]
fn cover_reads_what_to_cover_and_from_where() {
	let budget = Budget::household();
	assert_eq!(
		budget.read("cover my overspending from groceries"),
		Reading::Cover(Cover {
			category: None,
			source: Some(Source::Category("groceries".into())),
		})
	);
	assert_eq!(
		budget.read("cover overspending"),
		Reading::Cover(Cover {
			category: None,
			source: None,
		})
	);
	assert_eq!(
		budget.read("cover eating out from ready to assign"),
		Reading::Cover(Cover {
			category: Some("eating".into()),
			source: Some(Source::ReadyToAssign),
		})
	);
	assert_eq!(
		budget.read("Cover transport"),
		Reading::Cover(Cover {
			category: Some("transport".into()),
			source: None,
		})
	);
	// A name that is not a category here is not guessed at.
	assert_eq!(budget.read("cover holidays"), Reading::Unknown);
	assert_eq!(budget.read("cover it from savings"), Reading::Unknown);
}

#[test]
fn move_reads_the_amount_the_source_and_the_destination() {
	let budget = Budget::household();
	assert_eq!(
		budget.read("move 20 from clothes to eating out"),
		Reading::Move(Move {
			minor: Some(2000),
			from: Some(Source::Category("clothes".into())),
			to: Some("eating".into()),
		})
	);
	assert_eq!(
		budget.read("move £20 to eating out from clothes"),
		Reading::Move(Move {
			minor: Some(2000),
			from: Some(Source::Category("clothes".into())),
			to: Some("eating".into()),
		})
	);
	assert_eq!(
		budget.read("move 50 from ready to assign to gifts"),
		Reading::Move(Move {
			minor: Some(5000),
			from: Some(Source::ReadyToAssign),
			to: Some("gifts".into()),
		})
	);
	assert_eq!(
		budget.read("move to gifts"),
		Reading::Move(Move {
			minor: None,
			from: None,
			to: Some("gifts".into()),
		})
	);
	assert_eq!(
		budget.read("move 20 from holidays to gifts"),
		Reading::Unknown
	);
	assert_eq!(
		budget.read("move 20 and 30 to gifts"),
		Reading::Unclear(Unclear::Several)
	);
	assert_eq!(
		budget.read("move $20 to gifts"),
		Reading::Unclear(Unclear::Currency("$20".into()))
	);
}

#[test]
fn what_openbudget_does_not_do_is_named() {
	let budget = Budget::household();
	for text in [
		"buy 100 dollars of SOL",
		"sell my bitcoin",
		"swap usdc for sol",
		"stake 2 sol",
		"invest 100",
	] {
		assert_eq!(budget.read(text), Reading::Cant(Cant::Trade), "{text}");
	}
	assert_eq!(budget.read("send 20 to Sam"), Reading::Cant(Cant::Send));
	assert_eq!(
		budget.read("0x52908400098527886E0F7030069857D2E4169EE7"),
		Reading::Cant(Cant::EvmAddress)
	);
}

#[test]
fn the_form_questions_and_anything_else() {
	let budget = Budget::household();
	for text in [
		"add transaction",
		"form",
		"Add a transaction by hand",
		"by hand",
	] {
		assert_eq!(budget.read(text), Reading::ByHand, "{text}");
	}
	for text in [
		"how much did I spend on eating out last month?",
		"what do I need to prepare for my UK return",
		"is groceries funded?",
	] {
		assert_eq!(budget.read(text), Reading::Question, "{text}");
	}
	for text in ["remind me when my taxes are due", "hello", "lunch"] {
		assert_eq!(budget.read(text), Reading::Unknown, "{text}");
	}
	for text in ["", "   "] {
		assert_eq!(budget.read(text), Reading::Empty);
	}
	assert_eq!(budget.read(&"a".repeat(201)), Reading::Unknown);
	assert_eq!(budget.read("coffee\n4.50"), Reading::Unknown);
}

/// The reader is called on every keystroke: each prefix of a sentence has
/// a reading, and none of them panics.
#[test]
fn every_prefix_of_a_sentence_has_a_reading() {
	let budget = Budget::household();
	for sentence in [
		"coffee £4.50 yesterday from everyday",
		"cover my overspending from groceries",
		"move 20 from clothes to eating out",
		"rent 1.234,56 on 03/04/2026",
		"Café ☕ 3,20 €",
	] {
		for (end, _) in sentence.char_indices() {
			let _ = budget.read(&sentence[..end]);
		}
		let _ = budget.read(sentence);
	}
}

#[test]
fn a_spoken_note_reads_like_a_typed_one() {
	use openbudget_intake::spoken::written;

	let budget = Budget::household();
	for (heard, minor) in [
		("Coffee four pounds fifty.", 450),
		("coffee £4.50", 450),
		("groceries sixty three pounds", 6_300),
		("rent two hundred and fifty", 25_000),
		("coffee fifty pence", 50),
	] {
		let entry = budget.entry(&written(heard));
		assert_eq!(entry.minor, minor, "{heard}");
		assert_eq!(entry.currency, "GBP", "{heard}");
	}
	// "four fifty" could be £4.50 or £450: the reader asks rather than
	// guessing.
	assert!(!matches!(
		budget.read(&written("coffee four fifty")),
		Reading::Entry(Entry { minor: 450, .. }) | Reading::Entry(Entry { minor: 45_000, .. })
	));
}
