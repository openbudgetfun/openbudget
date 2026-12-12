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

use std::collections::BTreeMap;

use chrono::Datelike;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Shape;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkPath;
use leptoskit_skribble::skribble_core::InkScaling;
use leptoskit_skribble::skribble_core::Scribble;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::currency_symbol_for_code;
use openbudget_money::format_minor_total_for_code;
use openbudget_money::normalize_currency_code;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::FxQuoteView;
use openbudget_serverpod_client::ReportGrouping;
use openbudget_serverpod_client::TransactionQuery;
use openbudget_serverpod_client::TransactionView;

use crate::components::calm::Rule;
use crate::components::charts;
use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::pencil_mark;
use crate::components::ledger_layout::quiet_action;
use crate::components::ledger_layout::{self};
use crate::components::sketch::HandButton;
use crate::components::widths;
use crate::navigation;
use crate::routes::Accounts;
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
		// Match Serverpod's MonthKey range, and keep the chart readable.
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
					.and_then(parse_month)
					.zip(route.to.as_deref().and_then(parse_month))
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
			return self.last.format("%B %Y").to_string();
		}
		if self.first.year() == self.last.year() {
			return format!(
				"{} – {}",
				self.first.format("%b"),
				self.last.format("%b %Y")
			);
		}
		format!(
			"{} – {}",
			self.first.format("%b %Y"),
			self.last.format("%b %Y")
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
		(wire_day(self.first), wire_day(end))
	}
}

fn wire_day(day: NaiveDate) -> String {
	format!("{day}T00:00:00.000Z")
}

fn parse_month(text: &str) -> Option<NaiveDate> {
	let (year, month) = text.trim().split_once('-')?;
	if year.len() != 4 || month.len() != 2 {
		return None;
	}
	NaiveDate::from_ymd_opt(year.parse().ok()?, month.parse().ok()?, 1)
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
	entity: openbudget_serverpod_client::Entity,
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
}

impl CategorySpend {
	fn key(&self) -> &str {
		self.id.as_deref().unwrap_or(UNCATEGORISED)
	}
}

/// What everything is worth today, in the budget's currency.
#[derive(Clone, Debug, Default)]
struct Worth {
	total: i128,
	accounts: usize,
	/// The rates used for accounts in other currencies.
	rates: Vec<FxQuoteView>,
	/// Balances left out because no rate was found, by currency.
	missing: Vec<(String, i64)>,
}

#[derive(Clone, Debug)]
struct Report {
	period: Period,
	months: Vec<MonthFigures>,
	categories: Vec<CategorySpend>,
	/// Every category the period read, spent in or not, so colours are
	/// dealt over the whole budget as Plan deals them.
	names: Vec<String>,
	worth: Worth,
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
/// agrees on what "this month" is.
async fn read_budget(client: Client, token: String, entity_id: String) -> Result<Budget, Error> {
	let summary = client
		.list_entity_summaries(&token)
		.await?
		.into_iter()
		.find(|summary| summary.entity.id.as_deref() == Some(entity_id.as_str()))
		.ok_or(Error::InvalidPayload)?;
	Ok(Budget {
		currency: summary.entity.base_currency_code.clone(),
		current: month_of(summary.month).ok_or(Error::InvalidPayload)?,
		time_zone: summary.entity.time_zone.clone(),
		entity: summary.entity,
	})
}

async fn read(
	client: Client,
	token: String,
	route: Reflect,
	budget: Budget,
) -> Result<Report, Error> {
	let entity_id = route.entity_id.as_str();
	let period = Period::resolve(&route, budget.current);
	let (first, last) = (month_key(period.first), month_key(period.last));
	// Every category's name, so colours are dealt over the same set Plan
	// deals them over; without it a category keeps its own hue.
	let envelopes = async { Ok::<_, Error>(client.list_envelopes(&token, entity_id).await.unwrap_or_default()) };
	let (rows, mut summaries, accounts, envelopes) = futures::try_join!(
		client.report_spending(
			&token,
			entity_id,
			first,
			last,
			ReportGrouping::Envelope,
			true
		),
		client.report_month_summaries(&token, entity_id, first, last),
		client.list_accounts(&token, entity_id),
		envelopes,
	)?;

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
	let months = period
		.months()
		.zip(summaries)
		.map(|(date, summary)| {
			MonthFigures {
				date,
				income: summary.income_minor.into(),
				spent: rows
					.iter()
					.filter(|row| row.month == Some(month_key(date)))
					.map(|row| spent(row.outflow_minor))
					.sum(),
				assigned: summary.allocated_minor,
				ready: summary.ready_to_assign_minor,
			}
		})
		.collect();

	let mut categories = BTreeMap::<Option<String>, CategorySpend>::new();
	for row in &rows {
		let entry = categories.entry(row.group_id.clone()).or_insert_with(|| {
			CategorySpend {
				id: row.group_id.clone(),
				name: if row.group_id.is_some() {
					row.name.clone()
				} else {
					"Uncategorised".into()
				},
				spent: 0,
			}
		});
		entry.spent += spent(row.outflow_minor);
	}
	let mut names: Vec<String> = categories.values().filter(|category| category.id.is_some()).map(|category| category.name.clone()).collect();
	names.extend(envelopes.into_iter().map(|envelope| envelope.name));
	let mut categories: Vec<_> = categories
		.into_values()
		.filter(|category| category.spent > 0)
		.collect();
	categories.sort_by(|a, b| b.spent.cmp(&a.spent).then_with(|| a.name.cmp(&b.name)));

	// The native hosts have no browser clock, so the day comes from the host's
	// time in the budget's zone, or the budget's own month before it has one.
	let today = crate::services::entity_today(&budget.time_zone).unwrap_or(budget.current);
	let worth = worth(&client, &token, &budget.currency, today, accounts).await;
	Ok(Report {
		period,
		months,
		categories,
		names,
		worth,
	})
}

/// Every open account's balance, in the budget's currency. Accounts in other
/// currencies are converted at the stored rate for today; a balance with no
/// rate is left out and named, never guessed.
async fn worth(
	client: &Client,
	token: &str,
	base: &str,
	today: NaiveDate,
	accounts: Vec<Account>,
) -> Worth {
	let open: Vec<_> = accounts
		.into_iter()
		.filter(|account| account.closed_at.is_none())
		.collect();
	let base = normalize_currency_code(base);
	let totals = openbudget_money::aggregate_minor_by_currency(
		open.iter()
			.map(|account| (account.currency_code.as_str(), account.balance_minor)),
	)
	.unwrap_or_default();
	let mut worth = Worth {
		accounts: open.len(),
		..Worth::default()
	};
	let today = wire_day(today);
	for (code, minor) in totals {
		if code == base {
			worth.total += i128::from(minor);
			continue;
		}
		let converted = match client.fx_quote(token, &code, &base, &today).await {
			Ok(quote) => {
				convert_minor_units(
					minor,
					&quote.rate,
					currency_decimals_for_code(&code),
					currency_decimals_for_code(&base),
				)
				.map(|converted| (converted, quote))
			}
			Err(_) => None,
		};
		match converted {
			Some((converted, quote)) => {
				worth.total += i128::from(converted);
				worth.rates.push(quote);
			}
			None => worth.missing.push((code, minor)),
		}
	}
	worth
}

#[derive(Clone, Debug)]
enum Load {
	Loading,
	Failed,
	Ready(Report),
}

#[derive(Clone, Copy)]
struct Screen {
	budget: RwSignal<Option<Budget>>,
	report: RwSignal<Load>,
	request: RwSignal<u64>,
	generation: u64,
}

impl Screen {
	fn load(self, session: session::Session, navigation: Navigation, route: Reflect) {
		let request = self.request.get_untracked().wrapping_add(1);
		self.request.set(request);
		self.report.set(Load::Loading);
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
				}
			};
			let result = match budget {
				Ok(budget) => {
					// Kept even if the reports fail, so a retry reads only them.
					if current() && session.generation() == self.generation {
						self.budget.set(Some(budget.clone()));
						session.remember_entities([budget.entity.clone()]);
					}
					session
						.request(move |client, token| {
							read(client, token, route.clone(), budget.clone())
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
				Ok(report) => self.report.set(Load::Ready(report)),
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
	let over: Vec<_> = report
		.months
		.iter()
		// The running month is still waiting on its income, so it is not
		// called out for spending more than came in.
		.filter(|month| month.spent > month.income && month.date != budget.current)
		.map(|month| month.date.format("%B").to_string())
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
					month.date.format("%B")
				)),
				None => words.push_str(" Every month, less went out than came in."),
			}
		}
		[] => {}
		[_] if months == 1 => words.push_str(" More went out than came in."),
		names => {
			let listed = if names.len() > 3 {
				format!("{} and {} more", names[..3].join(", "), names.len() - 3)
			} else if let [rest @ .., last] = names {
				if rest.is_empty() {
					last.clone()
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

/// Paths for `shapes` drawn with the hand's wobble.
fn scribble(
	size: (f64, f64),
	shapes: Vec<Shape>,
	stroke: Tone,
	fill: Option<(FillStyle, Tone)>,
	stroke_width: f32,
	seed: i64,
) -> Vec<InkPath> {
	if shapes.is_empty() {
		return Vec::new();
	}
	let mut sketch = Scribble::new(size.0 as f32, size.1 as f32, shapes);
	sketch.seed = seed;
	sketch.stroke = stroke;
	sketch.theme = leptoskit_skribble::Theme {
		stroke_width,
		..OPENBUDGET
	};
	if let Some((style, tone)) = fill {
		sketch.fill_style = style;
		sketch.fill = tone;
	}
	sketch
		.drawing()
		.map(|drawing| drawing.paths)
		.unwrap_or_default()
}

/// Spending added up day by day: this month so far against the whole of last
/// month, for the month still running.
#[derive(Clone, Debug, PartialEq)]
struct Pace {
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
		let Some(day) = view
			.transaction
			.date
			.get(..10)
			.and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
		else {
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
		this,
		last: running(last),
		days,
	}
}

/// The running month's pace, read once from the register: this month's and
/// last month's transactions. `None` until they arrive, or when they could
/// not be read or run past one page.
fn pace(session: &session::Session, entity_id: &str, budget: &Budget) -> Option<Pace> {
	let current = budget.current;
	let scope = (session.generation(), entity_id.to_owned(), month_key(current));
	let result = remember_keyed(&scope, || None::<Option<Pace>>);
	let _started = remember_keyed(&scope, {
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
			query.from_date = Some(wire_day(previous));
			query.to_date = Some(wire_day(end));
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
				let value = complete.then(|| pace_from(&items, &currency, current, today));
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
	let month = budget.current.format("%B").to_string();
	let previous = budget
		.current
		.checked_sub_months(Months::new(1))
		.map(|date| date.format("%B").to_string())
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
		.series(charts::Series::sparse(previous.clone(), last, GRAPE).stroke(charts::Stroke::Dashed))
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
	let currency = &budget.currency;
	let words = chart_words(report, budget);
	let tabular = as_table.get();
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
	// The month still running reads best as a pace: how fast the money is
	// going against last month. Wide windows read it from the register.
	let running = report.months.len() == 1 && report.period.last == budget.current;
	let paced = (running && !tabular && navigation::table_width())
		.then(|| pace(session, entity_id, budget))
		.flatten();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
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
			.class("min-w-0 shrink text-lg min-[600px]:text-xl")
			.class(LEADING),
		)
		.child(toggle);
	if let Some(pace) = paced {
		return View()
			.class("min-w-0 gap-3")
			.child(header)
			.child(pace_chart(&pace, budget));
	}

	if tabular {
		return View()
			.class("min-w-0 gap-3")
			.child(header)
			.child(month_table(report, budget, false))
			.child(
				Text(words)
					.class("text-sm")
					.class(tone_class("text", INK_2)),
			);
	}
	let current = budget.current;
	let labels = report
		.months
		.iter()
		.enumerate()
		.map(|(index, month)| {
			let first_of_year = month.date.month() == 1 || index == 0;
			let name = if report.period.first.year() != report.period.last.year() && first_of_year {
				month.date.format("%b %y").to_string()
			} else {
				month.date.format("%b").to_string()
			};
			// The month still running is not a full bar yet; say so where room allows
			// (on narrow phones the dashed outline and "Still under way" key carry it).
			if month.date == current && report.months.len() > 1 && navigation::table_width() {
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
		.class("min-w-0 gap-2 min-[360px]:gap-3")
		.child(header)
		.child(bars.render())
}

/// One of the four figures at the top.
fn figure(
	label: &str,
	hue: Hue,
	value: Element,
	note: Option<String>,
	spoken: String,
	(trend, open): (Option<Vec<i64>>, bool),
	stacked: bool,
) -> Element {
	let headline = View()
		.class(if stacked {
			"w-full flex-row flex-wrap items-center justify-between gap-x-2"
		} else {
			"gap-0.5 min-[360px]:gap-1"
		})
		.child(
			View()
				.class("min-h-5 flex-row items-center justify-between gap-2 min-[600px]:h-7")
				.child(
					Text(label.to_uppercase())
						.aria_hidden(true)
						.class("text-[0.8125rem] font-bold tracking-wider")
						.class(tone_class("text", INK)),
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
		.child(value.aria_hidden(true));
	let content = View()
		.class("min-w-0 gap-0.5 px-1.5 py-1.5 min-[360px]:gap-1 min-[360px]:px-2.5 min-[360px]:py-2")
		.class("min-[600px]:px-3 min-[600px]:py-3")
		.aria_label(spoken)
		.child(headline)
		.children(note.map(|note| {
			Text(note)
				.aria_hidden(true)
				.class("text-[0.8125rem] min-[360px]:text-sm")
				.class(tone_class("text", INK_2))
		}));
	// Only cards beside one another need to match heights.
	let sticker = if stacked {
		crate::components::sketch::sticker
	} else {
		crate::components::sketch::tall_sticker
	};
	sticker(hue, 61 + label.len() as i64, content).test_id("reflect-figure")
}

fn plain_figure(text: String) -> Element {
	Text(text)
		.class(FIGURES)
		.class("text-lg min-[400px]:text-xl min-[600px]:text-2xl")
		.class(LARGE_LEADING)
}

fn figures(report: &Report, budget: &Budget) -> Element {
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
	let worth = &report.worth;
	let mut worth_note = Vec::new();
	if worth.accounts > 0 {
		worth_note.push(format!(
			"Across {} open account{}",
			worth.accounts,
			if worth.accounts == 1 { "" } else { "s" }
		));
	}
	for quote in &worth.rates {
		let date = quote
			.rate_date
			.get(..10)
			.and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
			.map_or_else(String::new, |day| {
				day.format(" · rate from %-d %b").to_string()
			});
		worth_note.push(format!(
			"{}1 = {}{}{date}{}",
			currency_symbol_for_code(&quote.from_currency_code),
			currency_symbol_for_code(&quote.to_currency_code),
			quote.rate.trim_end_matches('0').trim_end_matches('.'),
			if quote.is_stale {
				", may be out of date"
			} else {
				""
			}
		));
	}
	for (code, minor) in &worth.missing {
		worth_note.push(format!(
			"Leaves out {}: no rate yet",
			openbudget_money::format_minor_for_code(*minor, code)
		));
	}
	let worth_note = (!worth_note.is_empty()).then(|| worth_note.join(". "));

	let spoken = |label: &str, value: &str, note: &Option<String>| {
		match note {
			Some(note) => format!("{label} {}. {note}", calm::spoken_amount(value)),
			None => format!("{label} {}", calm::spoken_amount(value)),
		}
	};
	let income_text = amount(income, currency);
	let spent_text = amount(spent, currency);
	let kept_text = kept_words(kept, currency);
	let worth_text = amount(worth.total, currency);
	let stacked = navigation::phone_width()
		&& [&income_text, &spent_text, &kept_text, &worth_text]
			.into_iter()
			.any(|value| value.chars().count() > 10);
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
	let worth_trend = (report.months.len() >= 2).then(|| {
		let mut points = vec![0_i64; report.months.len()];
		let mut running = i64::try_from(worth.total).unwrap_or(0);
		for (index, month) in report.months.iter().enumerate().rev() {
			points[index] = running;
			running = running.saturating_sub(i64::try_from(month.kept()).unwrap_or(0));
		}
		points
	});
	let cells = [
		figure(
			"Income",
			MINT,
			plain_figure(income_text.clone()),
			income_note.clone(),
			spoken("Income", &income_text, &income_note),
			(trend(|month| month.income), open),
			stacked,
		),
		figure(
			"Spending",
			CORAL,
			plain_figure(spent_text.clone()),
			spent_note.clone(),
			spoken("Spending", &spent_text, &spent_note),
			(trend(|month| month.spent), open),
			stacked,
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
			(trend(MonthFigures::kept), open),
			stacked,
		),
		figure(
			"Net worth",
			GRAPE,
			plain_figure(worth_text.clone()).class(if worth.total < 0 {
				tone_class("text", OVERSPENT_PEN)
			} else {
				String::new()
			}),
			worth_note.clone(),
			spoken("Net worth", &worth_text, &worth_note),
			(worth_trend, false),
			stacked,
		),
	];
	let wide = navigation::table_width();
	let grid = if stacked {
		View().class("w-full gap-3").children(cells)
	} else if wide {
		View()
			.class("w-full flex-row items-stretch gap-3")
			.children(
				cells
					.into_iter()
					.map(|cell| View().class("relative min-w-0 flex-1").child(cell)),
			)
	} else {
		let [first, second, third, fourth] = cells;
		View()
			.class("w-full gap-2 min-[360px]:gap-3")
			.child(
				View()
					.class("w-full flex-row items-stretch gap-3")
					.child(View().class("relative min-w-0 flex-1").child(first))
					.child(View().class("relative min-w-0 flex-1").child(second)),
			)
			.child(
				View()
					.class("w-full flex-row items-stretch gap-3")
					.child(View().class("relative min-w-0 flex-1").child(third))
					.child(View().class("relative min-w-0 flex-1").child(fourth)),
			)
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
	drawing.paths.extend(scribble(
		(width, height),
		vec![Shape::rectangle(1.0, 2.0, filled, height - 4.0)],
		hue.pen,
		Some((FillStyle::Solid, hue.fill)),
		1.0,
		seed,
	));
	drawing.paths.extend(scribble(
		(width, height),
		vec![Shape::rectangle(1.0, 1.0, width - 2.0, height - 2.0)],
		CONTROL,
		None,
		1.0,
		seed + 1,
	));
	View()
		.class("relative w-full")
		.test_id("reflect-share-bar")
		.aria_hidden(true)
		.child(layer(&drawing))
}

fn categories(
	report: &Report,
	budget: &Budget,
	route: &Reflect,
	navigation: &Navigation,
	show_all: RwSignal<bool>,
	full_width_bars: bool,
) -> Element {
	let currency = &budget.currency;
	let total = report.spent();
	let title = if report.months.len() == 1 {
		format!("Where {} went", report.period.first.format("%B"))
	} else {
		"Where the money went".to_owned()
	};
	let wide = navigation::table_width();
	let header = View()
		.class("min-h-11 flex-row flex-wrap items-center justify-between gap-x-4")
		.child(calm::section_heading(&title))
		.child(
			Text(if report.period.last == budget.current {
				format!("{} so far", amount(total, currency))
			} else {
				amount(total, currency)
			})
			.class("text-sm")
			.class(tone_class("text", INK_2)),
		);
	if report.categories.is_empty() {
		return View().class("min-w-0 gap-3").child(header).child(
			Text(
				if report.period.last == budget.current && report.months.len() == 1 {
					format!("Nothing spent yet in {}.", report.period.first.format("%B"))
				} else {
					format!("Nothing spent in {}.", report.period.label())
				},
			)
			.class("text-base"),
		);
	}

	let listed = if wide { LISTED } else { 5 };
	let everything = show_all.get() || report.categories.len() <= listed + 1;
	let (shown, rest) = if everything {
		(&report.categories[..], &[][..])
	} else {
		report.categories.split_at(listed)
	};
	// Hues are dealt in name order, not rank, so a category keeps its colour
	// when the period changes how it ranks.
	let hues = {
		let dealt = crate::theme::category_hues(report.names.iter().map(String::as_str));
		report
			.categories
			.iter()
			.map(|category| dealt.get(&category.name).copied().unwrap_or_else(|| hue_for(&category.name)))
			.collect::<Vec<_>>()
	};
	let figures = |figure: String, share: String| {
		View()
			.class(if wide {
				"shrink-0 flex-row items-center gap-3"
			} else {
				"w-full flex-row flex-wrap items-center justify-between gap-x-3"
			})
			.child(right(
				if wide { "w-[6.5rem]" } else { "" },
				Text(figure).class(FIGURES).class("text-sm"),
			))
			.child(right(
				"w-9",
				Text(share)
					.class("text-[0.8125rem]")
					.class(tone_class("text", INK_3)),
			))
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
		let bar = share_bar(
			category.spent as f64 / total.max(1) as f64,
			hues.get(index).copied().unwrap_or_else(|| hue_for(&category.name)),
			70 + 2 * index as i64,
		)
		.class(if full_width_bars { "h-5" } else { "h-3.5" });
		let style = if index == 0 { "font-semibold" } else { "" };
		let row = navigation
			.link_replace(target, spoken)
			.role(Role::Link)
			.test_id("reflect-category")
			.class("relative min-h-11 rounded-lg px-2")
			.class(if full_width_bars { "py-4" } else { "py-1.5" })
			.class(tone_class("hover:bg", MIST))
			.child(calm::row_rule(Rule::Light));
		let mut row = if full_width_bars {
			row.class("gap-3")
				.child(
					View()
						.class("flex-row items-center gap-3")
						.child(calm::one_line(category.name.clone(), calm::Line::Body, style).class("flex-1"))
						.child(figures(figure, share)),
				)
				.child(bar)
		} else if wide {
			row.class("flex-row items-center gap-3")
				.child(
					calm::one_line(category.name.clone(), calm::Line::Body, style)
						.class("w-44 shrink-0"),
				)
				.child(
					View()
						.class("min-w-[8rem] flex-1 justify-center")
						.child(bar),
				)
				.child(figures(figure, share))
		} else {
			row.class("gap-1.5")
				.child(
					Text(category.name.clone())
						.class("w-full text-sm")
						.class(style),
				)
				.child(figures(figure, share))
				.child(bar)
		};
		if open {
			row = row.class(tone_class("bg", SELECT));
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
				.class("relative min-h-11 rounded-lg px-2 py-1.5")
				.class(if wide {
					"flex-row items-center gap-3"
				} else {
					"gap-1.5"
				})
				.class(tone_class("hover:bg", MIST))
				.on_press(move || show_all.set(true))
				.child(calm::row_rule(Rule::Light))
				.child(
					Text(format!("{} others", rest.len()))
						.class("text-sm font-semibold")
						.class(if wide { "w-44 shrink-0" } else { "w-full" })
						.class(tone_class("text", BALLPOINT)),
				)
				.children(wide.then(|| View().class("min-w-[8rem] flex-1")))
				.child(figures(amount(others, currency), percent(others, total))),
			),
		);
	}
	View().class("min-w-0 gap-2").child(header).child(list)
}

/// The months as a table, newest first. `full` adds the budget's own
/// columns (assigned, ready to assign); the chart's table alternative shows
/// only what the chart draws.
fn month_table(report: &Report, budget: &Budget, full: bool) -> Element {
	let currency = &budget.currency;
	let wide = navigation::table_width();
	// A phone names the month short, so four columns fit at 320 points.
	let month_width = if wide { "w-44" } else { "w-20" };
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
		.class(tone_class("bg", MIST))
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

	let rows = report.months.iter().rev().map(|month| {
		let now = month.date == budget.current;
		let kept = month.kept();
		let cell = |text: String| {
			View()
				.role(Role::Cell)
				.class("min-w-0 flex-1 items-end")
				.child(Text(text).class(FIGURES).class("text-sm"))
		};
		let kept_cell = View()
			.role(Role::Cell)
			.class("min-w-0 flex-1 flex-row items-center justify-end gap-1")
			.children(kept_alert(kept, now).then(|| Icon::Alert.draw("size-3.5", OVERSPENT_PEN)))
			.child(
				Text(kept_words(kept, currency))
					.class(FIGURES)
					.class("text-sm")
					.class(tone_class("text", kept_ink(kept, now))),
			);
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
						Text(
							month
								.date
								.format(if wide { "%B %Y" } else { "%b %Y" })
								.to_string(),
						)
						.class("text-sm")
						.class(if now { "font-bold" } else { "" }),
					)
					.children(now.then(|| {
						Text("so far")
							.class("text-[0.8125rem]")
							.class(tone_class("text", INK_3))
					})),
			)
			.child(cell(amount(month.income, currency)));
		if full {
			row = row.child(cell(amount(month.assigned.into(), currency)));
		}
		row = row
			.child(cell(amount(month.spent, currency)))
			.child(kept_cell);
		if full {
			let ready = View().role(Role::Cell).class("min-w-0 flex-1 items-end");
			row = row.child(if month.ready == 0 {
				ready.class("pr-1").child(
					Text(amount(0, currency))
						.class(FIGURES)
						.class("text-sm")
						.class(tone_class("text", INK_3)),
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
	});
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

/// The months on a phone: each one a ruled row, kept figure on the right.
fn month_list(report: &Report, budget: &Budget) -> Element {
	let currency = &budget.currency;
	View()
		.role(Role::List)
		.aria_label("Month by month")
		.children(report.months.iter().rev().map(|month| {
			let now = month.date == budget.current;
			let kept = month.kept();
			let name = format!(
				"{}{}",
				month.date.format("%B %Y"),
				if now { " so far" } else { "" }
			);
			let line = format!(
				"In {} · Out {}",
				amount(month.income, currency),
				amount(month.spent, currency)
			);
			let kept_text = kept_words(kept, currency);
			calm::spoken(
				View()
					.role(Role::ListItem)
					.class("relative min-h-14 flex-row items-center gap-3 py-2")
					.child(calm::row_rule(Rule::Light))
					.child(
						View()
							.class("min-w-0 flex-1 gap-0.5")
							.child(Text(name.clone()).class("text-base").class(if now {
								"font-bold"
							} else {
								""
							}))
							.child(
								Text(line.clone())
									.class("text-sm")
									.class(tone_class("text", INK_2)),
							),
					)
					.child(
						View()
							.class("shrink-0 flex-row items-center gap-1")
							.children(
								kept_alert(kept, now)
									.then(|| Icon::Alert.draw("size-3.5", OVERSPENT_PEN)),
							)
							.child(
								Text(kept_text.clone())
									.class(FIGURES)
									.class("text-base")
									.class(tone_class("text", kept_ink(kept, now))),
							),
					),
				format!(
					"{name}: {}, kept {}",
					calm::spoken_amount(&line),
					calm::spoken_amount(&kept_text)
				),
			)
		}))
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
		.class("flex-row flex-wrap items-center gap-1 min-[360px]:gap-2")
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

/// A month with buttons either side to step it.
fn month_stepper(
	label: &str,
	month: NaiveDate,
	earlier: Option<&str>,
	later: Option<&str>,
	step: impl Fn(i32) + Send + Sync + Clone + 'static,
) -> Element {
	let back = step.clone();
	View()
		.role(Role::Group)
		.aria_label(format!("{label}: {}", month.format("%B %Y")))
		.class("gap-1")
		.child(Text(label.to_owned()).class("text-sm font-semibold"))
		.child(
			View()
				.class("flex-row items-center gap-1")
				.child(
					icon_button(
						&format!("Earlier {} month", label.to_lowercase()),
						Icon::Left,
					)
					.unavailable(earlier)
					.on_press(move || back(-1)),
				)
				.child(
					Text(month.format("%B %Y").to_string())
						.class("min-w-[9rem] text-center text-base")
						.class(FIGURES),
				)
				.child(
					icon_button(
						&format!("Later {} month", label.to_lowercase()),
						Icon::Right,
					)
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
	let shift = |date: NaiveDate, by: i32| {
		if by < 0 {
			date.checked_sub_months(Months::new(by.unsigned_abs()))
		} else {
			date.checked_add_months(Months::new(by.unsigned_abs()))
		}
	};
	let too_long = format!("Up to {MAX_MONTHS} months at a time.");
	let from_earlier = Period::new(shift(period.first, -1)?, period.last)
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
	} else if Period::new(period.first, shift(period.last, 1)?).is_none() {
		Some(too_long.as_str())
	} else {
		None
	};
	let from = month_stepper(
		"From",
		period.first,
		from_earlier,
		from_later,
		move |by: i32| {
			draft.update(|draft| {
				if let Some(draft) = draft
					&& let Some(first) = shift(draft.first, by)
				{
					draft.first = first;
				}
			})
		},
	);
	let to = month_stepper("To", period.last, to_earlier, to_later, move |by: i32| {
		draft.update(|draft| {
			if let Some(draft) = draft
				&& let Some(last) = shift(draft.last, by)
			{
				draft.last = last;
			}
		})
	});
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
					from: Some(period.first.format("%Y-%m").to_string()),
					to: Some(period.last.format("%Y-%m").to_string()),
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
			.class(tone_class("text", INK_2)),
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

/// The three payees that took the most from the open category, largest
/// first, with what each took.
fn top_places(items: &[TransactionView], category: Option<&str>, currency: &str) -> Vec<(String, i64)> {
	let mut totals: Vec<(String, i64)> = Vec::new();
	for view in items {
		let Some(minor) = moved(view, category, currency).filter(|minor| *minor < 0) else {
			continue;
		};
		let name = view
			.payee_name
			.clone()
			.or_else(|| view.transaction.description.clone())
			.unwrap_or_else(|| "No payee".into());
		match totals.iter_mut().find(|(seen, _)| *seen == name) {
			Some((_, total)) => *total = total.saturating_add(minor.saturating_abs()),
			None => totals.push((name, minor.saturating_abs())),
		}
	}
	totals.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
	totals.truncate(3);
	totals
}

/// What the open category spent in each of `months`, from its
/// transactions: money out less money back, never below nothing.
fn spent_by_month(
	items: &[TransactionView],
	category: Option<&str>,
	currency: &str,
	months: &[NaiveDate],
) -> Vec<i64> {
	let mut totals = vec![0_i64; months.len()];
	for view in items {
		let Some(day) = view
			.transaction
			.date
			.get(..10)
			.and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
		else {
			continue;
		};
		let Some(index) = months
			.iter()
			.position(|month| month.year() == day.year() && month.month() == day.month())
		else {
			continue;
		};
		if let Some(minor) = moved(view, category, currency) {
			totals[index] = totals[index].saturating_sub(minor);
		}
	}
	totals.into_iter().map(|total| total.max(0)).collect()
}

/// The open category month by month over the period, as small bars in its
/// hue with the monthly average in words, so a panel answers "is this
/// usual?" before the list.
fn category_months(
	items: &[TransactionView],
	category: &CategorySpend,
	report: &Report,
	budget: &Budget,
	hue: Hue,
) -> Option<Element> {
	let months: Vec<NaiveDate> = report.months.iter().map(|month| month.date).collect();
	// A capped list would draw the oldest months short.
	if months.len() < 2 || items.len() >= 100 {
		return None;
	}
	let currency = &budget.currency;
	let values = spent_by_month(items, category.id.as_deref(), currency, &months);
	let running = months.iter().position(|month| *month == budget.current);
	let full: Vec<i64> = values
		.iter()
		.enumerate()
		.filter(|(index, _)| Some(*index) != running)
		.map(|(_, value)| *value)
		.collect();
	let average = (!full.is_empty()).then(|| {
		rounded_average(full.iter().map(|value| i128::from(*value)).sum(), full.len() as i128) as i64
	});
	let (most, most_value) = values
		.iter()
		.enumerate()
		.max_by_key(|(_, value)| **value)
		.map(|(index, value)| (index, *value))?;
	if most_value == 0 {
		return None;
	}
	let labels: Vec<String> = months.iter().map(|month| month.format("%b").to_string()).collect();
	let average_words = average.map(|average| {
		format!("{} a month on average", amount(average.into(), currency))
	});
	let words = format!(
		"{} by month. {}Most in {}, {}.",
		category.name,
		average_words
			.as_ref()
			.map_or_else(String::new, |words| format!("{}, over full months. ", capitalise(words))),
		months[most].format("%B"),
		amount(most_value.into(), currency)
	);
	let mut chart = charts::BarChart::new("reflect-category-months", words, currency.clone(), labels)
		.bars(charts::Bars::new(
			category.name.clone(),
			values,
			hue,
			FillStyle::Hachure,
		))
		.height(140.0);
	if let Some(index) = running {
		chart = chart.now(index).unfinished(index);
	}
	// The chart says its words under the bars: the average and the most.
	Some(chart.render())
}

/// `total` over `count`, rounded half away from zero to the minor unit, so
/// £13,942.72 over six months reads £2,323.79, not a truncated £2,323.78.
/// The months an average counts: all of them, or all but the last when
/// the last is still running.
fn full_months(months: &[MonthFigures], open: bool) -> &[MonthFigures] {
	match (open, months.split_last()) {
		(true, Some((_, full))) => full,
		_ => months,
	}
}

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
				.class("min-w-0 shrink").class(crate::theme::SHEET_TITLE),
		)
		.child(icon_button(&format!("Close {}", category.name), Icon::Close).on_press(close));

	let id = category.id.clone();
	let scope = (
		session.generation(),
		route.entity_id.clone(),
		category.key().to_owned(),
		report.period,
	);
	let result = remember_keyed(&scope, || None::<Result<Vec<TransactionView>, ()>>);
	let mut query = TransactionQuery::new(route.entity_id.clone());
	match &id {
		Some(id) => query.envelope_id = Some(id.clone()),
		None => query.uncategorized_only = true,
	}
	let (from, to) = report.period.days();
	query.from_date = Some(from);
	query.to_date = Some(to);
	query.limit = 100;
	let fetch = {
		let session = session.clone();
		move || {
			let session = session.clone();
			let query = query.clone();
			result.set(None);
			tasks::spawn(async move {
				let value = session
					.request(move |client, token| {
						let query = query.clone();
						async move { client.list_transactions(&token, &query).await }
					})
					.await
					.map(|page| page.items)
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

	let currency = &budget.currency;
	let hue = crate::theme::category_hues(report.names.iter().map(String::as_str))
		.get(&category.name)
		.copied()
		.unwrap_or_else(|| hue_for(&category.name));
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
			let places = top_places(&items, id.as_deref(), currency);
			let more = (items.len() >= 100).then(|| {
				Text("Showing the latest 100. The rest are in Accounts.")
					.class("text-sm")
					.class(tone_class("text", INK_2))
			});
			let months = category_months(&items, category, report, budget, hue);
			View()
				.class("gap-1")
				.children(months.map(|months| View().class("pb-3").child(months)))
				.children((places.len() > 1).then(|| {
					View()
						.class("gap-1 pb-2")
						.child(
							Text("Where it went most")
								.class("text-[0.8125rem] font-bold")
								.class(tone_class("text", INK_3)),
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
						.children(items.into_iter().map(|view| {
							let day =
								view.transaction.date.get(..10).and_then(|day| {
									NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()
								});
							let day = day
								.map_or_else(String::new, |day| day.format("%-d %b").to_string());
							let name = view
								.payee_name
								.clone()
								.or_else(|| view.transaction.description.clone())
								.unwrap_or_else(|| "No payee".into());
							let minor = moved(&view, id.as_deref(), currency);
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
							let original = moved_in_account(&view, id.as_deref(), currency);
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
										tone_class("text", FUNDED_PEN)
									} else {
										String::new()
									},
								))
								.children(original.map(|original| {
									Text(original)
										.class(FIGURES)
										.class("text-[0.8125rem]")
										.class(tone_class("text", INK_2))
								}));
							View().role(Role::ListItem).child(
								navigation
									.link(target, spoken)
									.role(Role::Link)
									.class(
										"relative min-h-12 flex-row items-center gap-3 rounded-lg px-1 py-1.5",
									)
									.class(tone_class("hover:bg", MIST))
									.child(calm::row_rule(Rule::Light))
									.child(
										Text(day)
											.class("w-14 shrink-0 text-sm")
											.class(tone_class("text", INK_2)),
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
		budget: remember_keyed(&key, || None::<Budget>),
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
			.class("text-2xl min-[600px]:text-3xl")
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
		let note = Text(format!("All figures in {}", budget.currency))
			.class("text-sm")
			.class(tone_class("text", INK_2));
		match &period_label {
			Some(label) => View()
				.class("flex-row flex-wrap items-center gap-1.5")
				.child(Text(label.clone()).class("text-sm").class(tone_class("text", INK_2)))
				.child(Text("·").aria_hidden(true).class("text-sm").class(tone_class("text", INK_2)))
				.child(note),
			None => note,
		}
	});
	let header =
		if wide {
			View()
				.class("w-full flex-row flex-wrap items-center justify-between gap-x-6 gap-y-2")
				.child(heading)
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-x-4 gap-y-2")
						.child(period_chips(route, navigation, false, open_custom.clone()))
						.children(in_currency),
				)
		} else {
			View()
				.class("w-full gap-1")
				.child(
					View()
						.class("w-full flex-row flex-wrap items-center justify-between gap-x-2 gap-y-0.5")
						.child(heading)
						.children(
							period_label
								.as_ref()
								.zip(budget.as_ref())
								.map(|(label, budget)| {
									Text(format!("{label} · in {}", budget.currency))
										.class("text-sm")
										.class(tone_class("text", INK_2))
								}),
						),
				)
				.child(period_chips(route, navigation, true, open_custom.clone()))
		};

	let mut detail = None;
	let body = match (&report, &budget) {
		(Load::Ready(report), Some(budget)) if report.is_empty() => {
			View()
				.class("w-full gap-3 py-6")
				.child(calm::empty_card(
					Icon::Reflect,
					GRAPE,
					if report.period.last == budget.current && report.months.len() == 1 {
						format!("Nothing spent yet in {}.", report.period.first.format("%B"))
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
			// A short list can put its bars below the figures, leaving more
			// room for the chart. Only split the width when side by side.
			let full_width_bars = wide && report.categories.len() <= 4;
			let (chart_width, list_width) = match (docks, full_width_bars) {
				(true, true) => ("min-[1800px]:flex-[3]", "min-[1800px]:flex-[2]"),
				(false, true) => ("min-[1440px]:flex-[3]", "min-[1440px]:flex-[2]"),
				(true, false) => ("min-[1800px]:flex-1", "min-[1800px]:flex-1"),
				(false, false) => ("min-[1440px]:flex-1", "min-[1440px]:flex-1"),
			};
			let chart = chart(report, budget, as_table, &session, &route.entity_id);
			let spending = categories(report, budget, route, navigation, show_all, full_width_bars);
			let months: Element = if wide {
				month_table(report, budget, true)
			} else {
				month_list(report, budget)
			};
			View()
				.class("w-full gap-2 min-[360px]:gap-4 min-[600px]:gap-8")
				.child(figures(report, budget))
				.child(
					View()
						// Side by side once each column has room for its rows: later
						// while an inspector takes 400 points beside the page.
						.class(if docks {
							"w-full gap-8 min-[1800px]:flex-row min-[1800px]:gap-10"
						} else {
							"w-full gap-8 min-[1440px]:flex-row min-[1440px]:gap-10"
						})
						.child(View().class("min-w-0").class(chart_width).child(chart))
						.child(View().class("min-w-0").class(list_width).child(spending)),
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
			.class("w-full gap-2 px-4 pt-2 pb-10 min-[360px]:gap-3 min-[600px]:gap-6 min-[600px]:px-5 min-[600px]:pt-4")
			.class("min-[900px]:px-6 min-[900px]:py-6")
			.child(header)
			.child(body),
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
						.class(tone_class("bg", RULE)),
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
		.class(tone_class("bg", PAPER))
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
