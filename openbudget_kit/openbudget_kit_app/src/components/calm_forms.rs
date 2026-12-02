//! Quiet controls and display formatting for forms.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::skribble_core::components;

use crate::theme::FIGURES;
use crate::theme::HAND;
use crate::theme::OPENBUDGET;

/// A ruled row whose value wraps under its label instead of colliding with it.
const WRAPPING_ROW: &str = "min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2";

/// A ruled picker row showing its current value.
pub(crate) fn picker_row(label: &str, value: &str) -> Element {
	Pressable(format!("{label}: {value}"))
		.class(HAND)
		.class(WRAPPING_ROW)
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(Text(label.to_owned()).class("min-w-0 text-base"))
		// The value drops under its label rather than clipping when the text is
		// large or the screen is narrow.
		.child(Text(format!("{value} ›")).class("min-w-0 grow text-end text-base"))
}

/// A date picker using the same ruled row as other pickers.
pub(crate) fn date_picker(
	picker: super::calendar::DatePicker,
	label: &str,
	value: chrono::NaiveDate,
) -> Element {
	picker_row(label, &display_date(&value.to_string()))
		.aria_label(format!("{label} {}", display_date(&value.to_string())))
		.focus_on(picker.focus())
		.on_press(move || picker.open(value))
}

pub(crate) fn required_date_picker(
	picker: super::calendar::DatePicker,
	label: &str,
	value: Option<chrono::NaiveDate>,
) -> Element {
	let initial = value.or_else(|| crate::services::entity_today("UTC"));
	let text = value.map_or_else(
		|| "Choose date".to_owned(),
		|day| display_date(&day.to_string()),
	);
	picker_row(label, &text)
		.enabled(initial.is_some())
		.focus_on(picker.focus())
		.on_press(move || {
			if let Some(day) = initial {
				picker.open(day);
			}
		})
}

/// An unboxed option which announces its selection.
pub(crate) fn choice(label: &str, selected: bool) -> Element {
	choice_disabled(label, selected, false)
}

pub(crate) fn choice_disabled(label: &str, selected: bool, disabled: bool) -> Element {
	choice_control(label, None, selected, disabled)
}

/// An option with separate context beneath its name.
pub(crate) fn choice_detail(label: &str, detail: &str, selected: bool) -> Element {
	choice_control(label, Some(detail), selected, false)
}

/// Lay out short choices together when they fit comfortably on a phone.
pub(crate) fn choice_group(label: &str, options: impl IntoIterator<Item = Element>) -> Element {
	let options: Vec<_> = options.into_iter().collect();
	let lengths: Option<Vec<_>> = options
		.iter()
		.map(|option| {
			option
				.children
				.last()?
				.props
				.text
				.as_ref()
				.map(|text| text.chars().count())
		})
		.collect();
	let inline = lengths.is_some_and(|lengths| {
		!lengths.is_empty()
			&& lengths.len() <= 3
			&& lengths.iter().all(|length| *length <= 12)
			&& lengths.iter().sum::<usize>() <= 16
	});
	View()
		.role(Role::RadioGroup)
		.aria_label(label.to_owned())
		.class(if inline { "flex-row gap-4" } else { "gap-0" })
		.children(options)
}

/// The choice mark: a hand-drawn ring, with a dot when chosen, at a fixed
/// size in `rem`. A text glyph would take its size from whichever font the
/// host falls back to for "●", which is far smaller on Android than on the web.
fn choice_mark(selected: bool) -> Element {
	let ink = components::radio(selected, 3, OPENBUDGET);
	View()
		.aria_hidden(true)
		.class("h-5 w-5 shrink-0")
		.child(layer(&ink.ring.drawing()))
		.children(ink.dot.map(|dot| layer(&dot.drawing())))
}

fn choice_control(label: &str, detail: Option<&str>, selected: bool, disabled: bool) -> Element {
	let control = Pressable(label.to_owned())
		.enabled(!disabled)
		.role(Role::Radio)
		.aria_checked(selected)
		.class(HAND)
		.child(choice_mark(selected));
	if let Some(detail) = detail {
		control
			.aria_description(detail.to_owned())
			.class("min-h-11 flex-row items-start gap-2 py-2")
			.child(
				View()
					.class("min-w-0 grow gap-1")
					.child(Text(label.to_owned()).class("text-base"))
					.child(Text(detail.to_owned()).class("text-sm")),
			)
	} else {
		control
			.class("min-h-11 flex-row items-center gap-2")
			.child(Text(label.to_owned()))
	}
}

/// A quiet disclosure control.
pub(crate) fn disclosure(label: &str, expanded: bool) -> Element {
	super::calm::action(label).aria_expanded(expanded)
}

/// Format a wire date for display, preserving unrecognised values.
pub(crate) fn display_date(value: &str) -> String {
	let date = value.get(..10).unwrap_or(value);
	chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
		.map(|date| date.format("%-d %b %Y").to_string())
		.unwrap_or_else(|_| value.to_owned())
}

/// A selectable account row with a right-aligned balance.
pub(crate) fn account_row(label: &str, value: &str, selected: bool) -> Element {
	Pressable(label.to_owned())
		.aria_pressed(selected)
		.class(HAND)
		.class(WRAPPING_ROW)
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(
			Text(if selected {
				format!("{label} ✓")
			} else {
				label.to_owned()
			})
			.class("min-w-0 text-base"),
		)
		.child(
			Text(value.to_owned())
				.class(FIGURES)
				.class("min-w-0 grow text-end text-lg"),
		)
}

#[cfg(test)]
mod tests {
	use leptoskit::native::Role;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;

	use super::display_date;
	use super::picker_row;

	#[test]
	fn picker_values_wrap_under_their_labels_instead_of_clipping() {
		// 160 points at 100% text is the room a 320-point phone gives at 200%.
		let tester = WidgetTester::new(
			|| picker_row("Account", "Everyday spending (GBP)"),
			160.0,
			400.0,
		)
		.unwrap();
		let label = tester.find(&Finder::text("Account")).unwrap().frame;
		let value = tester
			.find(&Finder::text("Everyday spending (GBP) ›"))
			.unwrap()
			.frame;
		assert!(value.x + value.width <= 160.5, "{value:?}");
		assert!(value.y >= label.y + label.height, "{label:?} {value:?}");
	}

	/// The mark is a fixed-size drawing, not a glyph whose size depends on
	/// the host's fallback font, and the whole row stays a 44-point target.
	#[test]
	fn choice_marks_are_fixed_size_drawings_in_44_point_rows() {
		let tester = WidgetTester::new(
			|| {
				super::choice_group(
					"Type",
					[
						super::choice("Expense", true),
						super::choice("Income", false),
					],
				)
			},
			390.0,
			844.0,
		)
		.unwrap();
		let surface = tester.surface();
		for name in ["Expense", "Income"] {
			let row = tester.find(&Finder::aria_role(Role::Radio, name)).unwrap();
			assert!(row.frame.height >= 44.0, "{row:?}");
			let id = surface
				.children(surface.root().unwrap())
				.iter()
				.copied()
				.find(|&id| surface.props(id).accessible_name() == Some(name))
				.unwrap();
			let mark = surface.children(id)[0];
			let props = surface.props(mark);
			assert_eq!(props.text, None, "the mark is drawn, not typed");
			assert_eq!(props.aria().hidden, Some(true));
			let frame = surface.frame(mark).unwrap();
			assert_eq!((frame.width, frame.height), (20.0, 20.0), "{frame:?}");
			assert!(
				!surface.children(mark).is_empty(),
				"the ring is drawn inside the mark"
			);
		}
	}

	#[test]
	fn formats_wire_dates_for_display() {
		assert_eq!(display_date("2026-11-30T00:00:00.000Z"), "30 Nov 2026");
		assert_eq!(display_date("2026-12-02"), "2 Dec 2026");
		assert_eq!(display_date("unknown"), "unknown");
	}
}
