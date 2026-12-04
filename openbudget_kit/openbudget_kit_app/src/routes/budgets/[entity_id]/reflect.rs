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
	let (rows, mut summaries, accounts) = futures::try_join!(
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

/// A short axis label: £4k, ¥1.2m.
fn axis_label(minor: i128, currency: &str) -> String {
	let decimals = i32::from(currency_decimals_for_code(currency));
	let units = minor as f64 / 10_f64.powi(decimals);
	let symbol = currency_symbol_for_code(currency);
	let short = |value: f64, suffix: &str| {
		let text = format!("{value:.1}");
		format!(
			"{}{suffix}",
			text.trim_end_matches('0').trim_end_matches('.')
		)
	};
	let text = if units >= 1_000_000.0 {
		short(units / 1_000_000.0, "m")
	} else if units >= 1_000.0 {
		short(units / 1_000.0, "k")
	} else {
		format!("{units:.0}")
	};
	format!("{symbol}{text}")
}

/// A round step for four gridlines that clear the tallest bar.
fn axis_step(largest: i128) -> i128 {
	let raw = (largest as f64 * 1.08 / 4.0).max(1.0);
	let magnitude = 10_f64.powf(raw.log10().floor());
	let step = [1.0, 2.0, 2.5, 5.0, 10.0]
		.into_iter()
		.map(|multiple| multiple * magnitude)
		.find(|step| *step >= raw)
		.unwrap_or(10.0 * magnitude);
	step.ceil() as i128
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
		.filter(|month| month.spent > month.income)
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
		[] if months > 1 => words.push_str(" Every month, less went out than came in."),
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

/// The chart's canvas: drawn at the size it is shown, so the hand's
/// strokes keep their weight.
fn canvas_size() -> (f64, f64) {
	if navigation::full_sidebar_width() {
		(820.0, 240.0)
	} else if navigation::table_width() {
		(760.0, 240.0)
	} else {
		(340.0, 200.0)
	}
}

/// Income as hatched green bars and spending as solid ink bars, month by
/// month, with a red-pink mark over every month that spent more than came
/// in, so colour is never the only sign.
fn chart_drawing(months: &[MonthFigures], top: i128, (width, height): (f64, f64)) -> InkDrawing {
	const PAD: f64 = 8.0;
	let floor = height - PAD;
	let y = |value: i128| floor - (value as f64 / top as f64) * (floor - PAD);
	let slot = width / months.len() as f64;
	let bar = (slot * 0.3).clamp(3.0, 30.0);
	let gap = (slot * 0.04).clamp(1.0, 5.0);
	let mut grid = Vec::new();
	for tick in 1..=4 {
		let at = y(top * tick / 4);
		grid.push(Shape::line((0.0, at), (width, at)));
	}
	let mut income = Vec::new();
	let mut spending = Vec::new();
	let mut marks = Vec::new();
	for (index, month) in months.iter().enumerate() {
		let centre = slot * (index as f64 + 0.5);
		if month.income > 0 {
			let top = y(month.income);
			income.push(Shape::rectangle(
				centre - gap / 2.0 - bar,
				top,
				bar,
				floor - top,
			));
		}
		if month.spent > 0 {
			let top = y(month.spent);
			spending.push(Shape::rectangle(centre + gap / 2.0, top, bar, floor - top));
			if month.spent > month.income {
				let x = centre + gap / 2.0 + bar / 2.0;
				let top = top.max(PAD + 14.0);
				marks.push(Shape::line((x, top - 15.0), (x, top - 8.0)));
				marks.push(Shape::circle(x, top - 4.0, 2.5));
			}
		}
	}
	let size = (width, height);
	let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
	drawing
		.paths
		.extend(scribble(size, grid, RULE, None, 1.0, 81));
	drawing.paths.extend(scribble(
		size,
		vec![Shape::line((0.0, floor), (width, floor))],
		CONTROL,
		None,
		1.2,
		82,
	));
	drawing.paths.extend(scribble(
		size,
		income,
		FUNDED_PEN,
		Some((FillStyle::Hachure, FUNDED_PEN)),
		1.4,
		83,
	));
	drawing.paths.extend(scribble(
		size,
		spending,
		INK,
		Some((FillStyle::Solid, INK)),
		1.4,
		84,
	));
	drawing
		.paths
		.extend(scribble(size, marks, OVERSPENT_PEN, None, 1.8, 85));
	drawing
}

/// A small drawn swatch for the legend.
fn swatch(tone: Tone, style: FillStyle) -> Element {
	let mut drawing = InkDrawing::new(14.0, 14.0, InkScaling::Fit);
	drawing.paths.extend(scribble(
		(14.0, 14.0),
		vec![Shape::rectangle(1.5, 1.5, 11.0, 11.0)],
		tone,
		Some((style, tone)),
		1.2,
		86,
	));
	View()
		.class("relative size-3.5 shrink-0")
		.aria_hidden(true)
		.child(layer(&drawing))
}

fn legend(any_over: bool) -> Element {
	let item = |mark: Element, label: &str| {
		View()
			.class("flex-row items-center gap-1.5")
			.child(mark)
			.child(Text(label.to_owned()).class("text-sm"))
	};
	View()
		.class("flex-row flex-wrap items-center gap-x-4 gap-y-1")
		.aria_hidden(true)
		.child(item(swatch(FUNDED_PEN, FillStyle::Hachure), "Income"))
		.child(item(swatch(INK, FillStyle::Solid), "Spending"))
		.children(any_over.then(|| {
			item(
				Icon::Alert.draw("size-3.5", OVERSPENT_PEN),
				"More out than in",
			)
		}))
}

fn chart(report: &Report, budget: &Budget, as_table: RwSignal<bool>) -> Element {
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
	.on_press(move || as_table.set(!tabular));
	let key =
		(!tabular).then(|| legend(report.months.iter().any(|month| month.spent > month.income)));
	// Wide, the key and the switch sit beside the heading. On phones they
	// take a row of their own, and the switch wraps under the key rather
	// than running off the edge.
	let header = if navigation::table_width() {
		View()
			.class("flex-row flex-wrap items-center justify-between gap-x-4 gap-y-1")
			.child(calm::section_heading("Income and spending"))
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-3")
					.children(key)
					.child(toggle),
			)
	} else {
		View()
			.class("gap-1")
			.child(calm::section_heading("Income and spending"))
			.child(
				View()
					.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1")
					.children(key)
					.child(toggle),
			)
	};

	let body = if tabular {
		month_table(report, budget, false)
	} else {
		let largest = report
			.months
			.iter()
			.map(|month| month.income.max(month.spent))
			.max()
			.unwrap_or(0);
		let step = axis_step(largest);
		let size = canvas_size();
		let height = if navigation::table_width() {
			"h-60"
		} else {
			"h-[12.5rem]"
		};
		let labels = View()
			.class("w-11 shrink-0 items-end justify-between")
			.class(height)
			.aria_hidden(true)
			.children((0..=4).rev().map(|tick| {
				Text(axis_label(step * tick, currency))
					.class("text-[0.8125rem] leading-4")
					.class(tone_class("text", INK_3))
			}));
		let every = report.months.len().div_ceil(12);
		let current = budget.current;
		let ticks = report.months.iter().enumerate().map(|(index, month)| {
			let now = month.date == current;
			let first_of_year = month.date.month() == 1 || index == 0;
			let label = if index % every != 0 {
				String::new()
			} else if report.period.first.year() != report.period.last.year() && first_of_year {
				month.date.format("%b %y").to_string()
			} else {
				month.date.format("%b").to_string()
			};
			Text(label)
				.class("min-w-0 flex-1 text-center text-[0.8125rem]")
				.class(if now { "font-bold" } else { "" })
				.class(tone_class("text", if now { INK } else { INK_2 }))
		});
		View()
			.class("gap-1")
			.child(
				View()
					.role(Role::Img)
					.aria_label(words.clone())
					.test_id("reflect-chart")
					.class("flex-row gap-2")
					.child(labels)
					.child(
						View()
							.class("relative min-w-0 flex-1")
							.class(height)
							.aria_hidden(true)
							.child(layer(&chart_drawing(&report.months, step * 4, size))),
					),
			)
			.child(
				View()
					.class("flex-row gap-2")
					.aria_hidden(true)
					.child(View().class("w-11 shrink-0"))
					.child(View().class("min-w-0 flex-1 flex-row").children(ticks)),
			)
	};

	View()
		.class("min-w-0 gap-3")
		.child(header)
		.child(body)
		.child(
			Text(words)
				.aria_hidden(!tabular)
				.class("text-sm")
				.class(tone_class("text", INK_2)),
		)
}

/// One of the four figures at the top.
fn figure(label: &str, value: Element, note: Option<String>, spoken: String) -> Element {
	View()
		.class("min-w-0 gap-1 py-3 pr-3")
		.aria_label(spoken)
		.child(
			Text(label.to_uppercase())
				.aria_hidden(true)
				.class("text-[0.8125rem] font-bold tracking-wider")
				.class(tone_class("text", INK_2)),
		)
		.child(value.aria_hidden(true))
		.children(note.map(|note| {
			Text(note)
				.aria_hidden(true)
				.class("text-sm")
				.class(tone_class("text", INK_2))
		}))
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
	let average = |total: i128| {
		(months > 1).then(|| format!("{} a month on average", amount(total / months, currency)))
	};
	let so_far = (report.period.last == budget.current && months == 1).then(|| "So far".to_owned());
	let kept_state = MoneyState::of(kept.signum() as i64);
	let kept_note = if kept < 0 {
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
	let kept_text = signed(kept, currency);
	let worth_text = amount(worth.total, currency);
	let income_note = average(income).or_else(|| so_far.clone());
	let spent_note = average(spent).or(so_far);
	let cells = [
		figure(
			"Income",
			plain_figure(income_text.clone()),
			income_note.clone(),
			spoken("Income", &income_text, &income_note),
		),
		figure(
			"Spending",
			plain_figure(spent_text.clone()),
			spent_note.clone(),
			spoken("Spending", &spent_text, &spent_note),
		),
		figure(
			"Kept",
			View().class("self-start").child(calm::money_marker(
				kept_state,
				&kept_text,
				"text-lg min-[400px]:text-xl min-[600px]:text-2xl",
				"size-4",
				87,
			)),
			kept_note.clone(),
			spoken("Kept", &kept_text, &kept_note),
		),
		figure(
			"Net worth",
			plain_figure(worth_text.clone()).class(if worth.total < 0 {
				tone_class("text", OVERSPENT_PEN)
			} else {
				String::new()
			}),
			worth_note.clone(),
			spoken("Net worth", &worth_text, &worth_note),
		),
	];
	let wide = navigation::table_width();
	View()
		.role(Role::Group)
		.aria_label(format!("{} at a glance", report.period.label()))
		.test_id("reflect-figures")
		.class("w-full")
		.child(calm::rule(Rule::Strong))
		.child(View().class("w-full flex-row flex-wrap").children(
			cells.into_iter().enumerate().map(|(index, cell)| {
				let mut cell = View()
					.class("relative min-w-0")
					.class(if wide { "flex-1 pl-4" } else { "w-1/2 pl-1" })
					.child(cell);
				if index > 0 && (wide || index % 2 == 1) {
					cell = cell.child(
						View()
							.aria_hidden(true)
							.class("absolute top-3 bottom-3 left-0 w-px")
							.class(tone_class("bg", RULE)),
					);
				}
				if !wide && index < 2 {
					cell = cell.child(calm::row_rule(Rule::Light));
				}
				cell
			}),
		))
		.child(calm::rule(Rule::Light))
}

/// `text` set against the right edge of a column `width` wide.
fn right(width: &str, text: Element) -> Element {
	View().class("shrink-0 items-end").class(width).child(text)
}

/// A category's share of the spending: an outline in the control line with
/// the share filled in the secondary ink. Shares are not the state of any
/// money, so they never borrow a status colour.
fn share_bar(share: f64, seed: i64) -> Element {
	let (width, height) = (100.0, 12.0);
	let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
	let filled = (share.clamp(0.0, 1.0) * (width - 2.0)).max(1.5);
	drawing.paths.extend(scribble(
		(width, height),
		vec![Shape::rectangle(1.0, 2.0, filled, height - 4.0)],
		INK_2,
		Some((FillStyle::Solid, INK_2)),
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
		.class("relative h-3 w-full")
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
		let bar = share_bar(category.spent as f64 / total as f64, 70 + 2 * index as i64);
		let name = calm::one_line(
			category.name.clone(),
			calm::Line::Body,
			if index == 0 { "font-semibold" } else { "" },
		)
		.class("flex-1");
		let figures = [
			right("w-[6.5rem]", Text(figure).class(FIGURES).class("text-sm")),
			right(
				"w-9",
				Text(share)
					.class("text-[0.8125rem]")
					.class(tone_class("text", INK_3)),
			),
		];
		let row = navigation
			.link_replace(target, spoken)
			.role(Role::Link)
			.test_id("reflect-category")
			.class("relative min-h-11 rounded-lg px-2 py-1.5")
			.class(tone_class("hover:bg", MIST))
			.child(calm::row_rule(Rule::Light));
		// A phone sets the bar under the name, where it has the row's width.
		let mut row = if wide {
			row.class("flex-row items-center gap-3")
				.child(name)
				.child(
					View()
						.class("w-28 shrink-0 justify-center min-[1600px]:w-40")
						.child(bar),
				)
				.children(figures)
		} else {
			row.class("gap-1.5")
				.child(
					View()
						.class("flex-row items-center gap-3")
						.child(name)
						.children(figures),
				)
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
				.class("relative min-h-11 flex-row items-center gap-3 rounded-lg px-2 py-1.5")
				.class(tone_class("hover:bg", MIST))
				.on_press(move || show_all.set(true))
				.child(calm::row_rule(Rule::Light))
				.child(
					Text(format!("{} others", rest.len()))
						.class("min-w-0 flex-1 text-sm")
						.class(tone_class("text", BALLPOINT)),
				)
				.children(wide.then(|| View().class("w-28 shrink-0 min-[1600px]:w-40")))
				.child(right(
					"w-[6.5rem]",
					Text(amount(others, currency))
						.class(FIGURES)
						.class("text-sm"),
				))
				.child(right(
					"w-9",
					Text(percent(others, total))
						.class("text-[0.8125rem]")
						.class(tone_class("text", INK_3)),
				)),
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
		head = head.child(header("Ready to assign at month end", true));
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
			.children((kept < 0).then(|| Icon::Alert.draw("size-3.5", OVERSPENT_PEN)))
			.child(
				Text(signed(kept, currency))
					.class(FIGURES)
					.class("text-sm")
					.class(tone_class(
						"text",
						match kept.signum() {
							1 => FUNDED_PEN,
							-1 => OVERSPENT_PEN,
							_ => INK_3,
						},
					)),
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
			.child(cell(amount(-month.spent, currency)))
			.child(kept_cell);
		if full {
			let ready = View().role(Role::Cell).class("min-w-0 flex-1 items-end");
			row = row.child(if month.ready == 0 {
				ready.child(
					Text(amount(0, currency))
						.class(FIGURES)
						.class("text-sm")
						.class(tone_class("text", INK_3)),
				)
			} else {
				ready.child(
					View()
						.class("flex-row justify-end")
						.child(calm::money_marker(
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
			let kept_text = signed(kept, currency);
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
								(kept < 0).then(|| Icon::Alert.draw("size-3.5", OVERSPENT_PEN)),
							)
							.child(
								Text(kept_text.clone())
									.class(FIGURES)
									.class("text-base")
									.class(tone_class(
										"text",
										match kept.signum() {
											1 => FUNDED_PEN,
											-1 => OVERSPENT_PEN,
											_ => INK_3,
										},
									)),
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
		.class("flex-row items-center gap-2")
		.class(if compact {
			"w-full justify-between"
		} else {
			"flex-wrap"
		})
		.children(Choice::ALL.map(|choice| {
			let label = if compact {
				choice.short()
			} else {
				choice.label()
			};
			let control = chip(label, choice.label().to_owned(), choice == chosen, None)
				.class(if compact { "flex-1" } else { "" });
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
				.class("min-w-0 shrink text-xl"),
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
	let summary = Text(format!(
		"{} in {}",
		amount(category.spent, currency),
		report.period.label()
	))
	.class("text-sm")
	.class(tone_class("text", INK_2));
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
			let more = (items.len() >= 100).then(|| {
				Text("Showing the latest 100. The rest are in Accounts.")
					.class("text-sm")
					.class(tone_class("text", INK_2))
			});
			View()
				.class("gap-1")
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
							let figure = moved(&view, id.as_deref(), currency)
								.map(|minor| amount(minor.into(), currency))
								.unwrap_or_default();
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
								.child(Text(figure).class(FIGURES).class("text-sm"))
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
											.class("w-12 shrink-0 text-sm")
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
			.child(calm::title("Reflect"))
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

	let heading = Heading(1, "Reflect")
		.class(DISPLAY)
		.class("text-3xl")
		.class(LARGE_LEADING)
		.focus_on(calm::on_arrival(
			"Reflect",
			leptoskit::native::FocusRequest::new(),
		));
	let report = screen.report.get();
	let period_label = match &report {
		Load::Ready(report) => Some(report.period.label()),
		_ => None,
	};
	let in_currency = budget
		.as_ref()
		.map(|budget| format!("All figures in {}", budget.currency));
	let header =
		if wide {
			View()
				.class("w-full flex-row flex-wrap items-center justify-between gap-x-6 gap-y-2")
				.child(heading)
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-x-4 gap-y-2")
						.child(period_chips(route, navigation, false, open_custom.clone()))
						.children(in_currency.map(|text| {
							Text(text).class("text-sm").class(tone_class("text", INK_3))
						})),
				)
		} else {
			View().class("w-full gap-0.5").child(heading).children(
				period_label
					.as_ref()
					.zip(budget.as_ref())
					.map(|(label, budget)| {
						Text(format!("{label} · in {}", budget.currency))
							.class("text-sm")
							.class(tone_class("text", INK_2))
					}),
			)
		};

	let mut detail = None;
	let body = match (&report, &budget) {
		(Load::Ready(report), Some(budget)) if report.is_empty() => {
			View()
				.class("w-full gap-3 py-6")
				.child(Icon::Reflect.draw("size-12", BALLPOINT))
				.child(calm::empty(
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
			// A column only grows when the two sit side by side; stacked, it
			// keeps the height of what it holds.
			let beside = if docks {
				"min-[1800px]:flex-1"
			} else {
				"min-[1440px]:flex-1"
			};
			let chart = chart(report, budget, as_table);
			let spending = categories(report, budget, route, navigation, show_all);
			let months: Element = if wide {
				month_table(report, budget, true)
			} else {
				month_list(report, budget)
			};
			View()
				.class("w-full gap-8")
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
			.class("w-full gap-6 px-4 py-4 min-[600px]:px-5 min-[900px]:px-6 min-[900px]:py-6")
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
	let foot = (!wide).then(|| {
		View()
			.class("relative shrink-0 px-4 pt-2 pb-2")
			.child(calm::rule(Rule::Light).class("absolute top-0 left-0"))
			.child(period_chips(route, navigation, true, open_custom))
	});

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
		.children(foot)
		.children(sheet)
		.children(custom_sheet)
}
