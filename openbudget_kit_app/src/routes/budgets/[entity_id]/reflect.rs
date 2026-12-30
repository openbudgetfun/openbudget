//! Reflect: what came in, what went out and where it went, month by month.
//!
//! One page answers "how am I doing?". Four figures lead: income, spending,
//! what was kept and what everything is worth. A hand-drawn chart sets
//! income against spending for each month, with the same months as a table
//! for anyone who would rather read numbers than bars. Beside it, where the
//! money went by category, and below, the months in full.
//!
//! The period lives in the address, so it survives a reload and can be
//! shared. Choosing a category opens its transactions beside the page on a
//! wide screen, or in a sheet on a narrower one, with the same query the
//! register uses.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use chrono::Datelike;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Shape;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkScaling;
use openbudget_money::format_minor_total_for_code;
use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_api::NetWorthView;
use openbudget_api::ReportGrouping;
use openbudget_api::TransactionQuery;
use openbudget_api::TransactionView;

use crate::components::calendar;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::charts;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::pencil_mark;
use crate::components::ledger_layout::quiet_action;
use crate::components::ledger_layout::{self};
use crate::components::reflect_worth as worth;
use crate::components::sketch::HandButton;
use crate::components::widths;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::navigation;
use crate::routes::Accounts;
use crate::routes::CutSpending;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct Reflect {
	pub entity_id: String,
	/// The period shown: `month`, `year` or `custom`. The last six months
	/// when absent.
	pub period: Option<String>,
	/// The first month of a custom period, as `YYYY-MM`.
	pub from: Option<String>,
	/// The last month of a custom period, as `YYYY-MM`.
	pub to: Option<String>,
	/// The category whose transactions are open: an envelope ID, or `none`
	/// for spending with no category.
	pub cat: Option<String>,
}

impl Reflect {
	/// The last six months of `entity_id`, with nothing open.
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			..Self::default()
		}
	}
}

/// The longest custom period: three years still draws a readable chart.
const MAX_MONTHS: u32 = 36;

/// The categories listed before the rest are summed into one row.
const LISTED: usize = 8;

/// The value of `cat` for spending with no category.
const UNCATEGORISED: &str = "none";

/// The periods offered beside the title, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
	Month,
	SixMonths,
	Year,
	Custom,
}

impl Choice {
	const ALL: [Self; 4] = [Self::Month, Self::SixMonths, Self::Year, Self::Custom];

	fn of(route: &Reflect) -> Self {
		match route.period.as_deref() {
			Some("month") => Self::Month,
			Some("year") => Self::Year,
			Some("custom") => Self::Custom,
			_ => Self::SixMonths,
		}
	}

	fn query(self) -> Option<String> {
		match self {
			Self::Month => Some("month".into()),
			Self::SixMonths => None,
			Self::Year => Some("year".into()),
			Self::Custom => Some("custom".into()),
		}
	}

	fn label(self) -> &'static str {
		match self {
			Self::Month => "This month",
			Self::SixMonths => "Last 6 months",
			Self::Year => "This year",
			Self::Custom => "Custom",
		}
	}

	/// The label on a phone, where four chips share one row.
	fn short(self) -> &'static str {
		match self {
			Self::Month => "Month",
			Self::SixMonths => "6 months",
			Self::Year => "Year",
			Self::Custom => "Custom",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Period {
	first: NaiveDate,
	last: NaiveDate,
}

impl Period {
	fn new(first: NaiveDate, last: NaiveDate) -> Option<Self> {
		let period = Self { first, last };
		// Match the API's MonthKey range, and keep the chart readable.
		(first <= last
			&& first.year() >= 1900
			&& last.year() <= 9999
			&& period.count() <= MAX_MONTHS)
			.then_some(period)
	}

	fn ending(last: NaiveDate, count: u32) -> Self {
		last.checked_sub_months(Months::new(count - 1))
			.and_then(|first| Self::new(first, last))
			.unwrap_or(Self { first: last, last })
	}

	/// The period `route` asks for, counted back from `current`, the
	/// budget's own month. A custom period the address cannot describe
	/// falls back to the last six months.
	fn resolve(route: &Reflect, current: NaiveDate) -> Self {
		match Choice::of(route) {
			Choice::Month => Self::ending(current, 1),
			Choice::SixMonths => Self::ending(current, 6),
			Choice::Year => {
				Self {
					first: NaiveDate::from_ymd_opt(current.year(), 1, 1).unwrap_or(current),
					last: current,
				}
			}
			Choice::Custom => {
				route
					.from
					.as_deref()
					.and_then(calendar::parse_year_month)
					.zip(route.to.as_deref().and_then(calendar::parse_year_month))
					.and_then(|(first, last)| Self::new(first, last))
					.unwrap_or_else(|| Self::ending(current, 6))
			}
		}
	}

	fn count(self) -> u32 {
		let months = (self.last.year() - self.first.year()) * 12 + self.last.month() as i32
			- self.first.month() as i32;
		u32::try_from(months + 1).unwrap_or(0)
	}

	fn label(self) -> String {
		if self.first == self.last {
			return calendar::month_year(self.last);
		}
		if self.first.year() == self.last.year() {
			return format!(
				"{} – {}",
				calendar::short_month(self.first),
				calendar::short_month_year(self.last)
			);
		}
		format!(
			"{} – {}",
			calendar::short_month_year(self.first),
			calendar::short_month_year(self.last)
		)
	}

	fn months(self) -> impl Iterator<Item = NaiveDate> {
		std::iter::successors(Some(self.first), |date| {
			date.checked_add_months(Months::new(1))
		})
		.take_while(move |date| *date <= self.last)
	}

	/// The first and last days, as the register's query takes them.
	fn days(self) -> (String, String) {
		let end = self
			.last
			.checked_add_months(Months::new(1))
			.and_then(|date| date.pred_opt())
			.unwrap_or(self.last);
		(calendar::wire_day(self.first), calendar::wire_day(end))
	}
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
	NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

fn month_key(date: NaiveDate) -> i32 {
	date.year() * 100 + date.month() as i32
}

fn month_of(key: i32) -> Option<NaiveDate> {
	NaiveDate::from_ymd_opt(key / 100, u32::try_from(key % 100).ok()?, 1)
}

/// The budget the page reports on, read once per budget and session.
#[derive(Clone, Debug)]
struct Budget {
	currency: String,
	/// The budget's own month, from the server, so every platform agrees.
	current: NaiveDate,
	/// The budget's time zone, which says what day it is for its rates.
	time_zone: String,
	/// The budget itself, which the header names.
	entity: openbudget_api::Entity,
}

#[derive(Clone, Debug)]
struct MonthFigures {
	date: NaiveDate,
	income: i128,
	spent: i128,
	assigned: i64,
	ready: i64,
}

impl MonthFigures {
	fn kept(&self) -> i128 {
		self.income - self.spent
	}
}

#[derive(Clone, Debug)]
struct CategorySpend {
	/// The envelope, or none for spending with no category.
	id: Option<String>,
	name: String,
	spent: i128,
	/// Dealt once over every budget category in name order, matching Plan.
	hue: Hue,
}

impl CategorySpend {
	fn key(&self) -> &str {
		self.id.as_deref().unwrap_or(UNCATEGORISED)
	}
}

#[derive(Clone, Debug)]
struct Report {
	id: u64,
	period: Period,
	months: Vec<MonthFigures>,
	categories: Vec<CategorySpend>,
	worth: Option<NetWorthView>,
}

impl Report {
	fn income(&self) -> i128 {
		self.months.iter().map(|month| month.income).sum()
	}

	fn spent(&self) -> i128 {
		self.months.iter().map(|month| month.spent).sum()
	}

	fn is_empty(&self) -> bool {
		self.months
			.iter()
			.all(|month| month.income == 0 && month.spent == 0)
	}
}

/// The budget's currency and own month, from the server, so every platform
/// agrees on what "this month" is. It is what the Plan screen opens with,
/// so coming from there it is already at hand.
async fn read_budget(client: Client, token: String, entity_id: String) -> Result<Budget, Error> {
	let opened = client.open_plan(&token, &entity_id, None).await?;
	Ok(Budget {
		currency: opened.entity.base_currency_code.clone(),
		current: month_of(opened.current_month).ok_or(Error::InvalidPayload)?,
		time_zone: opened.entity.time_zone.clone(),
		entity: opened.entity,
	})
}

async fn read(
	client: Client,
	token: String,
	route: Reflect,
	budget: Arc<Budget>,
) -> Result<Report, Error> {
	let entity_id = route.entity_id.as_str();
	let period = Period::resolve(&route, budget.current);
	let (first, last) = (month_key(period.first), month_key(period.last));
	// Every category's name, so colours are dealt over the same set Plan
	// deals them over; without it a category keeps its own hue.
	let required = async {
		futures::try_join!(
			client.report_spending(
				&token,
				entity_id,
				first,
				last,
				ReportGrouping::Envelope,
				true
			),
			client.report_month_summaries(&token, entity_id, first, last),
		)
	};
	let (required, worth, envelopes) = futures::join!(
		required,
		client.report_net_worth(&token, None, None, None),
		client.list_envelopes(&token, entity_id),
	);
	let (rows, mut summaries) = required?;
	let envelopes = envelopes.unwrap_or_default();
	let worth = worth.ok();

	// A missing month cannot contribute a reliable income total.
	summaries.sort_unstable_by_key(|month| month.month);
	if !summaries
		.iter()
		.map(|month| month.month)
		.eq(period.months().map(month_key))
	{
		return Err(Error::InvalidPayload);
	}

	let spent = |outflow: i64| -i128::from(outflow.min(0));
	let mut spent_by_month_key: HashMap<i32, i128> = HashMap::with_capacity(summaries.len());
	let mut categories: HashMap<Option<String>, CategorySpend> = HashMap::new();
	for row in rows {
		let amount = spent(row.outflow_minor);
		if let Some(month) = row.month {
			*spent_by_month_key.entry(month).or_insert(0) += amount;
		}
		let entry = categories.entry(row.group_id.clone()).or_insert_with(|| {
			let name = if row.group_id.is_some() {
				row.name
			} else {
				"Uncategorised".into()
			};
			CategorySpend {
				id: row.group_id,
				name,
				spent: 0,
				hue: GRAPE,
			}
		});
		entry.spent += amount;
	}

	let months = period
		.months()
		.zip(summaries)
		.map(|(date, summary)| MonthFigures {
			date,
			income: summary.received_minor().into(),
			spent: spent_by_month_key
				.get(&month_key(date))
				.copied()
				.unwrap_or(0),
			assigned: summary.allocated_minor,
			ready: summary.ready_to_assign_minor,
		})
		.collect();

	// Hues are dealt once per report in name order, not rank, so a category
	// keeps its colour when the period changes how it ranks.
	let dealt = {
		let mut names: Vec<&str> = categories
			.values()
			.filter(|category| category.id.is_some())
			.map(|category| category.name.as_str())
			.collect();
		names.extend(envelopes.iter().map(|envelope| envelope.name.as_str()));
		crate::theme::category_hues(names)
	};
	let mut categories: Vec<_> = categories
		.into_values()
		.filter(|category| category.spent > 0)
		.map(|mut category| {
			category.hue = dealt
				.get(&category.name)
				.copied()
				.unwrap_or_else(|| hue_for(&category.name));
			category
		})
		.collect();
	categories.sort_by(|a, b| b.spent.cmp(&a.spent).then_with(|| a.name.cmp(&b.name)));

	Ok(Report {
		id: next_id(),
		period,
		months,
		categories,
		worth,
	})
}

#[derive(Clone, Debug)]
enum Load {
	Loading,
	Failed,
	Ready(Arc<Report>),
}

#[derive(Clone, Copy)]
struct Screen {
	budget: RwSignal<Option<Arc<Budget>>>,
	report: RwSignal<Load>,
	request: RwSignal<u64>,
	generation: u64,
}

impl Screen {
	fn load(self, session: session::Session, navigation: Navigation, route: Reflect) {
		self.read_report(session, navigation, route, false);
	}

	fn read_report(
		self,
		session: session::Session,
		navigation: Navigation,
		route: Reflect,
		quiet: bool,
	) {
		let request = self.request.get_untracked().wrapping_add(1);
		self.request.set(request);
		if !quiet {
			self.report.set(Load::Loading);
		}
		let known = self.budget.get_untracked();

		tasks::spawn(async move {
			let current = || self.request.try_get_untracked() == Some(request);
			let budget = match known {
				Some(budget) => Ok(budget),
				None => {
					let entity_id = route.entity_id.clone();
					session
						.request(move |client, token| read_budget(client, token, entity_id.clone()))
						.await
						.map(Arc::new)
				}
			};
			let result = match budget {
				Ok(budget) => {
					// Kept even if the reports fail, so a retry reads only them.
					if current() && session.generation() == self.generation {
						self.budget.set(Some(Arc::clone(&budget)));
						session.remember_entities([budget.entity.clone()]);
					}
					session
						.request(move |client, token| {
							read(client, token, route.clone(), Arc::clone(&budget))
						})
						.await
				}
				Err(error) => Err(error),
			};

			// A newer period, budget or session has taken over.
			if !current() {
				return;
			}
			let signed_out =
				matches!(result, Err(session::SessionError::SignedOut)) && !session.is_signed_in();
			if signed_out {
				crate::navigation::session_ended(&navigation, &session, Login);
				return;
			}
			if session.generation() != self.generation {
				return;
			}
			match result {
				Ok(report) => self.report.set(Load::Ready(Arc::new(report))),
				Err(_) if quiet => {}
				Err(_) => self.report.set(Load::Failed),
			}
		});
	}
}

fn amount(minor: i128, currency: &str) -> String {
	format_minor_total_for_code(minor, currency)
}

/// An amount with its sign written out, for what was kept.
fn signed(minor: i128, currency: &str) -> String {
	if minor > 0 {
		format!("+{}", amount(minor, currency))
	} else {
		amount(minor, currency)
	}
}

/// A month's kept figure without a minus: "+£2,522.80" kept, or
/// "£1,497.85 over" when more went out than came in.
fn kept_words(minor: i128, currency: &str) -> String {
	if minor < 0 {
		format!("{} over", amount(-minor, currency))
	} else {
		signed(minor, currency)
	}
}

fn percent(part: i128, whole: i128) -> String {
	if whole <= 0 {
		return String::new();
	}
	let share = (part * 100 + whole / 2) / whole;
	if share == 0 && part > 0 {
		"<1%".into()
	} else {
		format!("{share}%")
	}
}

/// What the chart shows, in words: it is the chart's accessible name and is
/// set under it for everyone.
fn chart_words(report: &Report, budget: &Budget) -> String {
	let currency = &budget.currency;
	let (income, spent) = (
		amount(report.income(), currency),
		amount(report.spent(), currency),
	);
	let months = report.months.len();
	let over: Vec<&'static str> = report
		.months
		.iter()
		// The running month is still waiting on its income, so it is not
		// called out for spending more than came in.
		.filter(|month| month.spent > month.income && month.date != budget.current)
		.map(|month| calendar::full_month(month.date))
		.collect();
	let span = if months == 1 {
		let so_far = if report.period.last == budget.current {
			"so far "
		} else {
			""
		};
		format!("{so_far}in {}", report.period.label())
	} else {
		format!("over these {months} months")
	};
	let mut words = format!("{income} came in and {spent} went out {span}.");
	match over.as_slice() {
		[] if months > 1 => {
			// The running month is left out above, so say so rather than
			// claim it too; its income may not have landed yet.
			let running = report
				.months
				.iter()
				.find(|month| month.date == budget.current && month.spent > month.income);
			match running {
				Some(month) => words.push_str(&format!(
					" Every full month, less went out than came in. {} is still under way, with more out than in so far.",
					calendar::full_month(month.date)
				)),
				// A month with nothing in it kept nothing.
				None if report.months.iter().all(|month| month.income > month.spent) => {
					words.push_str(" Every month, less went out than came in.")
				}
				None => {}
			}
		}
		[] => {}
		[_] if months == 1 => words.push_str(" More went out than came in."),
		names => {
			let listed = if names.len() > 3 {
				format!("{} and {} more", names[..3].join(", "), names.len() - 3)
			} else if let [rest @ .., last] = names {
				if rest.is_empty() {
					(*last).to_owned()
				} else {
					format!("{} and {last}", rest.join(", "))
				}
			} else {
				String::new()
			};
			words.push_str(&format!(" More went out than came in during {listed}."));
		}
	}
	words
}

/// Spending added up day by day: this month so far against the whole of last
/// month, for the month still running.
#[derive(Clone, Debug, PartialEq)]
struct Pace {
	id: u64,
	/// Running totals for this month, one per day so far.
	this: Vec<i64>,
	/// Running totals for every day of last month.
	last: Vec<i64>,
	/// Days in this month.
	days: u32,
}

/// What a transaction spent, in the budget's currency, with or without a
/// category, as the Spending figure counts it; zero for transfers and money
/// in.
fn spent_by(view: &TransactionView, currency: &str) -> i64 {
	if view.transfer_peer.is_some() {
		return 0;
	}
	view.lines
		.iter()
		.filter_map(|line| {
			line.base_amount_minor.or_else(|| {
				(view.account_currency_code == currency)
					.then_some(line.amount_minor)
					.flatten()
			})
		})
		.filter(|minor| *minor < 0)
		.map(i64::saturating_neg)
		.fold(0, i64::saturating_add)
}

fn pace_from(items: &[TransactionView], currency: &str, current: NaiveDate, today: NaiveDate) -> Pace {
	let previous = current.checked_sub_months(Months::new(1)).unwrap_or(current);
	let length = |first: NaiveDate| {
		first
			.checked_add_months(Months::new(1))
			.and_then(|next| next.pred_opt())
			.map_or(30, |end| end.day())
	};
	let mut this = vec![0_i64; length(current) as usize];
	let mut last = vec![0_i64; length(previous) as usize];
	for view in items {
		let Some(day) = calendar::parse_iso_date(&view.transaction.date) else {
			continue;
		};
		let spent = spent_by(view, currency);
		let slot = if day.year() == current.year() && day.month() == current.month() {
			this.get_mut(day.day0() as usize)
		} else if day.year() == previous.year() && day.month() == previous.month() {
			last.get_mut(day.day0() as usize)
		} else {
			None
		};
		if let Some(slot) = slot {
			*slot = slot.saturating_add(spent);
		}
	}
	let running = |days: Vec<i64>| {
		days.into_iter()
			.scan(0_i64, |total, day| {
				*total = total.saturating_add(day);
				Some(*total)
			})
			.collect::<Vec<_>>()
	};
	let days = this.len() as u32;
	let mut this = running(this);
	let so_far = if today.year() == current.year() && today.month() == current.month() {
		today.day() as usize
	} else {
		this.len()
	};
	this.truncate(so_far);
	Pace {
		id: next_id(),
		this,
		last: running(last),
		days,
	}
}

#[cfg(test)]
thread_local! {
	/// Whether tests on a phone width answer the pace chart's register read.
	pub(crate) static READS_PACE_ON_PHONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_pace_on_phone() -> bool {
	#[cfg(test)]
	{
		READS_PACE_ON_PHONE.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

/// The running month's pace, read once from the register: this month's and
/// last month's transactions. `None` until they arrive, or when they could
/// not be read or run past one page.
fn pace(session: &session::Session, entity_id: &str, budget: &Budget) -> Option<Arc<Pace>> {
	let current = budget.current;
	let scope = (session.generation(), entity_id.to_owned(), month_key(current));
	let result = remember_keyed(&scope, || None::<Option<Arc<Pace>>>);
	let _started = remember_keyed(&(&scope, live::stamp(entity_id, Area::Reports)), {
		let session = session.clone();
		let entity_id = entity_id.to_owned();
		let currency = budget.currency.clone();
		let zone = budget.time_zone.clone();
		move || {
			let previous = current.checked_sub_months(Months::new(1)).unwrap_or(current);
			let end = current
				.checked_add_months(Months::new(1))
				.and_then(|next| next.pred_opt())
				.unwrap_or(current);
			let mut query = TransactionQuery::new(entity_id.clone());
			query.from_date = Some(calendar::wire_day(previous));
			query.to_date = Some(calendar::wire_day(end));
			query.limit = 200;
			tasks::spawn(async move {
				// Two months rarely run past a few pages; past five, the pace
				// stays unsaid rather than drawn from part of the month.
				let mut items = Vec::new();
				let mut complete = false;
				for _ in 0..5 {
					let asked = query.clone();
					let Ok(page) = session
						.request(move |client, token| {
							let query = asked.clone();
							async move { client.list_transactions(&token, &query).await }
						})
						.await
					else {
						// A re-read that fails keeps the pace already shown.
						if result.try_get_untracked().flatten().flatten().is_some() {
							return;
						}
						break;
					};
					items.extend(page.items);
					match page.next_cursor {
						Some(cursor) => query.cursor = Some(cursor),
						None => {
							complete = true;
							break;
						}
					}
				}
				let today = crate::services::entity_today(&zone).unwrap_or(current);
				let value = complete.then(|| Arc::new(pace_from(&items, &currency, current, today)));
				result.try_update(|state| *state = Some(value));
			});
			true
		}
	});
	result.get().flatten()
}

/// This month's spending so far as a line against last month's, so the pace
/// shows before the month ends.
fn pace_chart(pace: &Pace, budget: &Budget) -> Element {
	let currency = &budget.currency;
	let month = calendar::full_month(budget.current);
	let previous = budget
		.current
		.checked_sub_months(Months::new(1))
		.map(calendar::full_month)
		.unwrap_or_default();
	let so_far = pace.this.last().copied().unwrap_or(0);
	let day = pace.this.len();
	let then = pace
		.last
		.get(day.saturating_sub(1))
		.copied()
		.unwrap_or_else(|| pace.last.last().copied().unwrap_or(0));
	let words = format!(
		"{} spent by day {day} of {month}, against {} by the same day of {previous}.",
		amount(so_far.into(), currency),
		amount(then.into(), currency),
	);
	let length = (pace.days as usize).max(pace.last.len());
	let labels = (1..=length).map(|day| day.to_string()).collect();
	let mut this: Vec<Option<i64>> = pace.this.iter().copied().map(Some).collect();
	this.resize(length, None);
	let mut last: Vec<Option<i64>> = pace.last.iter().copied().map(Some).collect();
	last.resize(length, None);
	let mut chart = charts::LineChart::new("reflect-pace", words, currency.clone(), labels)
		.series(charts::Series::sparse(previous, last, GRAPE).stroke(charts::Stroke::Dashed))
		.series(charts::Series::sparse(format!("{month} so far"), this, CORAL).stroke(charts::Stroke::Area));
	if day > 0 {
		// Today, with how far ahead of or behind last month the spending is.
		let gap = so_far.saturating_sub(then);
		let label = match gap.signum() {
			1 => format!("Today: {} more than last month", amount(gap.into(), currency)),
			-1 => format!(
				"Today: {} less than last month",
				amount(gap.saturating_neg().into(), currency)
			),
			_ => "Today: level with last month".to_owned(),
		};
		chart = chart
			.now(day - 1)
			.marker(charts::Marker::new((day - 1) as f64, label, SUN));
	}
	chart.render()
}

fn chart(
	report: &Report,
	budget: &Budget,
	as_table: RwSignal<bool>,
	session: &session::Session,
	entity_id: &str,
) -> Element {
	let tabular = as_table.get();
	let wide = navigation::table_width();
	let full_sidebar = navigation::full_sidebar_width();
	// The month still running reads best as a pace: how fast the money is
	// going against last month, read from the register on every width.
	let running = report.months.len() == 1 && report.period.last == budget.current;
	let paced = (running && !tabular && (wide || reads_pace_on_phone()))
		.then(|| pace(session, entity_id, budget))
		.flatten();
	let paced_id = paced.as_ref().map(|pace| pace.id);
	crate::services::display::memo((report.id, tabular, paced_id, full_sidebar, wide), || {
		let currency = &budget.currency;
		let words = chart_words(report, budget);
		let toggle = quiet_action(
			if tabular {
				"Show as chart"
			} else {
				"Show as table"
			},
			if tabular { Icon::Reflect } else { Icon::Books },
		)
		.class("shrink-0 px-1.5")
		.on_press(move || as_table.set(!tabular));
		let header = View()
			.class("flex-row flex-wrap items-center justify-between gap-x-2")
			.child(
				Heading(
					2,
					if paced.is_some() {
						"Spending pace"
					} else {
						"Income and spending"
					},
				)
				.class(DISPLAY)
				.class("min-w-[5.5rem] flex-1 text-lg min-[600px]:text-xl")
				.class(LEADING),
			)
			.child(toggle);
		if let Some(pace) = &paced {
			return View()
				.class("min-w-0 gap-3")
				.child(header)
				.child(pace_chart(pace, budget));
		}

		if tabular {
			return View()
				.class("min-w-0 gap-3")
				.child(header)
				.child(months_view(report, budget, MonthsView::Table { full: false }, wide))
				.child(
					Text(words)
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				);
		}
		let current = budget.current;
		let labels = report
			.months
			.iter()
			.enumerate()
			.map(|(index, month)| {
				let first_of_year = month.date.month() == 1 || index == 0;
				let name =
					if report.period.first.year() != report.period.last.year() && first_of_year {
						calendar::short_month_short_year(month.date)
					} else {
						calendar::short_month(month.date).to_owned()
					};
				// The month still running is not a full bar yet; say so where room allows
				// (on narrow phones the dashed outline and "Still under way" key carry it).
				if month.date == current && report.months.len() > 1 && wide {
					format!("{name} so far")
				} else {
					name
				}
			})
			.collect();
		let clamp = |value: i128| i64::try_from(value).unwrap_or(i64::MAX);
		// Income in mint hachure, spending in coral cross-hatch: the hue and the
		// pattern both tell them apart, and a red-pink flag marks every month
		// that spent more than came in.
		let mut bars = charts::BarChart::new(
			"reflect-chart",
			words,
			currency.clone(),
			labels,
		)
		.bars(charts::Bars::new(
			"Income",
			report.months.iter().map(|month| clamp(month.income)).collect(),
			MINT,
			FillStyle::Hachure,
		))
		.bars(charts::Bars::new(
			"Spending",
			report.months.iter().map(|month| clamp(month.spent)).collect(),
			CORAL,
			FillStyle::CrossHatch,
		))
		.flag(
			report
				.months
				.iter()
				.enumerate()
				// The running month waits on its income, so it carries no flag.
				.filter(|(_, month)| month.spent > month.income && month.date != current)
				.map(|(index, _)| index)
				.collect(),
			"More out than in",
		);
		if let Some(index) = report.months.iter().position(|month| month.date == current) {
			bars = bars.now(index);
			// Beside full months, the one under way is an outline still being
			// filled in, not a bar to compare like for like.
			if report.months.len() > 1 {
				bars = bars.unfinished(index);
			}
		}
		View()
			.class("min-w-0 gap-3")
			.child(header)
			.child(bars.render())
	})
}

/// One of the four figures at the top.
fn figure(
	label: &str,
	hue: Hue,
	value: Element,
	note: Option<String>,
	spoken: String,
	trend: Option<Vec<i64>>,
	open: bool,
) -> Element {
	let content = View()
		.class("min-w-0 gap-1 px-3 py-3")
		.aria_label(spoken)
		.child(
			View()
				.class("h-7 flex-row items-center justify-between gap-2")
				.child(
					Text(label.to_uppercase())
						.aria_hidden(true)
						.class("text-[0.8125rem] font-bold tracking-wider")
						.class(crate::theme::TEXT_INK),
				)
				.children(
					trend
						.filter(|values| values.len() >= 2)
						.map(|values| {
							let words = format!("{label} month by month");
							let line = if open {
								charts::sparkline_open(&values, hue, &words)
							} else {
								charts::sparkline(&values, hue, &words)
							};
							line.aria_hidden(true).class("max-[599px]:hidden")
						}),
				),
		)
		.child(value.aria_hidden(true))
		.children(note.map(|note| {
			Text(note)
				.aria_hidden(true)
				.class("text-sm")
				.class(note_width())
				.class(crate::theme::TEXT_INK_2)
		}));
	// Tall, so the four cards line up even when one note runs to two lines.
	crate::components::sketch::tall_sticker(hue, 61 + label.len() as i64, content)
		.test_id("reflect-figure")
}

/// The width a figure's note has on a native phone while two cards share a
/// line: half the window less its margins and the gap between the cards, and
/// less the card's own padding and shadow.
fn note_width() -> String {
	navigation::native_width()
		.filter(|_| navigation::phone_width())
		.map_or_else(String::new, |width| format!("max-w-[{}px]", (width - 44.0) / 2.0 - 29.0))
}

fn plain_figure(text: String) -> Element {
	Text(text)
		.class(FIGURES)
		.class("text-lg min-[400px]:text-xl min-[600px]:text-2xl")
		.class(LARGE_LEADING)
}

fn figures(report: &Report, budget: &Budget, wide: bool) -> Element {
	let currency = &budget.currency;
	let months = report.months.len() as i128;
	let (income, spent) = (report.income(), report.spent());
	let kept = income - spent;
	let so_far = (report.period.last == budget.current && months == 1).then(|| "So far".to_owned());
	// A month still running often spends before its pay arrives: below zero
	// it reads as "so far", not as an overspend.
	let running = so_far.is_some();
	// Beside full months, the one under way draws its last step dashed.
	let open = months > 1 && report.period.last == budget.current;
	// An average counts full months only: the month under way has not had
	// all its income or bills yet, so it would pull the average down.
	let full = full_months(&report.months, open);
	let average = |pick: fn(&MonthFigures) -> i128| {
		(full.len() > 1).then(|| {
			let total = full.iter().map(|month| pick(month)).sum();
			let words = if open { "a month on average over full months" } else { "a month on average" };
			format!("{} {words}", amount(rounded_average(total, full.len() as i128), currency))
		})
	};
	let kept_state = if running && kept < 0 {
		MoneyState::NothingLeft
	} else {
		MoneyState::of(kept.signum() as i64)
	};
	let kept_note = if kept < 0 && running {
		Some("So far, before the rest of the month's income".to_owned())
	} else if kept < 0 {
		Some("More went out than came in".to_owned())
	} else {
		(income > 0).then(|| format!("{} of income", percent(kept, income)))
	};
	let worth = report.worth.as_ref();
	let worth_note = worth.and_then(worth::note);
	let spoken = |label: &str, value: &str, note: &Option<String>| match note {
		Some(note) => format!("{label} {}. {note}", calm::spoken_amount(value)),
		None => format!("{label} {}", calm::spoken_amount(value)),
	};
	let income_text = amount(income, currency);
	let spent_text = amount(spent, currency);
	let kept_text = kept_words(kept, currency);
	let worth_text = worth.map_or_else(
		|| En.worth_error().to_owned(),
		|v| {
			if v.currency_code == budget.currency {
				amount(v.net_worth_minor.into(), &v.currency_code)
			} else {
				crate::components::balances::named_amount(v.net_worth_minor, &v.currency_code)
			}
		},
	);
	let income_note = average(|month| month.income).or_else(|| so_far.clone());
	let spent_note = average(|month| month.spent).or(so_far);
	let trend = |value: fn(&MonthFigures) -> i128| {
		Some(
			report
				.months
				.iter()
				.map(|month| i64::try_from(value(month)).unwrap_or(0))
				.collect::<Vec<_>>(),
		)
	};
	let cells = [
		figure(
			"Income",
			MINT,
			plain_figure(income_text.clone()),
			income_note.clone(),
			spoken("Income", &income_text, &income_note),
			trend(|month| month.income),
			open,
		),
		figure(
			"Spending",
			CORAL,
			plain_figure(spent_text.clone()),
			spent_note.clone(),
			spoken("Spending", &spent_text, &spent_note),
			trend(|month| month.spent),
			open,
		),
		figure(
			"Kept",
			SUN,
			plain_figure(kept_text.clone())
				.test_id(format!("money-{}", kept_state.name()))
				.class(tone_class(
					"text",
					match kept_state {
						MoneyState::Overspent => OVERSPENT_PEN,
						_ => INK,
					},
				)),
			kept_note.clone(),
			spoken("Kept", &kept_text, &kept_note),
			trend(MonthFigures::kept),
			open,
		),
		figure(
			"Net worth",
			GRAPE,
			plain_figure(worth_text.clone()).class(
				if worth.is_some_and(|v| v.net_worth_minor < 0) {
					crate::theme::TEXT_OVERSPENT_PEN
				} else {
					""
				},
			),
			worth_note.clone(),
			spoken("Net worth", &worth_text, &worth_note),
			None,
			false,
		),
	];
	let grid = if wide {
		View()
			.class("w-full flex-row items-stretch gap-3")
			.children(
				cells
					.into_iter()
					.map(|cell| View().class("relative min-w-0 flex-1").child(cell)),
			)
	} else {
		// Two to a line, or one where larger text leaves no room for both
		// amounts on a phone. No host tells the app how large the text is, so
		// an unseen copy of the line's longer amount gives both cards their
		// least width. The note under an amount must not widen its card: the
		// stylesheet sees to that in a browser, and `note_width` elsewhere.
		let [first, second, third, fourth] = cells;
		let line = |left: (Element, &str), right: (Element, &str)| {
			let longest = if left.1.chars().count() < right.1.chars().count() {
				right.1
			} else {
				left.1
			};
			View()
				.class("w-full flex-row flex-wrap items-stretch gap-3")
				.children([left.0, right.0].map(|cell| {
					View()
						.class("relative min-w-0 shrink grow min-[600px]:basis-0")
						.child(
							View()
								.class("h-0 overflow-hidden px-4")
								.aria_hidden(true)
								.child(plain_figure(longest.to_owned())),
						)
						.child(cell)
				}))
		};
		View()
			.class("w-full gap-3")
			.child(line((first, &income_text), (second, &spent_text)))
			.child(line((third, &kept_text), (fourth, &worth_text)))
	};
	View()
		.role(Role::Group)
		.aria_label(format!("{} at a glance", report.period.label()))
		.test_id("reflect-figures")
		.class("w-full")
		.child(grid)
}

/// `text` set against the right edge of a column `width` wide.
fn right(width: &str, text: Element) -> Element {
	View().class("shrink-0 items-end").class(width).child(text)
}

/// A category's share of the spending: an outline in the control line with
/// the share filled in the secondary ink. Shares are not the state of any
/// money, so they never borrow a status colour.
fn share_bar(share: f64, hue: Hue, seed: i64) -> Element {
	let (width, height) = (240.0, 12.0);
	let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
	let filled = (share.clamp(0.0, 1.0) * (width - 2.0)).max(2.0);
	drawing.paths.extend(charts::scribble(
		(width, height),
		vec![Shape::rectangle(1.0, 2.0, filled, height - 4.0)],
		hue.pen,
		Some((FillStyle::Solid, hue.fill)),
		1.0,
		seed,
	));
	drawing.paths.extend(charts::scribble(
		(width, height),
		vec![Shape::rectangle(1.0, 1.0, width - 2.0, height - 2.0)],
		CONTROL,
		None,
		1.0,
		seed + 1,
	));
	View()
		.class("relative h-3.5 w-full")
		.aria_hidden(true)
		.child(layer(&drawing))
}

fn categories(
	report: &Report,
	budget: &Budget,
	route: &Reflect,
	navigation: &Navigation,
	show_all: RwSignal<bool>,
) -> Element {
	let wide = navigation::table_width();
	let show_all_val = show_all.get();
	crate::services::display::memo(
		(
			report.id,
			wide,
			show_all_val,
			&route.period,
			&route.from,
			&route.to,
			&route.cat,
		),
		|| {
			let currency = &budget.currency;
			let total = report.spent();
			let title = if report.months.len() == 1 {
				format!("Where {} went", calendar::full_month(report.period.first))
			} else {
				"Where the money went".to_owned()
			};
			let header = View()
				.class("min-h-11 flex-row flex-wrap items-center justify-between gap-x-4")
				.child(calm::section_heading(&title).class("max-w-full"))
				.child(
					Text(if report.period.last == budget.current {
						format!("{} so far", amount(total, currency))
					} else {
						amount(total, currency)
					})
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
				);
			if report.categories.is_empty() {
				return View().class("min-w-0 gap-3").child(header).child(
					Text(
						if report.period.last == budget.current && report.months.len() == 1 {
							format!(
								"Nothing spent yet in {}.",
								calendar::full_month(report.period.first)
							)
						} else {
							format!("Nothing spent in {}.", report.period.label())
						},
					)
					.class("text-base"),
				);
			}

			let listed = if wide { LISTED } else { 5 };
			let everything = show_all_val || report.categories.len() <= listed + 1;
			let (shown, rest) = if everything {
				(&report.categories[..], &[][..])
			} else {
				report.categories.split_at(listed)
			};
			// A phone's figures may outgrow their columns, and a name with too
			// little room beside them has the line above to itself.
			let (figure_width, share_width) = if wide {
				("w-[6.5rem]", "w-9")
			} else {
				("min-w-[104px]", "min-w-[36px]")
			};
			let row = |category: &CategorySpend, index: usize| {
				let open = route.cat.as_deref() == Some(category.key());
				let figure = amount(category.spent, currency);
				let share = percent(category.spent, total);
				let spoken = format!(
					"{}, {}, {share} of spending{}",
					category.name,
					calm::spoken_amount(&figure),
					if open { ", open" } else { "" }
				);
				let target = Reflect {
					cat: Some(category.key().to_owned()),
					..route.clone()
				};
				// Bars are measured directly against total spending, so each bar's
				// filled share matches the percentage written beside it on the 0-100% track.
				let bar = crate::services::display::memo((report.id, index), || {
					share_bar(
						category.spent as f64 / total.max(1) as f64,
						category.hue,
						70 + 2 * index as i64,
					)
				});
				let name = calm::name_line(
					&category.name,
					if index == 0 { "font-semibold" } else { "" },
				)
				.class(if wide { "w-44 shrink-0" } else { "min-w-[5rem] flex-1" });
				let figures = [
					right(figure_width, Text(figure).class(FIGURES).class("text-sm")),
					right(
						share_width,
						Text(share)
							.class("text-[0.8125rem]")
							.class(crate::theme::TEXT_INK_3),
					),
				];
				let row = navigation
					.link_replace(target, spoken)
					.role(Role::Link)
					.test_id("reflect-category")
					.class("relative min-h-11 rounded-lg px-2 py-1.5")
					.class(crate::theme::HOVER_BG_MIST)
					.child(calm::row_rule(Rule::Light));
				// A phone sets the bar under the name, where it has the row's width.
				let mut row = if wide {
					row.class("flex-row items-center gap-3")
						.child(name)
						.child(
							View()
								.class("min-w-[8rem] flex-1 justify-center")
								.child(bar),
						)
						.children(figures)
				} else {
					row.class("gap-1.5")
						.child(
							View()
								.class("flex-row flex-wrap items-center justify-end gap-x-3")
								.child(name)
								.child(
									View()
										.class("max-w-full shrink-0 flex-row flex-wrap items-center justify-end gap-x-3")
										.children(figures),
								),
						)
						.child(bar)
				};
				if open {
					row = row.class(crate::theme::BG_SELECT);
				}
				View().role(Role::ListItem).child(row)
			};
			let mut list = View().role(Role::List).aria_label(title.clone()).children(
				shown
					.iter()
					.enumerate()
					.map(|(index, category)| row(category, index)),
			);
			if !rest.is_empty() {
				let others: i128 = rest.iter().map(|category| category.spent).sum();
				list = list.child(
					View().role(Role::ListItem).child(
						Pressable(format!(
							"Show {} more categories, {}",
							rest.len(),
							calm::spoken_amount(&amount(others, currency))
						))
						.class(
							"relative min-h-11 flex-row flex-wrap items-center justify-end gap-x-3 rounded-lg px-2 py-1.5",
						)
						.class(crate::theme::HOVER_BG_MIST)
						.on_press(move || show_all.set(true))
						.child(calm::row_rule(Rule::Light))
						.child(
							Text(format!("{} others", rest.len()))
								.class(if wide {
									"w-44 shrink-0 text-sm font-semibold"
								} else {
									"min-w-[5rem] flex-1 text-sm font-semibold"
								})
								.class(crate::theme::TEXT_BALLPOINT),
						)
						.children(wide.then(|| View().class("min-w-[8rem] flex-1")))
						.child(right(
							figure_width,
							Text(amount(others, currency))
								.class(FIGURES)
								.class("text-sm"),
						))
						.child(right(
							share_width,
							Text(percent(others, total))
								.class("text-[0.8125rem]")
								.class(crate::theme::TEXT_INK_3),
						)),
					),
				);
			}
			View().class("min-w-0 gap-2").child(header).child(list)
		},
	)
}

/// Whether a month's kept figure is a warning: only once the month is over,
/// since the running month's income may not have arrived yet.
fn kept_alert(kept: i128, running: bool) -> bool {
	kept < 0 && !running
}

/// The ink of a month's kept figure: green kept, coral lost, and plain
/// for the month still running below zero.
fn kept_ink(kept: i128, running: bool) -> leptoskit_skribble::Tone {
	match kept.signum() {
		1 => FUNDED_PEN,
		-1 if running => INK_2,
		-1 => OVERSPENT_PEN,
		_ => INK_3,
	}
}

fn kept_badge(
	kept: i128,
	now: bool,
	text: String,
	text_class: &str,
	container_class: &str,
) -> Element {
	View()
		.class(container_class)
		.children(kept_alert(kept, now).then(|| Icon::Alert.draw("size-3.5", OVERSPENT_PEN)))
		.child(
			Text(text)
				.class(FIGURES)
				.class(text_class)
				.class(tone_class("text", kept_ink(kept, now))),
		)
}

#[derive(Clone, Copy)]
enum MonthsView {
	Table { full: bool },
	List,
}

/// The months newest first, either as a table (`full` adds Assigned and Left to
/// assign; the chart's table alternative omits them) or as a compact phone list.
fn months_view(report: &Report, budget: &Budget, mode: MonthsView, wide: bool) -> Element {
	let currency = &budget.currency;
	let month_width = if wide { "w-44" } else { "w-20" };
	let rows = report.months.iter().rev().map(|month| {
		let now = month.date == budget.current;
		let kept = month.kept();
		let income_text = amount(month.income, currency);
		let spent_text = amount(month.spent, currency);
		let kept_text = kept_words(kept, currency);
		match mode {
			MonthsView::List => {
				let name = format!(
					"{}{}",
					calendar::month_year(month.date),
					if now { " so far" } else { "" }
				);
				let line = format!("In {income_text} · Out {spent_text}");
				calm::spoken(
					View()
						.role(Role::ListItem)
						.class("relative min-h-14 flex-row flex-wrap items-center justify-end gap-x-3 py-2")
						.child(calm::row_rule(Rule::Light))
						.child(
							View()
								.class("min-w-[7rem] flex-1 gap-0.5")
								.child(Text(name.clone()).class("text-base").class(if now {
									"font-bold"
								} else {
									""
								}))
								.child(
									Text(line.clone())
										.class("text-sm")
										.class(crate::theme::TEXT_INK_2),
								),
						)
						.child(kept_badge(
							kept,
							now,
							kept_text.clone(),
							"text-base",
							"shrink-0 flex-row items-center gap-1",
						)),
					format!(
						"{name}: {}, kept {}",
						calm::spoken_amount(&line),
						calm::spoken_amount(&kept_text)
					),
				)
			}
			MonthsView::Table { full } => {
				let cell = |text: String| {
					View()
						.role(Role::Cell)
						.class("min-w-0 flex-1 items-end")
						.child(Text(text).class(FIGURES).class("text-sm"))
				};
				let month_label = if wide {
					calendar::month_year(month.date)
				} else {
					calendar::short_month_year(month.date)
				};
				let mut row = View()
					.role(Role::Row)
					.class("relative min-h-11 flex-row items-center gap-3 px-2")
					.child(calm::row_rule(Rule::Light))
					.child(
						View()
							.role(Role::Cell)
							.class(month_width)
							.class("flex-row flex-wrap items-end gap-x-1")
							.child(
								Text(month_label)
									.class("text-sm")
									.class(if now { "font-bold" } else { "" }),
							)
							.children(now.then(|| {
								Text("so far")
									.class("text-[0.8125rem]")
									.class(crate::theme::TEXT_INK_3)
							})),
					)
					.child(cell(income_text));
				if full {
					row = row.child(cell(amount(month.assigned.into(), currency)));
				}
				row = row.child(cell(spent_text)).child(
					kept_badge(
						kept,
						now,
						kept_text,
						"text-sm",
						"min-w-0 flex-1 flex-row items-center justify-end gap-1",
					)
					.role(Role::Cell),
				);
				if full {
					let ready = View().role(Role::Cell).class("min-w-0 flex-1 items-end");
					row = row.child(if month.ready == 0 {
						ready.class("pr-1").child(
							Text(amount(0, currency))
								.class(FIGURES)
								.class("text-sm")
								.class(crate::theme::TEXT_INK_3),
						)
					} else {
						ready.child(
							View()
								.class("-mr-1 flex-row justify-end")
								.child(calm::money_marker_unticked(
									MoneyState::of(month.ready),
									&amount(month.ready.into(), currency),
									"text-sm",
									"size-3",
									88,
								)),
						)
					});
				}
				row
			}
		}
	});
	match mode {
		MonthsView::List => {
			View()
				.role(Role::List)
				.aria_label("Month by month")
				.children(rows)
		}
		MonthsView::Table { full } => {
			let header = |label: &str, right: bool| {
				ledger_layout::column(
					label,
					if right { "min-w-0 flex-1" } else { month_width },
					right,
				)
			};
			let mut head = View()
				.role(Role::Row)
				.class("relative min-h-9 flex-row items-center gap-3 px-2")
				.class(crate::theme::BG_MIST)
				.child(header("Month", false))
				.child(header("Income", true));
			if full {
				head = head.child(header("Assigned", true));
			}
			head = head
				.child(header("Spending", true))
				.child(header("Kept", true));
			if full {
				head = head.child(header("Left to assign", true).class("pr-1"));
			}
			View()
				.role(Role::Table)
				.aria_label(if full {
					"Month by month"
				} else {
					"Income and spending by month"
				})
				.class("w-full")
				.child(head)
				.children(rows)
		}
	}
}

/// The period chips. On a phone they sit at the foot of the screen, under
/// the thumb, and say less.
fn period_chips(
	route: &Reflect,
	navigation: &Navigation,
	compact: bool,
	open_custom: impl Fn() + Send + Sync + Clone + 'static,
) -> Element {
	let chosen = Choice::of(route);
	View()
		.role(Role::Group)
		.aria_label("Period")
		.test_id("reflect-period")
		.class("flex-row flex-wrap items-center gap-2")
		.class(if compact { "w-full" } else { "" })
		.children(Choice::ALL.map(|choice| {
			let label = if compact {
				choice.short()
			} else {
				choice.label()
			};
			let control = chip(label, choice.label().to_owned(), choice == chosen, None);
			if choice == Choice::Custom {
				let open = open_custom.clone();
				return control.on_press(open);
			}
			let navigation = navigation.clone();
			let target = Reflect {
				period: choice.query(),
				from: None,
				to: None,
				cat: None,
				..route.clone()
			};
			control.on_press(move || navigation.replace(target.clone()))
		}))
}

fn shift_month(date: NaiveDate, by: i32) -> Option<NaiveDate> {
	if by < 0 {
		date.checked_sub_months(Months::new(by.unsigned_abs()))
	} else {
		date.checked_add_months(Months::new(by.unsigned_abs()))
	}
}

/// A month with buttons either side to step it.
fn month_stepper(
	label: &str,
	month: NaiveDate,
	earlier: Option<&str>,
	later: Option<&str>,
	draft: RwSignal<Option<Period>>,
	is_first: bool,
) -> Element {
	let month_label = calendar::month_year(month);
	let lower = label.to_lowercase();
	let step = move |by: i32| {
		draft.update(|draft| {
			if let Some(draft) = draft {
				let target = if is_first { &mut draft.first } else { &mut draft.last };
				if let Some(shifted) = shift_month(*target, by) {
					*target = shifted;
				}
			}
		});
	};
	View()
		.role(Role::Group)
		.aria_label(format!("{label}: {month_label}"))
		.class("gap-1")
		.child(Text(label.to_owned()).class("text-sm font-semibold"))
		.child(
			View()
				.class("flex-row items-center gap-1")
				.child(
					icon_button(&format!("Earlier {lower} month"), Icon::Left)
						.unavailable(earlier)
						.on_press(move || step(-1)),
				)
				.child(
					Text(month_label)
						.class("min-w-[9rem] text-center text-base")
						.class(FIGURES),
				)
				.child(
					icon_button(&format!("Later {lower} month"), Icon::Right)
						.unavailable(later)
						.on_press(move || step(1)),
				),
		)
}

fn custom_sheet(
	draft: RwSignal<Option<Period>>,
	current: NaiveDate,
	route: &Reflect,
	navigation: &Navigation,
) -> Option<Element> {
	let period = draft.get()?;
	let too_long = format!("Up to {MAX_MONTHS} months at a time.");
	let from_earlier = Period::new(shift_month(period.first, -1)?, period.last)
		.is_none()
		.then_some(if period.first.year() <= 1900 {
			"That is as early as a budget goes."
		} else {
			too_long.as_str()
		});
	let from_later =
		(period.first >= period.last).then_some("The first month cannot be after the last.");
	let to_earlier =
		(period.last <= period.first).then_some("The last month cannot be before the first.");
	let to_later = if period.last >= current {
		Some("Reflect looks back from this month.")
	} else if Period::new(period.first, shift_month(period.last, 1)?).is_none() {
		Some(too_long.as_str())
	} else {
		None
	};
	let from = month_stepper("From", period.first, from_earlier, from_later, draft, true);
	let to = month_stepper("To", period.last, to_earlier, to_later, draft, false);
	let close = move || draft.set(None);
	let show = {
		let navigation = navigation.clone();
		let route = route.clone();
		HandButton::builder()
			.label(format!("Show {}", period.label()))
			.theme(OPENBUDGET)
			.variant(leptoskit_skribble::ButtonVariant::Primary)
			.class(format!("{BODY} min-h-11 w-full"))
			.on_press(move || {
				draft.set(None);
				navigation.replace(Reflect {
					period: Choice::Custom.query(),
					from: Some(calendar::year_month(period.first)),
					to: Some(calendar::year_month(period.last)),
					cat: None,
					..route.clone()
				});
			})
			.build()
	};
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(Heading(2, "Choose months").class(DISPLAY).class("text-xl"))
		.child(icon_button("Close", Icon::Close).on_press(close));
	let body = View()
		.class("gap-4")
		.child(
			Text(format!(
				"Up to {MAX_MONTHS} months, ending this month at the latest."
			))
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.child(from)
		.child(to);
	Some(ledger_layout::sheet(
		"Choose months",
		"reflect-custom",
		ledger_layout::Form::Fit,
		ledger_layout::Parts::new(ledger_layout::pane(body))
			.header(header)
			.footer(show),
		close,
	))
}

/// What a transaction moved for the category open: its lines in that
/// category, in the budget's currency.
fn moved(view: &TransactionView, category: Option<&str>, currency: &str) -> Option<i64> {
	view.lines
		.iter()
		.filter(|line| line.envelope_id.as_deref() == category)
		.filter_map(|line| {
			line.base_amount_minor.or_else(|| {
				(view.account_currency_code == currency)
					.then_some(line.amount_minor)
					.flatten()
			})
		})
		.reduce(i64::saturating_add)
		.or(view.transaction.base_amount_minor)
}

/// A transaction in the open category with its date and base-currency movement
/// parsed once when fetched rather than re-parsed on every render.
struct CategoryItem {
	view: TransactionView,
	date: Option<NaiveDate>,
	moved: Option<i64>,
}

/// The three payees that took the most from the open category, largest
/// first, with what each took.
fn top_places(items: &[CategoryItem]) -> Vec<(String, i64)> {
	let mut totals: HashMap<&str, i64> = HashMap::new();
	for item in items {
		let Some(minor) = item.moved.filter(|minor| *minor < 0) else {
			continue;
		};
		let name = item
			.view
			.payee_name
			.as_deref()
			.or(item.view.transaction.description.as_deref())
			.unwrap_or("No payee");
		let total = totals.entry(name).or_insert(0);
		*total = total.saturating_add(minor.saturating_abs());
	}
	let mut places: Vec<(String, i64)> = totals
		.into_iter()
		.map(|(name, total)| (name.to_owned(), total))
		.collect();
	places.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
	places.truncate(3);
	places
}

/// Sums `(date, moved)` pairs into `months` using an O(1) month-key index:
/// money out less money back, never below nothing.
fn spent_by_month_entries(
	entries: impl IntoIterator<Item = (Option<NaiveDate>, Option<i64>)>,
	months: &[NaiveDate],
) -> Vec<i64> {
	let index_by_month: HashMap<i32, usize> = months
		.iter()
		.enumerate()
		.map(|(index, &month)| (month_key(month), index))
		.collect();
	let mut totals = vec![0_i64; months.len()];
	for (day, minor) in entries {
		let (Some(day), Some(minor)) = (day, minor) else {
			continue;
		};
		if let Some(&index) = index_by_month.get(&month_key(day)) {
			totals[index] = totals[index].saturating_sub(minor);
		}
	}
	totals.into_iter().map(|total| total.max(0)).collect()
}

/// What the open category spent in each of `months`, from its
/// transactions: money out less money back, never below nothing.
#[cfg(test)]
fn spent_by_month(
	items: &[TransactionView],
	category: Option<&str>,
	currency: &str,
	months: &[NaiveDate],
) -> Vec<i64> {
	spent_by_month_entries(
		items.iter().map(|view| {
			(
				calendar::parse_iso_date(&view.transaction.date),
				moved(view, category, currency),
			)
		}),
		months,
	)
}

/// The open category month by month over the period, as small bars in its
/// hue with the monthly average in words, so a panel answers "is this
/// usual?" before the list.
fn category_months(
	items: &[CategoryItem],
	category: &CategorySpend,
	report: &Report,
	budget: &Budget,
) -> Option<Element> {
	let months: Vec<NaiveDate> = report.months.iter().map(|month| month.date).collect();
	// A capped list would draw the oldest months short.
	if months.len() < 2 || items.len() >= 100 {
		return None;
	}
	let currency = &budget.currency;
	let values = spent_by_month_entries(
		items.iter().map(|item| (item.date, item.moved)),
		&months,
	);
	let running = months.iter().position(|month| *month == budget.current);
	let full: Vec<i64> = values
		.iter()
		.enumerate()
		.filter(|(index, _)| Some(*index) != running)
		.map(|(_, value)| *value)
		.collect();
	let average = (!full.is_empty()).then(|| {
		rounded_average(
			full.iter().map(|value| i128::from(*value)).sum(),
			full.len() as i128,
		) as i64
	});
	let (most, most_value) = values
		.iter()
		.enumerate()
		.max_by_key(|(_, value)| **value)
		.map(|(index, value)| (index, *value))?;
	if most_value == 0 {
		return None;
	}
	let labels: Vec<String> = months
		.iter()
		.map(|&month| calendar::short_month(month).to_owned())
		.collect();
	let average_words = average.map(|average| {
		format!("{} a month on average", amount(average.into(), currency))
	});
	let words = format!(
		"{} by month. {}Most in {}, {}.",
		category.name,
		average_words.as_ref().map_or_else(String::new, |words| {
			format!("{}, over full months. ", capitalise(words))
		}),
		calendar::full_month(months[most]),
		amount(most_value.into(), currency)
	);
	let mut chart =
		charts::BarChart::new("reflect-category-months", words, currency.clone(), labels)
			.bars(charts::Bars::new(
				category.name.clone(),
				values,
				category.hue,
				FillStyle::Hachure,
			))
			.height(140.0);
	if let Some(index) = running {
		chart = chart.now(index).unfinished(index);
	}
	// The chart says its words under the bars: the average and the most.
	Some(chart.render())
}

/// The months an average counts: all of them, or all but the last when
/// the last is still running. Months before any money moved are left out:
/// the budget had not started, so they would pull the average down.
fn full_months(months: &[MonthFigures], open: bool) -> &[MonthFigures] {
	let full = match (open, months.split_last()) {
		(true, Some((_, full))) => full,
		_ => months,
	};
	let started = full
		.iter()
		.position(|month| month.income != 0 || month.spent != 0)
		.unwrap_or(full.len());
	&full[started..]
}

/// `total` over `count`, rounded half away from zero to the minor unit, so
/// £13,942.72 over six months reads £2,323.79, not a truncated £2,323.78.
fn rounded_average(total: i128, count: i128) -> i128 {
	if count == 0 {
		return 0;
	}
	let half = count / 2;
	if total >= 0 { (total + half) / count } else { (total - half) / count }
}

fn capitalise(words: &str) -> String {
	let mut chars = words.chars();
	chars
		.next()
		.map(|first| first.to_uppercase().chain(chars).collect())
		.unwrap_or_default()
}

/// What a transaction in another currency moved for the category open, in
/// its account's own currency, shown under the converted figure.
fn moved_in_account(
	view: &TransactionView,
	category: Option<&str>,
	currency: &str,
) -> Option<String> {
	if view.account_currency_code == currency {
		return None;
	}
	view.lines
		.iter()
		.filter(|line| line.envelope_id.as_deref() == category)
		.filter_map(|line| line.amount_minor)
		.reduce(i64::saturating_add)
		.map(|minor| openbudget_money::format_minor_for_code(minor, &view.account_currency_code))
}

/// The open category's transactions over the period, newest first, each
/// opening in its account's register.
fn transactions(
	session: &session::Session,
	navigation: &Navigation,
	route: &Reflect,
	report: &Report,
	budget: &Budget,
	category: &CategorySpend,
) -> (Element, Element) {
	let close = {
		let navigation = navigation.clone();
		let route = route.clone();
		move || {
			navigation.replace(Reflect {
				cat: None,
				..route.clone()
			})
		}
	};
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(
			Heading(2, category.name.clone())
				.class(DISPLAY)
				.class("min-w-0 shrink")
				.class(crate::theme::SHEET_TITLE),
		)
		.child(icon_button(&format!("Close {}", category.name), Icon::Close).on_press(close));

	let id = category.id.clone();
	let scope = (
		session.generation(),
		route.entity_id.clone(),
		category.key().to_owned(),
		report.period,
	);
	let result = remember_keyed(&scope, || None::<Result<Arc<Vec<CategoryItem>>, ()>>);
	let mut query = TransactionQuery::new(route.entity_id.clone());
	match &id {
		Some(id) => query.envelope_id = Some(id.clone()),
		None => query.uncategorized_only = true,
	}
	let (from, to) = report.period.days();
	query.from_date = Some(from);
	query.to_date = Some(to);
	query.limit = 100;
	let currency = &budget.currency;
	let fetch = {
		let session = session.clone();
		let category_id = id.clone();
		let currency = currency.clone();
		move || {
			let session = session.clone();
			let query = query.clone();
			let category_id = category_id.clone();
			let currency = currency.clone();
			result.set(None);
			tasks::spawn(async move {
				let value = session
					.request(move |client, token| {
						let query = query.clone();
						async move { client.list_transactions(&token, &query).await }
					})
					.await
					.map(|page| {
						let parsed = page
							.items
							.into_iter()
							.map(|view| {
								let date = calendar::parse_iso_date(&view.transaction.date);
								let moved = moved(&view, category_id.as_deref(), &currency);
								CategoryItem { view, date, moved }
							})
							.collect();
						Arc::new(parsed)
					})
					.map_err(|_| ());
				result.try_update(|state| *state = Some(value));
			});
		}
	};
	let initial = fetch.clone();
	let _started = remember_keyed(&scope, move || {
		initial();
		true
	});

	let hue = category.hue;
	// The period's figure leads, on a sticker in the category's own hue.
	let summary = crate::components::sketch::sticker(
		hue,
		41,
		View()
			.class("gap-0.5 px-4 py-3")
			.aria_label(format!(
				"{} in {}",
				amount(category.spent, currency),
				report.period.label()
			))
			.child(
				Text(amount(category.spent, currency))
					.class(FIGURES)
					.class("text-3xl font-semibold")
					.class(tone_class("text", OPENBUDGET.on(hue.wash))),
			)
			.child(
				Text(format!("spent in {}", report.period.label()))
					.class("text-sm")
					.class(tone_class("text", OPENBUDGET.on(hue.wash))),
			),
	);
	let list = match result.get() {
		None => {
			View()
				.aria_label("Loading transactions")
				.class("gap-2")
				.child(Status("Loading transactions…").class("text-sm"))
				.child(pencil_mark("M1 12 Q44 10 99 12", "h-4 w-2/3"))
				.child(pencil_mark("M1 12 Q44 10 99 12", "h-4 w-1/2"))
				.child(pencil_mark("M1 12 Q44 10 99 12", "h-4 w-3/5"))
		}
		Some(Err(())) => calm::error_retry("Could not load these transactions.", fetch),
		Some(Ok(items)) if items.is_empty() => {
			Text("No transactions in this period.").class("text-base")
		}
		Some(Ok(items)) => {
			let places = top_places(&items);
			let more = (items.len() >= 100).then(|| {
				Text("Showing the latest 100. The rest are in Accounts.")
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2)
			});
			let months = category_months(&items, category, report, budget);
			View()
				.class("gap-1")
				.children(months.map(|months| View().class("pb-3").child(months)))
				.children((places.len() > 1).then(|| {
					View()
						.class("gap-1 pb-2")
						.child(
							Text("Where it went most")
								.class("text-[0.8125rem] font-bold")
								.class(crate::theme::TEXT_INK_3),
						)
						.child(View().class("flex-row flex-wrap gap-2").children(
							places.iter().map(|(name, minor)| {
								View()
									.class("flex-row items-center gap-1 rounded-lg px-2 py-1")
									.class(tone_class("bg", hue.wash))
									.child(
										Text(name.clone())
											.class("text-sm font-semibold")
											.class(tone_class("text", OPENBUDGET.on(hue.wash))),
									)
									.child(
										Text(amount((*minor).into(), currency))
											.class(FIGURES)
											.class("text-[0.8125rem]")
											.class(tone_class("text", OPENBUDGET.on(hue.wash))),
									)
							}),
						))
				}))
				.child(
					View()
						.role(Role::List)
						.aria_label(format!("{} transactions", category.name))
						.children(items.iter().map(|item| {
							let view = &item.view;
							let day = item.date.map_or_else(String::new, calendar::day_month);
							let name = view
								.payee_name
								.clone()
								.or_else(|| view.transaction.description.clone())
								.unwrap_or_else(|| "No payee".into());
							let minor = item.moved;
							let figure = minor
								.map(|minor| amount(minor.into(), currency))
								.unwrap_or_default();
							// Spending reads as a plain figure here; money back is
							// marked as such.
							let shown = minor.map_or_else(String::new, |minor| {
								if minor > 0 {
									format!("+{}", amount(minor.into(), currency))
								} else {
									amount(minor.saturating_abs().into(), currency)
								}
							});
							let back = minor.is_some_and(|minor| minor > 0);
							let original = moved_in_account(view, id.as_deref(), currency);
							let target = Accounts {
								initial_account_id: Some(view.transaction.account_id.clone()),
								txn: view.transaction.id.clone(),
								..Accounts::new(route.entity_id.clone())
							};
							let spoken = match &original {
								Some(original) => {
									format!(
										"{day}, {name}, {}, {}, {} in the account",
										view.account_name,
										calm::spoken_amount(&figure),
										calm::spoken_amount(original)
									)
								}
								None => {
									format!(
										"{day}, {name}, {}, {}",
										view.account_name,
										calm::spoken_amount(&figure)
									)
								}
							};
							let figure = View()
								.class("shrink-0 items-end")
								.child(Text(shown).class(FIGURES).class("text-sm").class(
									if back {
										crate::theme::TEXT_FUNDED_PEN
									} else {
										""
									},
								))
								.children(original.map(|original| {
									Text(original)
										.class(FIGURES)
										.class("text-[0.8125rem]")
										.class(crate::theme::TEXT_INK_2)
								}));
							View().role(Role::ListItem).child(
								navigation
									.link(target, spoken)
									.role(Role::Link)
									.class(
										"relative min-h-12 flex-row items-center gap-3 rounded-lg px-1 py-1.5",
									)
									.class(crate::theme::HOVER_BG_MIST)
									.child(calm::row_rule(Rule::Light))
									.child(
										Text(day)
											.class("w-14 shrink-0 text-sm")
											.class(crate::theme::TEXT_INK_2),
									)
									.child(
										View()
											.class("min-w-0 flex-1")
											.child(calm::one_line(
												name,
												calm::Line::Body,
												"font-semibold",
											))
											.child(calm::one_line(
												view.account_name.clone(),
												calm::Line::Small,
												"",
											)),
									)
									.child(figure),
							)
						})),
				)
				.children(more)
		}
	};
	let body = View().class("gap-3").child(summary).child(list);
	(header, body)
}

/// Pencil strokes in the page's shape while the figures arrive.
fn pencil() -> Element {
	let line = "M1 12 Q44 10 99 12";
	let shape = View()
		.class("w-full gap-5")
		.child(
			View()
				.class("flex-row flex-wrap gap-3")
				.children((0..4).map(|_| pencil_mark(line, "h-10 min-w-[8rem] flex-1"))),
		)
		.child(pencil_mark(
			"M1 2 Q49 1 99 2 L99 24 Q49 25 1 24 Z M8 24 L8 14 M14 24 L14 10 M30 24 L30 12 M36 24 L36 9 M52 24 L52 13 M58 24 L58 11 M74 24 L74 8 M80 24 L80 12",
			"h-48 w-full",
		))
		.children((0..5).map(|_| pencil_mark(line, "h-6 w-full")));
	ledger_layout::sketch("reflect", "Loading months", "Reading your months…", shape)
}

#[component]
pub fn Page(route: &Reflect, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};

	if session.signed_out() {
		let navigation = navigation.clone();
		return View()
			.class("gap-3 p-4")
			.child(calm::title_in("Reflect", crate::theme::GRAPE))
			.child(Text("Sign in to see your reports."))
			.child(
				HandButton::builder()
					.label("Sign in")
					.theme(OPENBUDGET)
					.variant(leptoskit_skribble::ButtonVariant::Primary)
					.class(format!("{BODY} min-h-11 px-3 py-2"))
					.on_press(move || navigation.replace(Login))
					.build(),
			);
	}

	let generation = session.generation();
	let key = (route.entity_id.clone(), generation);
	let screen = Screen {
		budget: remember_keyed(&key, || None::<Arc<Budget>>),
		report: remember_keyed(&key, || Load::Loading),
		request: remember_keyed(&key, || 0_u64),
		generation,
	};
	let want = (
		key.clone(),
		route.period.clone(),
		route.from.clone(),
		route.to.clone(),
	);
	{
		let (session, navigation, route) = (session.clone(), navigation.clone(), route.clone());
		let _requested = remember_keyed(&want, move || {
			screen.load(session, navigation, route);
			true
		});
	}
	if live::observe(&route.entity_id, &want, Area::Reports, false) == LiveUpdate::Refresh {
		screen.read_report(session.clone(), navigation.clone(), route.clone(), true);
	}
	let as_table = remember_keyed(&key, || false);
	let show_all = remember_keyed(&want, || false);
	let custom = remember_keyed(&key, || None::<Period>);

	let wide = navigation::table_width();
	let budget = screen.budget.get();
	let open_custom = {
		let budget = budget.clone();
		let route = route.clone();
		move || {
			if let Some(budget) = &budget {
				custom.set(Some(Period::resolve(&route, budget.current)));
			}
		}
	};

	let heading = calm::with_squiggle(
		Heading(1, "Reflect")
			.class(DISPLAY)
			.class("text-3xl")
			.class(LARGE_LEADING)
			.focus_on(calm::on_arrival(
				"Reflect",
				leptoskit::native::FocusRequest::new(),
			)),
		crate::theme::GRAPE,
	);
	let report = screen.report.get();
	let period_label = match &report {
		Load::Ready(report) => Some(report.period.label()),
		_ => None,
	};
	let in_currency = budget.as_ref().map(|budget| {
		let note = Text(match &report {
			Load::Ready(report)
				if let Some(view) = &report.worth
					&& view.currency_code != budget.currency =>
			{
				En.worth_different(&budget.currency, &view.currency_code)
			}
			_ => format!("All figures in {}", budget.currency),
		})
		.class("text-sm")
		.class(crate::theme::TEXT_INK_2);
		match &period_label {
			Some(label) => View()
				.class("flex-row flex-wrap items-center gap-1.5")
				.child(Text(label.clone()).class("text-sm").class(crate::theme::TEXT_INK_2))
				.child(Text("·").aria_hidden(true).class("text-sm").class(crate::theme::TEXT_INK_2))
				.child(note),
			None => note,
		}
	});
	let cut_spending_link = {
		let nav = navigation.clone();
		let entity_id = route.entity_id.clone();
		quiet_action(En.spending_cuts_title(), Icon::Reflect).on_press(move || {
			nav.navigate(CutSpending::new(entity_id.clone()));
		})
	};
	let header =
		if wide {
			View()
				.class("w-full flex-row flex-wrap items-center justify-between gap-x-6 gap-y-2")
				.child(heading)
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-x-4 gap-y-2")
						.child(period_chips(route, navigation, false, open_custom.clone()))
						.child(cut_spending_link)
						.children(in_currency),
				)
		} else {
			View()
				.class("w-full gap-2.5")
				.child(
					View()
						.class("w-full flex-row flex-wrap items-start justify-between gap-2")
						.child(
							View()
								.class("min-w-[7rem] flex-1 gap-0.5")
								.child(heading)
								.children(
									period_label
										.as_ref()
										.zip(budget.as_ref())
										.map(|(label, budget)| {
											Text(format!("{label} · in {}", budget.currency))
												.class("text-sm")
												.class(crate::theme::TEXT_INK_2)
										}),
								),
						)
						.child(cut_spending_link),
				)
				.child(period_chips(route, navigation, true, open_custom.clone()))
		};

	let mut detail = None;
	let body = match (&report, &budget) {
		(Load::Ready(report), Some(budget)) if report.is_empty() => {
			View()
				.class("w-full gap-3 py-6")
				.child(calm::empty_card_with_art(
					crate::components::nest::Reaction::Sleep.show("size-20"),
					GRAPE,
					if report.period.last == budget.current && report.months.len() == 1 {
						format!(
							"Nothing spent yet in {}.",
							calendar::full_month(report.period.first)
						)
					} else {
						format!(
							"Nothing came in or went out in {}. Spending you add in Accounts shows here.",
							report.period.label()
						)
					},
					None,
				))
		}
		(Load::Ready(report), Some(budget)) => {
			if let Some(category) = route.cat.as_deref().and_then(|key| {
				report
					.categories
					.iter()
					.find(|category| category.key() == key)
			}) {
				detail = Some(transactions(
					&session, navigation, route, report, budget, category,
				));
			}
			let docks = detail.is_some();
			// A column only grows when the two sit side by side; stacked, it
			// keeps the height of what it holds.
			let beside = if docks {
				"min-[1800px]:flex-1"
			} else {
				"min-[1440px]:flex-1"
			};
			let figures = crate::services::display::memo((report.id, wide, note_width()), || {
				figures(report, budget, wide)
			});
			let chart = chart(report, budget, as_table, &session, &route.entity_id);
			let spending = categories(report, budget, route, navigation, show_all);
			let months = crate::services::display::memo((report.id, wide), || {
				months_view(
					report,
					budget,
					if wide {
						MonthsView::Table { full: true }
					} else {
						MonthsView::List
					},
					wide,
				)
			});
			View()
				.class("w-full gap-8")
				.child(figures)
				.child(
					View()
						// Side by side once each column has room for its rows: later
						// while an inspector takes 400 points beside the page.
						.class(if docks {
							"w-full gap-8 min-[1800px]:flex-row min-[1800px]:gap-10"
						} else {
							"w-full gap-8 min-[1440px]:flex-row min-[1440px]:gap-10"
						})
						.child(View().class("min-w-0").class(beside).child(chart))
						.child(View().class("min-w-0").class(beside).child(spending)),
				)
				.child(
					View()
						.class("w-full gap-2")
						.child(calm::section_heading("Month by month"))
						.child(months),
				)
		}
		(Load::Failed, _) => {
			let (session, navigation, route) = (session.clone(), navigation.clone(), route.clone());
			calm::error_retry(
				"Could not load Reflect. Check your connection and try again.",
				move || screen.load(session.clone(), navigation.clone(), route.clone()),
			)
		}
		_ => pencil(),
	};

	let main = ScrollView().class("min-h-0 min-w-0 flex-1").child(
		View()
			.class("w-full gap-6 px-4 py-4 pb-10 min-[600px]:px-5 min-[900px]:px-6 min-[900px]:py-6")
			.child(header)
			.child(body)
			.children(match &report {
				Load::Ready(report) => Some(if let Some(view) = &report.worth {
					worth::panel(&session, view)
				} else {
					let (session, navigation, route) =
						(session.clone(), navigation.clone(), route.clone());
					calm::error_retry(En.worth_error(), move || {
						screen.load(session.clone(), navigation.clone(), route.clone())
					})
				}),
				_ => None,
			})
			.children(
				budget
					.as_ref()
					.filter(|_| matches!(report, Load::Ready(_)))
					.and_then(|budget| {
						crate::components::crypto_breakdown::section(
							&session,
							&route.entity_id,
							&budget.currency,
						)
					}),
			),
	);

	let mut docked = None;
	let mut sheet = None;
	if let Some((header, detail)) = detail {
		docked = Some(
			View()
				.role(Role::Complementary)
				.aria_label("Transactions")
				.test_id("reflect-inspector")
				.class(widths::DOCKED)
				.class("relative w-[360px] shrink-0 min-[1600px]:w-[400px]")
				.child(
					View()
						.aria_hidden(true)
						.class("absolute top-0 bottom-0 left-0 w-px")
						.class(crate::theme::BG_RULE),
				)
				.child(ledger_layout::docked_header(header.clone()))
				.child(ledger_layout::pane(detail.clone()).class("grow")),
		);
		if !navigation::inspector_docks() {
			let navigation = navigation.clone();
			let route = route.clone();
			sheet = Some(
				ledger_layout::sheet(
					"Transactions",
					"reflect-sheet",
					ledger_layout::Form::Full,
					ledger_layout::Parts::new(ledger_layout::pane(detail)).header(header),
					move || {
						navigation.replace(Reflect {
							cat: None,
							..route.clone()
						})
					},
				)
				.class(widths::UNDOCKED),
			);
		}
	}
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let navigation = navigation.clone();
		let route = route.clone();
		crate::navigation::on_system_back(move || {
			if custom.get_untracked().is_some() {
				custom.set(None);
				return true;
			}
			if route.cat.is_none() {
				return false;
			}
			navigation.replace(Reflect {
				cat: None,
				..route.clone()
			});
			true
		});
	}

	let custom_sheet = budget
		.as_ref()
		.and_then(|budget| custom_sheet(custom, budget.current, route, navigation));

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
		.children(sheet)
		.children(custom_sheet)
}

#[cfg(test)]
mod pace_tests {
	use super::*;

	fn view(date: &str, lines: serde_json::Value, transfer: bool) -> TransactionView {
		let mut value = serde_json::json!({
			"transaction": {"id": date, "accountId": "a", "date": format!("{date}T00:00:00.000Z"), "amountMinor": -1},
			"accountCurrencyCode": "GBP", "accountName": "Everyday",
			"lines": lines,
		});
		if transfer {
			value["transferPeer"] = serde_json::json!({"accountId": "b", "accountName": "Savings"});
		}
		serde_json::from_value(value).unwrap()
	}

	#[test]
	fn an_average_rounds_to_the_nearest_penny() {
		assert_eq!(rounded_average(1_394_272, 6), 232_379);
		assert_eq!(rounded_average(-1_394_272, 6), -232_379);
		assert_eq!(rounded_average(10, 4), 3);
		assert_eq!(rounded_average(5, 0), 0);
		let month = |income| MonthFigures {
			date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
			income,
			spent: 0,
			assigned: 0,
			ready: 0,
		};
		let months = [month(300), month(100), month(20)];
		assert_eq!(full_months(&months, true).len(), 2, "the running month is left out");
		assert_eq!(full_months(&months, false).len(), 3);
		let new = [month(0), month(0), month(300), month(0), month(20)];
		assert_eq!(full_months(&new, true).len(), 2, "months before the budget started are left out");
		assert!(full_months(&[month(0), month(20)], true).is_empty());
	}

	#[test]
	fn a_category_adds_up_month_by_month_with_refunds_taken_off() {
		let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
		let items = [
			view("2026-10-04", serde_json::json!([{"amountMinor": -4000, "envelopeId": "food"}]), false),
			view("2026-10-20", serde_json::json!([{"amountMinor": -1000, "envelopeId": "food"}]), false),
			// Money back in November comes off November.
			view("2026-11-02", serde_json::json!([{"amountMinor": -3000, "envelopeId": "food"}]), false),
			view("2026-11-09", serde_json::json!([{"amountMinor": 500, "envelopeId": "food"}]), false),
			// Another category, and a month outside the period, are left out.
			view("2026-11-10", serde_json::json!([{"amountMinor": -900, "envelopeId": "fun"}]), false),
			view("2026-09-30", serde_json::json!([{"amountMinor": -700, "envelopeId": "food"}]), false),
		];
		let months = [day("2026-10-01"), day("2026-11-01"), day("2026-12-01")];
		assert_eq!(
			spent_by_month(&items, Some("food"), "GBP", &months),
			vec![5000, 2500, 0]
		);
	}

	#[test]
	fn pace_adds_up_spending_by_day_and_stops_at_today() {
		let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
		let items = [
			view("2026-12-02", serde_json::json!([{"amountMinor": -500, "envelopeId": "food"}]), false),
			view("2026-12-02", serde_json::json!([{"amountMinor": -250, "envelopeId": "fun"}]), false),
			// Money in and a transfer are not spending; money out with no
			// category is, as the Spending figure counts it.
			view("2026-12-03", serde_json::json!([{"amountMinor": 9000}]), false),
			view("2026-12-04", serde_json::json!([{"amountMinor": -1999}]), false),
			view("2026-12-03", serde_json::json!([{"amountMinor": -700, "envelopeId": "food"}]), true),
			view("2026-11-30", serde_json::json!([{"amountMinor": -100, "envelopeId": "food"}]), false),
			view("2026-10-31", serde_json::json!([{"amountMinor": -999, "envelopeId": "food"}]), false),
		];
		let pace = pace_from(&items, "GBP", day("2026-12-01"), day("2026-12-04"));
		assert_eq!(pace.this, vec![0, 750, 750, 2749]);
		assert_eq!(pace.days, 31);
		assert_eq!(pace.last.len(), 30);
		assert_eq!(pace.last.last(), Some(&100));
	}
}
