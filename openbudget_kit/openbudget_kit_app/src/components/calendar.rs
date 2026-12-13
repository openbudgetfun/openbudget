//! Calendar-day selection shared by the browser and native guest.

use std::hash::Hash;

use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::native::FocusRequest;
use leptoskit::native::Live;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

use crate::components::ledger_icons::Icon;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::theme;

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

	pub(crate) fn render_calm(
		self,
		label: &str,
		current_date: NaiveDate,
		on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
	) -> Option<Element> {
		self.render_optional(label, Some(current_date), on_change)
	}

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

pub(crate) fn date_label(date: NaiveDate) -> String {
	date.format("%-d %b %Y").to_string()
}

fn picker(
	picker: DatePicker,
	selection: Selection,
	label: &str,
	current_date: Option<NaiveDate>,
	on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
) -> Element {
	let month = selection.month;
	let previous = month.checked_sub_months(Months::new(1));
	let next = month.checked_add_months(Months::new(1));
	let offset = month.weekday().num_days_from_monday();
	let last = next
		.and_then(|first| first.pred_opt())
		.map_or(31, |day| day.day());
	let weeks = (offset + last).div_ceil(7);
	let chosen = selection.chosen();
	let weekdays = View().class("w-full flex-row").aria_hidden(true).children(
		["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
			.into_iter()
			.map(|name| {
				View()
					.class("flex-1 min-w-11 items-center")
					.child(Text(name).class("text-sm"))
			}),
	);
	let days = (0..weeks).map(|week| {
		View()
			.class("w-full flex-row")
			.children((0..7).map(|weekday| {
				let slot = week * 7 + weekday;
				match slot
					.checked_sub(offset)
					.and_then(|slot| month.with_day(slot + 1))
				{
					Some(date) => day_button(picker, date, selection.selected == date),
					None => View().class("flex-1 min-w-11").aria_hidden(true),
				}
			}))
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
					Heading(2, month.format("%B %Y").to_string())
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
	let mut button = Pressable(date.format("%A, %-d %B %Y").to_string())
		.class("flex-1 min-w-11 h-12 items-center justify-center")
		.class(tone_class("text", ink.content_tone()))
		.aria_pressed(selected)
		.class(tone_class("hover:bg", theme::MIST_2))
		.class(if selected {
			tone_class("bg", theme::SELECT)
		} else {
			String::new()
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
		.tap(&Finder::label(target.format("%A, %-d %B %Y").to_string()))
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
	use leptoskit::reactive::owner::Owner;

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
}
