//! Recurring schedules: what repeats, when it lands next and whether its
//! category has the money for it.
//!
//! A wide window shows the schedules as a table beside a month calendar,
//! with the schedule open in the inspector; a phone lists them, then the
//! calendar. The server adds each due date itself within the hour, so the
//! actions here change the plan: add or change a schedule, skip its next
//! date, pause it, delete it, or add what is due now. Each change can be
//! undone except adding what is due, which says where the transactions went
//! instead, because the server reports only how many it added.
//!
//! A change is sent once. When its reply is lost, the screen says so and
//! asks for a fresh read before anything else is sent, so nothing is ever
//! posted or skipped twice.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::FocusRequest;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::Currency;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_units;
use openbudget_money::parse_minor_units;
use openbudget_api::Account;
use openbudget_api::BudgetMonth;
use openbudget_api::Client;
use openbudget_api::CreateRecurring;
use openbudget_api::EnvelopeMonth;
use openbudget_api::Error;
use openbudget_api::RecurrenceFrequency;
use openbudget_api::RecurringField;
use openbudget_api::RecurringReference;
use openbudget_api::RecurringTransaction;
use openbudget_api::ServerException;
use openbudget_api::UpdateRecurring;
use serde_json::json;

use super::calendar::Schedule;
use crate::admission;
use crate::components::amount_pad::AmountPad;
use crate::components::amount_pad::{self};
use crate::components::budget_navigation::back_to_more;
use crate::components::calendar::DatePicker;
use crate::components::calendar::MonthGrid;
use crate::components::calendar::{self};
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::quiet_action;
use crate::components::ledger_layout::{self};
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::widths;
use crate::navigation;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::entity_today;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::session::{self};
use crate::services::tasks;
use crate::theme::*;

/// The Recurring screen. Everything it shows is in the address: the
/// calendar's month, the schedule open in the inspector and the sheet open
/// over the page.
#[derive(Route, Clone, Debug, PartialEq)]
pub struct Recurring {
	pub entity_id: String,
	/// The calendar's month as `YYYY-MM`; this month when absent.
	pub month: Option<String>,
	/// The schedule open in the inspector.
	pub id: Option<String>,
	/// `add`, or `edit` for the schedule in `id`.
	pub sheet: Option<String>,
}

impl Recurring {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			month: None,
			id: None,
			sheet: None,
		}
	}
}

const ADD: &str = "add";
const EDIT: &str = "edit";

/// What the screen read: the schedules, the accounts they post to, how many
/// are due, and this month's categories for whether each is funded.
struct Snapshot {
	schedules: Vec<Schedule>,
	schedule_index: HashMap<String, usize>,
	accounts: HashMap<String, Account>,
	due: usize,
	today: NaiveDate,
	month: Option<BudgetMonth>,
	envelope_index: HashMap<String, usize>,
	payees: Vec<RecurringReference>,
	payee_index: HashMap<String, usize>,
}

impl Snapshot {
	fn new(
		schedules: Vec<Schedule>,
		accounts: HashMap<String, Account>,
		due: usize,
		today: NaiveDate,
		month: Option<BudgetMonth>,
		payees: Vec<RecurringReference>,
	) -> Self {
		let mut schedule_index = HashMap::with_capacity(schedules.len());
		for (index, schedule) in schedules.iter().enumerate() {
			if let Some(id) = &schedule.row.id {
				schedule_index.entry(id.clone()).or_insert(index);
			}
		}
		let mut envelope_index = HashMap::new();
		if let Some(month) = &month {
			envelope_index.reserve(month.envelopes.len());
			for (index, row) in month.envelopes.iter().enumerate() {
				if let Some(id) = &row.envelope.id {
					envelope_index.entry(id.clone()).or_insert(index);
				}
			}
		}
		let mut payee_index = HashMap::with_capacity(payees.len());
		for (index, payee) in payees.iter().enumerate() {
			if let Some(id) = &payee.id {
				payee_index.entry(id.clone()).or_insert(index);
			}
		}
		Self {
			schedules,
			schedule_index,
			accounts,
			due,
			today,
			month,
			envelope_index,
			payees,
			payee_index,
		}
	}

	fn find(&self, id: &str) -> Option<&Schedule> {
		self.schedules.get(*self.schedule_index.get(id)?)
	}

	fn account(&self, schedule: &Schedule) -> Option<&Account> {
		self.accounts.get(&schedule.row.account_id)
	}

	fn envelope(&self, id: Option<&str>) -> Option<&EnvelopeMonth> {
		let index = *self.envelope_index.get(id?)?;
		self.month.as_ref()?.envelopes.get(index)
	}

	fn payee(&self, id: Option<&str>) -> Option<&str> {
		let index = *self.payee_index.get(id?)?;
		self.payees.get(index).map(|payee| payee.name.as_str())
	}

	/// The accounts a schedule can post to, by name.
	fn writable(&self) -> Vec<(&String, &Account, &'static Currency)> {
		let mut accounts: Vec<_> = self
			.accounts
			.iter()
			.filter_map(|(id, account)| Some((id, account, schedule_currency(account)?)))
			.collect();
		accounts.sort_by(|(id, account, _), (other_id, other, _)| {
			(&account.name, id).cmp(&(&other.name, other_id))
		});
		accounts
	}
}

/// The currency of an account a schedule can post to: an open account
/// whose balance comes from its transactions.
fn schedule_currency(account: &Account) -> Option<&'static Currency> {
	if account.balance_source != "transactions" || account.closed_at.is_some() {
		return None;
	}
	currency_for_code(&account.currency_code)
}

fn name(schedule: &RecurringTransaction) -> &str {
	let name = schedule.description.trim();
	if name.is_empty() {
		"No description"
	} else {
		name
	}
}

/// A category's leading emoji, which marks its schedules on the calendar.
fn emoji(name: &str) -> Option<&str> {
	let (first, _) = name.trim().split_once(' ')?;
	first
		.chars()
		.all(|character| !character.is_ascii() && !character.is_alphanumeric())
		.then_some(first)
}

pub(super) fn frequency_label(frequency: RecurrenceFrequency) -> &'static str {
	match frequency {
		RecurrenceFrequency::Daily => "Daily",
		RecurrenceFrequency::Weekly => "Weekly",
		RecurrenceFrequency::Biweekly => "Every two weeks",
		RecurrenceFrequency::Monthly => "Monthly",
		RecurrenceFrequency::Yearly => "Yearly",
	}
}

const FREQUENCIES: [RecurrenceFrequency; 5] = [
	RecurrenceFrequency::Monthly,
	RecurrenceFrequency::Weekly,
	RecurrenceFrequency::Biweekly,
	RecurrenceFrequency::Yearly,
	RecurrenceFrequency::Daily,
];

/// A schedule's amount as it is shown: no minus sign, since the column and
/// its ink say which way the money goes; money coming in is marked "+".
fn shown(schedule: &RecurringTransaction, account: Option<&Account>) -> String {
	let figure = amount(schedule, account);
	match figure.strip_prefix('-') {
		Some(out) => out.to_owned(),
		// Money moved into savings stays in the household: no "+".
		None if tops_up(schedule) => figure,
		None if schedule.amount_minor > 0 => format!("+{figure}"),
		None => figure,
	}
}

/// The ink of a schedule's shown amount: green for money coming in, and
/// the sky blue of money kept for a top-up into savings, as on the calendar.
fn shown_ink(schedule: &RecurringTransaction) -> leptoskit_skribble::Tone {
	if tops_up(schedule) {
		crate::theme::SKY.pen
	} else if schedule.amount_minor > 0 {
		FUNDED_PEN
	} else {
		INK
	}
}

/// A schedule's amount in its account's currency.
fn amount(schedule: &RecurringTransaction, account: Option<&Account>) -> String {
	account.map_or_else(
		|| "Amount unavailable".to_owned(),
		|account| {
			if currency_for_code(&account.currency_code).is_some() {
				format_minor_for_code(schedule.amount_minor, &account.currency_code)
			} else {
				format!(
					"{} {} minor units",
					schedule.amount_minor, account.currency_code
				)
			}
		},
	)
}

/// When a date lands, said from today: "Today", "In 13 days", "3 days ago".
fn when(date: NaiveDate, today: NaiveDate) -> String {
	match (date - today).num_days() {
		..=-2 => format!("{} days ago", (today - date).num_days()),
		-1 => "Yesterday".into(),
		0 => "Today".into(),
		1 => "Tomorrow".into(),
		days @ 2..=45 => format!("In {days} days"),
		days => {
			let months = (days as f64 / 30.44).round() as i64;
			format!("In {months} months")
		}
	}
}

fn day(date: NaiveDate) -> String {
	calendar::day_month(date)
}

fn full_day(date: NaiveDate) -> String {
	calendar::date_label(date)
}

fn wire(date: NaiveDate) -> String {
	calendar::wire_day(date)
}

/// Where a schedule stands, as its row and inspector say it.
enum Standing {
	/// Its next date is today or earlier and the server has not added it.
	/// The flag records whether its category already holds enough for it.
	Due { funded: bool },
	/// Its category has the money for it this month.
	Funded,
	/// Its category is short by this much this month.
	Needs(String),
	/// It already came out this month, on this date, and lands next month.
	Paid(NaiveDate),
	/// Money coming in: income to assign, or a top-up when it lands in a
	/// category, with its date when that falls in this month.
	Coming { top_up: bool, on: Option<NaiveDate> },
	/// Money out with no category: nothing sets money aside for it.
	Uncategorised,
	/// A category that is gone, or one in another currency, so funding is
	/// not compared.
	Unknown(String),
	Paused,
	Ended,
}

fn standing(snapshot: &Snapshot, schedule: &Schedule) -> Standing {
	let row = &schedule.row;
	if !row.is_active {
		return if schedule.ended() {
			Standing::Ended
		} else {
			Standing::Paused
		};
	}
	if schedule.next <= snapshot.today {
		let funded = row.amount_minor < 0
			&& snapshot
				.envelope(row.envelope_id.as_deref())
				.is_some_and(|envelope| envelope.available_minor >= row.amount_minor.saturating_neg());
		return Standing::Due { funded };
	}
	if row.amount_minor > 0 {
		// Money that lands in a category is a top-up, not income to assign;
		// the row already names the category.
		let this_month = MonthGrid::for_month(snapshot.today);
		return Standing::Coming {
			top_up: snapshot.envelope(row.envelope_id.as_deref()).is_some(),
			on: (schedule.next <= this_month.last).then_some(schedule.next),
		};
	}
	let Some(envelope) = snapshot.envelope(row.envelope_id.as_deref()) else {
		return if row.envelope_id.is_some() {
			Standing::Unknown("Category unavailable".into())
		} else {
			Standing::Uncategorised
		};
	};
	let account = snapshot.account(schedule);
	let budget = snapshot
		.month
		.as_ref()
		.map(|month| month.currency_code.as_str());
	let paid_in = account.map(|account| account.currency_code.as_str());
	if paid_in != budget {
		return Standing::Unknown(format!("Paid in {}", paid_in.unwrap_or("another currency")));
	}
	// What it takes from the category for the rest of this month: every date
	// it still lands on before the month ends, or its next one if that falls
	// later.
	let current_month = MonthGrid::for_month(snapshot.today);
	let landings = schedule.dates(snapshot.today, current_month.last).count() as i64;
	if landings == 0
		&& let Some(paid) = schedule.last_posted()
		&& paid >= current_month.first
		&& paid <= snapshot.today
	{
		// This month's has come out and the next is next month's: asking
		// this month's money for it again would count the bill twice.
		return Standing::Paid(paid);
	}
	let landings = landings.max(1);
	let need = row.amount_minor.saturating_neg().saturating_mul(landings);
	if envelope.available_minor >= need {
		Standing::Funded
	} else {
		Standing::Needs(format_minor_for_code(
			need - envelope.available_minor.max(0),
			budget.unwrap_or_default(),
		))
	}
}

impl Standing {
	fn words(&self) -> String {
		match self {
			Self::Due { .. } => "Due".into(),
			Self::Funded => "Funded".into(),
			Self::Needs(short) => format!("Needs {short}"),
			Self::Paid(date) => format!("Paid {}", day(*date)),
			Self::Uncategorised => "Pick a category".into(),
			Self::Coming { top_up: false, on: Some(on) } => format!("Arrives {}", day(*on)),
			Self::Coming { top_up: true, on: Some(on) } => format!("Tops up {}", day(*on)),
			Self::Coming { top_up: false, on: None } => "Income".into(),
			Self::Coming { top_up: true, on: None } => "Top-up".into(),
			Self::Unknown(words) => words.clone(),
			Self::Paused => "Paused".into(),
			Self::Ended => "Ended".into(),
		}
	}

	fn mark(&self, seed: i64) -> Element {
		match self {
			Self::Funded => {
				calm::money_marker(MoneyState::Funded, "Funded", "text-sm", "size-3.5", seed)
			}
			Self::Needs(short) => {
				calm::money_marker(
					MoneyState::NeedsMoney,
					&format!("Needs {short}"),
					"text-sm",
					"size-3.5",
					seed,
				)
			}
			Self::Paid(_) => {
				calm::money_marker(MoneyState::Funded, &self.words(), "text-sm", "size-3.5", seed)
			}
			Self::Due { funded } => {
				let due = View()
					.class("flex-row items-center gap-1 rounded-md border px-2 py-0.5")
					.class(tone_class("border", crate::theme::CORAL.pen))
					.class(crate::theme::BG_CORAL_WASH)
					.child(Icon::Alert.draw("size-3.5 shrink-0", crate::theme::CORAL.pen))
					.child(
						Text("Due")
							.class("text-[0.8125rem] font-bold")
							.class(crate::theme::TEXT_INK),
					);
				View()
					.class("flex-row flex-wrap items-center gap-1.5")
					.child(due)
					.children(funded.then(|| {
						View()
							.class("flex-row items-center gap-1 rounded-md border px-1.5 py-0.5")
							.class(tone_class("border", crate::theme::MINT.pen))
							.class(tone_class("bg", crate::theme::MINT.wash))
							.child(Icon::Check.draw("size-3 shrink-0", crate::theme::MINT.pen))
							.child(
								Text("Funded")
									.class("text-[0.8125rem] font-semibold")
									.class(crate::theme::TEXT_INK),
							)
					}))
			}
			Self::Uncategorised => {
				// A problem to fix, so it wears the sun chip of the other
				// things that need doing, not the grey of a plain fact.
				View()
					.class("flex-row items-center gap-1 rounded-md border px-1.5 py-0.5")
					.class(crate::theme::BORDER_SUN_PEN)
					.class(crate::theme::BG_SUN_WASH)
					.child(Icon::Alert.draw("size-3.5", INK))
					.child(Text("Pick a category").class("text-sm font-semibold"))
			}
			// Money on its way this month: a chip in the colour of money
			// coming in, as the calendar marks it.
			Self::Coming { top_up, on: Some(_) } => {
				let hue = if *top_up { crate::theme::SKY } else { crate::theme::MINT };
				View()
					.class("flex-row items-center gap-1 rounded-md border px-1.5 py-0.5")
					.class(tone_class("border", hue.pen))
					.class(tone_class("bg", hue.wash))
					.child(Icon::Recurring.draw("size-3.5 shrink-0", hue.pen))
					.child(
						Text(self.words())
							.class("text-[0.8125rem] font-semibold")
							.class(crate::theme::TEXT_INK),
					)
			}
			other => {
				Text(other.words())
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2)
			}
		}
	}
}

// ── The form ────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
	Add,
	Edit(String),
}

/// The field an error belongs beside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
	Account,
	Description,
	Amount,
	End,
	Form,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chooser {
	Account,
	Category,
	Payee,
}

#[derive(Clone, PartialEq)]
struct Draft {
	target: Option<Target>,
	account_id: Option<String>,
	description: String,
	amount: String,
	expense: bool,
	frequency: RecurrenceFrequency,
	next: Option<NaiveDate>,
	end: Option<NaiveDate>,
	payee_id: Option<String>,
	envelope_id: Option<String>,
	memo: String,
	error: Option<(Field, String)>,
	chooser: Option<Chooser>,
	details: bool,
}

impl Draft {
	fn empty() -> Self {
		Self {
			target: None,
			account_id: None,
			description: String::new(),
			amount: String::new(),
			expense: true,
			frequency: RecurrenceFrequency::Monthly,
			next: None,
			end: None,
			payee_id: None,
			envelope_id: None,
			memo: String::new(),
			error: None,
			chooser: None,
			details: false,
		}
	}

	fn add(snapshot: &Snapshot) -> Self {
		let writable = snapshot.writable();
		Self {
			target: Some(Target::Add),
			// With one account to post to, it is already chosen.
			account_id: (writable.len() == 1).then(|| writable[0].0.clone()),
			next: Some(snapshot.today),
			..Self::empty()
		}
	}

	fn edit(schedule: &Schedule, currency: &Currency) -> Self {
		let row = &schedule.row;
		Self {
			target: row.id.clone().map(Target::Edit),
			account_id: Some(row.account_id.clone()),
			description: row.description.clone(),
			amount: format_minor_units(row.amount_minor.saturating_abs(), currency.decimals),
			expense: row.amount_minor < 0,
			frequency: row.frequency,
			next: Some(schedule.next),
			end: schedule.end,
			payee_id: row.payee_id.clone(),
			envelope_id: row.envelope_id.clone(),
			memo: row.memo.clone().unwrap_or_default(),
			details: schedule.end.is_some()
				|| row.memo.as_deref().is_some_and(|memo| !memo.is_empty()),
			..Self::empty()
		}
	}

	fn prepare(&self, snapshot: &Snapshot) -> Result<Save, (Field, String)> {
		let account_id = self.account_id.as_deref().ok_or((
			Field::Account,
			"Choose the account it comes out of or goes into.".into(),
		))?;
		let currency = snapshot
			.accounts
			.get(account_id)
			.and_then(schedule_currency)
			.ok_or((
				Field::Account,
				"That account is closed or cannot take transactions. Choose another.".into(),
			))?;
		let description = self.description.trim();
		if description.is_empty() {
			return Err((
				Field::Description,
				"Name it, such as Rent or Salary.".into(),
			));
		}
		let amount = parse_minor_units(&self.amount, currency.decimals)
			.filter(|amount| (1..=MAX_SAFE_MINOR).contains(amount))
			.ok_or_else(|| {
				(
					Field::Amount,
					match currency.decimals {
						0 => format!("Enter a whole amount above zero in {}.", currency.code),
						places => {
							format!(
								"Enter an amount above zero in {}, with at most {places} decimal places.",
								currency.code
							)
						}
					},
				)
			})?;
		let amount_minor = if self.expense { -amount } else { amount };
		let next = self
			.next
			.ok_or((Field::Form, "Choose the date it next lands.".into()))?;
		if let Some(end) = self.end
			&& end < next
		{
			return Err((
				Field::End,
				format!(
					"It cannot end before it next lands on {}. Choose a later end date or remove it.",
					full_day(next)
				),
			));
		}
		let memo = self.memo.trim();

		match &self.target {
			Some(Target::Edit(id)) => {
				let original = snapshot.find(id).ok_or((
					Field::Form,
					"This schedule has gone. Close the sheet to see the schedules as they are."
						.into(),
				))?;
				let row = &original.row;
				let end = match self.end {
					Some(date) if Some(date) != original.end => RecurringField::Set(wire(date)),
					None if original.end.is_some() => RecurringField::Clear,
					_ => RecurringField::Keep,
				};
				let input = UpdateRecurring {
					description: (description != row.description).then(|| description.to_owned()),
					amount_minor: (amount_minor != row.amount_minor).then_some(amount_minor),
					frequency: (self.frequency != row.frequency).then_some(self.frequency),
					// The server may have moved the date on since the sheet opened;
					// an unchanged date is left to it.
					next_date: (next != original.next).then(|| wire(next)),
					payee: reference_change(&self.payee_id, &row.payee_id),
					envelope: reference_change(&self.envelope_id, &row.envelope_id),
					memo: (memo != row.memo.as_deref().unwrap_or_default())
						.then(|| memo.to_owned()),
					end_date: end,
				};
				if input == UpdateRecurring::default() {
					return Err((Field::Form, "Nothing has changed yet.".into()));
				}
				Ok(Save::Edit {
					id: id.clone(),
					before: Box::new(Kept::from(row)),
					input,
				})
			}
			_ => {
				Ok(Save::Add(CreateRecurring {
					account_id: account_id.to_owned(),
					description: description.to_owned(),
					amount_minor,
					frequency: self.frequency,
					next_date: wire(next),
					payee_id: self.payee_id.clone(),
					envelope_id: self.envelope_id.clone(),
					memo: (!memo.is_empty()).then(|| memo.to_owned()),
					end_date: self.end.map(wire),
				}))
			}
		}
	}

	fn error(&self, field: Field) -> Option<Element> {
		self.error
			.as_ref()
			.filter(|(at, _)| *at == field)
			.map(|(_, message)| {
				Alert(message.clone())
					.class("text-sm")
					.class(crate::theme::TEXT_OVERSPENT_PEN)
			})
	}
}

fn reference_change(value: &Option<String>, original: &Option<String>) -> RecurringField<String> {
	match value {
		_ if value == original => RecurringField::Keep,
		Some(id) => RecurringField::Set(id.clone()),
		None => RecurringField::Clear,
	}
}

enum Save {
	Add(CreateRecurring),
	Edit {
		id: String,
		before: Box<Kept>,
		input: UpdateRecurring,
	},
}

// ── Changes and their undo ──────────────────────────────────────────────

/// A schedule as it was before a change, kept to put it back.
#[derive(Clone)]
struct Kept {
	id: Option<String>,
	account_id: String,
	description: String,
	amount_minor: i64,
	frequency: RecurrenceFrequency,
	next_date: String,
	payee_id: Option<String>,
	envelope_id: Option<String>,
	memo: Option<String>,
	end_date: Option<String>,
	is_active: bool,
}

impl From<&RecurringTransaction> for Kept {
	fn from(row: &RecurringTransaction) -> Self {
		Self {
			id: row.id.clone(),
			account_id: row.account_id.clone(),
			description: row.description.clone(),
			amount_minor: row.amount_minor,
			frequency: row.frequency,
			next_date: row.next_date.clone(),
			payee_id: row.payee_id.clone(),
			envelope_id: row.envelope_id.clone(),
			memo: row.memo.clone(),
			end_date: row.end_date.clone(),
			is_active: row.is_active,
		}
	}
}

/// How to take a change back.
#[derive(Clone)]
enum Undo {
	/// Delete the schedule just added.
	Remove(String),
	/// Put an edited schedule back as it was.
	Restore(Box<Kept>),
	/// Put back the date a skip moved past.
	Unskip { id: String, date: String },
	/// Pause or resume again.
	Activate { id: String, active: bool },
	/// Add a deleted schedule again.
	Recreate(Box<Kept>),
}

/// What a finished change leaves on screen.
struct Done {
	message: String,
	undo: Option<Undo>,
	/// The schedule to open afterwards; `None` closes the inspector.
	open: Option<String>,
	/// Whether the sheet's draft was saved, so it starts afresh next time.
	saved: bool,
}

#[derive(Clone)]
struct Toast {
	message: String,
	undo: Option<Arc<Undo>>,
}

#[derive(Clone)]
enum Stage {
	Loading,
	Unavailable,
	Ready(Arc<Snapshot>),
	/// A change is on its way; the page stays as it was read.
	Saving(Arc<Snapshot>),
	/// A change's reply was lost, so whether it happened is unknown.
	Uncertain,
}

#[derive(Clone)]
struct Screen {
	navigation: Navigation,
	route: Recurring,
	session: Session,
	generation: u64,
	budget_accounts: BudgetAccounts,
	stage: RwSignal<Stage>,
	toast: RwSignal<Option<Toast>>,
	draft: RwSignal<Draft>,
	start: DatePicker,
	finish: DatePicker,
	day: RwSignal<Option<NaiveDate>>,
}

impl Screen {
	/// Whether this screen is still the one on show, for the same budget and
	/// the same signed-in account.
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.session.is_signed_in()
			&& self.stage.try_get_untracked().is_some()
			&& self.navigation.current() == AppRoute::Recurring(self.route.clone())
	}

	fn today(&self) -> NaiveDate {
		self.session
			.budget_entity(&self.route.entity_id)
			.and_then(|entity| entity_today(&entity.time_zone))
			.or_else(|| entity_today("UTC"))
			.unwrap_or_default()
	}

	fn snapshot(&self) -> Option<Arc<Snapshot>> {
		match self.stage.get_untracked() {
			Stage::Ready(snapshot) => Some(snapshot),
			_ => None,
		}
	}

	/// Whether this budget's Recurring screen is on show, whoever is signed in.
	fn here(&self) -> bool {
		self.stage.try_get_untracked().is_some()
			&& matches!(self.navigation.current(), AppRoute::Recurring(route)
				if route.entity_id == self.route.entity_id)
	}

	/// Reads the schedules. A page already on show stays while they are
	/// read again after a change; anything else is sketched in pencil.
	fn load(&self) {
		self.read(None);
	}

	/// Reads the schedules again behind a page on show, as when the person
	/// comes back to the app: the page stays, and stays as it was if the
	/// read fails or a change starts meanwhile.
	fn refresh(&self) {
		if self.route.sheet.is_none()
			&& let Some(snapshot) = self.snapshot()
		{
			self.read(Some(snapshot));
		}
	}

	fn read(&self, baseline: Option<Arc<Snapshot>>) {
		let quiet = baseline.is_some();
		if !quiet && !matches!(self.stage.get_untracked(), Stage::Saving(_)) {
			self.stage.set(Stage::Loading);
		}
		let screen = self.clone();
		let today = self.today();
		tasks::spawn(async move {
			let entity = screen.route.entity_id.clone();
			let month = today.year() * 100 + today.month() as i32;
			let result = screen
				.session
				.request(|client, token| {
					let entity = entity.clone();
					async move {
						let (rows, due, accounts, month, payees) = futures::try_join!(
							client.list_recurring(&token, &entity),
							// The due count only adds a banner: without it the
							// schedules still read, and nothing says "due".
							async {
								Ok::<_, Error>(
									client
										.count_recurring_due(&token, &entity)
										.await
										.unwrap_or(0),
								)
							},
							client.list_accounts(&token, &entity),
							// Funding is extra: without it the rows still read.
							async {
								Ok::<_, Error>(
									client.budget_month(&token, &entity, month).await.ok(),
								)
							},
							async {
								Ok::<_, Error>(
									client
										.list_payees(&token, &entity)
										.await
										.unwrap_or_default(),
								)
							},
						)?;
						if rows.iter().any(|row| row.entity_id != entity) {
							return Err(Error::InvalidPayload);
						}
						let mut schedules = rows
							.into_iter()
							.map(Schedule::parse)
							.collect::<Result<Vec<_>, _>>()?;
						// What lands next comes first; paused and ended ones last.
						schedules.sort_by(|a, b| {
							(!a.row.is_active, a.next, name(&a.row)).cmp(&(
								!b.row.is_active,
								b.next,
								name(&b.row),
							))
						});
						Ok((schedules, due, accounts, month, payees))
					}
				})
				.await;
			if !screen.here() {
				return;
			}
			if matches!(result, Err(SessionError::SignedOut)) && !screen.session.is_signed_in() {
				crate::navigation::session_ended(&screen.navigation, &screen.session, Login);
				return;
			}
			if screen.session.generation() != screen.generation {
				return;
			}
			// A mutation can finish its own reload before an older quiet read.
			// Only replace the snapshot that was on screen when this read began.
			if let Some(before) = baseline
				&& (!screen.active()
					|| !matches!(screen.stage.get_untracked(), Stage::Ready(ref current)
						if Arc::ptr_eq(current, &before)))
			{
				return;
			}
			match result {
				Ok((schedules, due, accounts, month, payees)) => {
					screen.budget_accounts.publish(accounts.clone());
					let entity = &screen.route.entity_id;
					let accounts = accounts
						.into_iter()
						.filter(|account| account.entity_id == *entity)
						.filter_map(|account| Some((account.id.clone()?, account)))
						.collect();
					let payees = payees
						.into_iter()
						.filter(|payee| payee.entity_id == *entity && payee.id.is_some())
						.collect();
					screen.stage.set(Stage::Ready(Arc::new(Snapshot::new(
						schedules,
						accounts,
						due,
						today,
						month.filter(|month| month.entity_id == *entity),
						payees,
					))));
				}
				Err(_) if quiet => {}
				Err(_) => screen.stage.set(Stage::Unavailable),
			}
		});
	}

	/// The route with `edit` applied, for the schedule or sheet to open.
	fn current(&self) -> Recurring {
		match self.navigation.current() {
			AppRoute::Recurring(route) if route.entity_id == self.route.entity_id => route,
			_ => self.route.clone(),
		}
	}

	fn open(&self, id: Option<String>) {
		self.navigation.replace(Recurring {
			id,
			sheet: None,
			..self.current()
		});
	}

	fn open_sheet(&self, target: Target) {
		let Some(snapshot) = self.snapshot() else {
			return;
		};
		self.prepare_draft(&snapshot, &target);
		let route = self.current();
		self.navigation.navigate(match target {
			Target::Add => {
				Recurring {
					sheet: Some(ADD.into()),
					..route
				}
			}
			Target::Edit(id) => {
				Recurring {
					id: Some(id),
					sheet: Some(EDIT.into()),
					..route
				}
			}
		});
	}

	/// Starts the draft for `target`, unless it is already the draft: a
	/// sheet closed and opened again keeps what was typed.
	fn prepare_draft(&self, snapshot: &Snapshot, target: &Target) {
		if self
			.draft
			.with_untracked(|draft| draft.target.as_ref() == Some(target))
		{
			return;
		}
		let draft = match target {
			Target::Add => Draft::add(snapshot),
			Target::Edit(id) => {
				let Some(draft) = snapshot.find(id).and_then(|schedule| {
					let currency = snapshot.account(schedule).and_then(schedule_currency)?;
					Some(Draft::edit(schedule, currency))
				}) else {
					return;
				};
				draft
			}
		};
		self.draft.set(draft);
	}

	fn close_sheet(&self) {
		let route = self.current();
		if route.sheet.is_none() {
			return;
		}
		self.start.dismiss();
		self.finish.dismiss();
		self.draft.update(|draft| {
			draft.chooser = None;
			draft.error = None;
		});
		navigation::return_to(
			&self.navigation,
			Recurring {
				sheet: None,
				..route
			},
		);
	}

	fn change(&self, edit: impl FnOnce(&mut Draft)) {
		self.draft.update(|draft| {
			edit(draft);
			draft.error = None;
		});
	}

	fn save(&self) {
		let Stage::Ready(snapshot) = self.stage.get_untracked() else {
			return;
		};
		let save = match self.draft.get_untracked().prepare(&snapshot) {
			Ok(save) => save,
			Err(error) => {
				self.draft.update(|draft| draft.error = Some(error));
				return;
			}
		};
		let entity = self.route.entity_id.clone();
		let code = self
			.draft
			.with_untracked(|draft| draft.account_id.clone())
			.and_then(|id| snapshot.accounts.get(&id))
			.map(|account| account.currency_code.clone())
			.unwrap_or_default();
		self.mutate(Mutation::Schedule, move |client, token| async move {
			match save {
				Save::Add(input) => {
					let created = client.create_recurring(&token, &input).await?;
					let id = created
						.id
						.clone()
						.filter(|id| !id.is_empty())
						.ok_or(Error::InvalidPayload)?;
					if created.entity_id != entity || created.account_id != input.account_id {
						return Err(Error::InvalidPayload);
					}
					let first = super::calendar::wire_date(&created.next_date)?;
					Ok(Done {
						message: format!(
							"Added {}: {} {}, first on {}.",
							name(&created),
							format_minor_for_code(created.amount_minor, &code),
							frequency_label(created.frequency).to_lowercase(),
							full_day(first),
						),
						undo: Some(Undo::Remove(id.clone())),
						open: Some(id),
						saved: true,
					})
				}
				Save::Edit { id, before, input } => {
					let updated = client.update_recurring(&token, &id, &input).await?;
					if updated.id.as_ref() != Some(&id) || updated.entity_id != entity {
						return Err(Error::InvalidPayload);
					}
					Ok(Done {
						message: format!(
							"Saved {}: {} {}.",
							name(&updated),
							format_minor_for_code(updated.amount_minor, &code),
							frequency_label(updated.frequency).to_lowercase(),
						),
						undo: Some(Undo::Restore(before)),
						open: Some(id),
						saved: true,
					})
				}
			}
		});
	}

	fn post_due(&self) {
		let entity = self.route.entity_id.clone();
		let open = self.current().id;
		self.mutate(Mutation::PostDue, move |client, token| async move {
			let posted = client.post_recurring_due(&token, &entity).await?;
			Ok(Done {
					message: match posted {
						0 => "Nothing needed adding: the due dates were already in.".into(),
						1 => {
							"Added 1 transaction to its account. To take it back, delete it in Accounts."
								.into()
						}
						count => {
							format!(
								"Added {count} transactions to their accounts. To take one back, delete it in Accounts."
							)
						}
					},
					undo: None,
					open,
					saved: false,
				})
		});
	}

	fn skip(&self, schedule: &Schedule) {
		let Some(id) = schedule.row.id.clone() else {
			return;
		};
		let date = schedule.row.next_date.clone();
		let skipped = schedule.next;
		let label = name(&schedule.row).to_owned();
		let entity = self.route.entity_id.clone();
		self.mutate(Mutation::Schedule, move |client, token| async move {
			let updated = client.skip_recurring_occurrence(&token, &id, &date).await?;
			if updated.id.as_ref() != Some(&id) || updated.entity_id != entity {
				return Err(Error::InvalidPayload);
			}
			let next = super::calendar::wire_date(&updated.next_date)?;
			Ok(Done {
				message: if updated.is_active {
					format!(
						"Skipped {label} on {}. Next is {}.",
						day(skipped),
						day(next)
					)
				} else {
					format!(
						"Skipped {label} on {}. That was its last date, so it has ended.",
						day(skipped)
					)
				},
				undo: Some(Undo::Unskip {
					id: id.clone(),
					date,
				}),
				open: Some(id),
				saved: false,
			})
		});
	}

	fn set_active(&self, schedule: &Schedule, active: bool) {
		let Some(id) = schedule.row.id.clone() else {
			return;
		};
		let label = name(&schedule.row).to_owned();
		let entity = self.route.entity_id.clone();
		let missed = active && schedule.next <= self.today();
		self.mutate(Mutation::Schedule, move |client, token| async move {
			let updated = set_active(&client, &token, &id, active).await?;
			if updated.entity_id != entity {
				return Err(Error::InvalidPayload);
			}
			Ok(Done {
				message: match (active, missed) {
					(false, _) => {
						format!("Paused {label}. Nothing is added until you resume it.")
					}
					(true, true) => {
						format!("Resumed {label}. The dates it missed are added within the hour.")
					}
					(true, false) => format!("Resumed {label}."),
				},
				undo: Some(Undo::Activate {
					id: id.clone(),
					active: !active,
				}),
				open: Some(id),
				saved: false,
			})
		});
	}

	fn delete(&self, schedule: &Schedule) {
		let Some(id) = schedule.row.id.clone() else {
			return;
		};
		let before = Box::new(Kept::from(&schedule.row));
		let entity = self.route.entity_id.clone();
		self.mutate(Mutation::Schedule, move |client, token| async move {
			let deleted: RecurringTransaction = client
				.call(
					"recurringTransaction",
					"delete",
					&json!({"recurringTransactionId": id}),
					Some(&token),
				)
				.await?;
			if deleted.id.as_ref() != Some(&id) || deleted.entity_id != entity {
				return Err(Error::InvalidPayload);
			}
			Ok(Done {
				message: format!(
					"Deleted {}. What it already added stays in Accounts.",
					name(&deleted)
				),
				undo: Some(Undo::Recreate(before)),
				open: None,
				saved: false,
			})
		});
	}

	fn undo(&self, undo: Arc<Undo>) {
		let screen = self.clone();
		self.mutate(Mutation::Schedule, move |client, token| {
			async move {
				let entity = &screen.route.entity_id;
				let (message, open) = match undo.as_ref() {
					Undo::Remove(id) => {
						let removed: RecurringTransaction = client
							.call(
								"recurringTransaction",
								"delete",
								&json!({"recurringTransactionId": id}),
								Some(&token),
							)
							.await?;
						if removed.id.as_ref() != Some(id) || &removed.entity_id != entity {
							return Err(Error::InvalidPayload);
						}
						(format!("Removed {} again.", name(&removed)), None)
					}
					Undo::Restore(before) => {
						let id = before.id.clone().ok_or(Error::InvalidPayload)?;
						let input = UpdateRecurring {
							description: Some(before.description.clone()),
							amount_minor: Some(before.amount_minor),
							frequency: Some(before.frequency),
							next_date: Some(before.next_date.clone()),
							payee: before
								.payee_id
								.clone()
								.map_or(RecurringField::Clear, RecurringField::Set),
							envelope: before
								.envelope_id
								.clone()
								.map_or(RecurringField::Clear, RecurringField::Set),
							memo: Some(before.memo.clone().unwrap_or_default()),
							end_date: before
								.end_date
								.clone()
								.map_or(RecurringField::Clear, RecurringField::Set),
						};
						let restored = client.update_recurring(&token, &id, &input).await?;
						if restored.id.as_ref() != Some(&id) || &restored.entity_id != entity {
							return Err(Error::InvalidPayload);
						}
						(format!("Put {} back as it was.", name(&restored)), Some(id))
					}
					Undo::Unskip { id, date } => {
						let restored: RecurringTransaction = client
							.call(
								"recurringTransaction",
								"update",
								&json!({"recurringTransactionId": id, "nextDate": date, "isActive": true}),
								Some(&token),
							)
							.await?;
						if restored.id.as_ref() != Some(id) || &restored.entity_id != entity {
							return Err(Error::InvalidPayload);
						}
						let next = super::calendar::wire_date(&restored.next_date)?;
						(
							format!("{} lands on {} again.", name(&restored), day(next)),
							Some(id.clone()),
						)
					}
					Undo::Activate { id, active } => {
						let restored = set_active(&client, &token, id, *active).await?;
						if &restored.entity_id != entity {
							return Err(Error::InvalidPayload);
						}
						(
							format!(
								"{} is {} again.",
								name(&restored),
								if *active { "running" } else { "paused" }
							),
							Some(id.clone()),
						)
					}
					Undo::Recreate(before) => {
						let created = client
							.create_recurring(
								&token,
								&CreateRecurring {
									account_id: before.account_id.clone(),
									description: before.description.clone(),
									amount_minor: before.amount_minor,
									frequency: before.frequency,
									next_date: before.next_date.clone(),
									payee_id: before.payee_id.clone(),
									envelope_id: before.envelope_id.clone(),
									memo: before.memo.clone(),
									end_date: before.end_date.clone(),
								},
							)
							.await?;
						let id = created
							.id
							.clone()
							.filter(|id| !id.is_empty())
							.ok_or(Error::InvalidPayload)?;
						if &created.entity_id != entity || created.account_id != before.account_id {
							return Err(Error::InvalidPayload);
						}
						if !before.is_active {
							// Creation already succeeded. Even a refusal of the second
							// write is a partial outcome, never a refused undo.
							if !screen.active() {
								return Err(Error::InvalidPayload);
							}
							let paused = set_active(&client, &token, &id, false)
								.await
								.map_err(|_| Error::InvalidPayload)?;
							if &paused.entity_id != entity {
								return Err(Error::InvalidPayload);
							}
						}
						(format!("Brought back {}.", name(&created)), Some(id))
					}
				};
				Ok(Done {
					message,
					undo: None,
					open,
					saved: false,
				})
			}
		});
	}

	/// Sends a change once. Its reply opens what it names and reads the
	/// schedules again; a lost reply asks for a fresh read before anything
	/// else is sent.
	#[inline]
	fn mutate<F, Fut>(&self, mutation: Mutation, operation: F)
	where
		F: FnOnce(Client, String) -> Fut + 'static,
		Fut: Future<Output = Result<Done, Error>> + 'static,
	{
		self.mutate_boxed(
			mutation,
			Box::new(move |client, token| Box::pin(operation(client, token))),
		);
	}

	#[inline(never)]
	fn mutate_boxed(&self, mutation: Mutation, operation: MutationOp) {
		if !self.active() {
			return;
		}
		let Stage::Ready(snapshot) = self.stage.get_untracked() else {
			return;
		};
		let draft = self.draft.get_untracked();
		let check = admission::check();
		self.stage.set(Stage::Saving(snapshot.clone()));
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = match check {
				Some(check) => check.await,
				None => Ok(admission::Permit::disabled()),
			};
			// Month, selection and sheet share the budget's stage signal. A
			// different address must not dispatch the old screen's operation.
			let owns = || {
				screen.session.generation() == screen.generation
					&& screen.here()
					&& matches!(screen.stage.try_get_untracked(), Some(Stage::Saving(ref current))
						if Arc::ptr_eq(current, &snapshot))
			};
			let still_ours = owns();
			if !still_ours || !screen.active() || screen.draft.get_untracked() != draft {
				if still_ours {
					screen.stage.set(Stage::Ready(snapshot));
				}
				if let Ok(unused) = answer {
					unused.settle().await;
				}
				return;
			}
			let permit = match answer {
				Ok(permit) => permit,
				Err(message) => {
					screen.stage.set(Stage::Ready(snapshot));
					if screen.route.sheet.is_some() {
						screen.draft.update(|draft| {
							draft.error = Some((Field::Form, message.into()));
						});
					} else {
						screen.toast.set(Some(Toast {
							message: message.into(),
							undo: None,
						}));
					}
					return;
				}
			};
			screen.toast.set(None);
			let mut dispatched = false;
			let result = screen
				.session
				.request_once(screen.generation, |client, token| {
					dispatched = true;
					operation(client, token)
				})
				.await;
			let settle = !dispatched || mutation.definitive(&result);
			if owns() {
				if screen.active() && screen.draft.get_untracked() == draft {
					screen.finish_mutation(result);
				} else if result.is_ok() {
					// Keep the new selection and any edits. Only refresh the list.
					screen.load();
				} else {
					screen.stage.set(Stage::Uncertain);
				}
			}
			if settle {
				permit.settle().await;
			}
		});
	}

	fn finish_mutation(&self, result: Result<Done, SessionError>) {
		match result {
			Ok(done) => {
				self.toast.set(Some(Toast {
					message: done.message,
					undo: done.undo.map(Arc::new),
				}));
				if done.saved {
					self.draft.set(Draft::empty());
					self.start.dismiss();
					self.finish.dismiss();
				}
				let route = self.current();
				let after = Recurring {
					id: done.open,
					sheet: None,
					..route.clone()
				};
				if route.sheet.is_some() {
					navigation::return_to(&self.navigation, after);
				} else {
					self.navigation.replace(after);
				}
				self.load();
			}
			Err(_) => self.stage.set(Stage::Uncertain),
		}
	}
}

type MutationFuture = Pin<Box<dyn Future<Output = Result<Done, Error>>>>;
type MutationOp = Box<dyn FnOnce(Client, String) -> MutationFuture>;

enum Mutation {
	Schedule,
	PostDue,
}

impl Mutation {
	fn definitive(self, result: &Result<Done, SessionError>) -> bool {
		match result {
			Ok(_) | Err(SessionError::Request(Error::Server { status: 401, .. })) => true,
			// postDue commits each occurrence separately. After authentication,
			// even a validation or access error can follow earlier writes.
			Err(_) if matches!(self, Self::PostDue) => false,
			Err(SessionError::Request(Error::Server { status: 403, .. })) => true,
			Err(SessionError::Request(Error::Server {
				status: 400,
				exception: Some(ServerException::Validation),
			})) => true,
			_ => false,
		}
	}
}

async fn set_active(
	client: &Client,
	token: &str,
	id: &str,
	active: bool,
) -> Result<RecurringTransaction, Error> {
	let updated: RecurringTransaction = client
		.call(
			"recurringTransaction",
			"update",
			&json!({"recurringTransactionId": id, "isActive": active}),
			Some(token),
		)
		.await?;
	if updated.id.as_deref() != Some(id) || updated.is_active != active {
		return Err(Error::InvalidPayload);
	}
	Ok(updated)
}

// ── Rows ────────────────────────────────────────────────────────────────

/// Lower-cases a phrase's first letter to sit mid-sentence, leaving the
/// rest alone so "Paid in USD" keeps its currency code.
fn lower_first(phrase: &str) -> String {
	let mut characters = phrase.chars();
	characters.next().map_or_else(String::new, |first| {
		first.to_lowercase().chain(characters).collect()
	})
}

/// What a row says aloud, in one sentence.
fn spoken(
	schedule: &Schedule,
	account: Option<&Account>,
	state: &Standing,
	when_text: &str,
) -> String {
	let row = &schedule.row;
	let figure = amount(row, account);
	let next = if row.is_active {
		format!("next {}, {}", full_day(schedule.next), lower_first(when_text))
	} else {
		lower_first(&state.words())
	};
	let mut words = format!(
		"{}, {} {}, {next}",
		name(row),
		calm::spoken_amount(&figure),
		frequency_label(row.frequency).to_lowercase(),
	);
	if row.is_active && !matches!(state, Standing::Due { .. }) {
		words.push_str(&format!(", {}", lower_first(&state.words())));
	}
	words
}

/// The line under a schedule's name: its account, category and payee (skipping
/// the payee when the schedule name already includes it).
fn where_line(snapshot: &Snapshot, schedule: &Schedule) -> String {
	let row = &schedule.row;
	let title_lower = name(row).to_lowercase();
	let mut parts = vec![
		snapshot
			.account(schedule)
			.map_or("Account unavailable", |account| account.name.as_str())
			.to_owned(),
	];
	if let Some(envelope) = snapshot.envelope(row.envelope_id.as_deref()) {
		parts.push(envelope.envelope.name.clone());
	}
	if let Some(payee) = snapshot.payee(row.payee_id.as_deref())
		&& !title_lower.contains(&payee.to_lowercase())
	{
		parts.push(payee.to_owned());
	}
	parts.join(" · ")
}

fn row(
	screen: &Screen,
	snapshot: &Snapshot,
	schedule: &Schedule,
	wide: bool,
	open: bool,
	index: usize,
) -> Element {
	let record = &schedule.row;
	let Some(id) = record.id.clone() else {
		return View();
	};
	let account = snapshot.account(schedule);
	let state = standing(snapshot, schedule);
	let quiet = !record.is_active;
	let due_now = record.is_active && schedule.next <= snapshot.today;
	let target = Recurring {
		id: Some(id),
		sheet: None,
		..screen.current()
	};
	let when_text = if record.is_active {
		when(schedule.next, snapshot.today)
	} else {
		String::new()
	};
	let title = View()
		.class("min-w-0 flex-1 gap-0.5")
		.child(calm::one_line(
			name(record).to_owned(),
			calm::Line::Body,
			"font-semibold",
		))
		.child(calm::one_line(
			where_line(snapshot, schedule),
			calm::Line::Small,
			"",
		));
	let figure_text = Text(shown(record, account))
		.class(FIGURES)
		.class("shrink-0 text-base")
		.class(tone_class("text", if quiet { INK_3 } else { shown_ink(record) }));
	let mut link = screen
		.navigation
		.link_replace(target, spoken(schedule, account, &state, &when_text))
		.role(Role::Link)
		.test_id("recurring-row")
		.class("relative min-h-14 flex-row items-center gap-3 rounded-lg px-2 py-2")
		.class(crate::theme::HOVER_BG_MIST)
		.child(calm::row_rule(Rule::Light));
	if open {
		link = link.class(crate::theme::BG_SELECT);
	}
	let link = if wide {
		// How often rides under the next date, which leaves the schedule's
		// own name and account the room to be read whole.
		let often = if when_text.is_empty() {
			frequency_label(record.frequency).to_owned()
		} else {
			format!("{} · {}", frequency_label(record.frequency), when_text)
		};
		let next = View()
			.class("w-44 shrink-0 gap-0.5")
			.child(
				Text(if record.is_active {
					full_day(schedule.next)
				} else {
					"—".into()
				})
				.class(if due_now { "text-sm font-bold" } else { "text-sm" })
				.class(if due_now {
					crate::theme::TEXT_SUN_PEN
				} else {
					""
				}),
			)
			.child(
				Text(often)
					.class(if due_now {
						"text-[0.8125rem] font-semibold"
					} else {
						"text-[0.8125rem]"
					})
					.class(tone_class("text", if due_now { SUN.pen } else { INK_2 })),
			);
		link.child(title)
			.child(next)
			.child(
				View()
					.class("w-44 shrink-0 items-start")
					.child(state.mark(40 + index as i64)),
			)
			.child(View().class("w-28 shrink-0 items-end pr-1").child(figure_text))
	} else {
		let line = if record.is_active {
			format!(
				"{} · {} · {}",
				day(schedule.next),
				frequency_label(record.frequency),
				when_text
			)
		} else {
			frequency_label(record.frequency).to_owned()
		};
		link.child(
			View()
				.class("min-w-0 flex-1 gap-1")
				.child(
					View()
						.class("flex-row items-center gap-3")
						.child(title)
						.child(figure_text),
				)
				.child(
					View()
						.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1")
						.child(
							Text(line)
								.class(if due_now { "text-sm font-semibold" } else { "text-sm" })
								.class(tone_class("text", if due_now { SUN.pen } else { INK_2 })),
						)
						.child(state.mark(40 + index as i64)),
				),
		)
	};
	View().role(Role::ListItem).child(link)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
	All,
	Out,
	In,
	/// Money moved into one of the budget's own categories each time.
	TopUps,
}

/// Money a schedule moves into one of the budget's own categories, such as a
/// monthly top-up of savings: neither income to assign nor spending.
/// A day's total on the calendar: exact below a thousand, whole units
/// below ten thousand (£1,960, never "£2.0k" for a salary), then the short
/// form with a "k".
fn day_figure(minor: i128, currency: &str) -> String {
	let scale = 10_i128.pow(u32::from(openbudget_money::currency_decimals_for_code(currency)));
	if minor.abs() < 1_000 * scale || minor.abs() >= 10_000 * scale {
		return crate::components::charts::short_figure(minor, currency);
	}
	let whole = (minor.abs() + scale / 2) / scale * scale;
	let exact = openbudget_money::format_minor_total_for_code(whole, currency);
	let trimmed = match exact.rfind('.') {
		Some(dot) => exact[..dot].to_owned(),
		None => exact,
	};
	if minor < 0 { format!("-{trimmed}") } else { trimmed }
}

fn tops_up(row: &RecurringTransaction) -> bool {
	row.amount_minor > 0 && row.envelope_id.is_some()
}

impl Filter {
	fn includes(self, schedule: &Schedule) -> bool {
		match self {
			Self::All => true,
			Self::Out => schedule.row.amount_minor < 0,
			Self::In => schedule.row.amount_minor > 0 && !tops_up(&schedule.row),
			Self::TopUps => tops_up(&schedule.row),
		}
	}

	fn label(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Out => "Going out",
			Self::In => "Coming in",
			Self::TopUps => "Top-ups",
		}
	}
}

fn schedules(
	screen: &Screen,
	snapshot: &Snapshot,
	filter: RwSignal<Filter>,
	wide: bool,
) -> Element {
	let chosen = filter.get();
	let open = screen.current().id;
	let (mut out_count, mut in_count, mut top_up_count) = (0_usize, 0_usize, 0_usize);
	for schedule in &snapshot.schedules {
		if schedule.row.amount_minor < 0 {
			out_count += 1;
		} else if tops_up(&schedule.row) {
			top_up_count += 1;
		} else if schedule.row.amount_minor > 0 {
			in_count += 1;
		}
	}
	let chips = View()
		.role(Role::Group)
		.aria_label("Show")
		.class("flex-row flex-wrap items-center gap-2")
		// Every schedule falls under one chip besides All, so the counts add
		// up; top-ups get theirs only when there are some.
		.children(
			[
				(Filter::All, snapshot.schedules.len()),
				(Filter::Out, out_count),
				(Filter::In, in_count),
				(Filter::TopUps, top_up_count),
			]
			.into_iter()
			.filter_map(|(choice, count)| {
				if choice == Filter::TopUps && count == 0 && chosen != Filter::TopUps {
					return None;
				}
				Some(
					chip(
						&format!("{} · {count}", choice.label()),
						format!("{}, {count}", choice.label()),
						choice == chosen,
						None,
					)
					.on_press(move || filter.set(choice)),
				)
			}),
		);
	let rows: Vec<_> = snapshot
		.schedules
		.iter()
		.enumerate()
		.filter(|(_, schedule)| chosen.includes(schedule))
		.map(|(index, schedule)| {
			let here = open.is_some() && schedule.row.id == open;
			row(screen, snapshot, schedule, wide, here, index)
		})
		.collect();
	let list = if rows.is_empty() {
		Text(match chosen {
			Filter::In => "Nothing comes in on a schedule yet.",
			_ => "Nothing goes out on a schedule yet.",
		})
		.class("py-3 text-base")
	} else {
		let header = wide.then(|| {
			View()
				.role(Role::Row)
				.aria_hidden(true)
				.class("relative min-h-9 flex-row items-center gap-3 rounded-md px-2")
				.class(crate::theme::BG_MIST)
				.child(ledger_layout::column("Schedule", "min-w-0 flex-1", false))
				.child(ledger_layout::column("Next", "w-44 shrink-0", false))
				.child(ledger_layout::column("This month", "w-44 shrink-0", false))
				.child(ledger_layout::column("Amount", "w-28 shrink-0", true))
		});
		View().class("w-full").children(header).child(
			View()
				.role(Role::List)
				.aria_label("Schedules")
				.test_id("recurring-list")
				.class("w-full")
				.children(rows),
		)
	};
	View()
		.class("w-full min-w-0 gap-3")
		.child(chips)
		.child(list)
}

// ── The calendar ────────────────────────────────────────────────────────

fn month_of(route: &Recurring, today: NaiveDate) -> NaiveDate {
	route
		.month
		.as_deref()
		.and_then(calendar::parse_year_month)
		.filter(|month| (1900..=9998).contains(&month.year()))
		.unwrap_or_else(|| today.with_day(1).unwrap_or(today))
}

fn calendar_day_label(
	date: NaiveDate,
	snapshot: &Snapshot,
	landing: &[&Schedule],
	settled: &[&Schedule],
) -> String {
	let mut label = calendar::weekday_day_month(date);
	if landing.is_empty() && settled.is_empty() {
		label.push_str(", nothing scheduled");
		return label;
	}
	label.push_str(": ");
	let mut first = true;
	for schedule in landing {
		if !first {
			label.push_str(", ");
		}
		first = false;
		let spoken = calm::spoken_amount(&amount(&schedule.row, snapshot.account(schedule)));
		label.push_str(name(&schedule.row));
		label.push(' ');
		label.push_str(&spoken);
	}
	for schedule in settled {
		if !first {
			label.push_str(", ");
		}
		first = false;
		label.push_str(name(&schedule.row));
		label.push_str(" paid");
	}
	label
}

fn calendar_day_cell(
	screen: &Screen,
	snapshot: &Snapshot,
	date: NaiveDate,
	landing: &[&Schedule],
	settled: &[&Schedule],
	currency: &str,
	selected: bool,
	cell_height: &str,
) -> Element {
	let label = calendar_day_label(date, snapshot, landing, settled);
	let today = date == snapshot.today;
	let past = date < snapshot.today;
	let marks = landing.iter().take(3).map(|schedule| {
		match snapshot
			.envelope(schedule.row.envelope_id.as_deref())
			.and_then(|envelope| emoji(&envelope.envelope.name))
		{
			Some(icon) => Text(icon.to_owned()).class("text-[0.8125rem] leading-4"),
			None => Icon::Recurring.draw(
				"size-3",
				if tops_up(&schedule.row) {
					INK_2
				} else if schedule.row.amount_minor > 0 {
					crate::theme::MINT.pen
				} else {
					crate::theme::CORAL.pen
				},
			),
		}
	});
	// The day's net, short and signed: money in in mint, out in coral,
	// transfers to savings in sky blue.
	let (mut has_counted, mut net, mut moved) = (false, 0_i128, 0_i128);
	for schedule in landing {
		let minor = i128::from(schedule.row.amount_minor);
		if tops_up(&schedule.row) {
			moved += minor.abs();
		} else {
			has_counted = true;
			net += minor;
		}
	}
	let total = (!currency.is_empty() && (has_counted || moved > 0)).then(|| {
		let (figure, hue) = if !has_counted {
			(moved, crate::theme::SKY.pen)
		} else if net > 0 {
			(net, crate::theme::MINT.pen)
		} else {
			(net.abs(), crate::theme::CORAL.pen)
		};
		Text(day_figure(figure, currency))
			.aria_hidden(true)
			.class(FIGURES)
			.class("text-[0.8125rem] leading-4 font-semibold")
			.class(tone_class("text", hue))
	});
	let ticks = settled
		.iter()
		.take(3usize.saturating_sub(landing.len()))
		.map(|_| Icon::Check.draw("size-3", INK_3));
	let more = (landing.len() + settled.len() > 3).then(|| {
		Text(format!("+{}", landing.len() + settled.len() - 3))
			.class("text-[0.8125rem] leading-4")
			.class(crate::theme::TEXT_INK_2)
	});
	let mut cell = Pressable(label)
		.aria_pressed(selected)
		.class("min-w-0 flex-1 items-center gap-1 rounded-lg py-1.5")
		.class(cell_height)
		.class(crate::theme::HOVER_BG_MIST)
		.child(
			View()
				.class("size-7 items-center justify-center rounded-md")
				.class(if today { "border-2" } else { "" })
				.class(if today { tone_class("bg", SKY.wash) } else { String::new() })
				.class(crate::theme::BORDER_BALLPOINT)
				.child(
					Text(date.day().to_string())
						.class(FIGURES)
						.class("text-sm")
						.class(if today { "font-bold" } else { "" })
						.class(tone_class(
							"text",
							if today { BALLPOINT } else if past { INK_3 } else { INK },
						)),
				),
		)
		.child(
			View()
				.aria_hidden(true)
				.class("flex-row flex-wrap items-center justify-center gap-1 pt-0.5")
				.children(marks)
				.children(ticks)
				.children(more),
		)
		.children(total)
		.on_press({
			let day = screen.day;
			move || day.set((!selected).then_some(date))
		});
	if selected {
		cell = cell.class(crate::theme::BG_SELECT);
	}
	cell
}

fn calendar(screen: &Screen, snapshot: &Snapshot, wide: bool) -> Element {
	let route = screen.current();
	let grid_math = MonthGrid::for_month(month_of(&route, snapshot.today));
	let month = grid_math.first;
	let mut days: Vec<Vec<&Schedule>> = vec![Vec::new(); grid_math.days as usize];
	// What already came out this month stays on its day, ticked, so the
	// month's bills do not vanish from the calendar once they are paid.
	let mut paid: Vec<Vec<&Schedule>> = vec![Vec::new(); grid_math.days as usize];
	let (mut out_total, mut in_total) = (0_i64, 0_i64);
	let mut tally = |schedule: &Schedule| {
		if !tops_up(&schedule.row) {
			let minor = schedule.row.amount_minor;
			if minor < 0 {
				out_total = out_total.saturating_add(minor.saturating_neg());
			} else {
				in_total = in_total.saturating_add(minor);
			}
		}
	};
	for schedule in snapshot.schedules.iter().filter(|s| s.row.is_active) {
		for date in schedule.dates(grid_math.first, grid_math.last) {
			days[date.day0() as usize].push(schedule);
			tally(schedule);
		}
		if let Some(date) = schedule.last_posted()
			&& date >= grid_math.first
			&& date <= grid_math.last
			&& date <= snapshot.today
		{
			paid[date.day0() as usize].push(schedule);
			tally(schedule);
		}
	}
	let step = |by: i32| {
		let target = grid_math
			.step(by)
			.filter(|date| (1900..=9998).contains(&date.year()));
		let navigation = screen.navigation.clone();
		let route = route.clone();
		let (label, icon) = if by < 0 {
			("Earlier month", Icon::Left)
		} else {
			("Later month", Icon::Right)
		};
		icon_button(label, icon)
			.unavailable(target.is_none().then_some("That is as far as the calendar goes."))
			.on_press(move || {
				if let Some(target) = target {
					navigation.replace(Recurring {
						month: Some(calendar::year_month(target)),
						..route.clone()
					});
				}
			})
	};
	let month_title = calendar::month_year(month);
	let this_month = month == snapshot.today.with_day(1).unwrap_or(snapshot.today);
	let header = View()
		.class("min-h-11 flex-row items-center justify-between gap-2")
		.child(calm::section_heading(&month_title))
		.child(
			View()
				.class("flex-row items-center")
				.children((!this_month).then(|| {
					let navigation = screen.navigation.clone();
					let route = route.clone();
					quiet_action("This month", Icon::Circle).on_press(move || {
						navigation.replace(Recurring {
							month: None,
							..route.clone()
						})
					})
				}))
				.child(step(-1))
				.child(step(1)),
		);
	let chosen = screen
		.day
		.get()
		.filter(|date| date.with_day(1) == Some(month));
	let cell_height = if wide { "min-h-[4.5rem]" } else { "min-h-12" };
	let empty_class = if wide {
		"min-w-0 flex-1 min-h-[4.5rem]"
	} else {
		"min-w-0 flex-1 min-h-12"
	};
	let currency = snapshot
		.month
		.as_ref()
		.map_or("", |budget| budget.currency_code.as_str());
	let weekdays = calendar::weekday_header(
		"min-w-0 flex-1 items-center py-1.5",
		"text-[0.8125rem] font-bold",
		Some(INK_2),
	);
	let grid = View()
		.role(Role::Group)
		.aria_label(format!("{month_title} calendar"))
		.test_id("recurring-calendar")
		.class("w-full gap-1 rounded-xl border-2 p-2 min-[600px]:p-3")
		.class(crate::theme::BORDER_RULE)
		.class(crate::theme::BG_PAPER)
		.child(weekdays)
		.child(calm::rule(Rule::Light))
		.children(grid_math.rows("w-full flex-row gap-1", empty_class, |date| {
			let index = date.day0() as usize;
			calendar_day_cell(
				screen,
				snapshot,
				date,
				&days[index],
				&paid[index],
				currency,
				chosen == Some(date),
				cell_height,
			)
		}));
	let detail = match chosen {
		None => {
			Text("Choose a day to see what lands on it.")
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2)
		}
		Some(date) => {
			let landing = &days[date.day0() as usize];
			let settled = &paid[date.day0() as usize];
			View()
				.class("gap-1")
				.child(Heading(3, calendar::weekday_day_month(date)).class("text-base font-bold"))
				.children((landing.is_empty() && settled.is_empty()).then(|| {
					Text("Nothing lands on this day.")
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2)
				}))
				.children(
					landing
						.iter()
						.map(|schedule| (schedule, false))
						.chain(settled.iter().map(|schedule| (schedule, true)))
						.filter_map(|(schedule, done)| {
							let id = schedule.row.id.clone()?;
							let account = snapshot.account(schedule);
							let figure = amount(&schedule.row, account);
							Some(
								screen
									.navigation
									.link_replace(
										Recurring {
											id: Some(id),
											sheet: None,
											..route.clone()
										},
										format!(
											"{}, {}{}",
											name(&schedule.row),
											calm::spoken_amount(&figure),
											if done { ", paid" } else { "" }
										),
									)
									.role(Role::Link)
									.class(
										"relative min-h-11 flex-row items-center gap-3 rounded-lg px-2",
									)
									.class(crate::theme::HOVER_BG_MIST)
									.child(calm::row_rule(Rule::Light))
									.child(calm::one_line(
										name(&schedule.row).to_owned(),
										calm::Line::Body,
										"",
									))
									.child(View().class("flex-1"))
									.children(done.then(|| {
										View()
											.class("shrink-0 flex-row items-center gap-1")
											.child(Icon::Check.draw("size-3.5", INK_3))
											.child(
												Text("Paid")
													.class("text-sm")
													.class(crate::theme::TEXT_INK_2),
											)
									}))
									.child(
										Text(shown(&schedule.row, account))
											.class(FIGURES)
											.class("shrink-0 text-sm")
											.class(tone_class("text", shown_ink(&schedule.row))),
									),
							)
						}),
				)
		}
	};
	// What the month's schedules take and bring, as two chips over the grid.
	let totals = snapshot.month.as_ref().map(|budget| {
		let currency = budget.currency_code.as_str();
		let total_chip = |label: &str, minor: i64, hue: Hue| {
			View()
				.class("flex-row items-center gap-1.5 rounded-md border px-2.5 py-1")
				.class(tone_class("border", hue.pen))
				.class(tone_class("bg", hue.wash))
				.child(
					Text(label.to_owned())
						.class("text-sm font-semibold")
						.class(crate::theme::TEXT_INK),
				)
				.child(
					Text(format_minor_for_code(minor, currency))
						.class(FIGURES)
						.class("text-sm font-bold")
						.class(tone_class("text", hue.pen)),
				)
		};
		View()
			.class("flex-row flex-wrap gap-2")
			.test_id("recurring-month-totals")
			.child(total_chip("Going out", out_total, CORAL))
			.child(total_chip("Coming in", in_total, MINT))
	});
	View()
		.class("w-full min-w-0 gap-3")
		.child(header)
		.child(
			Text(
				"Paid (✓) and upcoming (⇄) items from each schedule. Added entries are in Accounts.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.children(totals)
		.child(grid)
		.child(detail)
}

// ── The inspector ───────────────────────────────────────────────────────

fn fact(label: &str, value: String) -> Element {
	View()
		.class("relative min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2")
		.aria_label(format!("{label}: {value}"))
		.child(calm::row_rule(Rule::Light))
		.child(
			Text(label.to_owned())
				.aria_hidden(true)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			Text(value)
				.aria_hidden(true)
				.class("min-w-0 shrink text-end text-sm"),
		)
}

fn detail(
	screen: &Screen,
	snapshot: &Arc<Snapshot>,
	schedule: &Schedule,
	busy: Option<&'static str>,
) -> (Element, Element) {
	let row = &schedule.row;
	let label = name(row).to_owned();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(
			Heading(2, label.clone())
				.class(DISPLAY)
				.class("min-w-0 shrink").class(crate::theme::SHEET_TITLE),
		)
		.child(
			icon_button(&format!("Close {label}"), Icon::Close).on_press({
				let screen = screen.clone();
				move || screen.open(None)
			}),
		);
	let account = snapshot.account(schedule);
	let account_name = account.map_or("an account that is no longer here", |account| {
		account.name.as_str()
	});
	let state = standing(snapshot, schedule);
	let direction = if row.amount_minor < 0 {
		format!("Goes out of {account_name}")
	} else {
		format!("Comes into {account_name}")
	};
	let behaviour = if !row.is_active {
		if schedule.ended() {
			"It has passed its end date, so nothing more is added.".to_owned()
		} else if schedule.next <= snapshot.today {
			format!(
				"Paused. Resuming adds the dates it missed since {}; skip them first if you do not want them.",
				day(schedule.next)
			)
		} else {
			"Paused. Nothing is added until you resume it.".to_owned()
		}
	} else if schedule.next <= snapshot.today {
		format!(
			"Due since {}. OpenBudget adds it to {account_name} within the hour, or add it now.",
			day(schedule.next)
		)
	} else {
		format!("OpenBudget adds it to {account_name} on each date, within the hour.")
	};
	let upcoming = if row.is_active {
		schedule
			.upcoming(4)
			.into_iter()
			.skip(1)
			.map(day)
			.collect::<Vec<_>>()
			.join(", ")
	} else {
		String::new()
	};
	let category = row.envelope_id.as_deref().map(|id| {
		snapshot.envelope(Some(id)).map_or_else(
			|| "Unavailable".to_owned(),
			|envelope| envelope.envelope.name.clone(),
		)
	});
	let reason = busy;
	let (actions, delete) = {
		let editable = account.and_then(schedule_currency).is_some();
		let edit = quiet_action("Edit", Icon::Settings)
			.unavailable(
				reason.or((!editable).then_some("Its account is closed, so it cannot change.")),
			)
			.on_press({
				let screen = screen.clone();
				let id = row.id.clone();
				move || {
					if let Some(id) = id.clone() {
						screen.open_sheet(Target::Edit(id));
					}
				}
			});
		let skip = row.is_active.then(|| {
			quiet_action(&format!("Skip {}", day(schedule.next)), Icon::ArrowRight)
				.aria_label(format!("Skip {} on {}", label, full_day(schedule.next)))
				.unavailable(reason)
				.on_press({
					let screen = screen.clone();
					let snapshot = snapshot.clone();
					let id = row.id.clone();
					move || {
						if let Some(schedule) = id.as_deref().and_then(|id| snapshot.find(id)) {
							screen.skip(schedule);
						}
					}
				})
		});
		let pause = (!schedule.ended()).then(|| {
			let active = row.is_active;
			quiet_action(
				if active { "Pause" } else { "Resume" },
				if active { Icon::Circle } else { Icon::Refresh },
			)
			.unavailable(reason)
			.on_press({
				let screen = screen.clone();
				let snapshot = snapshot.clone();
				let id = row.id.clone();
				move || {
					if let Some(schedule) = id.as_deref().and_then(|id| snapshot.find(id)) {
						screen.set_active(schedule, !active);
					}
				}
			})
		});
		let delete = calm::danger_action("Delete schedule")
			.aria_label(format!("Delete {label}"))
			.unavailable(reason)
			.on_press({
				let screen = screen.clone();
				let snapshot = snapshot.clone();
				let id = row.id.clone();
				move || {
					if let Some(schedule) = id.as_deref().and_then(|id| snapshot.find(id)) {
						screen.delete(schedule);
					}
				}
			});
		(
			View()
				.role(Role::Group)
				.aria_label(format!("Change {label}"))
				.class("flex-row flex-wrap items-center gap-x-1")
				.child(edit)
				.children(skip)
				.children(pause),
			delete,
		)
	};
	let body = View()
		.class("gap-4")
		.child(
			View()
				.class("gap-1")
				.child(
					Text(shown(row, account))
						.class(FIGURES)
						.class("text-3xl")
						.class(LARGE_LEADING)
						.class(tone_class("text", shown_ink(row))),
				)
				.child(
					Text(direction)
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(View().class("self-start").child(state.mark(61)))
		.child(Text(behaviour).class("text-sm"))
		.child(actions)
		.child(
			View()
				.child(fact("How often", frequency_label(row.frequency).to_owned()))
				.children(row.is_active.then(|| {
					fact(
						"Next",
						format!(
							"{} · {}",
							full_day(schedule.next),
							when(schedule.next, snapshot.today)
						),
					)
				}))
				.children((!upcoming.is_empty()).then(|| fact("Then", upcoming.clone())))
				.child(fact(
					"Ends",
					schedule
						.end
						.map_or_else(|| "No end date".to_owned(), full_day),
				))
				.child(fact(
					"Category",
					category.unwrap_or_else(|| "Not set".to_owned()),
				))
				// Without a payee, the title already names who is paid.
				.children(
					snapshot
						.payee(row.payee_id.as_deref())
						.map(|payee| fact("Payee", payee.to_owned())),
				)
				.children(
					row.memo
						.as_deref()
						.filter(|memo| !memo.trim().is_empty())
						.map(|memo| fact("Memo", memo.to_owned())),
				),
		)
		.child(
			View()
				.class("gap-2 pt-2")
				.child(calm::rule(Rule::Light))
				.child(View().class("self-start").child(delete)),
		);
	(header, body)
}

// ── The add and edit sheet ──────────────────────────────────────────────

fn chooser_row(label: String, selected: bool, trailing: Option<Element>) -> Element {
	Pressable(label.clone())
		.aria_pressed(selected)
		.class("relative min-h-11 flex-row items-center justify-between gap-2 px-2")
		.class(crate::theme::HOVER_BG_MIST)
		.class(tone_class("bg", if selected { SELECT } else { PAPER }))
		.child(calm::row_rule(Rule::Light))
		.child(Text(label).class("min-w-0 flex-1 text-base"))
		.children(trailing)
}

fn chooser(screen: &Screen, snapshot: &Snapshot, draft: &Draft, which: Chooser) -> Element {
	let back = {
		let screen = screen.clone();
		move || screen.change(|draft| draft.chooser = None)
	};
	let pick = |edit: Box<dyn Fn(&mut Draft) + Send + Sync>| {
		let screen = screen.clone();
		move || {
			screen.change(|draft| {
				edit(draft);
				draft.chooser = None;
			})
		}
	};
	let (title, rows): (&str, Vec<Element>) = match which {
		Chooser::Account => {
			(
				"Choose account",
				snapshot
					.writable()
					.into_iter()
					.map(|(id, account, currency)| {
						let id = id.clone();
						chooser_row(
							format!("{} · {}", account.name, currency.code),
							draft.account_id.as_ref() == Some(&id),
							None,
						)
						.on_press(pick(Box::new(move |draft| {
							if draft.account_id.as_ref() != Some(&id) {
								draft.account_id = Some(id.clone());
							}
						})))
					})
					.collect(),
			)
		}
		Chooser::Category => {
			let mut rows = vec![
				chooser_row("No category".into(), draft.envelope_id.is_none(), None)
					.on_press(pick(Box::new(|draft| draft.envelope_id = None))),
			];
			if let Some(month) = &snapshot.month {
				rows.extend(
					month
						.envelopes
						.iter()
						.filter(|row| !row.envelope.is_hidden)
						.filter_map(|row| {
							let id = row.envelope.id.clone()?;
							let money =
								format_minor_for_code(row.available_minor, &month.currency_code);
							let selected = draft.envelope_id.as_ref() == Some(&id);
							Some(
								chooser_row(
									row.envelope.name.clone(),
									selected,
									Some(calm::money_marker(
										MoneyState::of(row.available_minor),
										&money,
										"text-sm",
										"size-3.5",
										33,
									)),
								)
								.aria_label(format!(
									"{}, {} available",
									row.envelope.name,
									calm::spoken_amount(&money)
								))
								.on_press(pick(Box::new(
									move |draft| draft.envelope_id = Some(id.clone()),
								))),
							)
						}),
				);
			}
			("Choose category", rows)
		}
		Chooser::Payee => {
			let mut rows = vec![
				chooser_row("No payee".into(), draft.payee_id.is_none(), None)
					.on_press(pick(Box::new(|draft| draft.payee_id = None))),
			];
			rows.extend(snapshot.payees.iter().filter_map(|payee| {
				let id = payee.id.clone()?;
				Some(
					chooser_row(
						payee.name.clone(),
						draft.payee_id.as_ref() == Some(&id),
						None,
					)
					.on_press(pick(Box::new(move |draft| {
						draft.payee_id = Some(id.clone())
					}))),
				)
			}));
			("Choose payee", rows)
		}
	};
	View()
		.class("gap-2")
		.child(
			View()
				.class("flex-row items-center gap-2")
				.child(icon_button("Back to the schedule", Icon::Left).on_press(back))
				.child(Heading(3, title).class(DISPLAY).class("text-lg")),
		)
		.child(View().role(Role::List).aria_label(title).children(rows))
}

fn picker_field(label: &str, value: &str, focus: Option<FocusRequest>) -> Element {
	let row = calm_forms::picker_row(label, value);
	match focus {
		Some(focus) => row.focus_on(focus),
		None => row,
	}
}

fn form(
	screen: &Screen,
	snapshot: &Snapshot,
	wide: bool,
	busy: Option<&'static str>,
) -> (Element, Element, Option<Element>) {
	let draft = screen.draft.get();
	let editing = matches!(draft.target, Some(Target::Edit(_)));
	let title = if editing {
		"Edit schedule"
	} else {
		"New schedule"
	};
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(Heading(2, title).class(DISPLAY).class("text-xl"))
		.child(
			icon_button(&format!("Close {}", title.to_lowercase()), Icon::Close).on_press({
				let screen = screen.clone();
				move || screen.close_sheet()
			}),
		);
	let save_label = if editing {
		"Save changes"
	} else {
		"Add schedule"
	};
	let footer = calm::primary_with_reason(
		SketchPrimary(save_label)
			.test_id("primary-action")
			.on_press({
				let screen = screen.clone();
				move || screen.save()
			}),
		busy.map(str::to_owned),
	);

	// A date picker or a list of choices takes the sheet while it is open.
	let start = {
		let screen = screen.clone();
		screen
			.start
			.render_optional("Choose the next date", draft.next, move |date| {
				screen.change(|draft| draft.next = Some(date));
				screen.start.dismiss();
			})
	};
	if let Some(calendar) = start {
		return (header, calendar, None);
	}
	let finish = {
		let screen = screen.clone();
		screen.finish.render_optional(
			"Choose the end date",
			draft.end.or(draft.next),
			move |date| {
				screen.change(|draft| draft.end = Some(date));
				screen.finish.dismiss();
			},
		)
	};
	if let Some(calendar) = finish {
		return (header, calendar, None);
	}
	if let Some(which) = draft.chooser {
		return (header, chooser(screen, snapshot, &draft, which), None);
	}

	let account = draft
		.account_id
		.as_ref()
		.and_then(|id| snapshot.accounts.get(id));
	let currency = account.and_then(schedule_currency);
	let mut body = View().class("gap-4");

	// Which way the money goes, and its account, are fixed once a schedule
	// exists: the server keeps both.
	if !editing {
		body = body.child(
			View()
				.role(Role::Group)
				.aria_label("Which way")
				.class("flex-row gap-2")
				.children([(true, "Money going out"), (false, "Money coming in")].map(
					|(expense, label)| {
						let screen = screen.clone();
						chip(label, label.to_owned(), draft.expense == expense, None)
							.on_press(move || screen.change(|draft| draft.expense = expense))
					},
				)),
		);
	}

	// The account comes first: the amount is in its currency.
	let account_row = if editing {
		fact(
			if draft.expense {
				"Goes out of"
			} else {
				"Comes into"
			},
			account.map_or_else(|| "Unavailable".to_owned(), |account| account.name.clone()),
		)
	} else {
		let screen = screen.clone();
		picker_field(
			"Account",
			&account.map_or_else(
				|| "Choose account".to_owned(),
				|account| format!("{} · {}", account.name, account.currency_code),
			),
			None,
		)
		.on_press(move || screen.change(|draft| draft.chooser = Some(Chooser::Account)))
	};
	body = body.child(
		View()
			.class("gap-1")
			.child(account_row)
			.children(draft.error(Field::Account)),
	);

	// The amount: the app's keypad on a phone, a field in a wide window.
	let code = currency.map_or("", |currency| currency.code);
	let amount_part = if wide || currency.is_none() {
		let submit = screen.clone();
		let screen = screen.clone();
		let field = TextInput()
			.keyboard(calm_forms::amount_keyboard(code))
			.placeholder("0.00")
			.value(draft.amount.clone())
			.class(FIGURES)
			.on_change(move |text| {
				let text = text.to_owned();
				screen.change(|draft| draft.amount = text)
			});
		let field = calm_forms::submits(field, move || submit.save());
		// The amount is what a schedule is about, so with a currency known
		// it is the big figure of the sheet, its symbol written in.
		if code.is_empty() {
			crate::components::sketch::hero_money_editor("Amount", "", field, 3)
		} else {
			crate::components::sketch::hero_money_editor(
				&format!("Amount ({code})"),
				&openbudget_money::currency_symbol_for_code(code),
				field,
				3,
			)
		}
		.unavailable(
			currency
				.is_none()
				.then_some("Choose an account first: the amount is in its currency."),
		)
	} else {
		let screen = screen.clone();
		let decimals = currency.map_or(2, |currency| currency.decimals);
		let submit = screen.clone();
		AmountPad {
			label: "Amount",
			currency_code: code,
			text: &draft.amount,
			signed: false,
			id: None,
			focus: None,
		}
		.render(
			move |key| {
				screen
					.change(|draft| draft.amount = amount_pad::press(&draft.amount, key, decimals));
			},
			move || submit.save(),
		)
	};
	body = body.child(
		View()
			.class("gap-1")
			.child(amount_part)
			.children(draft.error(Field::Amount)),
	);

	let description = {
		let screen = screen.clone();
		let submit = screen.clone();
		crate::components::sketch::labeled_editor(
			"Name",
			calm_forms::submits(
				TextInput()
					.placeholder("e.g. Rent, Salary, Phone")
					.keyboard(Keyboard::Text)
					.value(draft.description.clone())
					.on_change(move |text| {
						let text = text.to_owned();
						screen.change(|draft| draft.description = text)
					}),
				move || submit.save(),
			),
			4,
		)
	};
	body = body.child(
		View()
			.class("gap-1")
			.child(description)
			.children(draft.error(Field::Description)),
	);

	let category = draft
		.envelope_id
		.as_deref()
		.map(|id| {
			snapshot
				.envelope(Some(id))
				.map_or("Unavailable", |row| row.envelope.name.as_str())
		})
		.unwrap_or("No category");
	let payee = draft
		.payee_id
		.as_deref()
		.map(|id| snapshot.payee(Some(id)).unwrap_or("Unavailable"))
		.unwrap_or("No payee");
	let frequency = View()
		.class("gap-1")
		.child(Text("How often").class("text-sm font-semibold"))
		.child(
			View()
				.role(Role::Group)
				.aria_label("How often")
				.class("flex-row flex-wrap gap-2")
				.children(FREQUENCIES.map(|choice| {
					let screen = screen.clone();
					let label = frequency_label(choice);
					chip(label, label.to_owned(), draft.frequency == choice, None)
						.on_press(move || screen.change(|draft| draft.frequency = choice))
				})),
		);
	let next_label = if editing { "Next date" } else { "First date" };
	let next = {
		let picker = screen.start;
		let value = draft
			.next
			.map_or_else(|| "Choose date".to_owned(), full_day);
		let opening = draft.next.or_else(|| entity_today("UTC"));
		picker_field(next_label, &value, Some(picker.focus())).on_press(move || {
			if let Some(day) = opening {
				picker.open(day);
			}
		})
	};
	let category_row = {
		let screen = screen.clone();
		picker_field("Category", category, None)
			.on_press(move || screen.change(|draft| draft.chooser = Some(Chooser::Category)))
	};
	let payee_row = {
		let screen = screen.clone();
		picker_field("Payee", payee, None)
			.on_press(move || screen.change(|draft| draft.chooser = Some(Chooser::Payee)))
	};
	body = body.child(View().child(category_row).child(payee_row).child(next));
	body = body.child(frequency);

	let more = {
		let screen = screen.clone();
		calm_forms::disclosure(
			if draft.details {
				"Fewer details"
			} else {
				"End date and memo"
			},
			draft.details,
		)
		.class("self-start")
		.on_press(move || screen.change(|draft| draft.details = !draft.details))
	};
	body = body.child(more);
	if draft.details {
		let end = {
			let picker = screen.finish;
			let value = draft.end.map_or_else(|| "No end date".to_owned(), full_day);
			let opening = draft.end.or(draft.next).or_else(|| entity_today("UTC"));
			picker_field("Ends", &value, Some(picker.focus())).on_press(move || {
				if let Some(day) = opening {
					picker.open(day);
				}
			})
		};
		let clear_end = draft.end.is_some().then(|| {
			let screen = screen.clone();
			calm::action("Remove end date")
				.class("self-start")
				.on_press(move || screen.change(|draft| draft.end = None))
		});
		let memo = {
			let screen = screen.clone();
			crate::components::sketch::labeled_editor(
				"Memo",
				TextInput()
					.keyboard(Keyboard::Text)
					.value(draft.memo.clone())
					.on_change(move |text| {
						let text = text.to_owned();
						screen.change(|draft| draft.memo = text)
					}),
				5,
			)
		};
		body = body
			.child(
				View()
					.class("gap-1")
					.child(end)
					.children(clear_end)
					.children(draft.error(Field::End)),
			)
			.child(memo);
	}
	body = body.children(draft.error(Field::Form));
	(header, body, Some(footer))
}

// ── The page ────────────────────────────────────────────────────────────

fn pencil() -> Element {
	ledger_layout::sketch(
		"recurring",
		"Loading schedules",
		"Reading your schedules…",
		ledger_layout::sketch_rows(5),
	)
}

fn due_banner(screen: &Screen, snapshot: &Snapshot, busy: Option<&'static str>) -> Option<Element> {
	(snapshot.due > 0).then(|| {
		let count = snapshot.due;
		let words = if count == 1 {
			"1 date is due and not added yet. OpenBudget adds it within the hour, or you can add it now.".to_owned()
		} else {
			format!("{count} dates are due and not added yet. OpenBudget adds them within the hour, or you can add them now.")
		};
		let screen = screen.clone();
		View()
			.test_id("recurring-due")
			.class("w-full flex-row flex-wrap items-center justify-between gap-x-4 gap-y-2.5 rounded-xl border-2 px-4 py-3")
			.class(crate::theme::BORDER_SUN_PEN)
			.class(crate::theme::BG_SUN_WASH)
			.child(
				View()
					.class("min-w-0 flex-1 basis-[16rem] flex-row items-center gap-2.5")
					.child(Icon::Alert.draw("size-5 shrink-0", SUN.pen))
					.child(Text(words).class("min-w-0 flex-1 text-sm font-medium").class(crate::theme::TEXT_INK)),
			)
			.child(
				View()
					.class("w-full min-[600px]:w-auto shrink-0")
					.child(
						SketchButton(if count == 1 { "Add 1 now".to_owned() } else { format!("Add {count} now") })
							.unavailable(busy)
							.on_press(move || screen.post_due()),
					),
			)
	})
}

#[component]
pub fn Page(route: &Recurring, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message()).role(Role::Alert);
	};
	// An expired session keeps the screen; the sign-in sheet is over it.
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (route.entity_id.clone(), generation);
	let screen = Screen {
		navigation: navigation.clone(),
		route: route.clone(),
		budget_accounts: BudgetAccounts::for_budget(&session, &route.entity_id),
		session,
		generation,
		stage: remember_keyed(&key, || Stage::Loading),
		toast: remember_keyed(&key, || None),
		draft: remember_keyed(&key, Draft::empty),
		start: DatePicker::new(&(key.clone(), "start")),
		finish: DatePicker::new(&(key.clone(), "end")),
		day: remember_keyed(&(key.clone(), "day"), || None),
	};
	let filter = remember_keyed(&key, || Filter::All);
	{
		let initial = screen.clone();
		remember_keyed(&key, move || initial.load());
	}
	let newer = live::observe(
		&route.entity_id,
		&key,
		Area::Recurring,
		route.sheet.is_some() || matches!(screen.stage.get(), Stage::Loading | Stage::Saving(_)),
	);
	if crate::services::foreground::came_back(&key) || newer == LiveUpdate::Refresh {
		screen.refresh();
	}
	let add_focus = FocusRequest::new();

	let wide = navigation::table_width();
	let stage = screen.stage.get();
	let (snapshot, busy) = match &stage {
		Stage::Ready(snapshot) => (Some(snapshot.clone()), None),
		Stage::Saving(snapshot) => {
			(
				Some(snapshot.clone()),
				Some("Waiting for the last change to finish."),
			)
		}
		_ => (None, None),
	};
	let uncertain = matches!(stage, Stage::Uncertain);

	// A sheet in the address whose draft is not ready yet, after a reload,
	// starts its draft once the schedules are in.
	if let Some(snapshot) = &snapshot {
		let wanted = match (route.sheet.as_deref(), &route.id) {
			(Some(ADD), _) => Some(Target::Add),
			(Some(EDIT), Some(id)) => Some(Target::Edit(id.clone())),
			_ => None,
		};
		if let Some(wanted) = wanted {
			let screen = screen.clone();
			let snapshot = snapshot.clone();
			let _ = remember_keyed(&(key.clone(), format!("{wanted:?}")), move || {
				screen.prepare_draft(&snapshot, &wanted);
				true
			});
		}
	}

	let empty = snapshot
		.as_ref()
		.is_some_and(|snapshot| snapshot.schedules.is_empty());
	let add_reason = busy.or(uncertain
		.then_some("Check your schedules first: the last change may already have been made."));
	// While the sheet is open its own button is the one primary. It shows
	// once there is something to add to, or, after a lost change, disabled
	// with the reason.
	let form_open = matches!(route.sheet.as_deref(), Some(ADD | EDIT));
	let add = ((snapshot.is_some() && !empty) || uncertain) && !form_open;
	let add = add.then(|| {
		let screen = screen.clone();
		View()
			.class("shrink-0 pr-1")
			.child(calm::primary_with_reason(
				SketchPrimary("Add schedule")
					.class("w-auto! shrink-0 px-4")
					.test_id("primary-action")
					.focus_on(add_focus)
					.on_press(move || screen.open_sheet(Target::Add)),
				add_reason.map(str::to_owned),
			))
	});

	let heading = calm::with_squiggle(
		Heading(1, "Recurring")
			.class(DISPLAY)
			.class("text-3xl")
			.class(LARGE_LEADING)
			.focus_on(calm::on_arrival("Recurring", FocusRequest::new())),
		crate::theme::SUN,
	);
	let summary = snapshot
		.as_ref()
		.filter(|snapshot| !snapshot.schedules.is_empty())
		.map(|snapshot| {
			let count = snapshot.schedules.len();
			let running = snapshot
				.schedules
				.iter()
				.filter(|schedule| schedule.row.is_active)
				.count();
			let mut words = format!("{count} schedule{}", if count == 1 { "" } else { "s" });
			if running < count {
				words.push_str(&format!(" · {} paused or ended", count - running));
			}
			if snapshot.due > 0 {
				words.push_str(&format!(" · {} due", snapshot.due));
			}
			Text(words)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2)
		});
	let header = View()
		.class("w-full gap-2")
		.child(back_to_more(navigation, &route.entity_id).class("self-start"))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center justify-between gap-x-6 gap-y-2")
				.child(
					View()
						.class("min-w-0 gap-0.5")
						.child(heading)
						.children(summary),
				)
				.children(add),
		);

	let toast = screen.toast.get().map(|toast| {
		let undo = toast.undo.clone().map(|undo| {
			let screen = screen.clone();
			#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
			if busy.is_none() {
				let screen = screen.clone();
				let undo = undo.clone();
				crate::navigation::on_undo(
					Some(std::rc::Rc::new(move || screen.undo(undo.clone()))),
					None,
				);
			}
			calm::action("Undo")
				.unavailable(busy)
				.on_press(move || screen.undo(undo.clone()))
		});
		ledger_layout::notice(toast.message.clone(), None, undo, {
			let toast_signal = screen.toast;
			move || toast_signal.set(None)
		})
	});

	let open = snapshot.as_ref().and_then(|snapshot| {
		route
			.id
			.as_deref()
			.and_then(|id| snapshot.find(id))
			.map(|schedule| detail(&screen, snapshot, schedule, busy))
	});
	let docks = open.is_some();

	let body = match (&stage, &snapshot) {
		(Stage::Uncertain, _) => {
			let screen = screen.clone();
			View()
				.class("w-full gap-2")
				.child(Alert(
					"Could not confirm that change. It may already have been made, so nothing is sent again until you check. What you typed is kept.",
				)
				.class("text-base"))
				.child(calm::action("Check schedules").class("self-start").on_press(move || screen.load()))
		}
		(Stage::Unavailable, _) => {
			let screen = screen.clone();
			calm::error_retry(
				"Could not load your schedules. Nothing has changed. Check your connection and try again.",
				move || screen.load(),
			)
		}
		(_, Some(snapshot)) if snapshot.schedules.is_empty() => {
			let screen = screen.clone();
			View()
				.class("w-full gap-3 py-6")
				.child(calm::empty_card(
					Icon::Recurring,
					SUN,
					"Nothing repeats yet. Add rent, pay or a subscription once and OpenBudget adds it on each date.",
					(!form_open).then(|| calm::primary_with_reason(
						SketchPrimary("Add schedule")
							.test_id("primary-action")
							.class("self-start max-w-[14rem]")
							.focus_on(add_focus)
							.on_press(move || screen.open_sheet(Target::Add)),
						add_reason.map(str::to_owned),
					)),
				))
		}
		(_, Some(snapshot)) => {
			let beside = if docks {
				"min-[1800px]:flex-row"
			} else {
				"min-[1440px]:flex-row"
			};
			let list_width = if docks {
				"min-[1800px]:flex-1"
			} else {
				"min-[1440px]:flex-1"
			};
			let calendar_width = if docks {
				"min-[1800px]:w-[22rem] min-[1800px]:shrink-0"
			} else {
				"min-[1440px]:w-[22rem] min-[1440px]:shrink-0"
			};
			View()
				.class("w-full gap-6")
				.children(due_banner(&screen, snapshot, busy))
				.child(
					View()
						.class("w-full gap-8 min-[1440px]:gap-10")
						.class(beside)
						.child(
							View()
								.class("min-w-0")
								.class(list_width)
								.child(schedules(&screen, snapshot, filter, wide)),
						)
						.child(
							View()
								.class("w-full max-w-[40rem] min-w-0")
								.class(calendar_width)
								.child(calendar(&screen, snapshot, wide)),
						),
				)
		}
		_ => pencil(),
	};

	let main = ScrollView().class("min-h-0 min-w-0 flex-1").child(
		View()
			.class("w-full gap-5 px-4 py-4 min-[600px]:px-5 min-[900px]:px-6 min-[900px]:py-6")
			.child(header)
			.children(toast)
			.child(body),
	);

	let mut docked = None;
	let mut sheets = Vec::new();
	if let Some((header, body)) = open {
		docked = Some(
			View()
				.role(Role::Complementary)
				.aria_label("Schedule")
				.test_id("recurring-inspector")
				.class(widths::DOCKED)
				.class("relative w-[360px] shrink-0 min-[1600px]:w-[400px]")
				.child(calm::column_rule(Rule::Light))
				.child(ledger_layout::docked_header(header.clone()))
				.child(ledger_layout::pane(body.clone()).class("grow")),
		);
		if !navigation::inspector_docks() && route.sheet.is_none() {
			let screen = screen.clone();
			sheets.push(
				ledger_layout::sheet(
					"Schedule",
					"recurring-detail",
					ledger_layout::Form::Fit,
					ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
					move || screen.open(None),
				)
				.class(widths::UNDOCKED),
			);
		}
	}
	if let Some(snapshot) = &snapshot
		&& matches!(route.sheet.as_deref(), Some(ADD | EDIT))
		&& screen.draft.with(|draft| draft.target.is_some())
	{
		let (header, body, footer) = form(&screen, snapshot, wide, busy);
		let header = header.children(newer.notice());
		let close = screen.clone();
		let mut parts = ledger_layout::Parts::new(ledger_layout::pane(body)).header(header);
		if let Some(footer) = footer {
			parts = parts.footer(footer);
		}
		sheets.push(ledger_layout::sheet(
			"Schedule",
			"recurring-sheet",
			ledger_layout::Form::Full,
			parts,
			move || close.close_sheet(),
		));
	}
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let screen = screen.clone();
		crate::navigation::on_system_back(move || {
			if screen.current().id.is_some() && screen.current().sheet.is_none() {
				screen.open(None);
				return true;
			}
			false
		});
	}

	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(crate::theme::BG_PAPER)
		.child(
			View()
				.class("min-h-0 min-w-0 flex-1 flex-row")
				.child(main)
				.children(docked),
		)
		.children(sheets)
}

#[cfg(test)]
mod day_figure_tests {
	#[test]
	fn a_calendar_day_shows_whole_pounds_below_ten_thousand() {
		assert_eq!(super::day_figure(1_999, "GBP"), "£19.99");
		assert_eq!(super::day_figure(196_000, "GBP"), "£1,960");
		assert_eq!(super::day_figure(284_443, "GBP"), "£2,844");
		assert_eq!(super::day_figure(1_250_000, "GBP"), "£12.5k");
	}
}

#[cfg(test)]
mod filter_tests {
	use super::Filter;
	use super::Schedule;

	fn schedule(amount: i64, envelope: Option<&str>) -> Schedule {
		Schedule::parse(
			serde_json::from_value(serde_json::json!({
				"id": "s", "entityId": "e", "accountId": "a", "description": "d",
				"amountMinor": amount, "frequency": "monthly",
				"nextDate": "2027-01-02T00:00:00.000Z", "envelopeId": envelope, "isActive": true,
			}))
			.unwrap(),
		)
		.unwrap()
	}

	#[test]
	fn every_schedule_counts_under_one_chip_besides_all() {
		let schedules = [
			schedule(-5_000, Some("rent")),
			schedule(300_000, None),
			schedule(20_000, Some("rainy")),
		];
		for schedule in &schedules {
			let under = [Filter::Out, Filter::In, Filter::TopUps]
				.into_iter()
				.filter(|filter| filter.includes(schedule))
				.count();
			assert_eq!(under, 1, "{}", schedule.row.amount_minor);
			assert!(Filter::All.includes(schedule));
		}
		assert!(Filter::TopUps.includes(&schedules[2]));
	}
}
