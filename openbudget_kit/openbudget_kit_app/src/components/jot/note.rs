//! What Jot shows for a reading: one note, built without drawing anything.
//!
//! [`note`] turns the sentence reader's [`Reading`], the corrections made on
//! the note's blanks ([`Edits`]) and what the budget holds ([`Budget`]) into
//! a [`Note`]: a label, one sentence whose facts are blanks, at most one
//! consequence line, and one primary action with at most two quiet ones. It
//! is plain data, so every intent's states are tested without a screen.

mod moving;
mod notice;
mod reading;

use std::collections::BTreeSet;

use chrono::Datelike;
use chrono::NaiveDate;
use openbudget_intake::sentence;
use openbudget_intake::sentence::Cant;
use openbudget_intake::sentence::Entry;
use openbudget_intake::sentence::Flow;
use openbudget_intake::sentence::Go;
use openbudget_intake::sentence::Name;
use openbudget_intake::sentence::Payee;
use openbudget_intake::sentence::Place;
use openbudget_intake::sentence::Reading;
use openbudget_intake::sentence::Source;
use openbudget_intake::sentence::Unclear;
use openbudget_intake::sentence::Unsure;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::format_minor_for_code;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::BudgetMonth;
use openbudget_serverpod_client::NoticeDraft;

pub(crate) use self::moving::sources;
pub(crate) use self::notice::draft_for as notice_draft;
pub(crate) use self::reading::note as read_note;
use crate::components::account_register::HandOver;
use crate::components::ledger_icons::Icon;
use crate::components::plan_money::Transfer;
use crate::routes;
use crate::routes::Route;
use crate::services::wallet_address;
use crate::services::wallet_address::Chain;
use crate::services::wallet_address::Check;
use crate::theme::MoneyState;

/// The fact a blank stands for, and the chooser it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Field {
	Amount,
	Payee,
	Category,
	Account,
	Date,
	/// Where moved money comes from.
	Source,
}

impl Field {
	pub(crate) fn name(self) -> &'static str {
		match self {
			Self::Amount => En.jot_field_amount(),
			Self::Payee => En.jot_field_payee(),
			Self::Category => En.jot_field_category(),
			Self::Account => En.jot_field_account(),
			Self::Date => En.jot_field_date(),
			Self::Source => En.jot_field_source(),
		}
	}
}

/// What the person changed on the note's blanks since the line last
/// changed. Typing on the line again starts over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Edits {
	pub(crate) amount: Option<i64>,
	pub(crate) payee: Option<String>,
	pub(crate) category: Option<String>,
	pub(crate) account: Option<String>,
	pub(crate) date: Option<NaiveDate>,
	pub(crate) inflow: Option<bool>,
	/// Where moved money comes from.
	pub(crate) source: Option<Source>,
	/// The overspent categories unticked on a cover note.
	pub(crate) skipped: BTreeSet<String>,
}

/// What the budget holds that a note reads from.
#[derive(Clone, Copy)]
pub(crate) struct Budget<'a> {
	pub(crate) entity_id: &'a str,
	pub(crate) today: NaiveDate,
	pub(crate) currency: &'a str,
	/// This month on the Plan, for what a category keeps.
	pub(crate) month: Option<&'a BudgetMonth>,
	/// The categories, the likeliest first.
	pub(crate) categories: &'a [Name],
	/// The accounts a transaction can be added to.
	pub(crate) accounts: &'a [Account],
	pub(crate) payees: &'a [Name],
	/// The account an entry goes to when the sentence names none.
	pub(crate) default_account: Option<&'a str>,
	/// Whether this budget keeps books.
	pub(crate) books: bool,
	/// Whether the budget's names have arrived. Until they have, a sentence
	/// that needs them waits rather than guessing.
	pub(crate) ready: bool,
	/// Whether the window is a phone's.
	pub(crate) phone: bool,
	/// Whether the Plan for `month` is on screen, behind the note.
	pub(crate) plan: bool,
}

impl Budget<'_> {
	fn category_name(&self, id: &str) -> Option<&str> {
		self.categories
			.iter()
			.find(|category| category.id == id)
			.map(|category| category.name.as_str())
	}

	fn account(&self, id: &str) -> Option<&Account> {
		self.accounts
			.iter()
			.find(|account| account.id.as_deref() == Some(id))
	}

	/// The account an entry in `currency` goes to: the one named, else the
	/// default when it holds that currency, else the first that does.
	fn account_for(&self, named: Option<&str>, currency: &str) -> Option<&Account> {
		named
			.and_then(|id| self.account(id))
			.filter(|account| account.currency_code == currency)
			.or_else(|| {
				self.default_account
					.and_then(|id| self.account(id))
					.filter(|account| account.currency_code == currency)
			})
			.or_else(|| {
				self.accounts
					.iter()
					.find(|account| account.currency_code == currency)
			})
	}

	/// The accounts an entry in `currency` can go to.
	pub(crate) fn accounts_in<'b>(
		&'b self,
		currency: &'b str,
	) -> impl Iterator<Item = &'b Account> + 'b {
		self.accounts
			.iter()
			.filter(move |account| account.currency_code == currency)
	}

	/// What the reader is told about this budget.
	pub(crate) fn names(&self) -> Vec<sentence::AccountName> {
		self.accounts
			.iter()
			.filter_map(|account| {
				Some(sentence::AccountName {
					id: account.id.clone()?,
					name: account.name.clone(),
					currency: account.currency_code.clone(),
				})
			})
			.collect()
	}
}

/// What kind of note it is, which decides how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
	/// Nothing typed yet: the ways in.
	Suggestions,
	/// Places to go, and the form.
	Rows,
	/// Spending or money in, ready to add.
	Add,
	/// One question with tap answers.
	Question,
	/// Something OpenBudget does not do, or cannot read.
	Cant,
	/// Waiting for the budget's names.
	Waiting,
	/// A wallet address, which the file door looks up.
	Wallet,
	/// Money moving between categories, marked on the Plan.
	Move,
	/// The disclosure before the first read by the model.
	Consent,
	/// A read by the model under way.
	Working,
	/// A statement's rows, read by the model, to check in the import review.
	Review,
	/// A fine, penalty or fee letter, read by the model: what is due, by
	/// when, and what missing the date costs.
	Notice,
}

impl Kind {
	pub(crate) fn key(self) -> &'static str {
		match self {
			Self::Suggestions => "suggestions",
			Self::Rows => "rows",
			Self::Add => "add",
			Self::Question => "question",
			Self::Cant => "cant",
			Self::Waiting => "waiting",
			Self::Wallet => "wallet",
			Self::Move => "move",
			Self::Consent => "consent",
			Self::Working => "working",
			Self::Review => "review",
			Self::Notice => "penalty",
		}
	}
}

/// A piece of a note's sentence: words, or a fact the person can change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
	Words(String),
	Blank(Field, String),
}

/// What a note says will follow: the words, then a figure on its marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Consequence {
	pub(crate) before: String,
	pub(crate) figure: String,
	pub(crate) after: String,
	pub(crate) state: MoneyState,
}

impl Consequence {
	pub(crate) fn text(&self) -> String {
		format!("{}{}{}", self.before, self.figure, self.after)
	}
}

/// What pressing something in a note does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
	/// Adds the entry.
	Add(HandOver),
	/// Opens the transaction form, filled from the entry when there is one.
	Form(Option<HandOver>),
	/// Goes somewhere; `other` is the reading not taken, which the toast
	/// offers.
	Go {
		to: Route,
		said: String,
		other: Option<(Route, String)>,
	},
	/// Opens the Money Guide.
	Guide,
	/// Answers a question with a category.
	Category(String),
	/// Answers a question with "money in".
	MoneyIn,
	/// Opens the category chooser.
	Choose(Field),
	/// Answers a question with a date.
	Date(NaiveDate),
	/// Opens the file chooser.
	File,
	/// Opens the camera.
	Photo,
	/// Picks a receipt to keep before reading it. True uses the camera.
	CaptureReceipt { camera: bool },
	/// Retries the current receipt save.
	RetryReceipt,
	/// Hands a wallet address to the file door.
	Wallet(String),
	/// Watches a wallet: the door's address line.
	WatchWallet,
	/// Moves money between categories in `month`, on the Plan.
	Move {
		month: i32,
		label: String,
		moves: Vec<Transfer>,
	},
	/// Ticks or unticks an overspent category on a cover note.
	Tick(String),
	/// Reads what is on the line with the model.
	Read,
	/// Says yes to reading with the model on this device, and reads.
	Consent,
	/// Puts the read by the model away, or stops it.
	StopRead,
	/// Reads the same thing again after the reader could not.
	ReadAgain,
	/// Opens the import review with a statement's rows, as a CSV.
	Review { csv: String, currency: &'static str },
	/// Tracks a notice read from a letter again, after tracking it
	/// automatically failed or was stopped.
	TrackNotice(Box<NoticeDraft>),
	/// Stops tracking the notice with this id.
	Untrack(String),
	/// Takes a photo of the letter's back and reads both pages again.
	AddBack,
	/// Closes Jot without doing anything.
	Close,
}

/// A row in a list of ways in or places to go.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
	pub(crate) icon: Icon,
	pub(crate) label: String,
	pub(crate) act: Act,
	/// The key that does it from anywhere, shown at the row's end.
	pub(crate) key: Option<&'static str>,
}

/// A button, and why it cannot be pressed yet when it cannot.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Button {
	pub(crate) label: String,
	pub(crate) act: Act,
	pub(crate) reason: Option<String>,
}

impl Button {
	fn new(label: impl Into<String>, act: Act) -> Self {
		Self {
			label: label.into(),
			act,
			reason: None,
		}
	}
}

/// A category, or Ready to assign, that a move changes: what it has, what
/// it will have, and the words the Plan draws beside it until the move is
/// made or put away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Affected {
	/// The category's id, or `None` for Ready to assign.
	pub(crate) id: Option<String>,
	pub(crate) name: String,
	pub(crate) before: String,
	pub(crate) before_state: MoneyState,
	pub(crate) after: String,
	/// What the Plan says beside the category, when it changes.
	pub(crate) mark: Option<String>,
	/// Whether a covered category is ticked, when it can be unticked.
	pub(crate) ticked: Option<bool>,
}

/// One note: what Jot shows for what was typed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
	pub(crate) kind: Kind,
	pub(crate) label: String,
	pub(crate) sentence: Vec<Piece>,
	pub(crate) consequence: Option<Consequence>,
	/// What a move changes, before and after.
	pub(crate) affected: Vec<Affected>,
	/// Where a move's money comes from.
	pub(crate) source: Option<Source>,
	/// A fine or fee's prices from today on, by date.
	pub(crate) prices: Vec<crate::services::notices::Price>,
	/// What can follow when a fine or fee is left unpaid.
	pub(crate) warning: Option<String>,
	/// Lines under the sentence that explain, never more than two.
	pub(crate) lines: Vec<String>,
	pub(crate) answers: Vec<Button>,
	pub(crate) rows: Vec<Row>,
	pub(crate) primary: Option<Button>,
	/// The quiet actions, at most two.
	pub(crate) quiet: Vec<Button>,
}

impl Note {
	fn new(kind: Kind, label: impl Into<String>) -> Self {
		Self {
			kind,
			label: label.into(),
			sentence: Vec::new(),
			consequence: None,
			affected: Vec::new(),
			source: None,
			prices: Vec::new(),
			warning: None,
			lines: Vec::new(),
			answers: Vec::new(),
			rows: Vec::new(),
			primary: None,
			quiet: Vec::new(),
		}
	}

	fn words(mut self, text: impl Into<String>) -> Self {
		self.sentence = vec![Piece::Words(text.into())];
		self
	}

	fn line(mut self, text: impl Into<String>) -> Self {
		self.lines.push(text.into());
		self
	}

	fn quiet(mut self, button: Button) -> Self {
		self.quiet.push(button);
		self
	}

	fn primary(mut self, button: Button) -> Self {
		self.primary = Some(button);
		self
	}

	/// The sentence alone, its blanks as their values.
	pub(crate) fn sentence_text(&self) -> String {
		self.sentence
			.iter()
			.map(|piece| {
				match piece {
					Piece::Words(words) => words.as_str(),
					Piece::Blank(_, value) => value.as_str(),
				}
			})
			.collect()
	}

	/// The sentence as it is read aloud.
	pub(crate) fn spoken(&self) -> String {
		let mut text: String = self
			.sentence
			.iter()
			.map(|piece| {
				match piece {
					Piece::Words(words) => words.as_str(),
					Piece::Blank(_, value) => value.as_str(),
				}
			})
			.collect();
		if let Some(consequence) = &self.consequence {
			text.push(' ');
			text.push_str(&consequence.text());
		}
		for line in &self.lines {
			text.push(' ');
			text.push_str(line);
		}
		text
	}

	/// What Enter does: the highlighted row, else the primary.
	pub(crate) fn enter(&self, highlight: usize) -> Option<&Act> {
		if !self.rows.is_empty() {
			return self.rows.get(highlight).map(|row| &row.act);
		}
		self.primary
			.as_ref()
			.filter(|button| button.reason.is_none())
			.map(|button| &button.act)
	}

	/// The month a move would change, and the words the Plan draws beside
	/// each category it changes.
	pub(crate) fn marks(&self) -> Option<(i32, Vec<(String, String)>)> {
		let Some(Act::Move { month, .. }) = self.primary.as_ref().map(|button| &button.act) else {
			return None;
		};
		let marks = self
			.affected
			.iter()
			.filter_map(|row| Some((row.id.clone()?, row.mark.clone()?)))
			.collect();
		Some((*month, marks))
	}

	/// The entry the note would add, which ⌘Enter hands to the form.
	pub(crate) fn entry(&self) -> Option<&HandOver> {
		match self.primary.as_ref().map(|button| &button.act) {
			Some(Act::Add(entry)) => Some(entry),
			_ => None,
		}
	}
}

/// The note for `text`, read in `budget` and corrected by `edits`.
pub(crate) fn note(text: &str, edits: &Edits, budget: &Budget<'_>) -> Note {
	if let Some(check) = wallet_address::check(text) {
		return wallet(text, check);
	}
	let accounts = budget.names();
	let context = sentence::Context {
		today: budget.today,
		currency: budget.currency,
		categories: budget.categories,
		accounts: &accounts,
		payees: budget.payees,
	};
	if text.trim().chars().count() > sentence::MAX_CHARS {
		// Pasted email text, say: the model may read what the line cannot.
		return Note::new(Kind::Cant, En.jot_label_cant_read())
			.words(En.jot_long_text(sentence::MAX_CHARS as i64))
			.primary(Button::new(En.jot_read_offer(), Act::Read));
	}
	let reading = sentence::read(text, &context);
	match reading.clone() {
		Reading::Empty => suggestions(budget),
		Reading::Entry(entry) if !budget.ready => waiting(&entry),
		Reading::Entry(entry) => self::entry(&entry, edits, budget),
		Reading::Go(go) => self::go(go, budget),
		Reading::ByHand => {
			let mut note = Note::new(Kind::Rows, "");
			note.rows.push(by_hand(budget));
			note
		}
		Reading::Cant(cant) => self::cant(cant),
		Reading::Question => {
			Note::new(Kind::Cant, En.jot_label_ask())
				.words(En.jot_cant_ask())
				.line(En.jot_cant_ask_then(text.trim()))
				.quiet(Button::new(En.jot_open_guide(), Act::Guide))
		}
		Reading::Unclear(unclear) => self::unclear(unclear),
		Reading::Cover(_) | Reading::Move(_) => moving::note(&reading, edits, budget),
		Reading::Unknown => unknown(text),
	}
}

fn by_hand(budget: &Budget<'_>) -> Row {
	Row {
		icon: Icon::Add,
		label: En.jot_by_hand().into(),
		act: Act::Form(None),
		key: (!budget.phone).then_some("N"),
	}
}

fn suggestions(budget: &Budget<'_>) -> Note {
	// Adding by hand leads, so Enter on an empty note opens the form rather
	// than a file picker nobody asked for.
	let mut note = Note::new(Kind::Suggestions, "");
	note.rows.push(by_hand(budget));
	note.rows.push(Row {
		icon: Icon::Paperclip,
		label: if budget.phone {
			En.jot_choose_file()
		} else {
			En.jot_attach()
		}
		.into(),
		act: Act::File,
		key: None,
	});
	note
}

fn waiting(entry: &Entry) -> Note {
	let label = match entry.flow {
		Flow::Out => En.jot_label_spending(),
		Flow::In => En.jot_label_money_in(),
	};
	Note::new(Kind::Waiting, label).words(En.jot_loading_names())
}

fn unknown(text: &str) -> Note {
	Note::new(Kind::Cant, En.jot_label_cant_read())
		.words(En.jot_cant_read(text.trim()))
		.line(En.jot_cant_read_then())
		.primary(Button::new(En.jot_read_offer(), Act::Read))
		.quiet(Button::new(En.jot_open_form(), Act::Form(None)))
}

fn cant(cant: Cant) -> Note {
	let note = Note::new(Kind::Cant, En.jot_label_cant());
	match cant {
		Cant::Trade => {
			note.words(En.jot_cant_trade())
				.line(En.jot_cant_trade_then())
				.quiet(Button::new(En.jot_watch_wallet(), Act::WatchWallet))
		}
		Cant::Send => note.words(En.jot_cant_send()).line(En.jot_cant_send_then()),
		Cant::EvmAddress => note.words(En.jot_cant_evm()).line(En.jot_cant_evm_then()),
	}
}

fn unclear(unclear: Unclear) -> Note {
	let (sentence, then) = match &unclear {
		Unclear::Amount(amount) => (En.jot_cant_amount(amount), En.jot_cant_amount_then()),
		Unclear::Currency(symbol) => (En.jot_cant_currency(symbol), En.jot_cant_currency_then()),
		Unclear::Unheld(code) => (En.jot_no_account(code), En.jot_no_account_then()),
		Unclear::Several => (En.jot_cant_several().into(), En.jot_cant_several_then()),
		Unclear::Future => (En.jot_cant_future().into(), En.jot_cant_future_then()),
		Unclear::Refund => (En.jot_cant_refund().into(), En.jot_cant_refund_then()),
	};
	Note::new(Kind::Cant, En.jot_label_cant_read())
		.words(sentence)
		.line(then)
		.quiet(Button::new(En.jot_open_form(), Act::Form(None)))
}

fn wallet(text: &str, check: Check) -> Note {
	match check {
		Check::Address(address) if address.chain == Chain::Evm => cant(Cant::EvmAddress),
		Check::Address(address) => {
			let mut note = Note::new(Kind::Wallet, En.jot_label_wallet(address.chain.name()));
			note.sentence = pieces(
				&En.jot_wallet_sentence(&slot(0)),
				&[(None, wallet_address::short(&address.display))],
			);
			note.lines.push(En.jot_wallet_then().into());
			note.primary = Some(Button::new(
				En.jot_wallet_look_up(),
				Act::Wallet(text.trim().to_owned()),
			));
			note
		}
		// Anything else wallet-shaped, a secret above all, is the door's to
		// explain: it already says what not to paste and why.
		_ => {
			let mut note = Note::new(Kind::Wallet, En.jot_label_cant());
			note.sentence = vec![Piece::Words(crate::services::intake::sentence(
				&crate::services::intake::recognise(&crate::services::intake::Incoming::Text(
					text.trim().to_owned(),
				)),
			))];
			note
		}
	}
}

fn go(go: Go, budget: &Budget<'_>) -> Note {
	let entity = budget.entity_id.to_owned();
	let (to, said, other): (Route, String, Option<(Route, String)>) = match go {
		Go::Place(place) => {
			let (route, name) = place_route(place, &entity, budget.books);
			(route, name.into(), None)
		}
		Go::Month { month, other } => {
			let plan = |month: NaiveDate| -> Route {
				routes::Plan {
					m: Some(month.format("%Y-%m").to_string()),
					..routes::Plan::new(entity.clone())
				}
				.into()
			};
			let said = month_name(month);
			(
				plan(month),
				said,
				other.map(|other| (plan(other), month_name(other))),
			)
		}
		Go::Category(category) => {
			(
				routes::Plan {
					cat: Some(category.id),
					..routes::Plan::new(entity.clone())
				}
				.into(),
				category.name,
				None,
			)
		}
		Go::Account(account) => {
			(
				routes::Accounts::for_account(entity.clone(), Some(account.id)).into(),
				account.name,
				None,
			)
		}
	};
	let mut note = Note::new(Kind::Rows, "");
	note.rows.push(Row {
		icon: Icon::ArrowRight,
		label: En.jot_go_to(&said),
		act: Act::Go {
			to,
			said: said.clone(),
			other: other.clone(),
		},
		key: None,
	});
	if let Some((route, name)) = other {
		note.rows.push(Row {
			icon: Icon::ArrowRight,
			label: En.jot_go_to(&name),
			act: Act::Go {
				to: route,
				said: name,
				other: None,
			},
			key: None,
		});
	}
	note
}

fn place_route(place: Place, entity: &str, books: bool) -> (Route, &'static str) {
	let entity = entity.to_owned();
	match place {
		Place::Plan => (routes::Plan::new(entity).into(), "Plan"),
		Place::Accounts => (routes::Accounts::new(entity).into(), "Accounts"),
		Place::Reflect => (routes::Reflect::new(entity).into(), "Reflect"),
		Place::Recurring => (routes::Recurring::new(entity).into(), "Recurring"),
		Place::Taxes => (routes::Tax { entity_id: entity }.into(), "Taxes"),
		// A budget without books keeps its money in its accounts.
		Place::Books if books => (routes::Books::new(entity).into(), "Books"),
		Place::Books => (routes::Accounts::new(entity).into(), "Accounts"),
		Place::Guide => {
			(
				routes::Assistant { entity_id: entity }.into(),
				"Money Guide",
			)
		}
		Place::Settings => (routes::More { entity_id: entity }.into(), "More"),
	}
}

pub(crate) fn month_name(month: NaiveDate) -> String {
	month.format("%B %Y").to_string()
}

/// How a note says a date: "today", "yesterday", a weekday in the last
/// week, else the day and month, with the year when it is not this one.
pub(crate) fn day_name(day: NaiveDate, today: NaiveDate) -> String {
	let ago = (today - day).num_days();
	match ago {
		0 => En.jot_today().into(),
		1 => En.jot_yesterday().into(),
		2..=6 => day.format("%A").to_string(),
		_ if day.year() == today.year() => format!("{} {}", day.day(), day.format("%B")),
		_ => format!("{} {} {}", day.day(), day.format("%B"), day.year()),
	}
}

/// How a note says an amount.
pub(crate) fn amount_name(minor: i64, currency: &str) -> String {
	format_minor_for_code(minor, currency)
}

fn entry(entry: &Entry, edits: &Edits, budget: &Budget<'_>) -> Note {
	let minor = edits.amount.unwrap_or(entry.minor);
	let inflow = edits.inflow.unwrap_or(entry.flow == Flow::In);
	let date = edits.date.unwrap_or(entry.date);
	let currency = entry.currency.as_str();
	let amount = amount_name(minor, currency);
	let category = if inflow {
		None
	} else {
		edits
			.category
			.clone()
			.or_else(|| entry.category.clone())
			.filter(|id| budget.category_name(id).is_some())
	};

	if let Some(Unsure::Date([first, second])) = entry.unsure
		&& edits.date.is_none()
	{
		let mut note = Note::new(Kind::Question, En.jot_label_question());
		let written = entry_date_text(entry);
		note.sentence = vec![Piece::Words(En.jot_which_date(
			&written,
			&long_day(first),
			&long_day(second),
		))];
		note.answers = [first, second]
			.into_iter()
			.map(|day| Button::new(long_day(day), Act::Date(day)))
			.collect();
		return note;
	}
	if !inflow && category.is_none() && edits.category.is_none() && !budget.categories.is_empty() {
		let mut note = Note::new(Kind::Question, En.jot_label_question());
		note.sentence = vec![Piece::Words(En.jot_what_for(&amount))];
		note.answers = budget
			.categories
			.iter()
			.take(4)
			.map(|category| Button::new(category.name.clone(), Act::Category(category.id.clone())))
			.chain([
				Button::new(En.jot_label_money_in(), Act::MoneyIn),
				Button::new(En.jot_something_else(), Act::Choose(Field::Category)),
			])
			.collect();
		return note;
	}

	let named = edits.account.as_deref().or(entry.account.as_deref());
	let Some(account) = budget.account_for(named, currency) else {
		return Note::new(Kind::Cant, En.jot_label_cant_read())
			.words(En.jot_no_account(currency))
			.line(En.jot_no_account_then())
			.quiet(Button::new(En.jot_open_form(), Act::Form(None)));
	};
	let account_id = account.id.clone().unwrap_or_default();
	let (payee, payee_id) = match (&edits.payee, &entry.payee) {
		(Some(text), _) => (text.trim().to_owned(), None),
		(None, Some(Payee::Known(name))) => (name.name.clone(), Some(name.id.clone())),
		(None, Some(Payee::Text(text))) => (text.clone(), None),
		(None, None) => (String::new(), None),
	};
	let hand_over = HandOver {
		account: account_id,
		minor,
		currency: currency.to_owned(),
		inflow,
		payee: payee.clone(),
		payee_id,
		category: category.clone(),
		date,
	};

	let day = day_name(date, budget.today);
	let category_name = category
		.as_deref()
		.and_then(|id| budget.category_name(id))
		.map(str::to_owned);
	let shown_category = category_name
		.clone()
		.unwrap_or_else(|| En.jot_choose_category().into());
	let blanks = [
		(Some(Field::Amount), amount.clone()),
		(Some(Field::Payee), payee.clone()),
		(Some(Field::Category), shown_category),
		(Some(Field::Account), account.name.clone()),
		(Some(Field::Date), day),
	];
	let template = match (inflow, payee.is_empty(), budget.categories.is_empty()) {
		(true, true, _) => En.jot_received(&slot(0), &slot(3), &slot(4)),
		(true, false, _) => En.jot_received_from(&slot(0), &slot(1), &slot(3), &slot(4)),
		(false, false, false) => En.jot_spent_at(&slot(0), &slot(1), &slot(2), &slot(3), &slot(4)),
		(false, true, false) => En.jot_spent_on(&slot(0), &slot(2), &slot(3), &slot(4)),
		(false, false, true) => En.jot_spent_at_no_category(&slot(0), &slot(1), &slot(3), &slot(4)),
		(false, true, true) => En.jot_spent_no_category(&slot(0), &slot(3), &slot(4)),
	};
	let label = if inflow {
		En.jot_label_money_in()
	} else {
		En.jot_label_spending()
	};
	let mut note = Note::new(Kind::Add, label);
	note.sentence = pieces(&template, &blanks);

	if inflow {
		if account.on_budget {
			note.lines.push(En.jot_goes_to_ready().into());
		}
	} else if let (Some(id), Some(name), Some(month)) = (&category, &category_name, budget.month)
		&& account.on_budget
		&& account.currency_code == month.currency_code
		&& let Some(row) = month
			.envelopes
			.iter()
			.find(|row| row.envelope.id.as_deref() == Some(id.as_str()))
		&& let Some(after) = row.available_minor.checked_sub(minor)
	{
		let figure = amount_name(after, &month.currency_code);
		let (template, state) = match after.cmp(&0) {
			std::cmp::Ordering::Less => (En.jot_overspent(name, &slot(0)), MoneyState::Overspent),
			std::cmp::Ordering::Equal => (En.jot_keeps(name, &slot(0)), MoneyState::NothingLeft),
			std::cmp::Ordering::Greater => (En.jot_keeps(name, &slot(0)), MoneyState::Funded),
		};
		let (before, after) = template
			.split_once(&slot(0))
			.map(|(before, after)| (before.to_owned(), after.to_owned()))
			.unwrap_or((template.clone(), String::new()));
		note.consequence = Some(Consequence {
			before,
			figure,
			after,
			state,
		});
	}

	let needs_category = !inflow && category.is_none() && !budget.categories.is_empty();
	note.primary = Some(Button {
		label: En.jot_add().into(),
		act: Act::Add(hand_over.clone()),
		reason: needs_category.then(|| En.jot_choose_category_first().into()),
	});
	note.quiet
		.push(Button::new(En.jot_open_form(), Act::Form(Some(hand_over))));
	note
}

/// How the sentence wrote its date, for a question about it.
fn entry_date_text(entry: &Entry) -> String {
	match entry.unsure {
		Some(Unsure::Date([first, _])) => {
			// Day-first is the first reading, so its day and month are the
			// first two numbers written.
			format!("{:02}/{:02}", first.day(), first.month())
		}
		_ => entry.date.to_string(),
	}
}

fn long_day(day: NaiveDate) -> String {
	format!("{} {}", ordinal(day.day()), day.format("%B"))
}

fn ordinal(day: u32) -> String {
	let suffix = match (day % 10, day % 100) {
		(1, 11) | (2, 12) | (3, 13) => "th",
		(1, _) => "st",
		(2, _) => "nd",
		(3, _) => "rd",
		_ => "th",
	};
	format!("{day}{suffix}")
}

/// A placeholder that survives formatting, so a message's blanks can be
/// found in the sentence it makes. Private-use characters never appear in
/// the catalogue or in a name the budget gives back here.
pub(crate) fn slot(index: usize) -> String {
	format!("\u{E000}{index}\u{E001}")
}

/// Splits a message formatted with [`slot`]s into words and blanks: slot
/// `i` becomes `values[i]`, a blank when it names a field and words when
/// it does not.
pub(crate) fn pieces(template: &str, values: &[(Option<Field>, String)]) -> Vec<Piece> {
	let mut pieces = Vec::new();
	let mut rest = template;
	while let Some(start) = rest.find('\u{E000}') {
		let (words, tail) = rest.split_at(start);
		if !words.is_empty() {
			pieces.push(Piece::Words(words.to_owned()));
		}
		let tail = &tail['\u{E000}'.len_utf8()..];
		let Some(end) = tail.find('\u{E001}') else {
			break;
		};
		let index: usize = tail[..end].parse().unwrap_or(usize::MAX);
		if let Some((field, value)) = values.get(index) {
			pieces.push(match field {
				Some(field) => Piece::Blank(*field, value.clone()),
				None => Piece::Words(value.clone()),
			});
		}
		rest = &tail[end + '\u{E001}'.len_utf8()..];
	}
	if !rest.is_empty() {
		pieces.push(Piece::Words(rest.to_owned()));
	}
	// Neighbouring words read as one run.
	let mut merged: Vec<Piece> = Vec::with_capacity(pieces.len());
	for piece in pieces {
		match (merged.last_mut(), piece) {
			(Some(Piece::Words(last)), Piece::Words(next)) => last.push_str(&next),
			(_, piece) => merged.push(piece),
		}
	}
	merged
}
