//! Shared layout and feedback for the budget ledgers.

use leptoskit::native::Live;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkScaling;

use crate::components::ledger_icons::Icon;
use crate::theme::*;

pub(crate) fn sheet(
	title: &str,
	test_id: &str,
	panel_classes: &str,
	content: Element,
	close: impl Fn() + Send + Sync + 'static,
) -> Element {
	Modal(true)
		.on_dismiss(close)
		.aria_label(title.to_owned())
		.test_id(test_id.to_owned())
		.class("p-0 border-0 justify-end items-center min-[900px]:items-end")
		.class(tone_class("bg", SCRIM))
		.child(
			View()
				.class(panel_classes)
				.class(tone_class("bg", PAPER))
				.child(content),
		)
}

pub(crate) fn pane(content: Element) -> Element {
	ScrollView()
		.class("min-h-0 flex-1")
		.child(content.class("px-4 py-3"))
}

pub(crate) fn icon_button(label: &str, icon: Icon) -> Element {
	Pressable(label.to_owned())
		.class("size-11 shrink-0 items-center justify-center rounded-lg")
		.class(tone_class("hover:bg", MIST_2))
		.child(icon.draw("size-5", INK_2).test_id("plan-button-icon"))
}

pub(crate) fn quiet_action(label: &str, icon: Icon) -> Element {
	Pressable(label.to_owned())
		.class("min-h-11 flex-row items-center gap-1 rounded-lg px-1")
		.class(tone_class("hover:bg", MIST))
		.child(
			icon.draw("size-4 shrink-0", BALLPOINT)
				.test_id("plan-button-icon"),
		)
		.child(Text(label.to_owned()).class(HAND).class("text-base"))
}

pub(crate) fn column(label: &str, class: &str, right: bool) -> Element {
	View()
		.role(Role::ColumnHeader)
		.class(class)
		.class(if right { "items-end pr-1" } else { "" })
		.child(Text(label.to_owned()).class("text-xs font-bold"))
}

pub(crate) fn chip(
	label: &str,
	accessible_label: String,
	selected: bool,
	badge: Option<Element>,
) -> Element {
	Pressable(accessible_label)
		.aria_pressed(selected)
		.class("min-h-11 shrink-0 items-center justify-center rounded-full min-[900px]:min-h-8")
		.child(
			View()
				.aria_hidden(true)
				.class("min-h-7 flex-row items-center gap-1 rounded-full border px-2 py-0.5")
				.class(tone_class(
					"border",
					if selected { BALLPOINT } else { CONTROL },
				))
				.class(tone_class("bg", if selected { SELECT } else { PAPER }))
				.child(Text(label.to_owned()).class("text-xs font-semibold"))
				.children(badge),
		)
}

pub(crate) fn pencil_mark(path: &str, class: &str) -> Element {
	let mut drawing = InkDrawing::new(100.0, 26.0, InkScaling::Stretch);
	drawing.push_stroke(path.to_owned(), CONTROL, 0.8);
	View()
		.class("relative")
		.class(class)
		.aria_hidden(true)
		.child(layer(&drawing))
}

pub(crate) fn notice(
	message: String,
	progress: Option<Element>,
	action: Option<Element>,
	dismiss: impl Fn() + Send + Sync + 'static,
) -> Element {
	View()
		.class("shrink-0")
		.child(
			Text(message.clone())
				.test_id("plan-live")
				.aria_live(Live::Polite)
				.class("absolute size-px overflow-hidden"),
		)
		.child(
			View()
				.children(progress)
				.children((!message.is_empty()).then(|| {
					View()
						.test_id("plan-toast")
						.class("flex-row items-center gap-2 rounded-lg px-3")
						.class(tone_class("bg", MIST_2))
						.child(
							Text(message)
								.aria_hidden(true)
								.class("min-w-0 flex-1 text-sm"),
						)
						.children(action)
						.child(icon_button("Dismiss message", Icon::Close).on_press(dismiss))
				})),
		)
}
