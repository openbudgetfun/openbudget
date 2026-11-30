//! Drawn frames for OpenBudget controls.
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

use crate::theme::HAND;
use crate::theme::OPENBUDGET;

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
		.child(Text(label).class("text-[17px] font-semibold text-center"))
}

/// Frame the existing native field without changing its input behavior.
pub fn sketch_input(field: Element) -> Element {
	let ink = components::input(1, OPENBUDGET);
	View()
		.class("justify-center min-h-11 px-4 py-3")
		.child(layer(&ink.drawing()))
		.child(
			field
				.class("w-full border-0 bg-[#00000000] text-base")
				.class(HAND),
		)
}

/// Draw the frame around a single-line editor with room for native insets.
pub fn sketch_editor(field: Element, seed: i64) -> Element {
	let ink = components::input(seed, OPENBUDGET);
	View()
		.class("w-full px-4")
		.child(layer(&ink.drawing()))
		.child(
			// Android's EditText retains its insets after the background is removed.
			field
				.class("min-h-11 w-full border-0 bg-[#00000000] py-3 text-base")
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

/// Group related content in the upstream card's drawn frame.
pub fn sketch_card(content: Element) -> Element {
	let ink = components::card(1, Default::default(), None, OPENBUDGET);
	View()
		.class("gap-3 px-6 py-5")
		.child(layer(&ink.drawing()))
		.child(content)
}
