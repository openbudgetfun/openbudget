//! Jot's notes for every intent, read without a screen, then Jot on screen:
//! opening, the note as it is typed, blanks, the form, adding with Undo, and
//! focus.

use chrono::NaiveDate;
use openbudget_intake::sentence::Name;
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
			("Choose a file, or drop one anywhere", &Act::File, None),
			("Add a transaction by hand", &Act::Form(None), Some("N")),
		]
	);
	assert_eq!(note.enter(1), Some(&Act::Form(None)));
	// A phone has no drop and no N key.
	household.phone = true;
	let note = household.note("");
	assert_eq!(note.rows[0].label, "Choose a file");
	assert_eq!(note.rows[1].key, None);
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
fn moving_money_waits_for_its_own_slice() {
	let household = Household::new();
	for text in ["cover coffee", "move 20 from coffee to rent"] {
		assert_eq!(
			household.note(text).label,
			"Not something OpenBudget can read",
			"{text}"
		);
	}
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

mod screen {
	use std::sync::Arc;
	use std::sync::Mutex;
	use std::time::Duration;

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

	/// A household with one pound account and a Coffee category holding
	/// £10.00, served as the API would.
	async fn server() -> (session::Session, Requests) {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}", listener.local_addr().unwrap());
		let requests: Requests = Arc::default();
		let capture = requests.clone();
		tokio::spawn(async move {
			loop {
				let (mut socket, _) = listener.accept().await.unwrap();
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
				}
				let mut body = vec![0; length];
				reader.read_exact(&mut body).await.unwrap();
				let body: Value = serde_json::from_slice(&body).unwrap();
				capture.lock().unwrap().push((path.clone(), body.clone()));
				let (status, response) = match path.as_str() {
					"/account/list" => {
						(
							"200 OK",
							json!([{
								"id":"everyday","name":"Everyday","currencyCode":"GBP","entityId":"home",
								"kind":"checking","balanceSource":"transactions","balanceMinor":12_000,
								"onBudget":true
							}]),
						)
					}
					"/account/getBalances" => {
						(
							"200 OK",
							json!({"accountId":"everyday","currencyCode":"GBP",
							"balanceMinor":12_000,"clearedMinor":12_000,"unclearedMinor":0}),
						)
					}
					"/budget/getMonth" => {
						(
							"200 OK",
							json!({
								"entityId":"home","month":body["month"],"currencyCode":"GBP",
								"summary":{"month":body["month"],"incomeMinor":0,"uncategorizedMinor":0,
									"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,
									"overspentLastMonthMinor":0,"assignedInFutureMinor":0,
									"readyToAssignMinor":0,"availableMinor":1000},
								"categories":[],
								"envelopes":[{"envelope":{"id":"coffee","entityId":"home",
									"categoryId":"daily","name":"Coffee","sortOrder":0,"isHidden":false,
									"createdAt":"now","updatedAt":"now"},
									"carryoverMinor":0,"allocatedMinor":1000,"activityMinor":0,
									"availableMinor":1000,"goalUnderfundedMinor":0}]
							}),
						)
					}
					"/envelope/list" => {
						(
							"200 OK",
							json!([{"id":"coffee","entityId":"home","name":"Coffee"}]),
						)
					}
					"/payee/list" => ("200 OK", json!([])),
					"/transaction/list" => ("200 OK", json!({"items":[],"nextCursor":null})),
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
					_ => ("404 Not Found", Value::Null),
				};
				let response = response.to_string();
				let header = format!(
					"HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
					response.len()
				);
				socket.write_all(header.as_bytes()).await.unwrap();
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
		Accounts::for_account("home", Some("everyday".into())).into()
	}

	fn button(name: &str) -> Finder {
		Finder::aria_role(Role::Button, name)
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
					mount(crate::routes::Plan::new("home").into(), session, 1440.0);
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
						entity_id: "home".into()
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
		serde_json::from_value(json!({
			"id":"home","ownerId":"user","name":"Household","kind":"individual",
			"countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London",
			"accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,
			"includeInNetWorth":true,"sortOrder":0,"createdAt":"now","updatedAt":"now"
		}))
		.unwrap()
	}

	/// The controls in the capture sheet, in the order they are reached.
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
	async fn a_phone_opens_jot_camera_first_and_writing_is_one_tap_away() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				let (_, mut tester) = mount(register(), session, 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				assert_eq!(tester.get(&tab).unwrap().props.aria().expanded, Some(false));
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				assert_eq!(tester.get(&tab).unwrap().props.aria().expanded, Some(true));
				// The camera, a file, the line, then the form. Nothing to
				// speak into: no device takes speech yet.
				let controls = controls_in(&tester, "jot-capture");
				let wanted = [
					"Take photo",
					"File",
					"Or write it: coffee 4.50",
					"Add a transaction by hand",
				];
				let order: Vec<_> = wanted
					.iter()
					.map(|label| controls.iter().position(|found| found == label))
					.collect();
				assert!(order.iter().all(Option::is_some), "{controls:?}");
				assert!(order.is_sorted(), "{controls:?}");
				assert!(!controls.iter().any(|label| label.contains("Speak")));
				tester
					.get_by_text("Point at a receipt, a bill or a statement")
					.unwrap();
				// The line: the sheet becomes Jot's line, which takes focus.
				tester.tap(&button("Or write it: coffee 4.50")).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-pad")).await;
				assert!(
					tester
						.query(&Finder::test_id("jot-capture"))
						.unwrap()
						.is_none()
				);
				assert!(focus_serial(&tester, &Finder::label(INPUT)).is_some());
				tester
					.enter_text(&Finder::label(INPUT), "coffee 4.50")
					.unwrap();
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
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
				let (_, mut tester) = mount(register(), session, 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				let before = focus_serial(&tester, &tab);
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				tester
					.press_key(&button("Take photo"), KeyPress::new("Escape"))
					.unwrap();
				gone(&mut tester, &Finder::test_id("jot-capture")).await;
				let after = focus_serial(&tester, &tab);
				assert!(after.is_some() && after != before, "{before:?} {after:?}");
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_photo_in_a_personal_budget_is_added_by_hand_and_the_photo_kept_by_you() {
		tokio::task::LocalSet::new()
			.run_until(async {
				let (session, _) = server().await;
				session.remember_entities([household()]);
				let (navigation, mut tester) = mount(register(), session.clone(), 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				tester.tap(&tab).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF synthetic".to_vec();
				crate::components::intake::TEST_PICKED.set(Some(Ok(Some(
					crate::services::intake::Incoming::File(
						crate::services::intake::IncomingFile {
							name: "Receipt photo.jpg".into(),
							mime: Some("image/jpeg".into()),
							size: jpeg.len() as u64,
							bytes: Some(Arc::new(jpeg)),
						},
					),
				))));
				tester.tap(&button("Take photo")).unwrap();
				appeared(
					&mut tester,
					&Finder::text(
						"OpenBudget can't keep receipts for personal budgets yet. Add the spending \
						 and keep the photo yourself.",
					),
				)
				.await;
				assert!(
					tester
						.query(&Finder::test_id("jot-capture"))
						.unwrap()
						.is_none()
				);
				tester.tap(&button("Add the spending by hand")).unwrap();
				let Route::Accounts(route) = navigation.current() else {
					panic!("{:?}", navigation.current());
				};
				assert_eq!(route.sheet.as_deref(), Some("add"));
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
				appeared(&mut tester, &Finder::test_id("jot-capture")).await;
				tester.tap(&button("Or write it: coffee 4.50")).unwrap();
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
}
