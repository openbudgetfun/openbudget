//! Quiet controls and display formatting for forms.
use std::sync::Arc;

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::KeyPress;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::FocusOutline;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkScaling;
use leptoskit_skribble::skribble_core::components;

use crate::theme::BALLPOINT;
use crate::theme::BODY;
use crate::theme::FIGURES;
use crate::theme::OPENBUDGET;
use crate::theme::TRANSPARENT;

/// A ruled row whose value wraps under its label instead of colliding with it.
const WRAPPING_ROW: &str = "min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2";

/// A ruled picker row showing its current value.
pub(crate) fn picker_row(label: &str, value: &str) -> Element {
	Pressable(format!("{label}: {value}"))
		.class(BODY)
		.class(WRAPPING_ROW)
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(Text(label.to_owned()).class("min-w-0 text-base"))
		// The value drops under its label rather than clipping when the text is
		// large or the screen is narrow.
		.child(
			View()
				.class("min-w-0 grow flex-row items-center justify-end gap-0.5")
				.child(Text(value.to_owned()).class("min-w-0 shrink text-end text-base"))
				.child(crate::components::calm::chevron()),
		)
}

/// A date in a form of labelled fields: its label above and the date in
/// the same drawn box as the fields beside it, so the row lines up. Its
/// accessible name is the label and the date, as [`date_picker`]'s is.
pub(crate) fn date_field(
	picker: super::calendar::DatePicker,
	label: &str,
	value: chrono::NaiveDate,
) -> Element {
	let shown = display_date(&value.to_string());
	View()
		.class("gap-1")
		.child(Text(label.to_owned()).class("text-base font-semibold"))
		.child(crate::components::sketch::sketch_editor(
			Pressable(format!("{label} {shown}"))
				.focus_on(picker.focus())
				.on_press(move || picker.open(value))
				.class("flex-row items-center justify-between gap-2")
				.child(Text(shown).class("min-w-0 shrink text-base"))
				.child(crate::components::calm::chevron()),
			9,
		))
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

/// The last field of a form: Enter in it does what the form's primary
/// button does, so a keyboard user need not leave the field to save.
#[inline]
pub(crate) fn submits(field: Element, submit: impl Fn() + Send + Sync + 'static) -> Element {
	submits_inner(field, Box::new(submit))
}

#[inline(never)]
fn submits_inner(field: Element, submit: Box<dyn Fn() + Send + Sync>) -> Element {
	field.on(NativeEventSlot::Submit, move |_| {
		submit();
		EventOutcome::Handled
	})
}

/// Presses Enter in the text field labelled `label`, as a keyboard does.
/// `WidgetTester` has no Enter helper, so this sends the field's `Submit`
/// event the way the web and native hosts do.
#[cfg(test)]
pub(crate) fn press_enter_in(
	tester: &mut leptoskit_testing::WidgetTester,
	label: &str,
) -> EventOutcome {
	use leptoskit::native::NativeEvent;
	use leptoskit::native::NativeKind;

	let surface = tester.surface();
	let mut pending: Vec<_> = surface.root().into_iter().collect();
	let mut field = None;
	while let Some(id) = pending.pop() {
		let typed = matches!(
			surface.kind(id),
			NativeKind::TextInput | NativeKind::PasswordInput
		);
		if typed && surface.props(id).accessibility_label.as_deref() == Some(label) {
			field = Some(id);
			break;
		}
		pending.extend(surface.children(id).iter().copied());
	}
	let field = field.unwrap_or_else(|| panic!("no text field labelled {label}"));
	let outcome = surface.dispatch_event(
		field,
		&NativeEvent::Submit {
			value: surface.props(field).value.clone().unwrap_or_default(),
		},
	);
	tester.pump();
	outcome
}

/// One option in a radio group: its row, and what choosing it does.
///
/// The group, not the row, owns the callback, so the arrow keys can choose
/// a neighbour the same way a press does.
pub(crate) struct Choice {
	row: Element,
	selected: bool,
	enabled: bool,
	on_select: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Choice {
	/// Runs when this option is chosen by a press or an arrow key.
	#[inline]
	pub(crate) fn on_press(mut self, on_select: impl Fn() + Send + Sync + 'static) -> Self {
		self.on_select = Some(Arc::new(on_select));
		self
	}

	/// Names the option for assistive technology when its visible label needs
	/// its question to make sense.
	#[inline]
	pub(crate) fn aria_label(mut self, label: impl Into<String>) -> Self {
		self.row = self.row.aria_label(label.into());
		self
	}

	/// A stable identifier for tests.
	#[inline]
	pub(crate) fn test_id(mut self, id: impl Into<String>) -> Self {
		self.row = self.row.test_id(id.into());
		self
	}

	/// Sizes the row within its group, such as a share of a wrapping row.
	pub(crate) fn class(mut self, class: &str) -> Self {
		self.row = self.row.class(class.to_owned());
		self
	}

	/// Adds something to look at after the option's words.
	pub(crate) fn child(mut self, child: Element) -> Self {
		self.row = self.row.child(child);
		self
	}
}

/// An unboxed option which announces its selection.
pub(crate) fn choice(label: &str, selected: bool) -> Choice {
	choice_disabled(label, selected, false)
}

pub(crate) fn choice_disabled(label: &str, selected: bool, disabled: bool) -> Choice {
	choice_control(label, None, selected, disabled)
}

/// An option with separate context beneath its name.
pub(crate) fn choice_detail(label: &str, detail: &str, selected: bool) -> Choice {
	choice_control(label, Some(detail), selected, false)
}

/// The icon and hue of an everyday kind of account, the same in setup as in
/// the account form.
pub(crate) fn account_kind_look(
	kind: openbudget_api::AccountKind,
) -> (crate::components::ledger_icons::Icon, crate::theme::Hue) {
	use openbudget_api::AccountKind;

	use crate::components::ledger_icons::Icon;
	match kind {
		AccountKind::Checking => (Icon::Accounts, crate::theme::LIME),
		AccountKind::Savings => (Icon::PiggyBank, crate::theme::MINT),
		AccountKind::Cash => (Icon::Banknote, crate::theme::SUN),
		AccountKind::Investment => (Icon::Reflect, crate::theme::GRAPE),
		_ => (Icon::Card, crate::theme::SKY),
	}
}

/// A big option drawn as a tile: its icon on a tile in its own hue above
/// the name, and its mark in the top right corner, at the same place in every
/// tile. Lay them out in [`TILES`].
pub(crate) fn choice_tile(
	label: &str,
	icon: crate::components::ledger_icons::Icon,
	hue: crate::theme::Hue,
	selected: bool,
) -> Choice {
	choice_tile_edged(label, icon, hue, crate::theme::RULE, selected)
}

/// As [`choice_tile`], outlined in `edge` until it is chosen: the hue's pen
/// where the tile sits on a coloured card, which a pale rule fades into.
pub(crate) fn choice_tile_edged(
	label: &str,
	icon: crate::components::ledger_icons::Icon,
	hue: crate::theme::Hue,
	edge: leptoskit_skribble::Tone,
	selected: bool,
) -> Choice {
	let ring = components::radio(selected, 3, OPENBUDGET).ring;
	let focus = FocusOutline::new(
		&ring,
		BALLPOINT,
		FocusIndicator::WhileFocusVisible,
		("tile", label),
	);
	let control = Pressable(label.to_owned())
		.role(Role::Radio)
		.aria_checked(selected)
		.class(BODY)
		// Two to a row, or one where large text leaves no room for two. The
		// narrowest phones keep room for a second line in every tile, so all
		// are one height when only one name needs it.
		.class("relative min-h-24 max-[379px]:min-h-[7.25rem] min-w-[5.5rem] grow basis-[40%]")
		.class("items-center gap-2 rounded-xl border-2 px-2 pt-3 pb-3")
		.class(tone_class("border", if selected { BALLPOINT } else { edge }))
		.class(tone_class("bg", hue.wash))
		.child(
			View()
				.aria_hidden(true)
				.class("size-10 shrink-0 items-center justify-center rounded-lg")
				.class(tone_class("bg", crate::theme::PAPER))
				.child(icon.draw("size-5", hue.pen)),
		)
		.child(
			// A long name takes a second line in a phone's narrow tile. The
			// icon stays where it is in the tile beside it.
			Text(label.to_owned())
				.class("max-w-full text-center text-base")
				.class(if selected { "font-bold" } else { "font-semibold" }),
		)
		// Last, so an icon grown by large text never hides it.
		.child(
			View()
				.aria_hidden(true)
				.class("absolute top-2.5 right-2.5")
				.child(choice_mark(selected, &focus)),
		);
	Choice {
		row: focus.control(control),
		selected,
		enabled: true,
		on_select: None,
	}
}

/// An option drawn as a card: its icon on a tile in its own hue beside the
/// name and a line under it, with an optional badge. One column on a phone,
/// two on a wide screen.
pub(crate) fn choice_card(
	label: &str,
	detail: &str,
	icon: crate::components::ledger_icons::Icon,
	hue: crate::theme::Hue,
	badge: Option<&str>,
	selected: bool,
) -> Choice {
	choice_card_sized(
		label,
		detail,
		(icon, hue, crate::theme::RULE),
		badge,
		selected,
		"w-full min-[900px]:w-[48%] min-[900px]:grow",
	)
}

/// As [`choice_card`], one card to a row at every width: for a list in a
/// narrow sheet.
pub(crate) fn choice_card_row(
	label: &str,
	detail: &str,
	icon: crate::components::ledger_icons::Icon,
	hue: crate::theme::Hue,
	badge: Option<&str>,
	selected: bool,
) -> Choice {
	choice_card_sized(label, detail, (icon, hue, crate::theme::RULE), badge, selected, "w-full")
}

/// As [`choice_card_row`], outlined in the hue's pen until it is chosen, for
/// a coloured card. Without a `detail` it is a name beside its icon.
pub(crate) fn choice_card_edged(
	label: &str,
	detail: &str,
	icon: crate::components::ledger_icons::Icon,
	hue: crate::theme::Hue,
	selected: bool,
) -> Choice {
	choice_card_sized(label, detail, (icon, hue, hue.pen), None, selected, "w-full")
}

fn choice_card_sized(
	label: &str,
	detail: &str,
	(icon, hue, edge): (
		crate::components::ledger_icons::Icon,
		crate::theme::Hue,
		leptoskit_skribble::Tone,
	),
	badge: Option<&str>,
	selected: bool,
	width: &str,
) -> Choice {
	let ring = components::radio(selected, 3, OPENBUDGET).ring;
	let focus = FocusOutline::new(
		&ring,
		BALLPOINT,
		FocusIndicator::WhileFocusVisible,
		("card", label),
	);
	let control = Pressable(label.to_owned())
		.role(Role::Radio)
		.aria_checked(selected)
		.class(BODY)
		// A name alone sits level with its icon.
		.class(if detail.is_empty() { "min-h-14 items-center py-2" } else { "min-h-20 items-start py-3" })
		.class("flex-row gap-3 rounded-xl border-2 px-3")
		.class(width)
		.class(tone_class("border", if selected { BALLPOINT } else { edge }))
		.class(tone_class("bg", hue.wash))
		.child(
			View()
				.aria_hidden(true)
				.class("size-10 shrink-0 items-center justify-center rounded-lg")
				.class(tone_class("bg", crate::theme::PAPER))
				.child(icon.draw("size-5", hue.pen)),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-1")
				.child(
					View()
						.class("w-full flex-row flex-wrap items-start gap-1.5")
						.child(Text(label.to_owned()).class("min-w-0 shrink text-base font-bold"))
						.children(badge.map(|badge| {
							Text(badge.to_owned())
								.class("shrink-0 rounded-md px-1.5 py-0.5 text-[0.8125rem] font-semibold")
								.class(tone_class("bg", crate::theme::PAPER))
								.class(tone_class("text", hue.pen))
						})),
				)
				.children((!detail.is_empty()).then(|| Text(detail.to_owned()).class("w-full text-sm"))),
		)
		// The mark sits at the card's far edge, so the title and the line
		// under it start at the same place.
		.child(choice_mark(selected, &focus));
	let control = if detail.is_empty() { control } else { control.aria_description(detail.to_owned()) };
	Choice {
		row: focus.control(control),
		selected,
		enabled: true,
		on_select: None,
	}
}

/// The layout of a group of [`choice_tile`]s.
pub(crate) const TILES: &str = "w-full flex-row flex-wrap items-stretch gap-3";

/// Short options in equal columns, as many as the longest leaves room for, so
/// the marks and the words line up down each column. Columns are sized in
/// `rem`: with large text there are fewer, and no word is cut.
#[track_caller]
pub(crate) fn radio_grid(
	label: impl Into<String>,
	options: impl IntoIterator<Item = Choice>,
) -> Element {
	let options: Vec<Choice> = options.into_iter().collect();
	let words = |option: &Choice| {
		let words = option.row.children.last().and_then(|child| child.props.text.as_ref());
		words.map_or(0, |words| words.chars().count())
	};
	let column = if options.iter().map(words).max() > Some(9) {
		"grow basis-[8.75rem] sm:basis-[9.5rem]"
	} else {
		"grow basis-[7.5rem] sm:basis-[8.25rem]"
	};
	// Blanks fill a short last row, or its options would grow wider than the
	// ones above. They have no height, nor any gap of their own.
	let blanks = (1..options.len()).map(|_| View().aria_hidden(true).class(column).class("h-0"));
	let options = options
		.into_iter()
		.map(|option| option.class(column).class("mb-2 gap-x-1.5 pl-2 pr-1 sm:gap-x-2 sm:pl-3 sm:pr-2"))
		.collect();
	radio_group_inner(label.into(), "-mb-2 flex-row flex-wrap gap-x-2 sm:gap-x-3", options).children(blanks)
}

/// Lay out short choices together when they fit comfortably on a phone.
#[inline]
#[track_caller]
pub(crate) fn choice_group(label: &str, options: impl IntoIterator<Item = Choice>) -> Element {
	choice_group_inner(label, options.into_iter().collect())
}

#[inline(never)]
#[track_caller]
fn choice_group_inner(label: &str, options: Vec<Choice>) -> Element {
	let mut sum = 0usize;
	let inline = !options.is_empty()
		&& options.len() <= 3
		&& options.iter().all(|option| {
			let Some(text) = option
				.row
				.children
				.last()
				.and_then(|child| child.props.text.as_ref())
			else {
				return false;
			};
			let len = text.chars().count();
			sum += len;
			len <= 12 && sum <= 16
		});
	radio_group_inner(
		label.to_owned(),
		if inline { "flex-row flex-wrap gap-x-4 gap-y-2" } else { "gap-2" },
		options,
	)
}

/// A radio group with one tab stop: Tab reaches the chosen option (or the
/// first one that can be chosen), and the arrow keys, Home and End choose
/// another and move focus to it, wrapping at the ends.
#[inline]
#[track_caller]
pub(crate) fn radio_group(
	label: impl Into<String>,
	class: &str,
	options: impl IntoIterator<Item = Choice>,
) -> Element {
	radio_group_inner(label.into(), class, options.into_iter().collect())
}

#[inline(never)]
#[track_caller]
fn radio_group_inner(label: String, class: &str, options: Vec<Choice>) -> Element {
	let focus = FocusRequest::new();
	let selected = options.iter().position(|option| option.selected);
	let stop = selected
		.or_else(|| options.iter().position(|option| option.enabled))
		.unwrap_or(0);
	let choose: Vec<_> = options
		.iter()
		.map(|option| option.enabled.then(|| option.on_select.clone()).flatten())
		.collect();
	let rows = options.into_iter().enumerate().map(|(index, option)| {
		let row = option.row.tab_index(if index == stop { 0 } else { -1 });
		let row = match option.on_select {
			Some(on_select) => row.on_press(move || on_select()),
			None => row,
		};
		if option.selected {
			// Apple hosts do not pass the checked state to VoiceOver, so the
			// name says it.
			let name = row.props.accessibility_label.clone().unwrap_or_default();
			row.aria_label(format!("{name}, selected")).focus_on(focus)
		} else {
			row
		}
	});
	View()
		.role(Role::RadioGroup)
		.aria_label(label)
		.class(class)
		.children(rows)
		.on_key(move |key| {
			let Some(next) = roving_target(key, stop, &choose) else {
				return EventOutcome::Unhandled;
			};
			if selected != Some(next)
				&& let Some(on_select) = &choose[next]
			{
				// Focus follows the choice, unless choosing moves it
				// somewhere else, as a chooser that closes does: the newest
				// request wins.
				focus.request();
				on_select();
			}
			EventOutcome::Handled
		})
}

/// The option an arrow, Home or End key moves to from `current`, skipping
/// options that cannot be chosen.
fn roving_target(
	key: &KeyPress,
	current: usize,
	choose: &[Option<Arc<dyn Fn() + Send + Sync>>],
) -> Option<usize> {
	let count = choose.len();
	if count == 0 || key.ctrl || key.alt || key.meta || key.shift {
		return None;
	}
	let open = |index: &usize| choose[*index].is_some();
	match key.key.as_str() {
		"ArrowDown" | "ArrowRight" => (1..=count).map(|step| (current + step) % count).find(open),
		"ArrowUp" | "ArrowLeft" => {
			(1..=count)
				.map(|step| (current + count - step) % count)
				.find(open)
		}
		"Home" => (0..count).find(open),
		"End" => (0..count).rev().find(open),
		_ => None,
	}
}

/// The choice mark: a hand-drawn ring, with a dot when chosen, at a fixed
/// size in `rem`. A text glyph would take its size from whichever font the
/// host falls back to for "●", which is far smaller on Android than on the web.
/// The ring is redrawn heavier in the ballpoint while its row has keyboard
/// focus.
fn choice_mark(selected: bool, focus: &FocusOutline) -> Element {
	let mark = components::radio(selected, 3, OPENBUDGET);
	// Coloured as a checkbox is, so the two read as a pair.
	let ring = if selected {
		mark.ring
			.outlined(crate::theme::TICKED_EDGE)
			.filled(FillStyle::Solid, crate::theme::TICKED)
	} else {
		mark.ring.outlined(crate::theme::UNTICKED_EDGE)
	};
	// The ring is drawn by hand; the dot inside it is a clean disc, since a
	// rough fill that small reads as a smudge.
	View()
		.aria_hidden(true)
		.class("relative h-5 w-5 shrink-0")
		.child(layer(&ring.drawing()))
		.child(focus.indicator())
		.children(selected.then(|| {
			View()
				.class("absolute inset-[0.3125rem] rounded-[0.3125rem]")
				.class(tone_class("bg", BALLPOINT))
		}))
}

/// A hand-drawn checkbox with a touch-sized target: the box is drawn at a
/// fixed size in `rem`, and the control around it is 44 points square, so a
/// thumb finds it on a phone. `name` is what is kept or included.
#[inline]
pub(crate) fn check(
	name: impl Into<String>,
	checked: bool,
	toggle: impl Fn(bool) + Send + Sync + 'static,
) -> Element {
	check_inner(name.into(), checked, None, Box::new(toggle))
}

/// As [`check`], filled with `hue` when ticked: for a list where each thing
/// kept wears its own colour.
pub(crate) fn check_in(
	hue: crate::theme::Hue,
	name: impl Into<String>,
	checked: bool,
	toggle: impl Fn(bool) + Send + Sync + 'static,
) -> Element {
	check_inner(name.into(), checked, Some(hue), Box::new(toggle))
}

/// A checkbox's square: paper when it is empty, and bright with a deeper edge
/// when it is ticked, in `hue` or in the brand's own violet.
pub(crate) fn tick_box(checked: bool, hue: Option<crate::theme::Hue>) -> Ink {
	let square = components::checkbox(checked, 5, OPENBUDGET).square;
	if !checked {
		return square.outlined(crate::theme::UNTICKED_EDGE);
	}
	let edge = hue.map_or(crate::theme::TICKED_EDGE, |hue| hue.pen);
	square.outlined(edge).filled(FillStyle::Solid, tick_ground(hue))
}

/// What a tick in `hue` is drawn on.
fn tick_ground(hue: Option<crate::theme::Hue>) -> leptoskit_skribble::Tone {
	hue.map_or(crate::theme::TICKED, |hue| hue.fill)
}

/// The tick on a ticked [`tick_box`] in `hue`, over all of its parent: clear
/// of the edge all round, and drawn in one stroke, since the second a pen
/// adds to a shape only thickens one this small.
pub(crate) fn tick(hue: Option<crate::theme::Hue>) -> Element {
	use std::sync::LazyLock;
	static STROKE: LazyLock<Option<(f64, f64, String)>> = LazyLock::new(|| {
		let drawing = components::checkbox(true, 5, OPENBUDGET).tick?.drawing();
		let stroke = drawing.paths.first()?.data.clone();
		Some((drawing.width, drawing.height, stroke))
	});
	View()
		.aria_hidden(true)
		.class("absolute inset-[0.1875rem]")
		.children(STROKE.as_ref().map(|(width, height, stroke)| {
			let mut drawing = InkDrawing::new(*width, *height, InkScaling::Stretch);
			drawing.push_stroke(stroke.clone(), OPENBUDGET.on(tick_ground(hue)), 2.25);
			layer(&drawing)
		}))
}

#[inline(never)]
fn check_inner(
	name: String,
	checked: bool,
	hue: Option<crate::theme::Hue>,
	toggle: Box<dyn Fn(bool) + Send + Sync>,
) -> Element {
	let square = tick_box(checked, hue);
	// The square is redrawn heavier in the ballpoint while the box has
	// keyboard focus.
	let focus = FocusOutline::new(
		&square,
		BALLPOINT,
		FocusIndicator::WhileFocusVisible,
		("check", &name),
	);
	focus.control(
		Pressable(name)
			.role(Role::Checkbox)
			.aria_checked(checked)
			.class("size-11 shrink-0 items-center justify-center rounded-lg")
			.class(crate::theme::HOVER_BG_MIST_2)
			.on_press(move || toggle(!checked))
			.child(
				View()
					.aria_hidden(true)
					.class("h-5 w-5")
					.child(layer(&square.drawing()))
					.child(focus.indicator())
					.children(checked.then(|| tick(hue))),
			),
	)
}

fn choice_control(label: &str, detail: Option<&str>, selected: bool, disabled: bool) -> Choice {
	let ring = components::radio(selected, 3, OPENBUDGET).ring;
	let focus = FocusOutline::new(
		&ring,
		BALLPOINT,
		FocusIndicator::WhileFocusVisible,
		("choice", label),
	);
	let control = Pressable(label.to_owned())
		.enabled(!disabled)
		.role(Role::Radio)
		.aria_checked(selected)
		.class(BODY)
		.class(crate::theme::HOVER_BG_MIST_2)
		.child(choice_mark(selected, &focus));
	let control = focus.control(control);
	// An option with a detail is a small card, outlined in the ballpoint
	// when chosen; a short option is a rounded chip. The chosen one is paper
	// with a ballpoint outline, so it shows on a violet sticker as well as
	// on the page: a violet tint vanished on the violet sticker.
	let row = if let Some(detail) = detail {
		control
			.aria_description(detail.to_owned())
			.class("min-h-11 flex-row items-start gap-2 rounded-xl border px-3 py-2.5")
			.class(if selected { tone_class("border", BALLPOINT) } else { crate::theme::BORDER_CONTROL.to_owned() })
			.class(tone_class("bg", if selected { crate::theme::PAPER } else { TRANSPARENT }))
			.child(
				View()
					.class("min-w-0 shrink grow gap-1")
					.child(Text(label.to_owned()).class(if selected {
						"text-base font-semibold"
					} else {
						"text-base"
					}))
					.child(Text(detail.to_owned()).class("text-sm")),
			)
	} else {
		control
			// The radio mark carries the state and the keyboard focus ring.
			// Every option is a tile, so a row of them reads as one set to
			// pick from; the chosen one is outlined in the ballpoint.
			.class("min-h-11 min-w-[5.5rem] max-w-full flex-row items-center gap-2 rounded-lg border px-3 py-1")
			.class(if selected { tone_class("border", BALLPOINT) } else { crate::theme::BORDER_CONTROL.to_owned() })
			.class(tone_class("bg", if selected { crate::theme::PAPER } else { TRANSPARENT }))
			.child(
				Text(label.to_owned())
					.class("min-w-0 shrink")
					.class(if selected { "font-semibold" } else { "" }),
			)
	};
	Choice {
		row,
		selected,
		enabled: !disabled,
		on_select: None,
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
		.map(crate::components::calendar::date_label)
		.unwrap_or_else(|_| value.to_owned())
}

/// A selectable account row with a right-aligned balance, written in the
/// overspent pen when it is below zero.
/// An account in the list: its name and balance. A balance below zero is
/// drawn in the overspent pen and described in words as `overdrawn`.
pub(crate) fn account_row(
	label: &str,
	value: &str,
	overdrawn: Option<String>,
	metadata: Option<String>,
	selected: bool,
) -> Element {
	let negative = overdrawn.is_some();
	let row = Pressable(label.to_owned()).aria_pressed(selected);
	let row = match overdrawn {
		Some(description) => row.aria_description(description),
		None => row,
	};
	row.class(BODY)
		.class(crate::theme::HOVER_BG_MIST_2)
		.class(if selected {
			crate::theme::BG_SELECT
		} else {
			""
		})
		.class(WRAPPING_ROW)
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(
			// The name claims room before the amount does, so a two-word
			// name stays on one line beside a short balance.
			View()
				.class("min-w-0 shrink grow basis-[8rem] gap-0.5")
				.child(Text(label.to_owned()).class("font-semibold"))
				.children(metadata.map(|text| {
					Text(text)
						.class("text-[0.8125rem]")
						.class(crate::theme::TEXT_INK_3)
				})),
		)
		.child(
			Text(value.to_owned())
				.class(FIGURES)
				.class("min-w-0 grow text-end text-lg")
				.class(crate::theme::LARGE_LEADING)
				.class(if negative {
					crate::theme::TEXT_OVERSPENT_PEN
				} else {
					""
				}),
		)
}

#[cfg(test)]
mod tests {
	use leptoskit::native::Role;
	use leptoskit::prelude::View;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;

	use super::account_row;
	use super::display_date;
	use super::picker_row;
	use crate::components::calm::overdrawn;

	#[test]
	fn an_overdrawn_account_says_so_in_words() {
		let description = |minor: i64| {
			account_row("Card", "x", overdrawn(minor, "GBP"), None, false)
				.props
				.aria()
				.description
				.clone()
		};
		assert_eq!(description(-123).as_deref(), Some("overdrawn by £1.23"));
		assert_eq!(description(0), None);
		assert_eq!(description(4_500), None);
		assert!(
			overdrawn(i64::MIN, "GBP").is_some(),
			"the most negative balance is still described"
		);
	}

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
			.find(&Finder::text("Everyday spending (GBP)"))
			.unwrap()
			.frame;
		assert!(value.x + value.width <= 160.5, "{value:?}");
		assert!(value.y >= label.y + label.height, "{label:?} {value:?}");
	}

	/// The mark is a fixed-size drawing, not a glyph whose size depends on
	/// the host's fallback font, and the whole row stays a 44-point target.
	#[test]
	fn enter_in_a_form_field_does_what_its_primary_button_does() {
		use std::sync::Arc;
		use std::sync::atomic::AtomicUsize;
		use std::sync::atomic::Ordering;

		use leptoskit::native::EventOutcome;
		use leptoskit::prelude::*;

		let saves = Arc::new(AtomicUsize::new(0));
		let counter = saves.clone();
		let mut tester = WidgetTester::new(
			move || {
				let counter = counter.clone();
				View()
					.child(TextInput().aria_label("Notes"))
					.child(super::submits(
						TextInput().aria_label("Amount"),
						move || {
							counter.fetch_add(1, Ordering::SeqCst);
						},
					))
			},
			390.0,
			844.0,
		)
		.unwrap();

		assert_eq!(
			super::press_enter_in(&mut tester, "Amount"),
			EventOutcome::Handled
		);
		assert_eq!(saves.load(Ordering::SeqCst), 1);
		// A field that does not submit leaves Enter alone.
		assert_eq!(
			super::press_enter_in(&mut tester, "Notes"),
			EventOutcome::Unhandled
		);
		assert_eq!(saves.load(Ordering::SeqCst), 1);
	}

	#[test]
	fn long_choices_wrap_inside_the_selected_background() {
		let label = "Professional occupations: £50,683.00 a year";
		let tester = WidgetTester::new(
			move || super::choice_group("Occupation", [super::choice(label, true)]),
			320.0,
			800.0,
		)
		.unwrap();
		let text = tester.find(&Finder::text(label)).unwrap().frame;
		// Leave space for the mark and gap at the start, and both gutters.
		assert!(text.x >= 40.0 && text.x + text.width <= 308.5, "{text:?}");
	}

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
		for name in ["Expense, selected", "Income"] {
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

	/// The marks of short options and of picture tiles line up, whatever the
	/// options say and however large the text is: each once sat beside words
	/// centred in, or as wide as, their own option.
	#[test]
	fn marks_line_up_at_every_width_and_text_size() {
		use crate::components::ledger_icons::Icon;

		// What is left for the options in setup at 320, 390 and 1440 points.
		for width in [251.0, 321.0, 498.0] {
			for scale in [1.0, 1.5, 2.0] {
				let mut tester = WidgetTester::new(
					|| {
						let codes = ["GBP (£)", "EUR (€)", "USD ($)", "NGN (₦)", "JPY (¥)", "CAD (CA$)", "CHF"];
						let codes = codes.map(|code| super::choice(code, code == "GBP (£)"));
						let kinds = ["Current account", "Savings", "Cash", "Credit card"].map(|kind| {
							super::choice_tile(kind, Icon::Card, crate::theme::SKY, kind == "Savings")
						});
						View()
							.child(super::radio_grid("Currency", codes))
							.child(super::radio_group("Kind", super::TILES, kinds))
					},
					width,
					2000.0,
				)
				.unwrap();
				tester.set_text_scale(scale);
				tester.pump();
				crate::test_api::marks_line_up(&tester, "Currency");
				let heights = crate::test_api::marks_line_up(&tester, "Kind");
				assert!(
					scale > 1.0 || heights.iter().all(|height| *height == heights[0]),
					"tiles are one height at {width}: {heights:?}"
				);
			}
		}
	}

	/// A radio group is one tab stop; the arrows, Home and End choose another
	/// option, skip one that cannot be chosen, wrap at the ends, and move
	/// focus to the new choice.
	#[test]
	fn a_radio_group_is_one_tab_stop_and_arrows_choose_and_move_focus() {
		use leptoskit::native::KeyPress;
		use leptoskit::remember::ScreenState;
		use leptoskit::reactive::Owner;
		use leptoskit::reactive::RwSignal;
		use leptoskit::reactive::Get;
		use leptoskit::reactive::GetUntracked;
		use leptoskit::reactive::Set;

		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		let chosen = owner.with(|| RwSignal::new(1_usize));
		let labels = ["Expense", "Income", "Transfer", "Refund"];
		let mut tester = WidgetTester::new(
			move || {
				owner.with(|| {
					screen.provide();
					screen.build(|| {
						super::radio_group(
							"Type",
							"gap-0",
							labels.into_iter().enumerate().map(|(index, label)| {
								super::choice_disabled(
									label,
									chosen.get() == index,
									label == "Transfer",
								)
								.on_press(move || chosen.set(index))
							}),
						)
					})
				})
			},
			390.0,
			844.0,
		)
		.unwrap();
		// The chosen option says so in its name.
		let option = |label: &str| {
			if labels[chosen.get_untracked()] == label {
				Finder::aria_role(Role::Radio, format!("{label}, selected"))
			} else {
				Finder::aria_role(Role::Radio, label)
			}
		};
		let tab_stops = |tester: &WidgetTester| {
			labels.map(|label| tester.find(&option(label)).unwrap().props.aria().tab_index)
		};
		assert_eq!(tab_stops(&tester), [Some(-1), Some(0), Some(-1), Some(-1)]);

		// Down skips the option that cannot be chosen.
		tester
			.press_key(&option("Income"), KeyPress::new("ArrowDown"))
			.unwrap();
		assert_eq!(chosen.get_untracked(), 3);
		assert_eq!(tab_stops(&tester), [Some(-1), Some(-1), Some(-1), Some(0)]);
		let refund = tester.find(&option("Refund")).unwrap();
		assert_eq!(
			refund.props.aria().checked,
			Some(leptoskit::native::Tristate::True)
		);
		assert!(
			refund.props.focus_request.is_some_and(|serial| serial > 0),
			"focus follows the choice: {:?}",
			refund.props.focus_request
		);

		// Right wraps from the last option to the first; Up wraps back.
		tester
			.press_key(&option("Refund"), KeyPress::new("ArrowRight"))
			.unwrap();
		assert_eq!(chosen.get_untracked(), 0);
		tester
			.press_key(&option("Expense"), KeyPress::new("ArrowUp"))
			.unwrap();
		assert_eq!(chosen.get_untracked(), 3);
		tester
			.press_key(&option("Refund"), KeyPress::new("Home"))
			.unwrap();
		assert_eq!(chosen.get_untracked(), 0);
		tester
			.press_key(&option("Expense"), KeyPress::new("End"))
			.unwrap();
		assert_eq!(chosen.get_untracked(), 3);

		// Other keys are left for the page.
		assert!(
			tester
				.press_key(&option("Refund"), KeyPress::new("a"))
				.is_err()
		);
		tester.tap(&option("Income")).unwrap();
		assert_eq!(chosen.get_untracked(), 1);
	}

	/// A choice that sends focus elsewhere, as a chooser that closes does,
	/// keeps it there: the radio group's own move to the new choice comes
	/// first, so the choice's request is the newer one and wins.
	#[test]
	fn a_choice_that_moves_focus_elsewhere_keeps_it_there() {
		use leptoskit::native::KeyPress;
		use leptoskit::remember::ScreenState;
		use leptoskit::reactive::Owner;
		use leptoskit::reactive::RwSignal;
		use leptoskit::reactive::Get;
		use leptoskit::reactive::Set;

		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		let chosen = owner.with(|| RwSignal::new(0_usize));
		let mut tester = WidgetTester::new(
			move || {
				owner.with(|| {
					screen.provide();
					screen.build(|| {
						let opener = leptoskit::native::FocusRequest::new();
						leptoskit::prelude::View()
							.child(
								leptoskit::prelude::Pressable("Account")
									.test_id("opener")
									.class("min-h-11")
									.focus_on(opener),
							)
							.child(super::radio_group(
								"Account",
								"",
								["Everyday", "Savings"].into_iter().enumerate().map(
									|(index, label)| {
										super::choice(label, chosen.get() == index).on_press(
											move || {
												chosen.set(index);
												opener.request();
											},
										)
									},
								),
							))
					})
				})
			},
			390.0,
			844.0,
		)
		.unwrap();
		tester
			.press_key(
				&Finder::aria_role(Role::Radio, "Everyday, selected"),
				KeyPress::new("ArrowDown"),
			)
			.unwrap();
		let row = tester.find(&Finder::test_id("opener")).unwrap();
		let option = tester
			.find(&Finder::aria_role(Role::Radio, "Savings, selected"))
			.unwrap();
		assert!(
			row.props.focus_request > option.props.focus_request,
			"{:?} {:?}",
			row.props.focus_request,
			option.props.focus_request
		);
	}


	#[test]
	fn formats_wire_dates_for_display() {
		assert_eq!(display_date("2026-11-30T00:00:00.000Z"), "30 Nov 2026");
		assert_eq!(display_date("2026-12-02"), "2 Dec 2026");
		assert_eq!(display_date("unknown"), "unknown");
	}
}
