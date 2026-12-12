//! Jot's notes for every intent, read without a screen, then Jot on screen:
//! opening, the note as it is typed, blanks, the form, adding with Undo, and
//! focus.

use chrono::NaiveDate;
use openbudget_intake::sentence::Name;
use openbudget_intake::sentence::Source;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::BudgetMonth;
use serde_json::json;

use super::note::Act;
use super::note::Budget;
use super::note::Edits;
use super::note::Field;
use super::note::Kind;
use super::note::Note;
use super::note::Piece;
use super::note::note;
use crate::components::account_register::HandOver;
use crate::components::plan_money::Transfer;
use crate::routes;
use crate::routes::Route;
use crate::theme::MoneyState;

/// Thursday 3 December 2026.
fn today() -> NaiveDate {
	NaiveDate::from_ymd_opt(2026, 12, 3).unwrap()
}

fn categories() -> Vec<Name> {
	[
		("coffee", "Coffee"),
		("groceries", "Groceries"),
		("eating", "Eating out"),
		("transport", "Transport"),
		("rent", "Rent"),
	]
	.into_iter()
	.map(|(id, name)| Name::new(id, name))
	.collect()
}

fn account(id: &str, name: &str, currency: &str, on_budget: bool) -> Account {
	Account {
		id: Some(id.to_owned()),
		entity_id: "home".into(),
		name: name.to_owned(),
		kind: "checking".into(),
		currency_code: currency.to_owned(),
		balance_source: "transactions".into(),
		balance_minor: 0,
		on_budget,
		closed_at: None,
		ledger_account_id: None,
	}
}

fn accounts() -> Vec<Account> {
	vec![
		account("everyday", "Everyday", "GBP", true),
		account("dollars", "Dollars", "USD", true),
	]
}

/// Coffee has £10.00 left this month, Groceries £20.00.
fn month() -> BudgetMonth {
	let row = |id: &str, name: &str, available: i64| {
		json!({
			"envelope": {"id": id, "entityId": "home", "categoryId": "daily", "name": name,
				"sortOrder": 0, "isHidden": false, "createdAt": "now", "updatedAt": "now"},
			"carryoverMinor": 0, "allocatedMinor": available, "activityMinor": 0,
			"availableMinor": available, "goalUnderfundedMinor": 0
		})
	};
	serde_json::from_value(json!({
		"entityId": "home", "month": 202612, "currencyCode": "GBP",
		"summary": {"month": 202612, "incomeMinor": 0, "uncategorizedMinor": 0,
			"fxDifferenceMinor": 0, "allocatedMinor": 0, "activityMinor": 0,
			"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0,
			"readyToAssignMinor": 0, "availableMinor": 0},
		"categories": [],
		"envelopes": [row("coffee", "Coffee", 1000), row("groceries", "Groceries", 2000)]
	}))
	.unwrap()
}

/// What Jot knows about a household budget, read on a wide screen.
struct Household {
	categories: Vec<Name>,
	accounts: Vec<Account>,
	payees: Vec<Name>,
	month: BudgetMonth,
	ready: bool,
	phone: bool,
	books: bool,
	plan: bool,
}

impl Household {
	fn new() -> Self {
		Self {
			categories: categories(),
			accounts: accounts(),
			payees: vec![Name::new("pret", "Pret")],
			month: month(),
			ready: true,
			phone: false,
			books: false,
			plan: false,
		}
	}

	fn budget(&self) -> Budget<'_> {
		Budget {
			entity_id: "home",
			today: today(),
			currency: "GBP",
			month: Some(&self.month),
			categories: &self.categories,
			accounts: &self.accounts,
			payees: &self.payees,
			default_account: Some("everyday"),
			books: self.books,
			ready: self.ready,
			phone: self.phone,
			plan: self.plan,
		}
	}

	fn note(&self, text: &str) -> Note {
		note(text, &Edits::default(), &self.budget())
	}

	fn edited(&self, text: &str, edits: &Edits) -> Note {
		note(text, edits, &self.budget())
	}
}

fn blanks(note: &Note) -> Vec<(Field, String)> {
	note.sentence
		.iter()
		.filter_map(|piece| {
			match piece {
				Piece::Blank(field, value) => Some((*field, value.clone())),
				Piece::Words(_) => None,
			}
		})
		.collect()
}

fn coffee() -> HandOver {
	HandOver {
		account: "everyday".into(),
		minor: 450,
		currency: "GBP".into(),
		inflow: false,
		payee: String::new(),
		payee_id: None,
		category: Some("coffee".into()),
		date: today(),
	}
}

#[test]
fn nothing_written_offers_a_file_and_the_form() {
	let mut household = Household::new();
	let note = household.note("  ");
	assert_eq!(note.kind, Kind::Suggestions);
	let rows: Vec<_> = note
		.rows
		.iter()
		.map(|row| (row.label.as_str(), &row.act, row.key))
		.collect();
	assert_eq!(
		rows,
		[
			("Add a transaction by hand", &Act::Form(None), Some("N")),
			("Choose a file, or drop one anywhere", &Act::File, None),
		]
	);
	// Enter on an empty note opens the form, never a file picker.
	assert_eq!(note.enter(0), Some(&Act::Form(None)));
	// A phone has no drop and no N key.
	household.phone = true;
	let note = household.note("");
	assert_eq!(note.rows[1].label, "Choose a file");
	assert_eq!(note.rows[0].key, None);
}

#[test]
fn one_coffee_is_one_press() {
	let household = Household::new();
	let note = household.note("coffee 4.50");
	assert_eq!(note.kind, Kind::Add);
	assert_eq!(note.label, "Spending");
	assert_eq!(
		note.spoken(),
		"Spent £4.50 on Coffee from Everyday, today. Coffee keeps £5.50."
	);
	assert_eq!(
		blanks(&note),
		[
			(Field::Amount, "£4.50".into()),
			(Field::Category, "Coffee".into()),
			(Field::Account, "Everyday".into()),
			(Field::Date, "today".into()),
		]
	);
	let consequence = note.consequence.as_ref().unwrap();
	assert_eq!(consequence.figure, "£5.50");
	assert_eq!(consequence.state, MoneyState::Funded);
	// Enter adds it, and nothing else does anything first.
	assert_eq!(note.enter(0), Some(&Act::Add(coffee())));
	assert_eq!(note.entry(), Some(&coffee()));
	let primary = note.primary.as_ref().unwrap();
	assert_eq!((primary.label.as_str(), &primary.reason), ("Add", &None));
	let quiet: Vec<_> = note
		.quiet
		.iter()
		.map(|button| button.label.as_str())
		.collect();
	assert_eq!(quiet, ["Open the form"]);
	assert_eq!(note.quiet[0].act, Act::Form(Some(coffee())));
	assert!(note.rows.is_empty() && note.answers.is_empty());
}

#[test]
fn a_payee_and_a_past_day_are_blanks_too() {
	let household = Household::new();
	let note = household.note("pret coffee 4.50 yesterday");
	assert_eq!(
		note.spoken(),
		"Spent £4.50 at Pret on Coffee from Everyday, yesterday. Coffee keeps £5.50."
	);
	let Some(Act::Add(entry)) = note.enter(0) else {
		panic!("{note:?}");
	};
	assert_eq!(
		(entry.payee.as_str(), entry.payee_id.as_deref()),
		("Pret", Some("pret"))
	);
	assert_eq!(entry.date, NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
	assert_eq!(blanks(&note)[1], (Field::Payee, "Pret".into()));
}

#[test]
fn the_consequence_says_overspent_in_words_not_colour_alone() {
	let household = Household::new();
	let note = household.note("coffee 12");
	let consequence = note.consequence.as_ref().unwrap();
	assert_eq!(consequence.state, MoneyState::Overspent);
	assert!(
		note.spoken().ends_with(&format!(
			"Coffee would be overspent: {}",
			consequence.figure
		)),
		"{}",
		note.spoken()
	);
	let note = household.note("coffee 10");
	assert_eq!(
		note.consequence.as_ref().unwrap().state,
		MoneyState::NothingLeft
	);
	// A category with no row this month says nothing rather than guess.
	assert!(household.note("rent 900").consequence.is_none());
}

#[test]
fn spending_without_a_purpose_asks_one_question() {
	let household = Household::new();
	let note = household.note("4.50");
	assert_eq!(note.kind, Kind::Question);
	assert_eq!(note.label, "One question");
	assert_eq!(note.spoken(), "What was £4.50 for?");
	let answers: Vec<_> = note
		.answers
		.iter()
		.map(|button| (button.label.as_str(), button.act.clone()))
		.collect();
	assert_eq!(
		answers,
		[
			("Coffee", Act::Category("coffee".into())),
			("Groceries", Act::Category("groceries".into())),
			("Eating out", Act::Category("eating".into())),
			("Transport", Act::Category("transport".into())),
			("Money in", Act::MoneyIn),
			("Something else", Act::Choose(Field::Category)),
		]
	);
	// Enter does nothing until it is answered.
	assert_eq!(note.enter(0), None);
	assert!(note.primary.is_none());

	let answered = household.edited(
		"4.50",
		&Edits {
			category: Some("groceries".into()),
			..Edits::default()
		},
	);
	assert_eq!(answered.kind, Kind::Add);
	assert_eq!(
		answered.spoken(),
		"Spent £4.50 on Groceries from Everyday, today. Groceries keeps £15.50."
	);

	let money_in = household.edited(
		"4.50",
		&Edits {
			inflow: Some(true),
			..Edits::default()
		},
	);
	assert_eq!(money_in.label, "Money in");
	assert_eq!(
		money_in.spoken(),
		"Received £4.50 into Everyday, today. It goes to Ready to assign."
	);
	let Some(Act::Add(entry)) = money_in.enter(0) else {
		panic!("{money_in:?}");
	};
	assert!(entry.inflow && entry.category.is_none());
}

#[test]
fn a_budget_without_categories_adds_without_asking() {
	let mut household = Household::new();
	household.categories.clear();
	let note = household.note("4.50");
	assert_eq!(note.kind, Kind::Add);
	assert_eq!(note.spoken(), "Spent £4.50 from Everyday, today.");
	assert!(note.enter(0).is_some());
}

#[test]
fn corrections_replace_what_was_read() {
	let household = Household::new();
	let edits = Edits {
		amount: Some(520),
		payee: Some("Corner Café".into()),
		category: Some("eating".into()),
		account: Some("everyday".into()),
		date: NaiveDate::from_ymd_opt(2026, 11, 20),
		inflow: None,
		..Edits::default()
	};
	let note = household.edited("coffee 4.50", &edits);
	assert_eq!(
		note.spoken(),
		"Spent £5.20 at Corner Café on Eating out from Everyday, 20 November."
	);
	let Some(Act::Add(entry)) = note.enter(0) else {
		panic!("{note:?}");
	};
	assert_eq!(
		(entry.minor, entry.payee.as_str(), entry.payee_id.as_deref()),
		(520, "Corner Café", None)
	);
	// An account in another currency is not offered for a pound entry.
	let other = household.edited(
		"coffee 4.50",
		&Edits {
			account: Some("dollars".into()),
			..Edits::default()
		},
	);
	assert_eq!(blanks(&other)[2], (Field::Account, "Everyday".into()));
}

#[test]
fn a_category_that_is_cleared_must_be_chosen_before_adding() {
	let mut household = Household::new();
	household.categories.truncate(1);
	let note = household.edited(
		"coffee 4.50",
		&Edits {
			category: Some("gone".into()),
			..Edits::default()
		},
	);
	let primary = note.primary.as_ref().unwrap();
	assert_eq!(primary.reason.as_deref(), Some("Choose a category first."));
	assert_eq!(note.enter(0), None);
	assert_eq!(
		blanks(&note)[1],
		(Field::Category, "choose a category".into())
	);
}

#[test]
fn a_date_that_reads_both_ways_is_asked() {
	let household = Household::new();
	let note = household.note("coffee 4.50 03/04");
	assert_eq!(note.kind, Kind::Question);
	assert_eq!(note.spoken(), "Is 03/04 the 3rd April or the 4th March?");
	let april = NaiveDate::from_ymd_opt(2026, 4, 3).unwrap();
	let march = NaiveDate::from_ymd_opt(2026, 3, 4).unwrap();
	let acts: Vec<_> = note
		.answers
		.iter()
		.map(|button| button.act.clone())
		.collect();
	assert_eq!(acts, [Act::Date(april), Act::Date(march)]);
	let answered = household.edited(
		"coffee 4.50 03/04",
		&Edits {
			date: Some(march),
			..Edits::default()
		},
	);
	assert_eq!(answered.kind, Kind::Add);
	assert!(
		answered.spoken().contains(", 4 March."),
		"{}",
		answered.spoken()
	);
}

#[test]
fn an_amount_in_a_currency_with_no_account_says_so() {
	let household = Household::new();
	// No account holds yen.
	let note = household.note("coffee 500 JPY");
	assert_eq!(note.kind, Kind::Cant);
	assert_eq!(
		note.spoken(),
		"You have no account in JPY to add this to. Add it by hand, or add an account first."
	);
	assert_eq!(note.quiet[0].act, Act::Form(None));
	// Dollars go to the dollar account.
	let note = household.note("coffee $4.50");
	assert_eq!(blanks(&note)[2], (Field::Account, "Dollars".into()));
	assert!(note.consequence.is_none(), "the month is in pounds");
}

#[test]
fn spending_waits_for_the_budgets_names() {
	let mut household = Household::new();
	household.ready = false;
	let note = household.note("coffee 4.50");
	assert_eq!(note.kind, Kind::Waiting);
	assert_eq!(note.spoken(), "Looking up your categories and accounts…");
	assert_eq!(note.enter(0), None);
	// Going somewhere needs no names.
	assert_eq!(household.note("plan").kind, Kind::Rows);
}

#[test]
fn places_months_categories_and_accounts_go_without_a_question() {
	let mut household = Household::new();
	let go = |note: &Note| -> Vec<(String, Route)> {
		note.rows
			.iter()
			.map(|row| {
				let Act::Go { to, .. } = &row.act else {
					panic!("{row:?}");
				};
				(row.label.clone(), to.clone())
			})
			.collect()
	};
	assert_eq!(
		go(&household.note("plan")),
		[("Go to Plan".into(), routes::Plan::new("home").into())]
	);
	assert_eq!(
		go(&household.note("taxes")),
		[(
			"Go to Taxes".into(),
			routes::Tax {
				entity_id: "home".into()
			}
			.into()
		)]
	);
	// A budget without books keeps its money in its accounts.
	assert_eq!(
		go(&household.note("books")),
		[(
			"Go to Accounts".into(),
			routes::Accounts::new("home").into()
		)]
	);
	household.books = true;
	assert_eq!(
		go(&household.note("books")),
		[("Go to Books".into(), routes::Books::new("home").into())]
	);
	let month = |m: &str| -> Route {
		routes::Plan {
			m: Some(m.into()),
			..routes::Plan::new("home")
		}
		.into()
	};
	// March is the last one; next March is the other reading, offered both
	// as a second row and, once gone, in the toast.
	let march = household.note("go to march");
	assert_eq!(
		go(&march),
		[
			("Go to March 2026".into(), month("2026-03")),
			("Go to March 2027".into(), month("2027-03")),
		]
	);
	let Act::Go { said, other, .. } = &march.rows[0].act else {
		unreachable!();
	};
	assert_eq!(said, "March 2026");
	assert_eq!(other, &Some((month("2027-03"), "March 2027".into())));
	assert_eq!(
		go(&household.note("coffee")),
		[(
			"Go to Coffee".into(),
			routes::Plan {
				cat: Some("coffee".into()),
				..routes::Plan::new("home")
			}
			.into()
		)]
	);
	assert_eq!(
		go(&household.note("everyday")),
		[(
			"Go to Everyday".into(),
			routes::Accounts::for_account("home", Some("everyday".into())).into()
		)]
	);
	assert!(matches!(
		household.note("plan").enter(0),
		Some(Act::Go { .. })
	));
}

#[test]
fn what_openbudget_does_not_do_is_said_plainly() {
	let household = Household::new();
	let trade = household.note("buy 100 dollars of SOL");
	assert_eq!(trade.kind, Kind::Cant);
	assert_eq!(trade.label, "Not something OpenBudget does");
	assert_eq!(
		trade.spoken(),
		"OpenBudget can't buy or sell crypto. It can watch a wallet you already have, so its \
		 value counts in your net worth."
	);
	assert_eq!(trade.quiet[0].act, Act::WatchWallet);
	assert!(trade.primary.is_none() && trade.enter(0).is_none());

	let send = household.note("send 20 to Sam");
	assert!(send.spoken().starts_with("OpenBudget can't send money."));

	let question = household.note("how much did I spend on eating out last month?");
	assert_eq!(question.label, "A question");
	assert_eq!(
		question.spoken(),
		"OpenBudget can't answer questions in Jot yet. The Money Guide can answer “how much \
		 did I spend on eating out last month?” today."
	);
	assert_eq!(question.quiet[0].act, Act::Guide);

	let unknown = household.note("remind me when my taxes are due");
	assert_eq!(unknown.label, "Not something OpenBudget can read");
	assert!(
		unknown
			.spoken()
			.starts_with("OpenBudget can't read “remind me when my taxes are due” yet.")
	);
	assert_eq!(unknown.quiet[0].act, Act::Form(None));

	let future = household.note("coffee 4.50 tomorrow");
	assert_eq!(
		future.spoken(),
		"OpenBudget adds spending once it has happened. Add it on the day, or set it up in \
		 Recurring."
	);

	let long = household.note(&"a".repeat(201));
	assert_eq!(
		long.spoken(),
		"Jot reads one line at a time, up to 200 characters."
	);
}

#[test]
fn the_form_is_a_row() {
	let household = Household::new();
	let note = household.note("add transaction");
	assert_eq!(note.kind, Kind::Rows);
	assert_eq!(note.enter(0), Some(&Act::Form(None)));
}

#[test]
fn a_wallet_address_is_looked_up_and_a_secret_never_kept() {
	let household = Household::new();
	let solana = "So11111111111111111111111111111111111111112";
	let note = household.note(solana);
	assert_eq!(note.kind, Kind::Wallet);
	assert_eq!(note.label, "Solana address");
	assert_eq!(note.primary.as_ref().unwrap().label, "Look it up");
	assert_eq!(note.enter(0), Some(&Act::Wallet(solana.into())));
	let ethereum = household.note("0x52908400098527886E0F7030069857D2E4169EE7");
	assert_eq!(ethereum.kind, Kind::Cant);
	assert!(
		ethereum
			.spoken()
			.starts_with("OpenBudget can't read Ethereum wallets yet.")
	);
	// A recovery phrase is the door's to explain, and nothing acts on it.
	let words = "abandon ability able about above absent absorb abstract absurd abuse access \
	             accident";
	let secret = household.note(words);
	assert_eq!(secret.kind, Kind::Wallet);
	assert!(secret.primary.is_none() && secret.enter(0).is_none());
	assert!(!secret.spoken().contains("abandon"));
}

// ------------------------------------------------------------- on screen

/// Eating out, Transport and Coffee are overspent by £47.11 in all;
/// Groceries has £281.04 and Rent £10.00; nothing is ready to assign.
fn overspent() -> BudgetMonth {
	let mut month = month();
	let row = |id: &str, name: &str, available: i64| {
		serde_json::from_value(json!({
			"envelope": {"id": id, "entityId": "home", "categoryId": "daily", "name": name,
				"sortOrder": 0, "isHidden": false, "createdAt": "now", "updatedAt": "now"},
			"carryoverMinor": 0, "allocatedMinor": 0, "activityMinor": available.min(0),
			"availableMinor": available, "goalUnderfundedMinor": 0
		}))
		.unwrap()
	};
	month.envelopes = vec![
		row("groceries", "Groceries", 28104),
		row("eating", "Eating out", -2650),
		row("transport", "Transport", -1240),
		row("coffee", "Coffee", -821),
		row("rent", "Rent", 1000),
	];
	month
}

fn moving_household() -> Household {
	Household {
		month: overspent(),
		plan: true,
		..Household::new()
	}
}

fn moves(note: &Note) -> Vec<Transfer> {
	match note.primary.as_ref().map(|button| &button.act) {
		Some(Act::Move { moves, .. }) => moves.clone(),
		other => panic!("not a move: {other:?}"),
	}
}

fn affected(note: &Note) -> Vec<(String, String, String)> {
	note.affected
		.iter()
		.map(|row| (row.name.clone(), row.before.clone(), row.after.clone()))
		.collect()
}

fn transfer(from: Option<&str>, to: &str, minor: i64) -> Transfer {
	Transfer {
		from: from.map(str::to_owned),
		to: Some(to.to_owned()),
		minor,
	}
}

#[test]
fn covering_overspending_from_a_category_lists_every_change_and_marks_the_plan() {
	let note = moving_household().note("cover my overspending from groceries");
	assert_eq!(note.kind, Kind::Move);
	assert_eq!(note.label, "Move money");
	assert_eq!(
		note.spoken(),
		"Cover 3 overspent categories from Groceries: £47.11 in all. \
		 The changes are marked in blue on your plan, behind this note."
	);
	assert_eq!(blanks(&note), [(Field::Source, "Groceries".into())]);
	assert_eq!(
		affected(&note),
		[
			("Eating out".into(), "-£26.50".into(), "£0.00".into()),
			("Transport".into(), "-£12.40".into(), "£0.00".into()),
			("Coffee".into(), "-£8.21".into(), "£0.00".into()),
			("Groceries".into(), "£281.04".into(), "£233.93".into()),
		]
	);
	assert_eq!(
		moves(&note),
		[
			transfer(Some("groceries"), "eating", 2650),
			transfer(Some("groceries"), "transport", 1240),
			transfer(Some("groceries"), "coffee", 821),
		]
	);
	let primary = note.primary.as_ref().unwrap();
	assert_eq!(primary.label, "Move £47.11");
	assert_eq!(primary.reason, None);
	assert_eq!(
		note.marks(),
		Some((
			202612,
			vec![
				("eating".into(), "Covered, goes to £0.00".into()),
				("transport".into(), "Covered, goes to £0.00".into()),
				("coffee".into(), "Covered, goes to £0.00".into()),
				("groceries".into(), "Gives £47.11, keeps £233.93".into()),
			]
		))
	);
	assert_eq!(note.quiet[0].label, "Not now");
	assert_eq!(note.quiet[0].act, Act::Close);
}

#[test]
fn covering_without_a_source_takes_it_from_where_there_is_enough() {
	// Nothing is ready to assign, so the category with most to spare pays.
	let note = moving_household().note("cover my overspending");
	assert_eq!(note.source, Some(Source::Category("groceries".into())));
	let mut household = moving_household();
	household.month.summary.ready_to_assign_minor = 10_000;
	let note = household.note("cover my overspending");
	assert_eq!(note.source, Some(Source::ReadyToAssign));
	assert_eq!(moves(&note)[0], transfer(None, "eating", 2650));
	assert_eq!(
		note.affected.last().unwrap().mark.as_deref(),
		Some("Gives £47.11, keeps £52.89")
	);
}

#[test]
fn an_unticked_category_is_left_overspent_and_unmarked() {
	let household = moving_household();
	let mut edits = Edits::default();
	edits.skipped.insert("coffee".into());
	let note = household.edited("cover my overspending from groceries", &edits);
	assert_eq!(
		note.affected
			.iter()
			.map(|row| row.ticked)
			.collect::<Vec<_>>(),
		[Some(true), Some(true), Some(false), None]
	);
	assert_eq!(note.affected[2].after, "-£8.21");
	assert_eq!(note.primary.as_ref().unwrap().label, "Move £38.90");
	assert_eq!(moves(&note).len(), 2);
	let (_, marks) = note.marks().unwrap();
	assert!(!marks.iter().any(|(id, _)| id == "coffee"));

	edits.skipped.extend(["eating".into(), "transport".into()]);
	let note = household.edited("cover my overspending from groceries", &edits);
	assert_eq!(
		note.primary.as_ref().unwrap().reason.as_deref(),
		Some("Tick a category to cover.")
	);
}

#[test]
fn covering_one_category_names_it() {
	let note = moving_household().note("cover coffee from groceries");
	assert_eq!(
		note.spoken(),
		"Cover Coffee's £8.21 from Groceries. \
		 The changes are marked in blue on your plan, behind this note."
	);
	assert_eq!(note.affected[0].ticked, None);
	assert_eq!(moves(&note), [transfer(Some("groceries"), "coffee", 821)]);
	match &note.primary.as_ref().unwrap().act {
		Act::Move { label, .. } => assert_eq!(label, "Covered £8.21 on Coffee from Groceries"),
		other => panic!("not a move: {other:?}"),
	}
}

#[test]
fn a_short_source_is_named_and_the_move_waits_for_another() {
	let note = moving_household().note("cover my overspending from rent");
	assert_eq!(
		note.lines[0],
		"Rent only has £10.00. Choose another source."
	);
	assert_eq!(
		note.primary.as_ref().unwrap().reason.as_deref(),
		Some("Rent only has £10.00. Choose another source.")
	);
	// Choosing Groceries on the source's blank puts it right.
	let edits = Edits {
		source: Some(Source::Category("groceries".into())),
		..Edits::default()
	};
	let note = moving_household().edited("cover my overspending from rent", &edits);
	assert_eq!(note.primary.as_ref().unwrap().reason, None);
	assert_eq!(blanks(&note), [(Field::Source, "Groceries".into())]);
}

#[test]
fn nothing_to_cover_says_so() {
	let note = Household::new().note("cover my overspending");
	assert_eq!(note.kind, Kind::Cant);
	assert_eq!(note.label, "Move money");
	assert_eq!(
		note.spoken(),
		"Nothing is overspent right now. Each category has what it needs this month."
	);
	assert_eq!(note.marks(), None);
	let note = moving_household().note("cover groceries");
	assert_eq!(note.spoken(), "Groceries isn't overspent: it has £281.04.");
}

#[test]
fn moving_an_amount_marks_both_ends() {
	let note = moving_household().note("move 20 from groceries to eating out");
	assert_eq!(
		note.spoken(),
		"Move £20.00 from Groceries to Eating out. \
		 The changes are marked in blue on your plan, behind this note."
	);
	assert_eq!(
		affected(&note),
		[
			("Groceries".into(), "£281.04".into(), "£261.04".into()),
			("Eating out".into(), "-£26.50".into(), "-£6.50".into()),
		]
	);
	assert_eq!(moves(&note), [transfer(Some("groceries"), "eating", 2000)]);
	assert_eq!(
		note.marks().unwrap().1,
		[
			("groceries".into(), "Gives £20.00, keeps £261.04".into()),
			("eating".into(), "Gets £20.00, goes to -£6.50".into()),
		]
	);
	assert_eq!(note.primary.as_ref().unwrap().label, "Move £20.00");
}

#[test]
fn a_move_missing_its_amount_or_place_asks_for_it() {
	let household = moving_household();
	assert_eq!(
		household.note("move from groceries to eating out").spoken(),
		"Say how much to move, as in “move 20 from Clothes to Eating out”."
	);
	assert_eq!(
		household.note("move 20 from groceries").spoken(),
		"Say which category it goes to, as in “move 20 from Clothes to Eating out”."
	);
	assert_eq!(
		household
			.note("move 20 from groceries to groceries")
			.spoken(),
		"The money would go from Groceries back to itself."
	);
}

#[test]
fn off_the_plan_the_note_says_the_plan_opens_and_a_phone_says_it_shorter() {
	let mut household = moving_household();
	household.plan = false;
	let note = household.note("move 20 from groceries to eating out");
	assert_eq!(note.lines, ["Your plan opens to show the changes."]);
	household.plan = true;
	household.phone = true;
	let note = household.note("move 20 from groceries to eating out");
	assert_eq!(note.lines, ["The changes are marked in blue on your plan."]);
}

#[test]
fn the_source_chooser_offers_ready_to_assign_then_what_can_spare_most() {
	assert_eq!(
		crate::components::jot::note::sources(&overspent())
			.into_iter()
			.map(|(_, name)| name)
			.collect::<Vec<_>>(),
		["Ready to assign", "Groceries", "Rent"]
	);
}

mod screen {
	use std::sync::Arc;
	use std::sync::Mutex;
	use std::time::Duration;

	use chrono::Datelike;
	use leptoskit::native::KeyPress;
	use leptoskit::native::Role;
	use leptoskit::remember::ScreenState;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_serverpod_client::Client;
	use openbudget_serverpod_client::Environment;
	use reactive_graph::owner::Owner;
	use serde_json::Value;
	use serde_json::json;
	use tokio::io::AsyncBufReadExt;
	use tokio::io::AsyncReadExt;
	use tokio::io::AsyncWriteExt;
	use tokio::io::BufReader;
	use tokio::net::TcpListener;

	use crate::navigation::TEST_WIDTH;
	use crate::routes::Accounts;
	use crate::routes::Navigation;
	use crate::routes::Route;
	use crate::services::session;

	type Requests = Arc<Mutex<Vec<(String, Value)>>>;

	const INPUT: &str = "Jot: add something, ask a question or say where to go";

	/// The household's id: a UUID, as the reader service requires.
	const HOME: &str = "01a237d8-0000-7000-8000-00000000a001";

	/// One kept inbox receipt: a UUID, as the reader reference requires.
	const INBOX_ID: &str = "01a237d8-0000-7000-8000-0000000000c1";

	/// A household with one pound account and a Coffee category holding
	/// £10.00, served as the API would.
	async fn server() -> (session::Session, Requests) {
		serve(vec![("coffee", "Coffee", 1000)]).await
	}

	/// The household overspent: Eating out, Transport and Coffee by £47.11
	/// in all, with £281.04 in Groceries and nothing ready to assign.
	async fn overspent_server() -> (session::Session, Requests) {
		serve(vec![
			("groceries", "Groceries", 28104),
			("eating", "Eating out", -2650),
			("transport", "Transport", -1240),
			("coffee", "Coffee", -821),
		])
		.await
	}

	/// This month's key, as the API gives it.
	fn this_month() -> i32 {
		let today = chrono::Utc::now().date_naive();
		today.year() * 100 + today.month() as i32
	}

	/// Serves the household with `envelopes` (id, name, available), moving
	/// money between them as the API does.
	async fn serve(
		envelopes: Vec<(&'static str, &'static str, i64)>,
	) -> (session::Session, Requests) {
		serve_reading(envelopes, Reader::default()).await
	}

	/// The reader service, as the tests script it: what a submission
	/// answers, and what each poll answers once the test lets it through.
	#[derive(Clone)]
	struct Reader {
		submit: Arc<Mutex<(&'static str, Value)>>,
		polls: Arc<Mutex<std::collections::VecDeque<Value>>>,
		gate: Arc<tokio::sync::Semaphore>,
	}

	impl Default for Reader {
		fn default() -> Self {
			Self {
				submit: Arc::new(Mutex::new((
					"202 Accepted",
					json!({"job_id":"01a237d8-0000-7000-8000-0000000000b1",
						"expires_in_seconds":600,"progress":{"status":"preparing"}}),
				))),
				polls: Arc::default(),
				gate: Arc::new(tokio::sync::Semaphore::new(0)),
			}
		}
	}

	impl Reader {
		/// The reader answers the next poll with `progress`.
		fn then(&self, progress: Value) {
			self.polls.lock().unwrap().push_back(progress);
			self.gate.add_permits(1);
		}

		/// A submission is refused at once with `status` and `code`.
		fn refuse(&self, status: &'static str, code: &str) {
			*self.submit.lock().unwrap() = (status, json!({"code":code,"message":"Refused."}));
		}
	}

	#[derive(Clone, Default)]
	struct ReceiptMock {
		staged: Arc<Mutex<Value>>,
		kept: Arc<Mutex<Option<Value>>>,
		/// The compact scan the server kept, served through the private
		/// download capability after keeping.
		kept_bytes: Arc<Mutex<Option<Vec<u8>>>>,
		lose_keep_reply: Arc<std::sync::atomic::AtomicBool>,
		keep_gate: Option<Arc<tokio::sync::Semaphore>>,
		/// Holds an original's capability until the test lets it through.
		download_gate: Option<Arc<tokio::sync::Semaphore>>,
		/// Refuses the original as a missing or expired file once.
		lose_download_reply: Arc<std::sync::atomic::AtomicBool>,
		/// What kept documents are attached to, as the server lists them.
		links: Arc<Mutex<Vec<Value>>>,
		/// The server's reading of a document, or none to fail it.
		reading: Arc<Mutex<Option<Value>>>,
		/// The transactions a search finds.
		found: Arc<Mutex<Vec<Value>>>,
		/// The notices `/notice/list` answers with.
		notices: Arc<Mutex<Vec<Value>>>,
	}

	impl ReceiptMock {
		async fn respond(&self, path: &str, body: &Value) -> (&'static str, Value) {
			match path {
				"/receipt/beginInboxUpload" => {
					let mut file = body.clone();
					file["id"] = json!(INBOX_ID);
					file["keptAt"] = json!("2026-12-04T09:00:00.000Z");
					*self.staged.lock().unwrap() = file;
					let description = json!({"type":"binary","method":"POST",
						"url":"https://upstream.invalid/serverpod_cloud_storage?method=upload&storage=private&key=upload-capability"});
					(
						"200 OK",
						json!({"receiptId":INBOX_ID, "uploadDescription":description.to_string()}),
					)
				}
				"/serverpod_cloud_storage?method=upload&storage=private&key=upload-capability" => {
					("200 OK", Value::Null)
				}
				"/receipt/keepInInbox" => {
					let mut file = self.staged.lock().unwrap().clone();
					for field in ["title", "pageCount"] {
						if !body[field].is_null() {
							file[field] = body[field].clone();
						}
					}
					if let Some(bytes) = self.kept_bytes.lock().unwrap().clone() {
						// The durable scan the real inbox keeps is WebP.
						file["mimeType"] = json!("image/webp");
						file["optimized"] = json!(true);
						file["originalSizeBytes"] = file["sizeBytes"].clone();
						file["sizeBytes"] = json!(bytes.len());
						file["fileName"] = json!(
							file["fileName"]
								.as_str()
								.unwrap_or("Receipt")
								.rsplit_once('.')
								.map_or_else(
									|| {
										format!(
											"{}.jpg",
											file["fileName"].as_str().unwrap_or("Receipt")
										)
									},
									|(stem, _)| format!("{stem}.jpg")
								)
						);
					}
					*self.kept.lock().unwrap() = Some(file.clone());
					if let Some(gate) = &self.keep_gate {
						gate.acquire().await.unwrap().forget();
					}
					if self
						.lose_keep_reply
						.swap(false, std::sync::atomic::Ordering::SeqCst)
					{
						return ("503 Service Unavailable", Value::Null);
					}
					("200 OK", file)
				}
				"/receipt/listInbox" => ("200 OK", json!(self.kept.lock().unwrap().as_slice())),
				"/receipt/getInboxDownload" => {
					if let Some(gate) = &self.download_gate {
						gate.acquire().await.unwrap().forget();
					}
					if self
						.lose_download_reply
						.swap(false, std::sync::atomic::Ordering::SeqCst)
					{
						return ("404 Not Found", Value::Null);
					}
					(
						"200 OK",
						json!(
							"https://upstream.invalid/serverpod_cloud_storage?method=temporaryFile&storage=private&key=private-download"
						),
					)
				}
				_ if path.contains("method=temporaryFile") => {
					(
						"200 OK",
						json!(self.kept_bytes.lock().unwrap().clone().unwrap_or_default()),
					)
				}
				"/receipt/discardInboxUpload" => ("200 OK", Value::Null),
				"/document/listLinks" => ("200 OK", json!(*self.links.lock().unwrap())),
				"/document/suggest" => {
					match self.reading.lock().unwrap().clone() {
						Some(reading) => ("200 OK", reading),
						None => ("503 Service Unavailable", Value::Null),
					}
				}
				"/document/link" => {
					let mut links = self.links.lock().unwrap();
					let transaction = body["transactionId"].as_str().unwrap_or_default();
					let link = json!({
						"id": format!("link-{}", links.len() + 1),
						"documentId": body["documentId"],
						"transactionId": transaction,
						"label": format!("Transaction {transaction}"),
						"date": "2026-11-28T00:00:00.000Z",
						"amountMinor": -2450,
						"currencyCode": "GBP",
						"suggested": body["suggested"],
					});
					links.push(link.clone());
					("200 OK", link)
				}
				"/document/unlink" => {
					self.links
						.lock()
						.unwrap()
						.retain(|link| link["id"] != body["linkId"]);
					("200 OK", Value::Null)
				}
				"/document/rename" => {
					let mut file = self.kept.lock().unwrap().clone().unwrap_or_default();
					file["title"] = body["title"].clone();
					("200 OK", file)
				}
				"/document/delete" => ("200 OK", Value::Null),
				"/transaction/list" => (
					"200 OK",
					json!({"items": *self.found.lock().unwrap(), "nextCursor": null}),
				),
				"/notice/list" => ("200 OK", json!(*self.notices.lock().unwrap())),
				"/notice/create" => {
					let draft = &body["draft"];
					// The same letter read again updates its notice.
					let mut notices = self.notices.lock().unwrap();
					if let Some(same) = notices
						.iter_mut()
						.find(|notice| notice["reference"] == draft["reference"])
					{
						same["stages"] = draft["stages"].clone();
						same["deadlines"] = draft["deadlines"].clone();
						return ("200 OK", same.clone());
					}
					drop(notices);
					// The server fills the stages a letter leaves out; the
					// fake does so for a reduced amount only.
					let reduced = draft["reducedAmountMinor"].as_i64();
					let stages = match (draft["stages"].as_array(), reduced) {
						(Some(stages), Some(reduced)) if stages.is_empty() => {
							let issued = chrono::NaiveDate::parse_from_str(
								&draft["issuedOn"].as_str().unwrap()[..10],
								"%Y-%m-%d",
							)
							.unwrap();
							let day = |days| {
								crate::services::notices::wire_date(
									issued + chrono::Duration::days(days),
								)
							};
							let full = draft["fullAmountMinor"].as_i64().unwrap();
							json!([
								{"amountMinor":reduced,"until":day(13)},
								{"amountMinor":full,"until":day(27)},
								{"amountMinor":full * 3 / 2}
							])
						}
						_ => draft["stages"].clone(),
					};
					let notice = json!({
						"id":"notice-1","entityId":body["entityId"],"kind":draft["kind"],
						"status":"open","issuer":draft["issuer"],"reference":draft["reference"],
						"currencyCode":draft["currencyCode"],
						"fullAmountMinor":draft["fullAmountMinor"],"issuedOn":draft["issuedOn"],
						"stages":stages,"deadlines":draft["deadlines"],
						"steps":draft["steps"],"remindByEmail":draft["remindByEmail"]
					});
					self.notices.lock().unwrap().push(notice.clone());
					("200 OK", notice)
				}
				"/notice/update" | "/notice/delete" => {
					let mut notices = self.notices.lock().unwrap();
					let Some(index) = notices
						.iter()
						.position(|notice| notice["id"] == body["noticeId"])
					else {
						return ("404 Not Found", Value::Null);
					};
					if path == "/notice/delete" {
						return ("200 OK", notices.remove(index));
					}
					let notice = &mut notices[index];
					if !body["status"].is_null() {
						notice["status"] = body["status"].clone();
					}
					if !body["paidMinor"].is_null() {
						notice["paidMinor"] = body["paidMinor"].clone();
					}
					if !body["remindByEmail"].is_null() {
						notice["remindByEmail"] = body["remindByEmail"].clone();
					}
					let notice = notice.clone();
					if matches!(notice["status"].as_str(), Some("paid" | "cancelled" | "closed")) {
						notices.remove(index);
					}
					("200 OK", notice)
				}
				"/notice/review" => {
					(
						"200 OK",
						json!({"from":"2025-12-07T00:00:00.000Z","to":"2026-12-06T00:00:00.000Z",
							"months":body["months"],"currencies":[{"currencyCode":"GBP",
							"spentMinor":24500,"couldHaveSavedUpToMinor":7000,"hasSavedMinor":4000,
							"monthlyUpToMinor":583,"lines":[]}],
							"assumptions":["Savings are ceilings."],
							"disclaimerKey":"guidance.general"}),
					)
				}
				_ => ("404 Not Found", Value::Null),
			}
		}
	}

	async fn serve_reading(
		envelopes: Vec<(&'static str, &'static str, i64)>,
		reader_service: Reader,
	) -> (session::Session, Requests) {
		serve_reading_with_accounts(envelopes, reader_service, Vec::new()).await
	}

	async fn serve_reading_with_accounts(
		envelopes: Vec<(&'static str, &'static str, i64)>,
		reader_service: Reader,
		extra_accounts: Vec<Value>,
	) -> (session::Session, Requests) {
		serve_with_receipts(
			envelopes,
			reader_service,
			extra_accounts,
			ReceiptMock::default(),
		)
		.await
	}

	async fn serve_with_receipts(
		envelopes: Vec<(&'static str, &'static str, i64)>,
		reader_service: Reader,
		extra_accounts: Vec<Value>,
		receipts: ReceiptMock,
	) -> (session::Session, Requests) {
		let state = Arc::new(Mutex::new((0_i64, envelopes)));
		let mut accounts = vec![json!({
			"id":"everyday","name":"Everyday","currencyCode":"GBP","entityId":HOME,
			"kind":"checking","balanceSource":"transactions","balanceMinor":12_000,
			"onBudget":true
		})];
		accounts.extend(extra_accounts);
		let accounts = json!(accounts);
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}", listener.local_addr().unwrap());
		crate::services::reader::TEST_ORIGIN.with(|origin| {
			*origin.borrow_mut() = Some(format!("{url}/"));
		});
		let requests: Requests = Arc::default();
		let capture = requests.clone();
		tokio::spawn(async move {
			loop {
				let (mut socket, _) = listener.accept().await.unwrap();
				let state = state.clone();
				let capture = capture.clone();
				let reader_service = reader_service.clone();
				let accounts = accounts.clone();
				let receipts = receipts.clone();
				tokio::spawn(async move {
					let mut reader = BufReader::new(&mut socket);
					let mut request = String::new();
					reader.read_line(&mut request).await.unwrap();
					let path = request
						.split_whitespace()
						.nth(1)
						.unwrap_or_default()
						.to_owned();
					let mut length = 0;
					loop {
						let mut header = String::new();
						if reader.read_line(&mut header).await.unwrap() == 0 || header == "\r\n" {
							break;
						}
						if let Some((name, value)) = header.split_once(':')
							&& name.eq_ignore_ascii_case("content-length")
						{
							length = value.trim().parse().unwrap();
						}
						if path.starts_with("/serverpod_cloud_storage?") {
							assert!(!header.to_ascii_lowercase().starts_with("authorization:"));
						}
					}
					let mut body = vec![0; length];
					reader.read_exact(&mut body).await.unwrap();
					let body: Value = if path.starts_with("/serverpod_cloud_storage?") {
						json!(body)
					} else {
						serde_json::from_slice(&body).unwrap_or(Value::Null)
					};
					capture.lock().unwrap().push((path.clone(), body.clone()));
					let reading = path.starts_with("/api/reader/v1/budgets/");
					let (status, response) = match path.as_str() {
						_ if reading && path.ends_with("/jobs") => {
							reader_service.submit.lock().unwrap().clone()
						}
						_ if reading => {
							reader_service.gate.acquire().await.unwrap().forget();
							let progress = reader_service
								.polls
								.lock()
								.unwrap()
								.pop_front()
								.unwrap_or(json!({"status":"reading"}));
							("200 OK", progress)
						}
						"/account/list" => ("200 OK", accounts),
						"/account/getBalances" => {
							(
								"200 OK",
								json!({"accountId":"everyday","currencyCode":"GBP",
							"balanceMinor":12_000,"clearedMinor":12_000,"unclearedMinor":0}),
							)
						}
						"/budget/getMonth" => ("200 OK", month_json(&state, &body["month"])),
						"/budget/moveMoney" => {
							{
								let mut state = state.lock().unwrap();
								let minor = body["amountMinor"].as_i64().unwrap();
								for (end, delta) in
									[("fromEnvelopeId", -minor), ("toEnvelopeId", minor)]
								{
									match body[end].as_str() {
										Some(id) => {
											if let Some(row) =
												state.1.iter_mut().find(|row| row.0 == id)
											{
												row.2 += delta;
											}
										}
										None => state.0 += delta,
									}
								}
							}
							("200 OK", month_json(&state, &body["month"]))
						}
						"/entity/listSummaries" => {
							(
								"200 OK",
								json!([{"entity": serde_json::to_value(household_json()).unwrap(),
								"month": this_month()}]),
							)
						}
						"/entity/get" => ("200 OK", household_json()),
						"/envelope/list" => {
							(
								"200 OK",
								json!([{"id":"coffee","entityId":HOME,"name":"Coffee"}]),
							)
						}
						"/payee/list" => ("200 OK", json!([])),
						"/transaction/list" if body["query"]["search"].is_string() => {
							receipts.respond(&path, &body).await
						}
						"/transaction/list" => ("200 OK", json!({"items":[],"nextCursor":null})),
						"/transaction/findDuplicates" => ("200 OK", json!([])),
						"/transaction/create" => {
							let input = &body["input"];
							(
								"200 OK",
								json!({
									"transaction":{"id":"jotted","accountId":input["accountId"],
										"date":input["date"],"description":input["description"],
										"amountMinor":input["amountMinor"],"status":"uncleared"},
									"accountCurrencyCode":"GBP","accountName":"Everyday",
									"lines":input["lines"],
								}),
							)
						}
						"/transaction/delete" => ("200 OK", Value::Null),
						_ => receipts.respond(&path, &body).await,
					};
					let response = if path.contains("method=temporaryFile") {
						serde_json::from_value::<Vec<u8>>(response).unwrap()
					} else {
						response.to_string().into_bytes()
					};
					let header = format!(
						"HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
						response.len()
					);
					socket.write_all(header.as_bytes()).await.unwrap();
					socket.write_all(&response).await.unwrap();
				});
			}
		});
		let session = session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
		session.sign_in(
			serde_json::from_value(
				json!({"authStrategy":"jwt","token":"fixture","authUserId":"user","scopeNames":[]}),
			)
			.unwrap(),
		);
		(session, requests)
	}

	fn mount(route: Route, session: session::Session, width: f32) -> (Navigation, WidgetTester) {
		let navigation = Navigation::new(route);
		let nav = navigation.clone();
		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		let tester = WidgetTester::new(
			move || {
				owner.with(|| {
					TEST_WIDTH.set(width);
					screen.provide();
					session::install(Ok(session.clone()));
					screen.build(|| crate::navigation::render(&nav))
				})
			},
			width,
			900.0,
		)
		.unwrap();
		(navigation, tester)
	}

	fn register() -> Route {
		Accounts::for_account(HOME, Some("everyday".into())).into()
	}

	fn button(name: &str) -> Finder {
		Finder::aria_role(Role::Button, name)
	}

	fn pick_receipt(name: &str, mime: &str, bytes: &[u8]) {
		crate::components::intake::TEST_PICKED.set(Some(Ok(Some(
			crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
				name: name.into(),
				mime: Some(mime.into()),
				size: bytes.len() as u64,
				bytes: Some(Arc::new(bytes.to_vec())),
				staged: None,
				receipt_qr_codes: Default::default(),
			}),
		))));
	}

	async fn appeared(tester: &mut WidgetTester, finder: &Finder) {
		tokio::time::timeout(Duration::from_secs(3), async {
			while tester.query(finder).unwrap().is_none() {
				tokio::time::sleep(Duration::from_millis(8)).await;
				tester.pump();
			}
		})
		.await
		.unwrap_or_else(|_| panic!("{finder:?} missing\n{}", tester.describe()));
	}

	async fn gone(tester: &mut WidgetTester, finder: &Finder) {
		tokio::time::timeout(Duration::from_secs(3), async {
			while tester.query(finder).unwrap().is_some() {
				tokio::time::sleep(Duration::from_millis(8)).await;
				tester.pump();
			}
		})
		.await
		.unwrap_or_else(|_| panic!("{finder:?} still there\n{}", tester.describe()));
	}

	fn requests_for(requests: &Requests, path: &str) -> Vec<Value> {
		requests
			.lock()
			.unwrap()
			.iter()
			.filter(|(seen, _)| seen == path)
			.map(|(_, body)| body.clone())
			.collect()
	}

	fn focus_serial(tester: &WidgetTester, finder: &Finder) -> Option<u64> {
		tester.get(finder).unwrap().props.focus_request
	}

	/// The node with test id `id`.
	fn node(tester: &WidgetTester, id: &str) -> leptoskit::yoga::NodeId {
		let surface = tester.surface();
		let mut pending: Vec<_> = surface.root().into_iter().collect();
		while let Some(node) = pending.pop() {
			if surface.props(node).test_id() == Some(id) {
				return node;
			}
			pending.extend(surface.children(node).iter().copied());
		}
		panic!("no {id}\n{}", tester.describe());
	}

	/// The words inside the node with test id `id`, in reading order, with
	/// the punctuation drawn beside a word put back against it.
	fn text_of(tester: &WidgetTester, id: &str) -> String {
		let surface = tester.surface();
		let mut pending = vec![node(tester, id)];
		let mut words = Vec::new();
		while let Some(node) = pending.pop() {
			if let Some(text) = &surface.props(node).text {
				words.push(text.clone());
			}
			pending.extend(surface.children(node).iter().rev().copied());
		}
		words
			.join(" ")
			.replace(" ,", ",")
			.replace(" .", ".")
			.replace(" ?", "?")
			.replace(" :", ":")
	}

	/// Opens Jot from the sidebar line and writes `text`.
	async fn write(tester: &mut WidgetTester, text: &str) {
		let line = button("Jot anything");
		appeared(tester, &line).await;
		tester.tap(&line).unwrap();
		appeared(tester, &Finder::test_id("jot-pad")).await;
		tester.enter_text(&Finder::label(INPUT), text).unwrap();
	}

	#[tokio::test(flavor = "current_thread")]
	async fn coffee_is_added_with_one_enter_and_undone_from_the_toast() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, requests) = server().await;
				let (navigation, mut tester) = mount(register(), session, 1440.0);
				write(&mut tester, "coffee 4.50").await;
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
				assert_eq!(
					text_of(&tester, "jot-sentence"),
					"Spent £4.50 on Coffee from Everyday, today."
				);
				// The whole note is announced once typing pauses.
				assert_eq!(
					text_of(&tester, "jot-live"),
					"Spent £4.50 on Coffee from Everyday, today. Coffee keeps £5.50."
				);
				// The blanks are buttons named for what they hold.
				tester.get(&button("Category: Coffee. Change")).unwrap();
				tester.get(&button("Amount: £4.50. Change")).unwrap();
				assert_eq!(
					crate::components::calm_forms::press_enter_in(&mut tester, INPUT),
					leptoskit::native::EventOutcome::Handled
				);
				appeared(&mut tester, &Finder::test_id("jot-toast")).await;
				assert!(tester.query(&Finder::test_id("jot-pad")).unwrap().is_none());
				let created = requests_for(&requests, "/transaction/create");
				assert_eq!(created.len(), 1);
				let input = &created[0]["input"];
				assert_eq!(input["accountId"], json!("everyday"));
				assert_eq!(input["amountMinor"], json!(-450));
				assert_eq!(input["lines"][0]["envelopeId"], json!("coffee"));
				assert_eq!(text_of(&tester, "jot-toast-live"), "Added £4.50 to Coffee.");
				// The register on screen is where it landed, so there is
				// nothing to show.
				assert!(
					tester
						.query(&Finder::test_id("jot-show"))
						.unwrap()
						.is_none()
				);
				assert_eq!(navigation.current(), register());
				tester.tap(&Finder::test_id("jot-undo")).unwrap();
				tokio::time::timeout(Duration::from_secs(3), async {
					while text_of(&tester, "jot-toast-live") != "Adding £4.50 undone." {
						tokio::time::sleep(Duration::from_millis(8)).await;
						tester.pump();
					}
				})
				.await
				.expect("the undo is said");
				assert_eq!(
					requests_for(&requests, "/transaction/delete"),
					[json!({"transactionId":"jotted"})]
				);
				assert!(
					tester
						.query(&Finder::test_id("jot-undo"))
						.unwrap()
						.is_none()
				);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_blank_opens_its_chooser_and_escape_backs_out_one_step_at_a_time() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				let line = button("Jot anything");
				appeared(&mut tester, &line).await;
				let before = focus_serial(&tester, &line);
				write(&mut tester, "coffee 4.50").await;
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
				let blank = button("Category: Coffee. Change");
				assert_eq!(
					tester.get(&blank).unwrap().props.aria().expanded,
					Some(false)
				);
				tester.tap(&blank).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-chooser")).await;
				assert_eq!(
					tester.get(&blank).unwrap().props.aria().expanded,
					Some(true)
				);
				let coffee = Finder::test_id("jot-choice-0");
				assert_eq!(
					tester.get(&coffee).unwrap().props.aria().pressed,
					Some(true.into())
				);
				// Escape closes the chooser first and gives focus back to its
				// blank.
				tester
					.press_key(&Finder::label(INPUT), KeyPress::new("Escape"))
					.unwrap();
				assert!(
					tester
						.query(&Finder::test_id("jot-chooser"))
						.unwrap()
						.is_none()
				);
				tester.get(&Finder::test_id("jot-pad")).unwrap();
				assert!(focus_serial(&tester, &blank).is_some());
				// Then Jot, and focus goes back to the line that opened it.
				tester
					.press_key(&Finder::label(INPUT), KeyPress::new("Escape"))
					.unwrap();
				gone(&mut tester, &Finder::test_id("jot-pad")).await;
				let after = focus_serial(&tester, &line);
				assert!(after.is_some() && after != before, "{before:?} {after:?}");
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn an_example_writes_itself_into_the_line() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				let line = button("Jot anything");
				appeared(&mut tester, &line).await;
				tester.tap(&line).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-try")).await;
				tester.tap(&button("Try coffee 4.50")).unwrap();
				// The example reads like typing it: the note follows, and the
				// examples step aside.
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
				assert_eq!(
					tester.get(&Finder::label(INPUT)).unwrap().props.value.as_deref(),
					Some("coffee 4.50")
				);
				assert!(tester.query(&Finder::test_id("jot-try")).unwrap().is_none());
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn choosing_money_in_rewrites_the_note() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				write(&mut tester, "4.50").await;
				appeared(&mut tester, &Finder::test_id("jot-question")).await;
				assert_eq!(text_of(&tester, "jot-sentence"), "What was £4.50 for?");
				tester.tap(&button("Money in")).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
				assert_eq!(
					text_of(&tester, "jot-sentence"),
					"Received £4.50 into Everyday, today."
				);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn open_the_form_hands_the_note_to_the_register_form() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, requests) = server().await;
				let (navigation, mut tester) =
					mount(crate::routes::Plan::new(HOME).into(), session, 1440.0);
				write(&mut tester, "coffee 4.50").await;
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
				tester.tap(&button("Open the form")).unwrap();
				let Route::Accounts(route) = navigation.current() else {
					panic!("{:?}", navigation.current());
				};
				assert_eq!(route.sheet.as_deref(), Some("add"));
				assert_eq!(route.initial_account_id.as_deref(), Some("everyday"));
				appeared(&mut tester, &button("Category: Coffee")).await;
				// The amount and the account came with it.
				tester.get(&button("Save £4.50")).unwrap();
				assert!(tester.query(&Finder::test_id("jot-pad")).unwrap().is_none());
				assert!(requests_for(&requests, "/transaction/create").is_empty());
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn going_somewhere_goes_and_names_the_other_reading() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				let (navigation, mut tester) = mount(register(), session, 1440.0);
				write(&mut tester, "taxes").await;
				appeared(&mut tester, &Finder::test_id("jot-rows")).await;
				crate::components::calm_forms::press_enter_in(&mut tester, INPUT);
				assert_eq!(
					navigation.current(),
					crate::routes::Tax {
						entity_id: HOME.into()
					}
					.into()
				);
				// A place with one reading needs no toast.
				assert!(
					tester
						.query(&Finder::test_id("jot-toast"))
						.unwrap()
						.is_none()
				);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn the_keyboard_opens_jot_and_its_controls_draw_their_own_focus() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				appeared(&mut tester, &button("Jot anything")).await;
				let primary = {
					let meta = KeyPress::new("k").meta();
					if meta.is_primary() {
						meta
					} else {
						KeyPress::new("k").ctrl()
					}
				};
				assert!(leptoskit::native::shortcut::dispatch(&primary, false));
				tester.pump();
				tester.get(&Finder::test_id("jot-pad")).unwrap();
				assert!(leptoskit::native::shortcut::dispatch(&primary, true));
				tester.pump();
				assert!(tester.query(&Finder::test_id("jot-pad")).unwrap().is_none());
				// "/" opens it, except while typing somewhere else.
				assert!(!leptoskit::native::shortcut::dispatch(
					&KeyPress::new("/"),
					true
				));
				assert!(leptoskit::native::shortcut::dispatch(
					&KeyPress::new("/"),
					false
				));
				tester.pump();
				tester.get(&Finder::test_id("jot-pad")).unwrap();
				// Focus is drawn in ink by the control that has it, not by a
				// ring the host draws.
				assert!(
					tester
						.query(&Finder::test_id("jot-focus"))
						.unwrap()
						.is_none()
				);
				let close = node(&tester, "jot-close");
				let _ = tester
					.surface()
					.dispatch_event(close, &leptoskit::native::NativeEvent::Focus);
				tester.pump();
				tester.get(&Finder::test_id("jot-focus")).unwrap();
			})
			.await;
	}

	fn household() -> openbudget_serverpod_client::Entity {
		serde_json::from_value(household_json()).unwrap()
	}

	fn household_json() -> Value {
		json!({
			"id":HOME,"ownerId":"user","name":"Household","kind":"individual",
			"countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London",
			"accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,
			"includeInNetWorth":true,"sortOrder":0,"createdAt":"now","updatedAt":"now"
		})
	}

	type State = Arc<Mutex<(i64, Vec<(&'static str, &'static str, i64)>)>>;

	/// The month as the API gives it, from what the server holds now.
	fn month_json(state: &State, month: &Value) -> Value {
		let state = state.lock().unwrap();
		let envelopes: Vec<Value> = state
			.1
			.iter()
			.enumerate()
			.map(|(order, (id, name, available))| {
				json!({"envelope":{"id":id,"entityId":HOME,"categoryId":"daily","name":name,
					"sortOrder":order,"isHidden":false,"createdAt":"now","updatedAt":"now"},
					"carryoverMinor":0,"allocatedMinor":available.max(&0),
					"activityMinor":available.min(&0),"availableMinor":available,
					"goalUnderfundedMinor":0})
			})
			.collect();
		json!({
			"entityId":HOME,"month":month,"currencyCode":"GBP",
			"summary":{"month":month,"incomeMinor":0,"uncategorizedMinor":0,
				"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,
				"overspentLastMonthMinor":0,"assignedInFutureMinor":0,
				"readyToAssignMinor":state.0,"availableMinor":0},
			"categories":[{"id":"daily","entityId":HOME,"name":"Everyday","sortOrder":0,
				"isHidden":false,"createdAt":"now","updatedAt":"now"}],
			"envelopes":envelopes
		})
	}

	/// The controls under an element, in the order they are reached.
	fn controls_in(tester: &WidgetTester, id: &str) -> Vec<String> {
		let surface = tester.surface();
		let mut pending = vec![node(tester, id)];
		let mut found = Vec::new();
		while let Some(node) = pending.pop() {
			let props = surface.props(node);
			if surface.kind(node) == leptoskit::native::NativeKind::Pressable
				&& props.aria().hidden != Some(true)
				&& let Some(label) = &props.accessibility_label
			{
				found.push(label.clone());
			}
			pending.extend(surface.children(node).iter().rev().copied());
		}
		found
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_phone_opens_jot_on_the_line_with_the_camera_and_a_file_under_it() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				session.remember_entities([household()]);
				let (_, mut tester) = mount(register(), session, 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				assert_eq!(tester.get(&tab).unwrap().props.aria().expanded, Some(false));
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				assert_eq!(tester.get(&tab).unwrap().props.aria().expanded, Some(true));
				// The line comes first and takes focus: the keyboard is the
				// fastest way to "coffee 4.50".
				tester.get(&Finder::test_id("jot-pad")).unwrap();
				assert!(focus_serial(&tester, &Finder::label(INPUT)).is_some());
				let line = tester.get(&Finder::label(INPUT)).unwrap().frame;
				let photo = tester.get(&button("Scan and save receipt")).unwrap().frame;
				assert!(line.y < photo.y, "{line:?} {photo:?}");
				// Then the camera, a file and the form, and nothing that
				// pretends to be a camera. Nothing to speak into: no device
				// takes speech yet.
				let controls = controls_in(&tester, "jot-capture");
				assert_eq!(
					controls,
					[
						"Scan and save receipt",
						"Choose a file",
						"Add a transaction by hand"
					],
				);
				assert!(
					tester
						.query(&Finder::test_id("jot-viewfinder"))
						.unwrap()
						.is_none()
				);
				assert!(
					tester
						.query(&Finder::text("Point at a receipt, a bill or a statement"))
						.unwrap()
						.is_none()
				);
				// Writing replaces the offers with the note, and clearing the
				// line brings them back.
				tester
					.enter_text(&Finder::label(INPUT), "coffee 4.50")
					.unwrap();
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
				gone(&mut tester, &Finder::test_id("jot-capture")).await;
				tester.enter_text(&Finder::label(INPUT), "").unwrap();
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				tester.tap(&button("Close Jot")).unwrap();
				gone(&mut tester, &Finder::test_id("jot-pad")).await;
				assert!(focus_serial(&tester, &tab).is_some());
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn closing_the_capture_sheet_gives_focus_back_to_the_tab() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				session.remember_entities([household()]);
				let (_, mut tester) = mount(register(), session, 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				let before = focus_serial(&tester, &tab);
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				tester
					.press_key(&button("Scan and save receipt"), KeyPress::new("Escape"))
					.unwrap();
				gone(&mut tester, &Finder::test_id("jot-capture")).await;
				let after = focus_serial(&tester, &tab);
				assert!(after.is_some() && after != before, "{before:?} {after:?}");
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_picked_pdf_is_kept_only_after_save_and_can_be_reopened_from_more() {
		tokio::task::LocalSet::new()
			.run_until(async {
				crate::services::reader::TEST_CONSENT.with(|consent| consent.set(false));
				let (session, requests) = server().await;
				session.remember_entities([household()]);
				let (navigation, mut tester) = mount(register(), session.clone(), 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				let pdf = b"%PDF-1.7 synthetic receipt";
				pick_receipt("receipt.pdf", "application/pdf", pdf);
				tester.tap(&button("Choose a file")).unwrap();
				appeared(&mut tester, &button("Save receipt")).await;
				assert!(requests_for(&requests, "/receipt/beginInboxUpload").is_empty());
				tester.tap(&button("Save receipt")).unwrap();
				appeared(&mut tester, &Finder::text("Saved to Documents · receipt.pdf")).await;
				assert_eq!(requests_for(&requests, "/receipt/beginInboxUpload"), [
					json!({"entityId":HOME,"fileName":"receipt.pdf","mimeType":"application/pdf","sizeBytes":pdf.len()})
				]);
				assert_eq!(requests_for(&requests, "/serverpod_cloud_storage?method=upload&storage=private&key=upload-capability"), [json!(pdf)]);
				assert!(requests_for(&requests, "/transaction/create").is_empty());
				tester.tap(&button("Close Jot")).unwrap();
				navigation.navigate(crate::routes::More { entity_id: HOME.into() });
				let receipts = Finder::aria_role(Role::Link, "Documents");
				appeared(&mut tester, &receipts).await;
				tester.tap(&receipts).unwrap();
				assert!(matches!(navigation.current(), Route::InboxReceipts(_)));
				let original = button("Open scan for receipt.pdf");
				appeared(&mut tester, &original).await;
				assert_eq!(requests_for(&requests, "/receipt/listInbox"), [json!({"entityId":HOME})]);
				crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
				tester.tap(&original).unwrap();
				appeared(&mut tester, &Finder::text("Opening scan…")).await;
				gone(&mut tester, &Finder::text("Opening scan…")).await;
				let urls = crate::receipt_entry::TEST_OPENED.take().unwrap();
				assert_eq!(urls.len(), 1);
				assert!(urls[0].starts_with("http://127.0.0.1:"));
				assert!(urls[0].ends_with("/serverpod_cloud_storage?method=temporaryFile&storage=private&key=private-download"));
				assert_eq!(requests_for(&requests, "/receipt/getInboxDownload"), [
					json!({"entityId":HOME,"receiptId":INBOX_ID})
				]);
			})
			.await;
	}

	/// A real 1x1 PNG: the nonempty image bytes a camera or picker gives.
	const PHOTO: &[u8] = &[
		0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
		0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
		0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xfc,
		0xcf, 0xc0, 0x50, 0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0x00, 0x00,
		0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
	];

	/// Saves one original from Jot and leaves the tester on More → Receipts.
	async fn inbox_with(
		name: &str,
		mime: &str,
		bytes: &[u8],
		receipts: ReceiptMock,
	) -> (session::Session, Requests, Navigation, WidgetTester) {
		crate::services::reader::TEST_CONSENT.with(|consent| consent.set(false));
		let (session, requests) = serve_with_receipts(
			vec![("coffee", "Coffee", 1000)],
			Reader::default(),
			Vec::new(),
			receipts,
		)
		.await;
		session.remember_entities([household()]);
		let (navigation, mut tester) = mount(register(), session.clone(), 390.0);
		let tab = Finder::test_id("jot-tab");
		appeared(&mut tester, &tab).await;
		tester.tap(&tab).unwrap();
		appeared(&mut tester, &Finder::test_id("jot-capture")).await;
		pick_receipt(name, mime, bytes);
		tester.tap(&button("Choose a file")).unwrap();
		appeared(&mut tester, &button("Save receipt")).await;
		tester.tap(&button("Save receipt")).unwrap();
		appeared(
			&mut tester,
			&Finder::text(format!("Saved to Documents · {name}")),
		)
		.await;
		tester.tap(&button("Close Jot")).unwrap();
		navigation.navigate(crate::routes::More {
			entity_id: HOME.into(),
		});
		let link = Finder::aria_role(Role::Link, "Documents");
		appeared(&mut tester, &link).await;
		tester.tap(&link).unwrap();
		(session, requests, navigation, tester)
	}

	fn next_credentials() -> openbudget_serverpod_client::AuthSuccess {
		serde_json::from_value(
			json!({"authStrategy":"jwt","token":"next","authUserId":"user","scopeNames":[]}),
		)
		.unwrap()
	}

	async fn settle(tester: &mut WidgetTester) {
		for _ in 0..10 {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_kept_photo_opens_its_private_capability_from_more() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (_session, requests, _navigation, mut tester) = inbox_with(
					"Receipt photo.png",
					"image/png",
					PHOTO,
					ReceiptMock::default(),
				)
				.await;
				let original = button("Open scan for Receipt photo.png");
				appeared(&mut tester, &original).await;
				assert_eq!(requests_for(&requests, "/receipt/listInbox"), [
					json!({"entityId":HOME})
				]);
				crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
				tester.tap(&original).unwrap();
				appeared(&mut tester, &Finder::text("Opening scan…")).await;
				gone(&mut tester, &Finder::text("Opening scan…")).await;
				let urls = crate::receipt_entry::TEST_OPENED.take().unwrap();
				assert_eq!(urls.len(), 1);
				assert!(urls[0].starts_with("http://127.0.0.1:"));
				assert!(urls[0].ends_with(
					"/serverpod_cloud_storage?method=temporaryFile&storage=private&key=private-download"
				));
				assert_eq!(requests_for(&requests, "/receipt/getInboxDownload"), [
					json!({"entityId":HOME,"receiptId":INBOX_ID})
				]);
				assert!(
					tester
						.query(&Finder::text("Could not open the scan. Try again."))
						.unwrap()
						.is_none()
				);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn an_optimized_scan_is_named_webp_and_opens_from_the_inbox() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let receipts = ReceiptMock::default();
				*receipts.kept.lock().unwrap() = Some(json!({
					"id":INBOX_ID,
					"fileName":"Camera photo.webp",
					"mimeType":"image/webp",
					"sizeBytes":491_520,
					"keptAt":"2026-12-04T09:00:00.000Z",
					"optimized":true,
					"originalSizeBytes":6_291_456
				}));
				let (session, requests) = serve_with_receipts(
					vec![("coffee", "Coffee", 1000)],
					Reader::default(),
					Vec::new(),
					receipts,
				)
				.await;
				session.remember_entities([household()]);
				let (_navigation, mut tester) = mount(
					Route::InboxReceipts(crate::routes::InboxReceipts {
						entity_id: HOME.into(),
					}),
					session,
					390.0,
				);
				let scan = button("Open scan for Camera photo.webp");
				appeared(&mut tester, &scan).await;
				tester.get(&Finder::text("Camera photo.webp")).unwrap();
				assert_eq!(requests_for(&requests, "/receipt/listInbox"), [
					json!({"entityId":HOME})
				]);

				crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
				tester.tap(&scan).unwrap();
				appeared(&mut tester, &Finder::text("Opening scan…")).await;
				gone(&mut tester, &Finder::text("Opening scan…")).await;
				let urls = crate::receipt_entry::TEST_OPENED.take().unwrap();
				assert_eq!(urls.len(), 1);
				assert!(urls[0].starts_with("http://127.0.0.1:"));
				assert!(urls[0].ends_with(
					"/serverpod_cloud_storage?method=temporaryFile&storage=private&key=private-download"
				));
				assert_eq!(requests_for(&requests, "/receipt/getInboxDownload"), [
					json!({"entityId":HOME,"receiptId":INBOX_ID})
				]);
				assert!(
					tester
						.query(&Finder::text("Could not open the scan. Try again."))
						.unwrap()
						.is_none()
				);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_missing_original_marks_its_row_and_a_retry_opens_it() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let receipts = ReceiptMock {
					lose_download_reply: Arc::new(true.into()),
					..ReceiptMock::default()
				};
				let retry = receipts.clone();
				let (_session, _requests, _navigation, mut tester) =
					inbox_with("Receipt photo.png", "image/png", PHOTO, receipts).await;
				let original = button("Open scan for Receipt photo.png");
				appeared(&mut tester, &original).await;
				crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
				tester.tap(&original).unwrap();
				let failed = Finder::text("Could not open the scan. Try again.");
				appeared(&mut tester, &failed).await;
				assert!(crate::receipt_entry::TEST_OPENED.take().unwrap().is_empty());

				retry
					.lose_download_reply
					.store(false, std::sync::atomic::Ordering::SeqCst);
				crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
				tester.tap(&original).unwrap();
				until(&mut tester, "the retry opens the original", |_| {
					crate::receipt_entry::TEST_OPENED.with_borrow(|opened| {
						opened.as_ref().is_some_and(|urls| urls.len() == 1)
					})
				})
				.await;
				gone(&mut tester, &failed).await;
				assert_eq!(crate::receipt_entry::TEST_OPENED.take().unwrap().len(), 1);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn replacing_the_session_during_an_open_never_opens_the_old_original() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let gate = Arc::new(tokio::sync::Semaphore::new(0));
				let receipts = ReceiptMock {
					download_gate: Some(gate.clone()),
					..ReceiptMock::default()
				};
				let (session, requests, navigation, mut tester) =
					inbox_with("Receipt photo.png", "image/png", PHOTO, receipts).await;
				let original = button("Open scan for Receipt photo.png");
				appeared(&mut tester, &original).await;
				crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
				tester.tap(&original).unwrap();
				appeared(&mut tester, &Finder::text("Opening scan…")).await;

				session.sign_in(next_credentials());
				navigation.replace(crate::routes::Login);
				tester.pump();
				gate.add_permits(1);
				settle(&mut tester).await;

				navigation.navigate(Route::InboxReceipts(crate::routes::InboxReceipts {
					entity_id: HOME.into(),
				}));
				appeared(&mut tester, &original).await;
				assert!(crate::receipt_entry::TEST_OPENED.take().unwrap().is_empty());
				assert_eq!(requests_for(&requests, "/receipt/getInboxDownload").len(), 1);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn leaving_receipts_during_an_open_cancels_it() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let gate = Arc::new(tokio::sync::Semaphore::new(0));
				let receipts = ReceiptMock {
					download_gate: Some(gate.clone()),
					..ReceiptMock::default()
				};
				let (_session, _requests, navigation, mut tester) =
					inbox_with("Receipt photo.png", "image/png", PHOTO, receipts).await;
				let original = button("Open scan for Receipt photo.png");
				appeared(&mut tester, &original).await;
				crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
				tester.tap(&original).unwrap();
				appeared(&mut tester, &Finder::text("Opening scan…")).await;
				assert!(tester.tap(&original).is_err());

				tester.tap(&button("Back to More")).unwrap();
				assert!(matches!(navigation.current(), Route::More(_)));
				gate.add_permits(1);
				settle(&mut tester).await;
				assert!(crate::receipt_entry::TEST_OPENED.take().unwrap().is_empty());
			})
			.await;
	}

	/// Measure the visible control itself, including its full width on the sheet.
	fn phone_target(tester: &WidgetTester, finder: &Finder) {
		let frame = tester.get(finder).unwrap().frame;
		let panel = tester.get(&Finder::test_id("jot-pad-panel")).unwrap().frame;
		assert!(
			frame.width >= 44.0
				&& frame.height >= 44.0
				&& frame.x >= panel.x
				&& frame.x + frame.width <= panel.x + panel.width
				&& frame.y >= panel.y
				&& frame.y + frame.height <= panel.y + panel.height,
			"{finder:?}: {frame:?} in {panel:?}"
		);
	}

	#[tokio::test(flavor = "current_thread")]
	async fn phone_targets_on_a_compact_jot_pad() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = serve(vec![("coffee", "Coffee", 1000), ("x", "X", 0)]).await;
				let (navigation, mut tester) = mount(register(), session.clone(), 320.0);
				tester.resize(320.0, 568.0).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-tab")).await;
				// Open the empty pad as Search does. The tab opens the camera instead.
				super::super::open(&session, &navigation, "", None);
				appeared(&mut tester, &Finder::test_id("jot-try")).await;
				for label in [
					"Add a transaction by hand",
					"Choose a file",
					"Try coffee 4.50",
					"Try go to March",
					"Try cover my overspending",
				] {
					phone_target(&tester, &button(label));
				}
				tester.tap(&button("Try coffee 4.50")).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
				for id in [
					"jot-blank-amount",
					"jot-blank-category",
					"jot-blank-account",
					"jot-blank-date",
				] {
					phone_target(&tester, &Finder::test_id(id));
				}
				// A taller button must not lift its value off the sentence's line.
				let spent = tester.get(&Finder::text("Spent")).unwrap().frame;
				let amount = tester.get(&Finder::text("£4.50")).unwrap().frame;
				assert!((spent.y - amount.y).abs() <= 1.0, "{spent:?} {amount:?}");
				tester.tap(&Finder::test_id("jot-blank-amount")).unwrap();
				phone_target(&tester, &Finder::test_id("jot-chooser-input"));
				tester.tap(&Finder::test_id("jot-chooser-done")).unwrap();
				tester.tap(&Finder::test_id("jot-blank-category")).unwrap();
				// Even a one-letter category needs the full width in both places.
				phone_target(&tester, &button("X"));
				tester.tap(&button("X")).unwrap();
				phone_target(&tester, &button("Category: X. Change"));
				tester.enter_text(&Finder::label(INPUT), "4.50").unwrap();
				appeared(&mut tester, &Finder::test_id("jot-question")).await;
				phone_target(&tester, &Finder::test_id("jot-answer-0"));
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn phone_targets_in_the_scrolling_plan_half_sheet() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = overspent_server().await;
				let (_, mut tester) = mount(crate::routes::Plan::new(HOME).into(), session, 390.0);
				appeared(&mut tester, &Finder::test_id("plan-row-eating")).await;
				tester.tap(&Finder::test_id("jot-tab")).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-pad")).await;
				tester
					.enter_text(
						&Finder::label(INPUT),
						"cover my overspending from groceries",
					)
					.unwrap();
				appeared(&mut tester, &Finder::test_id("jot-move")).await;
				let tick = Finder::aria_role(Role::Checkbox, "Cover Eating out");
				phone_target(&tester, &tick);
				let frame = tester.get(&tick).unwrap().frame;
				let footer = tester.get(&Finder::test_id("sheet-footer")).unwrap().frame;
				assert!(frame.y + frame.height <= footer.y, "{frame:?} {footer:?}");
				tester.tap(&tick).unwrap();
				assert_eq!(
					tester.get(&tick).unwrap().props.aria().checked,
					Some(false.into())
				);

				// The host does not emulate scrolling. Check the overflow belongs
				// to a scroll view, with the action still in reach on a short screen.
				tester.resize(390.0, 568.0).unwrap();
				let surface = tester.surface();
				let note = node(&tester, "jot-note");
				let pane = surface.parent(note).unwrap();
				assert_eq!(
					surface.kind(pane),
					leptoskit::native::NativeKind::ScrollView
				);
				assert!(surface.layout(note).height > surface.layout(pane).height);
				phone_target(&tester, &Finder::test_id("jot-primary"));
				let input = tester.get(&Finder::test_id("jot-input")).unwrap().frame;
				assert!(input.y > 568.0 / 3.0, "{input:?}");
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_phone_opens_jot_from_its_centre_tab_as_a_sheet() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				let (_, mut tester) = mount(register(), session, 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-pad")).await;
				// Nothing written: a file, and the form, with no Enter mark on
				// a phone.
				tester.get(&button("Choose a file")).unwrap();
				tester.get(&button("Add a transaction by hand")).unwrap();
				assert!(tester.find_all(&Finder::text("↵")).is_empty());
				tester.tap(&button("Close Jot")).unwrap();
				gone(&mut tester, &Finder::test_id("jot-pad")).await;
				assert!(focus_serial(&tester, &tab).is_some());
			})
			.await;
	}

	/// Waits, pumping, until `done` holds.
	async fn until(tester: &mut WidgetTester, what: &str, done: impl Fn(&WidgetTester) -> bool) {
		tokio::time::timeout(Duration::from_secs(3), async {
			while !done(tester) {
				tokio::time::sleep(Duration::from_millis(8)).await;
				tester.pump();
			}
		})
		.await
		.unwrap_or_else(|_| panic!("{what}"));
	}

	fn count(tester: &WidgetTester, id: &str) -> usize {
		tester.find_all(&Finder::test_id(id)).len()
	}

	#[tokio::test(flavor = "current_thread")]
	async fn covering_from_a_sentence_marks_the_plan_then_moves_with_one_enter_and_undoes() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, requests) = overspent_server().await;
				let (navigation, mut tester) =
					mount(crate::routes::Plan::new(HOME).into(), session, 1440.0);
				appeared(&mut tester, &Finder::test_id("plan-row-eating")).await;
				assert_eq!(count(&tester, "plan-mark"), 0);
				write(&mut tester, "cover my overspending from groceries").await;
				appeared(&mut tester, &Finder::test_id("jot-move")).await;
				assert_eq!(
					text_of(&tester, "jot-sentence"),
					"Cover 3 overspent categories from Groceries: £47.11 in all."
				);
				// Every change is listed, and read out as a sentence each.
				tester
					.get(&Finder::aria_role(
						Role::ListItem,
						"Eating out: -£26.50 goes to £0.00",
					))
					.unwrap();
				tester
					.get(&Finder::aria_role(
						Role::ListItem,
						"Groceries: £281.04 goes to £233.93",
					))
					.unwrap();
				// The same changes are drawn on the Plan behind the note.
				until(&mut tester, "the plan is marked", |tester| {
					count(tester, "plan-mark") == 4
				})
				.await;
				assert!(text_of(&tester, "plan-row-eating").contains("Covered, goes to £0.00"));
				assert!(
					text_of(&tester, "plan-row-groceries").contains("Gives £47.11, keeps £233.93")
				);
				assert!(requests_for(&requests, "/budget/moveMoney").is_empty());

				assert_eq!(
					crate::components::calm_forms::press_enter_in(&mut tester, INPUT),
					leptoskit::native::EventOutcome::Handled
				);
				until(&mut tester, "the moves are made", |_| {
					requests_for(&requests, "/budget/moveMoney").len() == 3
				})
				.await;
				assert!(tester.query(&Finder::test_id("jot-pad")).unwrap().is_none());
				let moves = requests_for(&requests, "/budget/moveMoney");
				assert_eq!(moves[0]["fromEnvelopeId"], json!("groceries"));
				assert_eq!(moves[0]["toEnvelopeId"], json!("eating"));
				assert_eq!(moves[0]["amountMinor"], json!(2650));
				until(&mut tester, "the plan says what it did", |tester| {
					text_of(tester, "plan-live")
						== "Covered 3 categories from Groceries. £0.00 ready to assign."
				})
				.await;
				// The ballpoint turned into ink: the marks are gone and the
				// figures are the new ones.
				until(&mut tester, "the marks go", |tester| {
					count(tester, "plan-mark") == 0
				})
				.await;
				assert!(text_of(&tester, "plan-row-groceries").contains("£233.93"));
				assert!(matches!(navigation.current(), Route::Plan(_)));

				// Undo is offered once the last move is saved.
				until(&mut tester, "Undo is offered", |tester| {
					tester.query(&button("Undo")).unwrap().is_some()
				})
				.await;
				tester.tap(&button("Undo")).unwrap();
				until(&mut tester, "the moves are taken back", |_| {
					requests_for(&requests, "/budget/moveMoney").len() == 6
				})
				.await;
				let back = &requests_for(&requests, "/budget/moveMoney")[3];
				assert_eq!(back["toEnvelopeId"], json!("groceries"));
				until(&mut tester, "the figure comes back", |tester| {
					text_of(tester, "plan-row-groceries").contains("£281.04")
				})
				.await;
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn unticking_a_category_updates_the_note_and_the_plan_and_escape_puts_it_all_away() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, requests) = overspent_server().await;
				let (_navigation, mut tester) =
					mount(crate::routes::Plan::new(HOME).into(), session, 1440.0);
				appeared(&mut tester, &Finder::test_id("plan-row-eating")).await;
				write(&mut tester, "cover my overspending from groceries").await;
				appeared(&mut tester, &Finder::test_id("jot-move")).await;
				let coffee = Finder::aria_role(Role::Checkbox, "Cover Coffee");
				assert_eq!(
					tester.get(&coffee).unwrap().props.aria().checked,
					Some(true.into())
				);
				tester.tap(&coffee).unwrap();
				appeared(&mut tester, &button("Move £38.90")).await;
				assert_eq!(
					tester.get(&coffee).unwrap().props.aria().checked,
					Some(false.into())
				);
				until(&mut tester, "coffee's mark goes", |tester| {
					count(tester, "plan-mark") == 3
				})
				.await;
				assert!(!text_of(&tester, "plan-row-coffee").contains("Covered"));

				// The source is a blank: Ready to assign has nothing, and
				// the note says so and waits.
				tester.tap(&button("From: Groceries. Change")).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-chooser")).await;
				tester.tap(&button("Ready to assign")).unwrap();
				appeared(&mut tester, &button("From: Ready to assign. Change")).await;
				assert!(
					text_of(&tester, "jot-note")
						.contains("Ready to assign only has £0.00. Choose another source.")
				);

				tester
					.press_key(&Finder::label(INPUT), KeyPress::new("Escape"))
					.unwrap();
				gone(&mut tester, &Finder::test_id("jot-pad")).await;
				until(&mut tester, "the marks go with the note", |tester| {
					count(tester, "plan-mark") == 0
				})
				.await;
				assert!(requests_for(&requests, "/budget/moveMoney").is_empty());
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_move_written_elsewhere_opens_the_plan_and_is_made_there() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, requests) = overspent_server().await;
				let (navigation, mut tester) = mount(register(), session, 1440.0);
				write(&mut tester, "move 20 from groceries to eating out").await;
				appeared(&mut tester, &Finder::test_id("jot-move")).await;
				assert!(
					text_of(&tester, "jot-note").contains("Your plan opens to show the changes.")
				);
				tester.tap(&button("Move £20.00")).unwrap();
				until(&mut tester, "the move is made", |_| {
					requests_for(&requests, "/budget/moveMoney").len() == 1
				})
				.await;
				assert!(matches!(navigation.current(), Route::Plan(_)));
				until(&mut tester, "the plan says what it did", |tester| {
					text_of(tester, "plan-live")
						== "Moved £20.00 from Groceries to Eating out. £0.00 ready to assign."
				})
				.await;
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_phone_covers_from_a_half_sheet_with_the_plan_marked_above_it() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _requests) = overspent_server().await;
				let (_navigation, mut tester) =
					mount(crate::routes::Plan::new(HOME).into(), session, 390.0);
				appeared(&mut tester, &Finder::test_id("plan-row-eating")).await;
				let tab = Finder::test_id("jot-tab");
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-pad")).await;
				tester
					.enter_text(&Finder::label(INPUT), "cover coffee from groceries")
					.unwrap();
				appeared(&mut tester, &Finder::test_id("jot-move")).await;
				assert!(
					text_of(&tester, "jot-note")
						.contains("The changes are marked in blue on your plan.")
				);
				until(&mut tester, "the plan is marked", |tester| {
					count(tester, "plan-mark") == 2
				})
				.await;
				assert!(text_of(&tester, "plan-row-coffee").contains("Covered, goes to £0.00"));
				// The sheet stops near half the screen, so the Plan shows
				// above it.
				let input = tester.get(&Finder::test_id("jot-input")).unwrap().frame;
				assert!(input.y > 360.0, "the sheet starts halfway: {input:?}");
				// Its action is pinned under the list, in reach.
				let primary = tester.get(&button("Move £8.21")).unwrap().frame;
				assert!(primary.y + primary.height <= 900.0, "{primary:?}");
				// The first category it changes is asked to scroll to the top,
				// above the sheet. The test host does not scroll, so the
				// request is what is checked here.
				let revealed = tester.get(&Finder::test_id("plan-revealed")).unwrap();
				assert_eq!(
					revealed.props.reveal.map(|reveal| reveal.align),
					Some(leptoskit::native::ScrollAlign::Start)
				);
				let revealed = text_of(&tester, "plan-revealed");
				assert!(
					revealed.contains("Groceries Gives £8.21, keeps £272.83"),
					"{revealed}"
				);
			})
			.await;
	}

	/// What the line says.
	fn line_text(tester: &WidgetTester) -> String {
		tester
			.get(&Finder::label(INPUT))
			.unwrap()
			.props
			.value
			.clone()
			.unwrap_or_default()
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_phone_covers_from_the_plan_on_jots_note_with_only_the_changes_above_it() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, requests) = overspent_server().await;
				let (_navigation, mut tester) =
					mount(crate::routes::Plan::new(HOME).into(), session, 390.0);
				appeared(&mut tester, &Finder::test_id("plan-row-eating")).await;
				tester.get(&Finder::test_id("plan-banner")).unwrap();
				// The row's marker opens Jot's note, written as a sentence,
				// rather than a sheet of its own.
				tester
					.tap(&button("Cover the overspending on Coffee"))
					.unwrap();
				appeared(&mut tester, &Finder::test_id("jot-move")).await;
				assert_eq!(line_text(&tester), "cover Coffee");
				let sentence = text_of(&tester, "jot-sentence");
				assert!(
					sentence.starts_with("Cover Coffee's £8.21 from"),
					"{sentence}"
				);
				until(&mut tester, "the plan is marked", |tester| {
					count(tester, "plan-mark") > 0
				})
				.await;
				// The header folds away and the table keeps only what the
				// move changes, so all of it shows above the half sheet.
				assert!(
					tester
						.query(&Finder::test_id("plan-banner"))
						.unwrap()
						.is_none()
				);
				tester.get(&Finder::test_id("plan-only-changes")).unwrap();
				assert!(text_of(&tester, "plan-row-coffee").contains("Covered, goes to £0.00"));
				for unchanged in ["plan-row-eating", "plan-row-transport"] {
					assert!(
						tester.query(&Finder::test_id(unchanged)).unwrap().is_none(),
						"{unchanged} is not changed by the move"
					);
				}
				let input = tester.get(&Finder::test_id("jot-input")).unwrap().frame;
				for row in tester.find_all(&Finder::test_id("plan-row-coffee")) {
					assert!(
						row.frame.y + row.frame.height <= input.y,
						"the changed row shows above the sheet: {:?} {input:?}",
						row.frame
					);
				}
				// Putting the note away brings the header and the table back.
				tester.tap(&button("Not now")).unwrap();
				gone(&mut tester, &Finder::test_id("jot-pad")).await;
				appeared(&mut tester, &Finder::test_id("plan-banner")).await;
				tester.get(&Finder::test_id("plan-row-eating")).unwrap();
				assert!(
					tester
						.query(&Finder::test_id("plan-only-changes"))
						.unwrap()
						.is_none()
				);
				assert!(requests_for(&requests, "/budget/moveMoney").is_empty());
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn the_inspectors_cover_opens_the_same_note() {
		for width in [390.0, 1440.0] {
			tokio::task::LocalSet::new()
				.run_until(async {
					let (session, _requests) = overspent_server().await;
					let route = crate::routes::Plan {
						cat: Some("coffee".into()),
						..crate::routes::Plan::new(HOME)
					};
					let (navigation, mut tester) = mount(route.into(), session, width);
					let cover = button("Cover");
					appeared(&mut tester, &cover).await;
					tester.tap(&cover).unwrap();
					appeared(&mut tester, &Finder::test_id("jot-move")).await;
					assert_eq!(line_text(&tester), "cover Coffee", "at {width}");
					let Route::Plan(plan) = navigation.current() else {
						panic!("still on the Plan at {width}");
					};
					// No Cover sheet of the Plan's own opens.
					assert_eq!(plan.sheet, None, "at {width}");
					// On a phone the inspector makes way for the note; a
					// docked one stays beside it.
					assert_eq!(plan.cat.is_some(), width > 1000.0, "at {width}");
				})
				.await;
		}
	}

	#[tokio::test(flavor = "current_thread")]
	async fn escape_on_a_phones_sheet_closes_the_chooser_first_wherever_focus_is() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _requests) = overspent_server().await;
				let (_navigation, mut tester) =
					mount(crate::routes::Plan::new(HOME).into(), session, 390.0);
				appeared(&mut tester, &Finder::test_id("plan-row-eating")).await;
				tester.tap(&Finder::test_id("jot-tab")).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-pad")).await;
				tester
					.enter_text(&Finder::label(INPUT), "coffee 4.50")
					.unwrap();
				let blank = button("Category: Coffee. Change");
				appeared(&mut tester, &blank).await;
				tester.tap(&blank).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-chooser")).await;
				// A tap on the sheet's own paper leaves focus on the sheet,
				// not on one of Jot's controls: the sheet's Escape steps back
				// one level all the same.
				let panel = Finder::test_id("jot-pad-panel");
				tester.press_key(&panel, KeyPress::new("Escape")).unwrap();
				gone(&mut tester, &Finder::test_id("jot-chooser")).await;
				tester.get(&Finder::test_id("jot-pad")).unwrap();
				assert!(focus_serial(&tester, &blank).is_some());
				// Then the sheet.
				tester.press_key(&panel, KeyPress::new("Escape")).unwrap();
				gone(&mut tester, &Finder::test_id("jot-pad")).await;
			})
			.await;
	}

	mod documents;
	mod fines;
	mod reading;
}
