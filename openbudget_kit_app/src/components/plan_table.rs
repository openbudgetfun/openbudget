//! The responsive ledger for a single month of Plan.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::NativeKind;
use leptoskit::native::Reveal;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::prelude::*;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkScaling;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_api::BudgetMonth;
use openbudget_api::EnvelopeMonth;

use crate::components::balances::budget_amount;
use crate::components::calm::Line;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::column;
use crate::components::ledger_layout::pencil_mark;
use crate::components::plan_money::Money;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::theme::*;

#[derive(Clone)]
pub(crate) struct Selection {
	pub(crate) navigation: Navigation,
	pub(crate) route: Plan,
	pub(crate) focused: RwSignal<Option<String>>,
	pub(crate) focus: FocusRequest,
	/// The control that opened the current sheet, which takes focus back
	/// when it closes. A sheet opened from the keyboard or a row returns
	/// focus to the row instead.
	pub(crate) opener: RwSignal<Option<FocusRequest>>,
	pub(crate) docked: bool,
	pub(crate) table_layout: bool,
	/// The session, when the Plan shows this month, the one Jot moves money
	/// in: Cover then opens Jot's note. Another month keeps its Cover sheet.
	pub(crate) jot: Option<crate::services::session::Session>,
}

impl Selection {
	pub(crate) fn open(&self, id: &str) {
		let next = Plan {
			cat: Some(id.to_owned()),
			..self.route.clone()
		};
		self.focused.set(Some(id.to_owned()));
		if self.docked || self.route.cat.is_some() {
			self.navigation.replace(next);
		} else {
			self.navigation.navigate(next);
		}
	}

	/// Opens `sheet` from a control that takes focus back when it closes.
	pub(crate) fn open_sheet_from(&self, sheet: &str, id: Option<&str>, opener: FocusRequest) {
		self.opener.set(Some(opener));
		self.open_sheet(sheet, id);
	}

	pub(crate) fn open_sheet(&self, sheet: &str, id: Option<&str>) {
		let url = match id {
			Some(id) => format!("{sheet}:{id}"),
			None => sheet.to_owned(),
		};
		let next = Plan {
			sheet: Some(url),
			..self.route.clone()
		};
		if self.route.sheet.is_some() {
			self.navigation.replace(next);
		} else {
			self.navigation.navigate(next);
		}
	}

	pub(crate) fn close_sheet(&self) {
		let parent = Plan {
			sheet: None,
			..self.route.clone()
		};
		match self.opener.get_untracked() {
			Some(opener) => {
				self.opener.set(None);
				opener.request();
			}
			None => {
				// A row's sheet returns focus to its row.
				if let Some((_, id)) = self
					.route
					.sheet
					.as_deref()
					.and_then(|url| url.split_once(':'))
				{
					self.focused.set(Some(id.to_owned()));
				}
				self.focus.request();
			}
		}
		crate::navigation::return_to(&self.navigation, parent);
	}

	/// Covers the overspending on the category `id`, called `name`: Jot's
	/// note, written as "cover {name}", so covering is one note however it
	/// starts. On a phone the inspector makes way for it. Focus goes back
	/// to the category's row when the note closes.
	pub(crate) fn cover(&self, id: &str, name: &str) {
		self.focused.set(Some(id.to_owned()));
		let Some(session) = &self.jot else {
			self.open_sheet("cover", Some(id));
			return;
		};
		if !self.docked && self.route.cat.is_some() {
			crate::navigation::return_to(
				&self.navigation,
				Plan {
					cat: None,
					..self.route.clone()
				},
			);
		}
		crate::components::jot::open(
			session,
			&self.navigation,
			&format!("cover {name}"),
			Some(self.focus),
		);
	}

	pub(crate) fn close(&self) {
		let parent = Plan {
			cat: None,
			..self.route.clone()
		};
		// The category's row takes focus back.
		if let Some(id) = &self.route.cat {
			self.focused.set(Some(id.clone()));
		}
		self.focus.request();
		crate::navigation::return_to(&self.navigation, parent);
	}

	fn move_focus(&self, id: &str) {
		if self.docked {
			self.open(id);
		} else {
			self.focused.set(Some(id.to_owned()));
		}
		self.focus.request();
	}
}

// The category column gives way before an amount does: its name is the one
// cell that may be cut short.
const NAME: &str =
	"min-w-0 flex-1 min-[900px]:flex-initial min-[900px]:w-[12.5rem] min-[900px]:min-w-[7rem] min-[1920px]:w-[15.5rem]";
const DESKTOP: &str = "hidden min-[900px]:flex";
const ROW: &str =
	"min-h-[40px] flex-row items-center px-[12px] min-[900px]:min-h-[2.3125rem] min-[900px]:flex-nowrap";

/// The classes of the columns beside the category, sized for one month: each
/// money column is as wide as its longest amount, whatever its currency and
/// digits, and the target column takes what is left. Every row is laid out
/// on its own, so the widths come from the amounts and are the same in all of
/// them; an amount wider than its estimate still widens its own cell and
/// never reaches the next.
struct Columns {
	progress: String,
	/// The target's own amount on a wide window, when anything has one.
	target: Option<String>,
	assigned: String,
	/// The assigned column while an amount is typed into it: it keeps its
	/// width whatever the field and its hints hold.
	assigned_editor: String,
	activity: String,
	available: String,
}

impl Columns {
	/// The room a money column has before its amounts ask for more, and what
	/// the three of them may take before each keeps only what it needs.
	const MONEY: f32 = 6.5;
	const MONEY_ROOM: f32 = 20.5;
	/// The least a money column takes: its heading.
	const HEADING: f32 = 5.0;
	/// The row inside its padding at the narrowest table, less a category
	/// that has given up 2.5rem of its name: the target column keeps its full
	/// width until then.
	const BESIDE_CATEGORY: f32 = 36.5;
	/// The same row on the narrowest window that shows the target's own
	/// amount, less the whole category: what that amount shares.
	const BESIDE_CATEGORY_WIDE: f32 = 41.0;
	/// The most room the target's own amount has without asking for it. It
	/// gives this up before the category gives up any of its name.
	const TARGET: f32 = 7.0;
	/// The gap before a figure and the room after it: `pl-3` and `pr-1`.
	const FIGURE_SPACE: f32 = 1.0;
	/// The gap before a highlight, `pl-5`: its ink reaches 0.375rem past it.
	const HIGHLIGHT_GAP: f32 = 1.25;

	fn new(
		month: &BudgetMonth,
		rows: &[&EnvelopeMonth],
		totals: impl Iterator<Item = (i64, i64, i64)>,
		marks: &[(String, String)],
	) -> Self {
		let currency = &month.currency_code;
		let figure = |minor: i64| Self::FIGURE_SPACE + amount_width(&budget_amount(minor, currency));
		let (mut assigned, mut activity, mut available) = (0.0_f32, 0.0_f32, 0.0_f32);
		for (allocated, spent, left) in totals {
			assigned = assigned.max(figure(allocated));
			activity = activity.max(activity_width(spent, currency) + Self::FIGURE_SPACE);
			available = available.max(figure(left) + 0.5);
		}
		let mut target = None::<f32>;
		for row in rows {
			assigned = assigned.max(figure(row.allocated_minor));
			activity = activity.max(activity_width(row.activity_minor, currency) + Self::FIGURE_SPACE);
			let marked = marks
				.iter()
				.any(|(id, _)| row.envelope.id.as_ref() == Some(id));
			available = available.max(
				Self::HIGHLIGHT_GAP
					+ calm::MARKER_SPACE
					+ amount_width(&budget_amount(row.available_minor, currency))
					+ if marked { 1.0 } else { 0.0 },
			);
			if let Some(goal) = &row.goal {
				target = Some(target.unwrap_or(Self::HEADING).max(figure(goal.amount_minor)));
			}
		}
		// Quarter steps, so a digit more or less seldom moves a column.
		let step = |width: f32| (width * 4.0).ceil() / 4.0;
		let needed = [assigned, activity, available].map(|width| step(width.max(Self::HEADING)));
		let roomy = needed.map(|width| width.max(Self::MONEY));
		let money = if roomy.iter().sum::<f32>() <= Self::MONEY_ROOM {
			roomy
		} else {
			needed
		};
		let taken = money.iter().sum::<f32>();
		let progress = (Self::BESIDE_CATEGORY - taken).clamp(6.0, 14.0);
		let spare = (Self::BESIDE_CATEGORY_WIDE - taken - progress).min(Self::TARGET);
		let least = |width: f32, gap: &str| {
			format!(
				"min-w-0 shrink-0 min-[900px]:min-w-[{width}rem] min-[900px]:{gap} min-[1920px]:min-w-[{}rem]",
				width.max(7.5)
			)
		};
		let assigned = least(money[0], "pl-3");
		Self {
			progress: format!(
				"min-w-0 w-full min-[900px]:w-auto min-[900px]:flex-1 min-[900px]:min-w-[{progress}rem]"
			),
			target: target.map(|width| {
				let width = step(width).max(spare);
				format!(
					"hidden shrink-0 min-[1600px]:flex min-[1600px]:min-w-[{width}rem] min-[1600px]:pl-3 min-[1920px]:min-w-[{}rem]",
					width.max(Self::TARGET)
				)
			}),
			assigned_editor: format!(
				"{assigned} min-[900px]:w-[{}rem] min-[1920px]:w-[{}rem]",
				money[0],
				money[0].max(7.5)
			),
			assigned,
			activity: least(money[1], "pl-3"),
			available: least(money[2], "pl-5"),
		}
	}
}

/// How wide `amount` is in rem as a table figure, never less than it draws.
/// The figure face gives every digit and nearly every symbol 0.6 of the text
/// size; a character it lacks is given a whole one.
fn amount_width(amount: &str) -> f32 {
	const TEXT: f32 = 0.875;
	amount
		.chars()
		.map(|letter| match letter {
			',' | '.' | '\'' | '\u{2019}' | ' ' | '\u{a0}' | '\u{202f}' => 0.35,
			'W' => 0.95,
			'M' | 'm' => 0.85,
			'A'..='Z' => 0.66,
			'\0'..='\x7f' | '£' | '€' | '¥' | '₦' | '₹' | '₩' | '₫' | '₺' | '₴' | '₽' | '₱' | '฿' | '−' | '•' => 0.61,
			_ => 1.0,
		})
		.sum::<f32>()
		* TEXT
}

fn activity_width(minor: i64, currency: &str) -> f32 {
	amount_width(&activity_text(minor, currency))
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Filter {
	#[default]
	All,
	Needs,
	Overspent,
	Available,
}

impl Filter {
	const ALL: [Self; 4] = [Self::All, Self::Needs, Self::Overspent, Self::Available];

	pub(crate) fn from_query(query: Option<&str>) -> Self {
		match query {
			Some("warn") => Self::Needs,
			Some("over") => Self::Overspent,
			Some("good") => Self::Available,
			_ => Self::All,
		}
	}

	fn query(self) -> Option<String> {
		match self {
			Self::All => None,
			Self::Needs => Some("warn".into()),
			Self::Overspent => Some("over".into()),
			Self::Available => Some("good".into()),
		}
	}

	fn label(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Needs => "Needs money",
			Self::Overspent => "Overspent",
			Self::Available => "Money available",
		}
	}

	pub(crate) fn matches(self, row: &EnvelopeMonth) -> bool {
		match self {
			Self::All => true,
			// Every category short of its target, overspent ones included, so
			// the filter, "Still needed" and Fill count the same categories.
			Self::Needs => row.goal_underfunded_minor > 0,
			Self::Overspent => state(row) == MoneyState::Overspent,
			Self::Available => row.available_minor > 0,
		}
	}
}

pub(crate) fn state(row: &EnvelopeMonth) -> MoneyState {
	MoneyState::of_envelope(row.available_minor, row.goal_underfunded_minor)
}

pub(crate) fn status(row: &EnvelopeMonth, currency: &str) -> String {
	match state(row) {
		MoneyState::Funded if row.goal.is_none() => "No target".into(),
		MoneyState::Funded => "Funded".into(),
		MoneyState::NeedsMoney => {
			let amount = budget_amount(row.goal_underfunded_minor, currency);
			let due = row
				.goal
				.as_ref()
				.and_then(|goal| goal.target_date.as_deref())
				.and_then(|date| date.get(..10))
				.and_then(|date| chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
			match due {
				Some(due) => format!(
					"{amount} more by {}",
					crate::components::calendar::day_month(due)
				),
				None => format!("{amount} more this month"),
			}
		}
		MoneyState::Overspent => {
			let over = row.available_minor.saturating_neg();
			// "Still needed" counts the target as well as the overspend, so
			// the row says both and the two figures agree.
			if row.goal_underfunded_minor > over {
				format!(
					"Over {} · needs {}",
					budget_amount(over, currency),
					budget_amount(row.goal_underfunded_minor, currency)
				)
			} else {
				format!("Overspent by {}", budget_amount(over, currency))
			}
		}
		MoneyState::NothingLeft if row.activity_minor < 0 => "Paid".into(),
		MoneyState::NothingLeft => "Nothing left".into(),
	}
}

pub(crate) fn rows(month: &BudgetMonth) -> impl Iterator<Item = &EnvelopeMonth> {
	let hidden_groups: HashSet<&str> = month
		.categories
		.iter()
		.filter(|group| group.is_hidden)
		.filter_map(|group| group.id.as_deref())
		.collect();
	month.envelopes.iter().filter(move |row| {
		!row.envelope.is_hidden && !hidden_groups.contains(row.envelope.category_id.as_str())
	})
}

/// Precomputes the tile letters for every category in `month` in a single
/// `O(E)` pass, matching [`crate::theme::category_mark`] for each envelope.
pub(crate) fn category_marks(month: &BudgetMonth) -> HashMap<&str, String> {
	let unique: HashSet<&str> = month
		.envelopes
		.iter()
		.map(|row| row.envelope.name.trim())
		.collect();
	let mut seen = HashSet::with_capacity(unique.len());
	let shared = unique
		.iter()
		.filter_map(|other| {
			other
				.chars()
				.find(|c| c.is_alphanumeric())
				.and_then(|c| c.to_lowercase().next())
		})
		.any(|letter| !seen.insert(letter));
	let mut marks = HashMap::with_capacity(month.envelopes.len());
	for row in &month.envelopes {
		let name = row.envelope.name.as_str();
		marks.entry(name).or_insert_with(|| {
			let mut chars = name.trim().chars().filter(|c| c.is_alphanumeric());
			let mut mark = String::new();
			if let Some(first) = chars.next() {
				mark.extend(first.to_uppercase());
				if shared && let Some(second) = chars.next() {
					mark.extend(second.to_lowercase());
				}
			}
			mark
		});
	}
	marks
}

pub(crate) fn filters(month: &BudgetMonth, active: Filter, selection: &Selection) -> Vec<Element> {
	let mut counts = [0_usize; 4];
	for row in rows(month) {
		counts[0] += 1;
		if Filter::Needs.matches(row) {
			counts[1] += 1;
		}
		if Filter::Overspent.matches(row) {
			counts[2] += 1;
		}
		if Filter::Available.matches(row) {
			counts[3] += 1;
		}
	}
	// A filter with nothing in it is left out: "Overspent 0" is a chip to
	// read and nothing to find. The chosen one always stays.
	Filter::ALL
		.into_iter()
		.zip(counts)
		.filter(|(choice, count)| *count > 0 || *choice == Filter::All || *choice == active)
		.map(|(choice, count)| filter_chip(choice, count, active, selection))
		.collect()
}

fn filter_chip(choice: Filter, count: usize, active: Filter, selection: &Selection) -> Element {
	let select = selection.clone();
	let label = format!("{} ({count})", choice.label());
	let selected = choice == active;
	// A filter with nothing in it goes grey: a coloured "0" reads as
	// a warning that isn't there.
	let badge = match choice {
		Filter::Needs if count > 0 => MoneyState::NeedsMoney.marker(),
		Filter::Overspent if count > 0 => MoneyState::Overspent.marker(),
		_ => MIST_2,
	};
	chip(
		choice.label(),
		label,
		selected,
		Some(
			View()
				.class("min-w-5 items-center rounded-[0.4375rem] px-1.5")
				.class(tone_class("bg", badge))
				.child(
					Text(count.to_string())
						.class("text-[0.8125rem] font-bold")
						.class(tone_class("text", OPENBUDGET.on(badge))),
				),
		),
	)
	.on_press(move || {
		select.navigation.replace(Plan {
			f: choice.query(),
			..select.route.clone()
		})
	})
}

/// A chip-sized action that adds something, drawn like the filter chips
/// beside it so the row reads as one set: a pen outline, a drawn plus.
pub(crate) fn add_chip(label: &str) -> Element {
	Pressable(label.to_owned())
		.class("min-h-11 shrink-0 items-center justify-center rounded-2xl min-[900px]:min-h-8")
		.child(
			View()
				.aria_hidden(true)
				.class("min-h-7 flex-row items-center gap-1 rounded-[0.875rem] border px-2 py-0.5")
				.class(tone_class("border", PINK.pen))
				.child(
					crate::components::ledger_icons::Icon::Add
						.draw("size-4", PINK.pen)
						.test_id("plan-button-icon"),
				)
				.child(
					Text(label.to_owned())
						.class("text-[0.8125rem] font-semibold")
						.class(tone_class("text", PINK.pen)),
				),
		)
}

/// The column headings. When the page scrolls as one they stick under its
/// top bar while the categories pass beneath, on a solid ground so nothing
/// shows through; with a list of their own they sit above it.
fn header(columns: &Columns, sticks: bool) -> Element {
	View()
		.test_id("plan-columns")
		.class("hidden shrink-0 min-[900px]:flex")
		.class(if sticks { "sticky top-0 z-10" } else { "" })
		.class(BG_MIST)
		.child(
			View()
				.role(Role::Row)
				.class(ROW)
				.child(column("Category", NAME, false))
				.child(column("This month's target", &columns.progress, false).class("min-[900px]:pl-2"))
				.children(columns.target.as_ref().map(|class| column("Target", class, true)))
				.child(column("Assigned", &columns.assigned, true))
				.child(column("Activity", &columns.activity, true))
				.child(column("Available", &columns.available, true)),
		)
		.child(calm::rule(Rule::Light))
}

fn figure(minor: i64, currency: &str) -> Element {
	calm::one_line(
		budget_amount(minor, currency),
		Line::Body,
		&format!("text-end pr-1 {FIGURES}"),
	)
	.class("items-end")
}

/// A category's activity without a minus sign: spending is the plain
/// figure, and money coming back in, such as a refund, is "+" in green.
fn activity_figure(minor: i64, currency: &str) -> Element {
	calm::one_line(
		activity_text(minor, currency),
		Line::Body,
		&format!(
			"text-end pr-1 {FIGURES}{}",
			if minor > 0 { format!(" {TEXT_FUNDED_PEN}") } else { String::new() }
		),
	)
	.class("items-end")
}

fn activity_text(minor: i64, currency: &str) -> String {
	if minor > 0 {
		format!("+{}", budget_amount(minor, currency))
	} else {
		budget_amount(minor.saturating_neg(), currency)
	}
}

fn cell(class: &str, value: Option<Element>) -> Element {
	View()
		.role(Role::Cell)
		.class(class)
		.class("items-end")
		.children(value)
}

/// The target bar and what the category needs, or, while a note on Jot
/// would move money here, what the move does to it, in ballpoint. A paid
/// category shows a tick in place of the bar. The words take a fixed share
/// of the row, so every bar starts and ends at the same place.
fn progress(row: &EnvelopeMonth, currency: &str, class: &str, mark: Option<&str>) -> Element {
	let prefs = crate::services::display::get();
	if prefs.contrast || prefs.bars || prefs.money.hidden {
		let mut words = status(row, currency);
		if prefs.contrast && state(row) == MoneyState::NeedsMoney {
			use openbudget_messages::Messages;
			words = format!("{} · {words}", openbudget_messages::En.prefs_need());
		}
		return View()
			.role(Role::Cell)
			.test_id("plan-cell-target")
			.class(class)
			.children(mark.map(|m| Text(m.to_owned()).test_id("plan-mark")))
			.child(Text(words).test_id("plan-status"));
	}
	let test_id = format!(
		"plan-bar-{}",
		row.envelope.id.as_deref().unwrap_or_default()
	);
	if paid(row) && mark.is_none() {
		return View()
			.role(Role::Cell)
			.test_id("plan-cell-target")
			.class(class)
			.class("flex-row items-center justify-end min-[900px]:justify-start gap-1.5 min-[900px]:pl-2")
			.child(
				View()
					.test_id(test_id)
					.aria_hidden(true)
					.class("shrink-0 flex-row items-center")
					.child(Icon::Check.draw("size-4", FUNDED_PEN)),
			)
			.child(
				calm::one_line(
					status(row, currency),
					Line::Small,
					&format!("text-start font-bold {TEXT_FUNDED_PEN}"),
				)
				.test_id("plan-status"),
			);
	}
	let (words, pen_class) = match mark {
		Some(mark) => (mark.to_owned(), TEXT_BALLPOINT),
		None => {
			(
				status(row, currency),
				match state(row) {
					MoneyState::Funded if row.goal.is_none() => TEXT_INK_2,
					MoneyState::Funded => TEXT_FUNDED_PEN,
					MoneyState::NeedsMoney => TEXT_NEEDS_MONEY_PEN,
					MoneyState::Overspent => TEXT_OVERSPENT_PEN,
					MoneyState::NothingLeft => TEXT_INK_3,
				},
			)
		}
	};
	// With no target there is nothing to measure against: a full bar would
	// say "done", so the cell keeps only its words, at the start of the
	// column like a paid category's. A phone, where the cell is a line of
	// its own under the row, leaves it out: it would say nothing new.
	if row.goal.is_none() && state(row) == MoneyState::Funded && mark.is_none() {
		return View()
			.role(Role::Cell)
			.test_id("plan-cell-target")
			.class(class)
			.class("hidden flex-row items-center justify-end min-[900px]:flex min-[900px]:justify-start gap-1.5 min-[900px]:pl-2")
			.child(View().test_id(test_id).aria_hidden(true).class("size-0"))
			.child(
				status_words(words, &format!("text-start {pen_class}")).test_id("plan-status"),
			);
	}
	let visual = bar(row).test_id(test_id).class("min-w-[48px] min-[900px]:min-w-6 flex-1");
	View()
		.role(Role::Cell)
		.test_id("plan-cell-target")
		.class(class)
		.class("flex-row items-center justify-between gap-[12px] min-[900px]:gap-2 min-[900px]:pl-2")
		.child(visual)
		.child(
			status_words(
				words,
				&format!(
					"text-end min-[900px]:text-start {pen_class}{}",
					if mark.is_some() { " font-bold" } else { "" }
				),
			)
			.test_id(if mark.is_some() {
				"plan-mark"
			} else {
				"plan-status"
			})
			.class("w-auto max-w-[60%] shrink-0 justify-end min-[900px]:shrink min-[900px]:w-[11.5rem] min-[900px]:max-w-none min-[900px]:justify-start"),
		)
}

/// What a category needs, in words. They name amounts, so where the room runs
/// out they take a second line and are never cut.
fn status_words(words: String, style: &str) -> Element {
	View().class("min-w-0 flex-row").child(
		Text(words)
			.class("min-w-0 shrink text-[0.8125rem] leading-4")
			.class(style),
	)
}

/// Whether the category's money all went on what it was for this month.
pub(crate) fn paid(row: &EnvelopeMonth) -> bool {
	state(row) == MoneyState::NothingLeft && row.activity_minor < 0
}

/// How much of the bar each part takes: the money the category had this
/// month, and the share of it already spent, both against the target when
/// there is one, so a bar reads at a glance.
pub(crate) fn bar_parts(row: &EnvelopeMonth) -> (f64, f64) {
	let had = row.available_minor.saturating_sub(row.activity_minor).max(0) as f64;
	let spent = row.activity_minor.saturating_neg().max(0) as f64;
	let whole = had + row.goal_underfunded_minor.max(0) as f64;
	if whole <= 0.0 {
		return (0.0, 0.0);
	}
	((had / whole).min(1.0), (spent.min(had) / whole).min(1.0))
}

/// The category's bar, coloured by its state only: hachure for the money it
/// holds, solid ink for the part already spent, and the empty track for what
/// the target still needs. An overspent category is cross-hatched end to end.
pub(crate) fn bar(row: &EnvelopeMonth) -> Element {
	let style = crate::services::display::get();
	if style.bars || style.money.hidden {
		return View();
	}
	use std::fmt::Write;
	let mut drawing = InkDrawing::new(100.0, 9.0, InkScaling::Stretch);
	let track = "M1 1.7 Q51 2.4 99 1.4 L98.8 7.6 Q49 6.8 1.3 7.7 Z";
	drawing.push_fill(track.into(), MIST_2);
	drawing.push_stroke(track.into(), CONTROL, 0.65);
	let pen = state(row).pen();
	if row.available_minor < 0 {
		let mut hatch = String::new();
		for x in (3..97).step_by(4) {
			let _ = write!(hatch, "M{x} 7 l2 -5 M{} 2 l2 5 ", x + 1);
		}
		drawing.push_stroke(hatch, pen, 1.2);
	} else {
		let (held, spent) = bar_parts(row);
		let held_end = 1.0 + held * 98.0;
		let spent_end = 1.0 + spent * 98.0;
		if held_end > 2.0 {
			let mut hatch = String::new();
			let mut x = 2.0;
			while x + 2.0 <= held_end {
				let _ = write!(hatch, "M{x:.1} 7 l2 -5 ");
				x += 3.0;
			}
			drawing.push_stroke(hatch, pen, 1.1);
			drawing.push_stroke(format!("M{held_end:.1} 1.6 L{held_end:.1} 7.6"), pen, 1.2);
		}
		if spent_end > 2.0 {
			drawing.push_stroke(
				format!("M1 4.7 Q{:.1} 3.9 {spent_end:.1} 4.5", (spent_end + 1.0) / 2.0),
				pen,
				5.0,
			);
		}
	}
	if row.goal.is_some() {
		drawing.push_stroke("M98 0.6 L98 8.3".into(), INK_3, 1.0);
	}
	View()
		.aria_hidden(true)
		.class("relative h-2.5 w-full")
		.child(layer(&drawing))
}

fn row_name(name: &str, hue: crate::theme::Hue, letters: String) -> Element {
	let first = name.chars().next().unwrap_or_default();
	let emoji = matches!(first, '\u{1f000}'..='\u{1faff}' | '\u{2300}'..='\u{23ff}' | '\u{2600}'..='\u{27bf}');
	let (mark, label) = if emoji {
		name.split_once(' ').map_or_else(
			|| (name.to_owned(), ""),
			|(icon, rest)| (icon.to_owned(), rest),
		)
	} else {
		(letters, name)
	};
	let slot = View()
		.aria_hidden(true)
		.class("size-6 shrink-0 items-center justify-center rounded-md");
	let icon = if emoji {
		slot.child(Text(mark).class("text-base"))
	} else {
		let (badge, words) = hue.badge();
		slot.class(tone_class("bg", badge)).child(
			Text(mark)
				.class("text-[0.8125rem] font-bold")
				.class(tone_class("text", words)),
		)
	};
	View()
		.class("min-w-0 flex-row items-center gap-2")
		.child(icon)
		.child(calm::name_line(label, ""))
}

fn more(name: &str, kind: &'static str, id: &str, selection: &Selection) -> Element {
	let selection = selection.clone();
	let id = id.to_owned();
	Pressable(format!("More actions for {name}"))
		.test_id("plan-row-menu")
		.class(
			"min-h-[44px] min-w-[44px] shrink-0 items-center justify-center min-[900px]:min-h-9 min-[900px]:min-w-8",
		)
		.child(Icon::More.draw("size-4", INK_3).test_id("plan-button-icon"))
		.on_press(move || {
			if kind == "manage" {
				selection.focused.set(Some(id.clone()));
			}
			selection.open_sheet(kind, Some(&id));
		})
}

/// Makes `control` one of a row's inner controls on the web: out of the
/// Tab order, so the row is one tab stop, and reached from its neighbours
/// with the arrow keys. Left and Right move to the controls beside it,
/// Escape returns to the row, and Up and Down leave for the next row.
fn inner_control(
	control: Element,
	focus: FocusRequest,
	left: impl Fn() + Send + Sync + 'static,
	right: Option<FocusRequest>,
	vertical: impl Fn(i32) + Send + Sync + 'static,
) -> Element {
	control.tab_index(-1).focus_on(focus).on_key(move |key| {
		if key.alt || key.ctrl || key.meta || key.shift {
			return EventOutcome::Unhandled;
		}
		match key.key.as_str() {
			"ArrowLeft" | "Escape" => left(),
			"ArrowRight" => {
				match right {
					Some(right) => right.request(),
					None => return EventOutcome::Unhandled,
				}
			}
			"ArrowUp" => vertical(-1),
			"ArrowDown" => vertical(1),
			_ => return EventOutcome::Unhandled,
		}
		EventOutcome::Handled
	})
}

fn category(
	row: &EnvelopeMonth,
	month: &BudgetMonth,
	columns: &Columns,
	selection: &Selection,
	order: &Arc<[EnvelopeMonth]>,
	money: &Money,
	focused: Option<&str>,
	hue: Hue,
	letters: &str,
	mark: Option<&str>,
) -> Element {
	let currency = &month.currency_code;
	let name = &row.envelope.name;
	let available = budget_amount(row.available_minor, currency);
	let spoken_state = match state(row) {
		MoneyState::Funded => "funded".to_owned(),
		MoneyState::NothingLeft => "nothing left".to_owned(),
		_ => status(row, currency).to_lowercase(),
	};
	let mut phrase = format!(
		"{name}, {} available, {spoken_state}, assigned {}, activity {}",
		calm::spoken_amount(&available),
		calm::spoken_amount(&budget_amount(row.allocated_minor, currency)),
		calm::spoken_amount(&budget_amount(row.activity_minor, currency))
	);
	if let Some(mark) = mark {
		phrase.push_str(", ");
		phrase.push_str(mark);
	}
	let category_marker = || {
		let mut marker = calm::money_marker(
			state(row),
			&available,
			"text-sm",
			"size-3.5",
			60 + i64::from(row.envelope.sort_order),
		);
		if mark.is_some() {
			marker = pending(marker, i64::from(row.envelope.sort_order));
		}
		if let Some(id) = row
			.envelope
			.id
			.clone()
			.filter(|_| row.available_minor < 0 && !money.blocked())
		{
			let select = selection.clone();
			let cover_name = name.clone();
			Pressable(format!("Cover the overspending on {name}"))
				.class("min-h-11 justify-center items-end min-[900px]:min-h-9")
				.child(marker.test_id("plan-button-marker"))
				.on_press(move || select.cover(&id, &cover_name))
		} else {
			marker
		}
	};
	let id = row.envelope.id.clone();
	let selected = id.is_some() && selection.route.cat == id;
	let tab = id.is_some() && id.as_deref() == focused;
	// Inside a row, the arrow keys reach the assigned figure and the row's
	// menu; Tab moves between rows only.
	let row_key = id.clone().unwrap_or_default();
	let own_focus = FocusRequest::new();
	let assigned_focus = FocusRequest::new();
	let menu_focuses = [FocusRequest::new(), FocusRequest::new()];
	let menu_focus = |desktop: bool| menu_focuses[usize::from(desktop)];
	let editable = !money.read_only;
	let selector = |class: &str, responsive: &str, desktop: bool| {
		let Some(id) = id.clone() else {
			return row_name(name, hue, letters.to_owned()).class(class).class(responsive);
		};
		let selection = selection.clone();
		let keys = selection.clone();
		let order = order.clone();
		let money = money.clone();
		let row = row.clone();
		let ready = month.summary.ready_to_assign_minor;
		let mut button = Pressable(phrase.clone())
			.class(class)
			.class(responsive)
			.class("min-h-11 justify-center min-[900px]:min-h-9")
			.tab_index(if tab { 0 } else { -1 })
			.test_id(format!("plan-category-{id}"))
			.child(row_name(name, hue, letters.to_owned()));
		if tab && selection.table_layout == desktop {
			button = button.focus_on(selection.focus);
		} else if !tab {
			button = button.focus_on(own_focus);
		}
		let beside = if desktop && editable {
			assigned_focus
		} else {
			menu_focus(desktop)
		};
		let pressed = id.clone();
		button
			.on_press(move || selection.open(&pressed))
			.on_key(move |key| {
				if !key.ctrl
					&& !key.meta
					&& !(key.alt && key.shift)
					&& (key.alt || key.shift)
					&& matches!(key.key.as_str(), "ArrowLeft" | "ArrowRight")
				{
					let scale = 10_i64.pow(u32::from(
						openbudget_money::currency_decimals_for_code(&money.currency),
					));
					let step = scale
						* if key.shift { 10 } else { 1 }
						* if key.key == "ArrowLeft" { -1 } else { 1 };
					money.nudge(&row, step);
					return EventOutcome::Handled;
				}
				if key.alt || key.ctrl || key.meta || key.shift {
					return EventOutcome::Unhandled;
				}
				let Some(index) = order
					.iter()
					.position(|row| row.envelope.id.as_deref() == Some(id.as_str()))
				else {
					return EventOutcome::Unhandled;
				};
				let next = match key.key.as_str() {
					"Enter" | "F2" => {
						money.edit(&row, None);
						return EventOutcome::Handled;
					}
					"m" if !money.blocked() && row.available_minor > 0 => {
						keys.open_sheet("move", Some(&id));
						return EventOutcome::Handled;
					}
					"c" if !money.blocked() && row.available_minor < 0 => {
						keys.cover(&id, &row.envelope.name);
						return EventOutcome::Handled;
					}
					"=" | "t" => {
						money.target(&row);
						return EventOutcome::Handled;
					}
					"r" => {
						money.nudge(&row, ready.max(0));
						return EventOutcome::Handled;
					}
					digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => {
						money.edit(&row, Some(digit));
						return EventOutcome::Handled;
					}
					"ArrowRight" => {
						beside.request();
						return EventOutcome::Handled;
					}
					"ArrowDown" | "j" => order.get(index + 1),
					"ArrowUp" | "k" => index.checked_sub(1).and_then(|index| order.get(index)),
					"Home" => order.first(),
					"End" => order.last(),
					_ => return EventOutcome::Unhandled,
				};
				if let Some(next) = next.and_then(|row| row.envelope.id.as_ref()) {
					keys.move_focus(next);
				}
				EventOutcome::Handled
			})
	};
	let step = {
		let money = money.clone();
		let selection = selection.clone();
		let ordered = order.clone();
		let id = row.envelope.id.clone();
		move |direction: i32, keep_editing: bool| {
			let Some(index) = ordered.iter().position(|row| row.envelope.id == id) else {
				return;
			};
			let next = index
				.checked_add_signed(direction as isize)
				.and_then(|index| ordered.get(index))
				.unwrap_or(&ordered[index]);
			let Some(next_id) = next.envelope.id.as_ref() else {
				return;
			};
			if keep_editing {
				selection.focused.set(Some(next_id.clone()));
				money.edit(next, None);
			} else {
				selection.move_focus(next_id);
			}
		}
	};
	let back = {
		let selection = selection.clone();
		let id = row_key.clone();
		move || selection.move_focus(&id)
	};
	let vertical = {
		let selection = selection.clone();
		let order = order.clone();
		let id = row_key.clone();
		move |direction: i32| {
			let Some(index) = order
				.iter()
				.position(|row| row.envelope.id.as_deref() == Some(id.as_str()))
			else {
				return;
			};
			if let Some(next) = index
				.checked_add_signed(direction as isize)
				.and_then(|index| order.get(index))
				.and_then(|row| row.envelope.id.as_ref())
			{
				selection.move_focus(next);
			}
		}
	};
	let mut assigned = money.edit_cell(row, month, selection.table_layout, step.clone());
	if assigned.kind == NativeKind::Pressable {
		assigned = inner_control(
			assigned,
			assigned_focus,
			back.clone(),
			Some(menu_focus(true)),
			vertical.clone(),
		);
	}
	let row_error = id.as_deref().and_then(|id| money.failure_on(id));
	let menu = |desktop: bool| {
		id.as_deref().map(|id| {
			let left = {
				let back = back.clone();
				move || {
					if desktop && editable {
						assigned_focus.request();
					} else {
						back();
					}
				}
			};
			inner_control(
				more(name, "manage", id, selection),
				menu_focus(desktop),
				left,
				None,
				vertical.clone(),
			)
		})
	};
	let settled = paid(row) && mark.is_none();
	let mut content = View()
		.role(Role::Row)
		.aria_selected(selected)
		.test_id(format!("plan-row-{}", id.as_deref().unwrap_or_default()))
		.class(if selected { BG_SELECT } else { BG_PAPER });
	content = if selected {
		content.class(crate::theme::HOVER_BG_SELECT)
	} else {
		content.class(HOVER_BG_MIST_2)
	};
	let mut content = content
		.class(ROW).class("max-[900px]:min-h-[60px] max-[900px]:flex-col max-[900px]:items-stretch max-[900px]:justify-center max-[900px]:gap-0.5 max-[900px]:pb-2")
		// The category claims room for its tile and a few letters, and for
		// more where a browser's larger text narrows the page. Without that
		// room, the figure and the menu take a line of their own under it.
		.child(View().class("min-[900px]:hidden min-h-11 flex-row flex-wrap items-center justify-end gap-x-[8px]")
			.test_id("plan-phone-row-heading")
			.child(selector("flex-1 min-w-[3.5rem] max-[300px]:min-w-[7rem]", "min-[900px]:hidden", false))
			.child(View().class("max-w-full shrink-0 flex-row items-center gap-[8px]").test_id("plan-phone-figures")
			.children(settled.then(|| {
				// A paid bill says so on its one line: nothing is left to
				// track, so it needs no bar under it.
				View()
					.class("shrink-0 flex-row items-center gap-1")
					.test_id("plan-phone-paid")
					.child(Icon::Check.draw("size-4", FUNDED_PEN))
					.child(Text("Paid").class("text-sm font-bold").class(TEXT_FUNDED_PEN))
			}))
			.child(View().class("shrink-0 justify-center pl-[6px]").test_id("plan-phone-available").child(category_marker()))
			.children(menu(false))))
		.child(View().role(Role::Cell).test_id("plan-cell-name").class(NAME).class("hidden min-[900px]:flex flex-row items-center gap-1.5").child(selector("min-w-0 flex-1", "max-[900px]:hidden", true)).children(menu(true)))
		.child(progress(row, currency, &columns.progress, mark).class(if settled { "max-[900px]:hidden" } else { "" }))
		.children(columns.target.as_ref().map(|class| cell(class, row.goal.as_ref().map(|goal| figure(goal.amount_minor, currency)))))
		.child(cell(
			if id.as_deref().is_some_and(|id| money.is_editing(id)) {
				&columns.assigned_editor
			} else {
				&columns.assigned
			},
			Some(assigned),
		).class(DESKTOP))
		.child(cell(&columns.activity, Some(activity_figure(row.activity_minor, currency))).class(DESKTOP).test_id("plan-cell-activity"))
		.child(cell(&columns.available, Some(
			View().class("w-full flex-row items-center justify-end").child(category_marker())
		)).class(DESKTOP).test_id("plan-cell-available"));
	if let Some(id) = id.clone() {
		let select = selection.clone();
		content = content.on_press(move || select.open(&id));
	}
	View()
		.child(content)
		.children(
			id.as_deref()
				.filter(|id| money.is_editing(id) && !selected)
				.map(|_| {
					money
						.edit_cell(row, month, !selection.table_layout, step)
						.class("min-[900px]:hidden px-3 pb-2")
				}),
		)
		.children(row_error)
}

/// A figure a note on Jot would change, hatched and boxed in ballpoint the
/// way a pending drag is, until the move is made or put away.
fn pending(marker: Element, seed: i64) -> Element {
	let ink = Ink::outline(
		InkShape::Rectangle,
		Canvas::new(110.0, 32.0),
		170 + seed,
		OPENBUDGET,
	)
	.outlined(BALLPOINT)
	.filled(FillStyle::Hachure, BALLPOINT);
	View()
		.test_id("plan-pending")
		.class("relative py-0.5 pr-1 pl-3")
		.child(
			View()
				.aria_hidden(true)
				.class("absolute inset-0")
				.child(layer(&ink.drawing())),
		)
		.child(marker)
}

/// The Plan's table. `marks` are the words a note on Jot draws beside the
/// categories its move would change, by category id. The table takes its full
/// height in the page's scroller, where its headings stick; with `own_list`
/// its rows scroll in a list of their own under headings that stay above it.
pub(crate) fn table(
	month: &BudgetMonth,
	filter: Filter,
	collapsed: RwSignal<BTreeSet<String>>,
	selection: &Selection,
	money: &Money,
	marks: &[(String, String)],
	own_list: bool,
) -> Element {
	let currency = &month.currency_code;
	let visible_rows: Vec<&EnvelopeMonth> = rows(month).collect();
	// On a phone, while a move on Jot's note is drawn, the table keeps only
	// the categories it changes, whatever the filter, so every one of them
	// shows above the note's half sheet. Groups' totals would count only
	// those, so their rows go too.
	let narrowed = !marks.is_empty() && crate::navigation::phone_width();
	let marked = |row: &EnvelopeMonth| {
		row.envelope
			.id
			.as_deref()
			.is_some_and(|id| marks.iter().any(|(marked, _)| marked == id))
	};
	let collapsed_groups = if narrowed {
		BTreeSet::new()
	} else {
		collapsed.get()
	};
	let known_groups: HashSet<&str> = month
		.categories
		.iter()
		.filter_map(|group| group.id.as_deref())
		.collect();
	let mut group_totals: HashMap<&str, (i64, i64, i64)> =
		HashMap::with_capacity(month.categories.len() + 1);
	let mut matching_by_group: HashMap<&str, Vec<&EnvelopeMonth>> =
		HashMap::with_capacity(month.categories.len() + 1);
	let mut any_matching = false;
	let mut order_vec: Vec<EnvelopeMonth> = Vec::with_capacity(visible_rows.len());
	for &row in &visible_rows {
		let group_key = if known_groups.contains(row.envelope.category_id.as_str()) {
			row.envelope.category_id.as_str()
		} else {
			""
		};
		// A group's totals are the whole group's, whatever the filter shows:
		// a filtered list of two rows must not read as the group's month.
		let totals = group_totals.entry(group_key).or_insert((0, 0, 0));
		totals.0 = totals.0.saturating_add(row.allocated_minor);
		totals.1 = totals.1.saturating_add(row.activity_minor);
		totals.2 = totals.2.saturating_add(row.available_minor);
		let matches = if narrowed {
			marked(row)
		} else {
			filter.matches(row)
		};
		if matches {
			any_matching = true;
			matching_by_group.entry(group_key).or_default().push(row);
			if !collapsed_groups.contains(&row.envelope.category_id) {
				order_vec.push(row.clone());
			}
		}
	}
	let columns = Columns::new(month, &visible_rows, group_totals.values().copied(), marks);
	let order: Arc<[EnvelopeMonth]> = Arc::from(order_vec);
	let focused = selection
		.focused
		.get()
		.filter(|id| order.iter().any(|row| row.envelope.id.as_ref() == Some(id)))
		.or_else(|| {
			selection
				.route
				.cat
				.clone()
				.filter(|id| order.iter().any(|row| row.envelope.id.as_ref() == Some(id)))
		})
		.or_else(|| order.first().and_then(|row| row.envelope.id.clone()));
	let hues = crate::theme::category_hues(
		month.envelopes.iter().map(|row| row.envelope.name.as_str()),
	);
	let tile_marks = category_marks(month);
	// On a phone, a note's half sheet covers the lower half of the Plan, so
	// the first category its move changes is scrolled to the top, once for
	// each new move.
	let reveal = Reveal::new();
	let first_marked = order
		.iter()
		.filter_map(|row| row.envelope.id.clone())
		.find(|id| marks.iter().any(|(marked, _)| marked == id));
	let revealed = remember(|| None::<String>);
	if crate::navigation::phone_width() && revealed.get_untracked() != first_marked {
		revealed.set(first_marked.clone());
		if first_marked.is_some() {
			reveal.request();
		}
	}
	let mut groups = View().role(Role::RowGroup).class("min-w-0");
	for (group_id, name) in month
		.categories
		.iter()
		.filter(|group| !group.is_hidden)
		.filter_map(|group| Some((group.id.as_deref()?, group.name.as_str())))
		.chain([("", "Uncategorised")])
	{
		let group_rows = matching_by_group.remove(group_id).unwrap_or_default();
		if group_rows.is_empty() && (narrowed || filter != Filter::All || group_id.is_empty()) {
			continue;
		}
		let (allocated, activity, available) =
			group_totals.get(group_id).copied().unwrap_or((0, 0, 0));
		let closed = collapsed_groups.contains(group_id);
		// A group header is one tab stop too: Right reaches its menu.
		let toggle_focus = FocusRequest::new();
		let group_menu_focuses = [FocusRequest::new(), FocusRequest::new()];
		let group_menu_focus = group_menu_focuses[usize::from(selection.table_layout)];
		let make_menu = |desktop: bool| {
			(!group_id.is_empty()).then(|| {
				inner_control(
					more(name, "group", group_id, selection),
					group_menu_focuses[usize::from(desktop)],
					move || toggle_focus.request(),
					None,
					|_| {},
				)
			})
		};
		let has_menu = !group_id.is_empty();
		let group_id = group_id.to_owned();
		let toggle = Pressable(name.to_owned())
			.focus_on(toggle_focus)
			.on_key(move |key| {
				if has_menu
					&& key.key == "ArrowRight"
					&& !(key.alt || key.ctrl || key.meta || key.shift)
				{
					group_menu_focus.request();
					EventOutcome::Handled
				} else {
					EventOutcome::Unhandled
				}
			})
			.aria_expanded(!closed)
			.class("min-h-[44px] min-w-0 flex-row items-center gap-1.5 min-[900px]:min-h-9")
			.child(
				if closed { Icon::Right } else { Icon::Down }
					.draw("size-4", INK_3)
					.test_id("plan-button-icon"),
			)
			.child(calm::name_line(name, "font-bold"))
			.on_press(move || {
				collapsed.update(|groups| {
					if !groups.remove(&group_id) {
						groups.insert(group_id.clone());
					}
				});
			});
		if !narrowed {
			groups = groups
				.child(
					View()
						.role(Role::Row)
						.class(ROW)
						.class("max-[899px]:relative max-[899px]:flex-wrap max-[899px]:justify-end max-[899px]:gap-x-[8px]")
						.class(BG_MIST)
						.child(
							View()
								.role(Role::Cell)
								.class(NAME)
								.class("flex-row items-center gap-1.5 max-[899px]:min-w-[5rem]")
								.child(toggle.class("flex-1"))
								.children(make_menu(true).map(|el| el.class(DESKTOP))),
						)
						.child(View().role(Role::Cell).class(columns.progress.as_str()).class(DESKTOP))
						.children(columns.target.as_ref().map(|class| cell(class, None)))
						.child(
							cell(&columns.assigned, Some(figure(allocated, currency))).class(DESKTOP),
						)
						.child(
							cell(&columns.activity, Some(activity_figure(activity, currency)))
								.class(DESKTOP),
						)
						.child(
							// The menu sits beside the figure on whichever line
							// larger text leaves it.
							cell(
								&columns.available,
								Some(
									calm::name_line(&budget_amount(available, currency), FIGURES)
										.class("justify-end pr-1"),
								),
							)
							.class(if has_menu { "max-[899px]:mr-[52px]" } else { "" }),
						)
						.children(make_menu(false).map(|el| {
							el.class("absolute right-[12px] bottom-0 min-[900px]:hidden")
						})),
				)
				.child(calm::rule(Rule::Light));
		}
		if !closed {
			groups = groups.children(group_rows.into_iter().map(|row| {
				let mut line = View();
				if first_marked.is_some() && row.envelope.id == first_marked {
					line = line
						.test_id("plan-revealed")
						.reveal_on(reveal, ScrollAlign::Start);
				}
				let row_hue = hues
					.get(row.envelope.name.as_str())
					.copied()
					.unwrap_or_else(|| hue_for(&row.envelope.name));
				let letters = tile_marks
					.get(row.envelope.name.as_str())
					.map(String::as_str)
					.unwrap_or("");
				line.child(category(
					row,
					month,
					&columns,
					selection,
					&order,
					money,
					focused.as_deref(),
					row_hue,
					letters,
					row.envelope.id.as_deref().and_then(|id| {
						marks
							.iter()
							.find(|(mark_id, _)| mark_id == id)
							.map(|(_, mark)| mark.as_str())
					}),
				))
				.child(calm::rule(Rule::Light))
			}));
		}
	}
	let rows = if !any_matching && filter != Filter::All {
		calm::empty("No categories match this filter.", None).class("p-3")
	} else {
		groups
	};
	let table = View()
		.role(Role::Table)
		.aria_label("Categories")
		.child(header(&columns, !own_list));
	if own_list {
		table.class("min-h-0 min-w-0 flex-1").child(
			ScrollView()
				.test_id("plan-list")
				.class("min-h-0 flex-1")
				.child(rows),
		)
	} else {
		table
			.class("min-w-0 shrink-0")
			.child(View().test_id("plan-list").child(rows))
	}
}

pub(crate) fn pencil() -> Element {
	let line = "M1 12 Q44 10 99 12";
	View()
		.test_id("plan-pencil")
		.child(
			Text("Sketching the page while your numbers arrive…")
				.test_id("plan-pencil-slow")
				.class("text-sm"),
		)
		.class("gap-3")
		.aria_label("Loading month")
		.child(pencil_mark(
			"M1 2 Q49 1 99 2 L99 24 Q49 25 1 24 Z M5 10 L27 10 M5 15 L40 15",
			"h-24 w-full",
		))
		.child(
			View()
				.class("flex-row gap-3")
				.children((0..4).map(|_| pencil_mark(line, "h-7 flex-1"))),
		)
		.children((0..6).map(|_| {
			View()
				.class("h-11 gap-1")
				.child(
					View()
						.class("flex-row justify-between")
						.child(pencil_mark(line, "h-4 w-1/3"))
						.child(pencil_mark(line, "h-4 w-1/6")),
				)
				.child(pencil_mark(line, "h-3 w-full"))
		}))
}

#[cfg(test)]
mod tests {
	use leptoskit::native::NativeProps;
	use leptoskit::yoga::Dimension;
	use leptoskit::yoga::PositionType;
	use leptoskit::yoga::Style;

	use super::*;

	/// The headings stick to the top of the page's scroller, above the rows
	/// and on a ground that hides them.
	#[test]
	fn the_headings_stick_over_the_categories_on_a_solid_ground() {
		let columns = Columns {
			progress: String::new(),
			target: None,
			assigned: String::new(),
			assigned_editor: String::new(),
			activity: String::new(),
			available: String::new(),
		};
		for dark in [false, true] {
			let context = leptoskit::native::StyleContext {
				viewport: leptoskit::yoga::Size::new(1440.0, 900.0),
				dark,
				..Default::default()
			};
			let resolve = |sticks| {
				let (mut style, mut props) = (Style::default(), NativeProps::default());
				header(&columns, sticks)
					.classes()
					.apply(&mut style, &mut props, &context);
				(style, props)
			};
			let (style, props) = resolve(true);
			assert_eq!(style.position, PositionType::Sticky);
			assert_eq!(style.inset.top, Dimension::Points(0.0));
			assert!(style.z_index > Some(0));
			assert_eq!(props.background.unwrap().alpha(), 255);
			// Above a list of its own the headings have nothing to stick to.
			assert_eq!(resolve(false).0.position, PositionType::Relative);
		}
	}

	/// The estimate is never narrower than the figure face draws, measured at
	/// 100 units to the text size in a browser.
	#[test]
	fn an_amounts_estimated_width_covers_what_it_draws() {
		for (amount, drawn) in [("£1,000.00", 490.0), ("£12,345,678.90", 765.0)] {
			let width = amount_width(amount);
			let drawn = drawn / 100.0 * 0.875;
			assert!(width >= drawn && width < drawn * 1.05, "{amount}: {width} for {drawn}");
		}
	}
}
