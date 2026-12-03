//! Drawn frames for OpenBudget controls.
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

use crate::theme::BODY;
use crate::theme::CONTROL;
use crate::theme::HAND;
use crate::theme::OPENBUDGET;
use crate::theme::TRANSPARENT;

/// A button label: 17px at the default text size, and relative to it.
const LABEL: &str = "text-[1.0625rem] font-semibold text-center";

/// Preserve the toolkit button's enabled and callback builders around Skribble ink.
#[allow(non_snake_case)]
pub fn SketchButton(label: impl Into<String>) -> Element {
	button(label.into(), ButtonVariant::Secondary)
}

/// Mark the primary action with the upstream filled button.
#[allow(non_snake_case)]
pub fn SketchPrimary(label: impl Into<String>) -> Element {
	button(label.into(), ButtonVariant::Primary)
}

fn button(label: String, variant: ButtonVariant) -> Element {
	let ink = components::button(variant, 1, OPENBUDGET);
	Pressable(label.clone())
		.class("w-full items-center justify-center min-h-11 px-5 py-3")
		.class(HAND)
		.class(tone_class("text", ink.content_tone()))
		.child(layer(&ink.drawing()))
		.child(Text(label).class(LABEL))
}

const INPUT_THEME: leptoskit_skribble::Theme = leptoskit_skribble::Theme {
	light: leptoskit_skribble::Palette {
		ink: CONTROL.light,
		..OPENBUDGET.light
	},
	dark: leptoskit_skribble::Palette {
		ink: CONTROL.dark,
		..OPENBUDGET.dark
	},
	..OPENBUDGET
};

/// Frame the existing native field without changing its input behavior.
pub fn sketch_input(field: Element) -> Element {
	let ink = components::input(1, INPUT_THEME);
	View()
		.class("justify-center px-4")
		.child(layer(&ink.drawing()))
		.child(
			// The field fills its frame, so a tap anywhere inside it lands.
			field
				.class("min-h-11 w-full border-0 py-3 text-base")
				.class(tone_class("bg", TRANSPARENT))
				.class(BODY)
				.class(tone_class("text", OPENBUDGET.ink())),
		)
}

/// Draw the frame around a single-line editor with room for native insets.
pub fn sketch_editor(field: Element, seed: i64) -> Element {
	let ink = components::input(seed, INPUT_THEME);
	View()
		.class("w-full px-4")
		.child(layer(&ink.drawing()))
		.child(
			// Android's EditText retains its insets after the background is removed.
			field
				.class("min-h-11 w-full border-0 py-3 text-base")
				.class(tone_class("bg", TRANSPARENT))
				.class(BODY)
				.class(tone_class("text", OPENBUDGET.ink())),
		)
}

/// Give the editor the same visible and accessible name.
pub fn labeled_editor(label: &str, field: Element, seed: i64) -> Element {
	View()
		.class("gap-1")
		.child(Text(label).class("text-base font-semibold"))
		.child(sketch_editor(field.aria_label(label), seed))
}

/// The upstream hand-drawn button, with its label sized in `rem` so it grows
/// with the reader's text size like every other label.
#[component]
pub fn HandButton(
	/// The visible label, which also names the button.
	#[prop(into)]
	label: String,
	/// Runs when the button is activated by pointer, touch, or keyboard.
	on_press: impl Fn() + Send + Sync + 'static,
	/// Filled with the accent, or an outline only.
	#[prop(optional)]
	variant: ButtonVariant,
	/// Shows the button but ignores activation.
	#[prop(optional)]
	disabled: bool,
	/// Chooses the wobble.
	#[prop(default = 1)]
	seed: i64,
	/// The colours to draw with.
	#[prop(default = OPENBUDGET)]
	theme: leptoskit_skribble::Theme,
	/// Extra Tailwind classes, such as `w-full`.
	#[prop(optional, into)]
	class: Option<String>,
) -> Element {
	let ink = components::button(variant, seed, theme);
	let button = Pressable(label.clone())
		.class("self-start items-center justify-center min-h-11 px-5 py-3")
		.class(HAND)
		.class(tone_class("text", ink.content_tone()))
		.enabled(!disabled)
		.child(layer(&ink.drawing()))
		.child(Text(label).class(LABEL))
		.on_press(on_press);
	let button = if disabled {
		button.class("opacity-50")
	} else {
		button
	};
	match class {
		Some(class) => button.class(class),
		None => button,
	}
}
