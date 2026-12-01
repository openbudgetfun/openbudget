//! Calendar-day selection shared by the browser and native guest.

use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::native::Live;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredButton;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

use super::Screen;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::theme;

#[derive(Clone, Copy)]
pub(super) struct DatePicker {
	month: NaiveDate,
	selected: NaiveDate,
}

impl DatePicker {
	pub(super) fn new(day: NaiveDate) -> Self {
		Self {
			month: day - Days::new(day.day0().into()),
			selected: day,
		}
	}

	fn chosen(self) -> Option<NaiveDate> {
		(self.selected.with_day(1) == Some(self.month)).then_some(self.selected)
	}
}

pub(super) fn date_label(date: NaiveDate) -> String {
	date.format("%-d %B %Y").to_string()
}

pub(super) fn picker(screen: &Screen, picker: DatePicker, current_date: NaiveDate) -> Element {
	let month = picker.month;
	let previous = month.checked_sub_months(Months::new(1));
	let next = month.checked_add_months(Months::new(1));
	let offset = month.weekday().num_days_from_monday();
	let last = next
		.and_then(|first| first.pred_opt())
		.map_or(31, |day| day.day());
	let weeks = (offset + last).div_ceil(7);
	let chosen = picker.chosen();
	let confirm = screen.clone();
	let cancel = screen.clone();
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
					Some(date) => day_button(screen, date, picker.selected == date),
					None => View().class("flex-1 min-w-11").aria_hidden(true),
				}
			}))
	});

	View()
		.class("gap-3")
		.role(Role::Group)
		.aria_label("Choose entry date")
		.child(
			View()
				.class("flex-row items-center justify-between gap-2")
				.child(month_button(screen, previous, "‹", "Previous month"))
				.child(
					Heading(2, month.format("%B %Y").to_string())
						.class("text-xl text-center")
						.aria_live(Live::Polite)
						.class(theme::DISPLAY),
				)
				.child(month_button(screen, next, "›", "Next month")),
		)
		.child(View().class("-mx-5").child(weekdays).children(days))
		.child(
			SketchPrimary(chosen.map_or_else(
				|| "Choose a day".into(),
				|day| format!("Use {}", date_label(day)),
			))
			.enabled(chosen.is_some())
			.on_press(move || {
				if confirm.editing()
					&& let Some(chosen) = confirm
						.date_picker
						.get_untracked()
						.and_then(DatePicker::chosen)
				{
					if chosen != current_date {
						confirm.change(|draft| {
							draft.date = chosen;
							draft.saved = false;
						});
					}
					confirm.dismiss_date_picker();
				}
			}),
		)
		.child(SketchButton("Cancel").on_press(move || {
			cancel.dismiss_date_picker();
		}))
}

fn month_button(screen: &Screen, target: Option<NaiveDate>, icon: &str, name: &str) -> Element {
	let target = target.filter(|date| (0..=9999).contains(&date.year()));
	let screen = screen.clone();
	WiredButton::builder()
		.theme(theme::OPENBUDGET)
		.variant(ButtonVariant::Secondary)
		.label(icon)
		.class("shrink-0 min-w-11 px-3 py-2")
		.disabled(target.is_none())
		.on_press(move || {
			if screen.editing()
				&& let Some(target) = target
			{
				screen.date_picker.update(|picker| {
					if let Some(picker) = picker {
						picker.month = target;
					}
				});
			}
		})
		.build()
		.aria_label(name)
}

fn day_button(screen: &Screen, date: NaiveDate, selected: bool) -> Element {
	let screen = screen.clone();
	let variant = if selected {
		ButtonVariant::Primary
	} else {
		ButtonVariant::Secondary
	};
	let ink = components::button(variant, i64::from(date.day()), theme::OPENBUDGET);
	let mut button = Pressable(date.format("%A, %-d %B %Y").to_string())
		.class("flex-1 min-w-11 h-12 items-center justify-center")
		.class(tone_class("text", ink.content_tone()))
		.aria_pressed(selected)
		.children(selected.then(|| layer(&ink.drawing())))
		.child(Text(date.day().to_string()).class(theme::FIGURES));
	if selected {
		button = button.focus_on(screen.date_focus);
	}
	button.on_press(move || {
		if screen.editing() {
			screen.date_picker.update(|picker| {
				if let Some(picker) = picker
					&& date.with_day(1) == Some(picker.month)
				{
					picker.selected = date;
				}
			});
		}
	})
}
