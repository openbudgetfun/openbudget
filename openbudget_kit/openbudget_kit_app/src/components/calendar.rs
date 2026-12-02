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
use leptoskit_skribble::WiredButton;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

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

	pub(crate) fn button(self, label: String, date: NaiveDate) -> Element {
		SketchButton(label).focus_on(self.focus).on_press(move || {
			self.open(date);
		})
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

	pub(crate) fn is_open(self) -> bool {
		self.selection.get().is_some()
	}

	pub(crate) fn render(
		self,
		label: &str,
		current_date: NaiveDate,
		on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
	) -> Option<Element> {
		let selection = self.selection.get()?;
		Some(picker(
			self,
			selection,
			label,
			current_date,
			on_change,
			false,
		))
	}

	pub(crate) fn render_calm(
		self,
		label: &str,
		current_date: NaiveDate,
		on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
	) -> Option<Element> {
		let selection = self.selection.get()?;
		Some(picker(
			self,
			selection,
			label,
			current_date,
			on_change,
			true,
		))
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
	date.format("%-d %B %Y").to_string()
}

fn picker(
	picker: DatePicker,
	selection: Selection,
	label: &str,
	current_date: NaiveDate,
	on_change: impl Fn(NaiveDate) + Send + Sync + 'static,
	quiet: bool,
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
					Some(date) => day_button(picker, date, selection.selected == date, quiet),
					None => View().class("flex-1 min-w-11").aria_hidden(true),
				}
			}))
	});

	View()
		.class("gap-3")
		.role(Role::Group)
		.aria_label(label)
		.child(
			View()
				.class("flex-row items-center justify-between gap-2")
				.child(month_button(picker, previous, "‹", "Previous month", quiet))
				.child(
					Heading(2, month.format("%B %Y").to_string())
						.class("text-xl text-center")
						.aria_live(Live::Polite)
						.class(theme::DISPLAY),
				)
				.child(month_button(picker, next, "›", "Next month", quiet)),
		)
		.child(View().class("-mx-5").child(weekdays).children(days))
		.child(
			SketchPrimary(chosen.map_or_else(
				|| "Choose a day".into(),
				|day| format!("Use {}", date_label(day)),
			))
			.enabled(chosen.is_some())
			.on_press(move || {
				if let Some(chosen) = picker
					.selection
					.try_get_untracked()
					.flatten()
					.and_then(Selection::chosen)
				{
					picker.dismiss();
					if chosen != current_date {
						on_change(chosen);
					}
				}
			}),
		)
		.child(SketchButton("Cancel").on_press(move || {
			picker.dismiss();
		}))
}

fn month_button(
	picker: DatePicker,
	target: Option<NaiveDate>,
	icon: &str,
	name: &str,
	quiet: bool,
) -> Element {
	let target = target.filter(|date| (0..=9999).contains(&date.year()));
	if quiet {
		return crate::components::calm::action(icon)
			.aria_label(name)
			.enabled(target.is_some())
			.on_press(move || {
				if let Some(target) = target {
					picker.selection.try_update(|selection| {
						if let Some(selection) = selection {
							selection.month = target;
						}
					});
				}
			});
	}
	WiredButton::builder()
		.theme(theme::OPENBUDGET)
		.variant(ButtonVariant::Secondary)
		.label(icon)
		.class("shrink-0 min-w-11 px-3 py-2")
		.disabled(target.is_none())
		.on_press(move || {
			if let Some(target) = target {
				picker.selection.try_update(|selection| {
					if let Some(selection) = selection {
						selection.month = target;
					}
				});
			}
		})
		.build()
		.aria_label(name)
}

fn day_button(picker: DatePicker, date: NaiveDate, selected: bool, quiet: bool) -> Element {
	let variant = if selected && !quiet {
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
		button = button.focus_on(picker.focus);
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
