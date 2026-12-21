//! Calendar-day selection shared by the browser and native guest.

use std::hash::Hash;
use std::sync::Arc;

use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::native::FocusRequest;
use leptoskit::native::Live;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

use crate::components::ledger_icons::Icon;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::theme;

const SHORT_WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const FULL_WEEKDAYS: [&str; 7] = [
	"Monday",
	"Tuesday",
	"Wednesday",
	"Thursday",
	"Friday",
	"Saturday",
	"Sunday",
];
const SHORT_MONTHS: [&str; 12] = [
	"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const FULL_MONTHS: [&str; 12] = [
	"January",
	"February",
	"March",
	"April",
	"May",
	"June",
	"July",
	"August",
	"September",
	"October",
	"November",
	"December",
];

/// Abbreviated month name (`%b`), e.g. `"Mar"`.
pub(crate) fn short_month(date: NaiveDate) -> &'static str {
	SHORT_MONTHS[date.month0() as usize]
}

/// Full month name (`%B`), e.g. `"March"`.
pub(crate) fn full_month(date: NaiveDate) -> &'static str {
	FULL_MONTHS[date.month0() as usize]
}

/// Full weekday name (`%A`), e.g. `"Saturday"`.
pub(crate) fn full_weekday(date: NaiveDate) -> &'static str {
	FULL_WEEKDAYS[date.weekday().num_days_from_monday() as usize]
}

/// Short day and month (`%-d %b`), e.g. `"14 Mar"`.
pub(crate) fn day_month(date: NaiveDate) -> String {
	if let Some(label) = crate::services::display::date(date) {
		return label;
	}
	format!("{} {}", date.day(), short_month(date))
}

/// Short date (`%-d %b %Y`), e.g. `"14 Mar 2026"`.
pub(crate) fn date_label(date: NaiveDate) -> String {
	if let Some(label) = crate::services::display::date(date) {
		return label;
	}
	format!("{} {} {:04}", date.day(), short_month(date), date.year())
}

/// Full month and year (`%B %Y`), e.g. `"March 2026"`.
pub(crate) fn month_year(date: NaiveDate) -> String {
	format!("{} {:04}", full_month(date), date.year())
}

/// Abbreviated month and year (`%b %Y`), e.g. `"Mar 2026"`.
pub(crate) fn short_month_year(date: NaiveDate) -> String {
	format!("{} {:04}", short_month(date), date.year())
}

/// Abbreviated month and two-digit year (`%b %y`), e.g. `"Mar 26"`.
pub(crate) fn short_month_short_year(date: NaiveDate) -> String {
	format!("{} {:02}", short_month(date), date.year().rem_euclid(100))
}

/// Query-parameter month key (`%Y-%m`), e.g. `"2026-03"`.
pub(crate) fn year_month(date: NaiveDate) -> String {
	format!("{:04}-{:02}", date.year(), date.month())
}

/// Full weekday, day, and month (`%A %-d %B`), e.g. `"Saturday 14 March"`.
pub(crate) fn weekday_day_month(date: NaiveDate) -> String {
	if let Some(label) = crate::services::display::date(date) {
		return label;
	}
	format!("{} {} {}", full_weekday(date), date.day(), full_month(date))
}

/// Full accessible date (`%A, %-d %B %Y`), e.g. `"Saturday, 14 March 2026"`.
pub(crate) fn full_date_label(date: NaiveDate) -> String {
	if let Some(label) = crate::services::display::date(date) {
		return label;
	}
	format!(
		"{}, {} {} {:04}",
		full_weekday(date),
		date.day(),
		full_month(date),
		date.year()
	)
}

/// UTC midnight wire timestamp (`YYYY-MM-DDT00:00:00.000Z`).
pub(crate) fn wire_day(date: NaiveDate) -> String {
	format!(
		"{:04}-{:02}-{:02}T00:00:00.000Z",
		date.year(),
		date.month(),
		date.day()
	)
}

fn parse_ascii_digits(bytes: &[u8]) -> Option<u32> {
	let mut value = 0_u32;
	for &byte in bytes {
		if !byte.is_ascii_digit() {
			return None;
		}
		value = value * 10 + u32::from(byte - b'0');
	}
	Some(value)
}

/// Parses a `YYYY-MM-DD` date prefix without `chrono` strftime parsing.
pub(crate) fn parse_iso_date(text: &str) -> Option<NaiveDate> {
	let bytes = text.as_bytes();
	if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
		return None;
	}
	let year = parse_ascii_digits(&bytes[0..4])? as i32;
	let month = parse_ascii_digits(&bytes[5..7])?;
	let day = parse_ascii_digits(&bytes[8..10])?;
	NaiveDate::from_ymd_opt(year, month, day)
}

/// Parses a `YYYY-MM` month string as the first day of that month.
pub(crate) fn parse_year_month(text: &str) -> Option<NaiveDate> {
	let bytes = text.trim().as_bytes();
	if bytes.len() != 7 || bytes[4] != b'-' {
		return None;
	}
	let year = parse_ascii_digits(&bytes[0..4])? as i32;
	let month = parse_ascii_digits(&bytes[5..7])?;
	NaiveDate::from_ymd_opt(year, month, 1)
}

/// Monday-first month layout math shared by the date picker and the recurring calendar.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MonthGrid {
	pub(crate) first: NaiveDate,
	pub(crate) last: NaiveDate,
	pub(crate) offset: u32,
	pub(crate) days: u32,
	pub(crate) weeks: u32,
}

impl MonthGrid {
	pub(crate) fn for_month(month: NaiveDate) -> Self {
		let first = month.with_day(1).unwrap_or(month);
		let last = first
			.checked_add_months(Months::new(1))
			.and_then(|next| next.pred_opt())
			.unwrap_or_else(|| first.with_day(31).unwrap_or(first));
		let offset = first.weekday().num_days_from_monday();
		let days = last.day();
		let weeks = (offset + days).div_ceil(7);
		Self {
			first,
			last,
			offset,
			days,
			weeks,
		}
	}

	pub(crate) fn step(self, delta: i32) -> Option<NaiveDate> {
		if delta < 0 {
			self.first
				.checked_sub_months(Months::new(delta.unsigned_abs()))
		} else {
			self.first
				.checked_add_months(Months::new(delta.unsigned_abs()))
		}
	}

	pub(crate) fn date_at(self, slot: u32) -> Option<NaiveDate> {
		let day_index = slot.checked_sub(self.offset)?;
		(day_index < self.days)
			.then(|| self.first.with_day(day_index + 1))
			.flatten()
	}

	#[inline]
	pub(crate) fn rows(
		self,
		row_class: &str,
		empty_class: &str,
		mut render_cell: impl FnMut(NaiveDate) -> Element,
	) -> Vec<Element> {
		self.rows_dyn(row_class, empty_class, &mut render_cell)
	}

	#[inline(never)]
	fn rows_dyn(
		self,
		row_class: &str,
		empty_class: &str,
		render_cell: &mut dyn FnMut(NaiveDate) -> Element,
	) -> Vec<Element> {
		let mut rows = Vec::with_capacity(self.weeks as usize);
		for week in 0..self.weeks {
			let mut row = View().class(row_class);
			for weekday in 0..7 {
				let cell = match self.date_at(week * 7 + weekday) {
					Some(date) => render_cell(date),
					None => View().class(empty_class).aria_hidden(true),
				};
				row = row.child(cell);
			}
			rows.push(row);
		}
		rows
	}
}

/// Shared Monday-through-Sunday header row for calendar grids.
pub(crate) fn weekday_header(cell_class: &str, text_class: &str, tone: Option<Tone>) -> Element {
	let tone_cls = tone.map(|t| tone_class("text", t));
	View()
		.class("w-full flex-row")
		.aria_hidden(true)
		.children(SHORT_WEEKDAYS.map(|name| {
			let mut label = Text(name).class(text_class);
			if let Some(ref cls) = tone_cls {
				label = label.class(cls.clone());
			}
			View().class(cell_class).child(label)
		}))
}

#[derive(Clone, Copy)]
pub(crate) struct DatePicker {
	selection: RwSignal<Option<Selection>>,
	focus: FocusRequest,
}

impl DatePicker {
	pub(crate) fn new<K: Hash + ?Sized>(key: &K) -> Self {
		Self {
			selection: remember_keyed(key, || None),
			focus: FocusRequest::new(),
		}
	}

	pub(crate) fn open(self, date: NaiveDate) {
		if self
			.selection
			.try_update(|selection| *selection = Some(Selection::new(date)))
			.is_some()
		{
			self.focus.request();
		}
	}

	pub(crate) fn focus(self) -> FocusRequest {
		self.focus
	}

	pub(crate) fn dismiss(self) -> bool {
		if self.selection.try_get_untracked().flatten().is_none() {
			return false;
		}
		self.selection.set(None);
		self.focus.request();
		true
	}

	#[inline]
	pub(crate) fn render_calm(
		self,
		label: &str,
		current_date: NaiveDate,
		on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
	) -> Option<Element> {
		self.render_optional(label, Some(current_date), on_change)
	}

	#[inline]
	pub(crate) fn render_optional(
		self,
		label: &str,
		current_date: Option<NaiveDate>,
		on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
	) -> Option<Element> {
		let selection = self.selection.get()?;
		Some(picker(self, selection, label, current_date, on_change))
	}
}

#[derive(Clone, Copy)]
struct Selection {
	month: NaiveDate,
	selected: NaiveDate,
}

impl Selection {
	fn new(day: NaiveDate) -> Self {
		Self {
			month: day - Days::new(day.day0().into()),
			selected: day,
		}
	}

	fn chosen(self) -> Option<NaiveDate> {
		(self.selected.with_day(1) == Some(self.month)).then_some(self.selected)
	}
}

#[inline]
fn picker(
	picker: DatePicker,
	selection: Selection,
	label: &str,
	current_date: Option<NaiveDate>,
	on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
) -> Element {
	picker_inner(picker, selection, label, current_date, Arc::new(on_change))
}

#[inline(never)]
fn picker_inner(
	picker: DatePicker,
	selection: Selection,
	label: &str,
	current_date: Option<NaiveDate>,
	on_change: Arc<dyn Fn(NaiveDate) + Send + Sync>,
) -> Element {
	let grid = MonthGrid::for_month(selection.month);
	let previous = grid.step(-1);
	let next = grid.step(1);
	let chosen = selection.chosen();
	let weekdays = weekday_header("flex-1 min-w-11 items-center", "text-sm", None);
	let days = grid.rows("w-full flex-row", "flex-1 min-w-11", |date| {
		day_button(picker, date, selection.selected == date)
	});

	// A named region gives the browser a separate element when the
	// picker replaces the form. Its Escape listener mounts with it.
	let calendar = View()
		.class("gap-3")
		.role(Role::Region)
		.aria_label(label)
		.child(
			View()
				.class("flex-row items-center justify-between gap-2")
				.child(month_button(picker, previous, Icon::Left, "Previous month"))
				.child(
					Heading(2, month_year(grid.first))
						.class("text-xl text-center")
						.aria_live(Live::Polite)
						.class(theme::DISPLAY),
				)
				.child(month_button(picker, next, Icon::Right, "Next month")),
		)
		.child(
			View()
				.class("-mx-5 max-[360px]:-mx-3")
				.child(weekdays)
				.children(days),
		)
		.child(crate::components::calm::primary_with_reason(
			SketchPrimary(chosen.map_or_else(
				|| "Choose a day".into(),
				|day| format!("Use {}", date_label(day)),
			))
			.on_press(move || {
				if let Some(chosen) = picker
					.selection
					.try_get_untracked()
					.flatten()
					.and_then(Selection::chosen)
				{
					picker.dismiss();
					if Some(chosen) != current_date {
						on_change(chosen);
					}
				}
			}),
			chosen
				.is_none()
				.then(|| "Pick a day in this month first.".to_owned()),
		))
		.child(SketchButton("Cancel").on_press(move || {
			picker.dismiss();
		}));
	// Escape cancels like Cancel; dismiss hands focus back to the row that
	// opened the calendar.
	crate::components::calm::closes_on_escape(calendar, None, move || picker.dismiss())
}

fn month_button(picker: DatePicker, target: Option<NaiveDate>, icon: Icon, name: &str) -> Element {
	let target = target.filter(|date| (0..=9999).contains(&date.year()));
	crate::components::ledger_layout::icon_button(name, icon)
		.enabled(target.is_some())
		.on_press(move || {
			if let Some(target) = target {
				picker.selection.try_update(|selection| {
					if let Some(selection) = selection {
						selection.month = target;
					}
				});
			}
		})
}

fn day_button(picker: DatePicker, date: NaiveDate, selected: bool) -> Element {
	let ink = components::button(
		ButtonVariant::Secondary,
		i64::from(date.day()),
		theme::OPENBUDGET,
	);
	let mut button = Pressable(full_date_label(date))
		.class("flex-1 min-w-11 h-12 items-center justify-center")
		.class(tone_class("text", ink.content_tone()))
		.aria_pressed(selected)
		.class(crate::theme::HOVER_BG_MIST_2)
		.class(if selected {
			crate::theme::BG_SELECT
		} else {
			""
		})
		.child(Text(date.day().to_string()).class(theme::FIGURES));
	if selected {
		// The chosen day is framed by hand, so its focus is too; the other
		// days keep the app's ring.
		button = crate::components::sketch::drawn_control(
			button,
			&ink,
			FocusIndicator::WhileFocusVisible,
			("day", date),
		)
		.focus_on(picker.focus);
	}
	button.on_press(move || {
		picker.selection.try_update(|selection| {
			if let Some(selection) = selection
				&& date.with_day(1) == Some(selection.month)
			{
				selection.selected = date;
			}
		});
	})
}

#[cfg(test)]
pub(crate) fn select_date_for_test(
	tester: &mut leptoskit_testing::WidgetTester,
	label: &str,
	previous: Option<NaiveDate>,
	target: NaiveDate,
) {
	use leptoskit_testing::Finder;
	let today = crate::services::entity_today("UTC").unwrap();
	let current = previous.unwrap_or(today);
	let value = previous.map_or_else(
		|| "Choose date".to_owned(),
		|day| super::calm_forms::display_date(&day.to_string()),
	);
	tester
		.tap(&Finder::label(format!("{label}: {value}")))
		.unwrap();
	let difference =
		(target.year() - current.year()) * 12 + target.month() as i32 - current.month() as i32;
	for _ in 0..difference.unsigned_abs() {
		tester
			.tap(&Finder::label(if difference < 0 {
				"Previous month"
			} else {
				"Next month"
			}))
			.unwrap();
	}
	tester
		.tap(&Finder::label(full_date_label(target)))
		.unwrap();
	tester
		.tap(&Finder::label(format!("Use {}", date_label(target))))
		.unwrap();
}

#[cfg(test)]
mod tests {
	use leptoskit::native::KeyPress;
	use leptoskit::prelude::*;
	use leptoskit::remember::ScreenState;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;
	use leptoskit::reactive::Owner;

	use super::DatePicker;

	#[test]
	fn escape_closes_the_calendar_and_returns_focus_to_its_row() {
		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
		let mut tester = WidgetTester::new(
			move || {
				owner.with(|| {
					screen.provide();
					screen.build(|| {
						let picker = DatePicker::new("date");
						let row = crate::components::calm_forms::date_picker(picker, "Date", day);
						let view = View().child(row);
						match picker.render_calm("Date", day, |_| {}) {
							Some(calendar) => view.child(calendar),
							None => view,
						}
					})
				})
			},
			390.0,
			844.0,
		)
		.unwrap();
		let row = Finder::label("Date 14 Mar 2026");
		let serial = |tester: &WidgetTester| tester.find(&row).unwrap().props.focus_request;
		let before = serial(&tester);
		tester.tap(&row).unwrap();
		let selected = Finder::label("Saturday, 14 March 2026");
		assert!(tester.find(&selected).is_ok());

		tester
			.press_key(&selected, KeyPress::new("Escape"))
			.unwrap();
		assert!(tester.find(&selected).is_err(), "the calendar closes");
		assert!(
			serial(&tester) > before,
			"focus returns to the row that opened it"
		);
		// With the calendar closed, Escape is left for the page.
		assert!(tester.press_key(&row, KeyPress::new("Escape")).is_err());
	}

	#[test]
	fn table_formatters_and_parsers_match_chrono() {
		let dates = [
			chrono::NaiveDate::from_ymd_opt(2024, 2, 29).unwrap(),
			chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
			chrono::NaiveDate::from_ymd_opt(2026, 3, 14).unwrap(),
			chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
		];
		for date in dates {
			assert_eq!(super::short_month(date), date.format("%b").to_string());
			assert_eq!(super::full_month(date), date.format("%B").to_string());
			assert_eq!(super::full_weekday(date), date.format("%A").to_string());
			assert_eq!(super::day_month(date), date.format("%-d %b").to_string());
			assert_eq!(super::date_label(date), date.format("%-d %b %Y").to_string());
			assert_eq!(super::month_year(date), date.format("%B %Y").to_string());
			assert_eq!(super::short_month_year(date), date.format("%b %Y").to_string());
			assert_eq!(
				super::short_month_short_year(date),
				date.format("%b %y").to_string()
			);
			assert_eq!(super::year_month(date), date.format("%Y-%m").to_string());
			assert_eq!(
				super::weekday_day_month(date),
				date.format("%A %-d %B").to_string()
			);
			assert_eq!(
				super::full_date_label(date),
				date.format("%A, %-d %B %Y").to_string()
			);
			assert_eq!(super::parse_iso_date(&super::wire_day(date)), Some(date));
			assert_eq!(
				super::parse_year_month(&super::year_month(date)),
				chrono::NaiveDate::from_ymd_opt(
					chrono::Datelike::year(&date),
					chrono::Datelike::month(&date),
					1
				)
			);
		}
		assert_eq!(super::parse_iso_date("not-a-date"), None);
		assert_eq!(super::parse_year_month("2026-13"), None);
	}
}
