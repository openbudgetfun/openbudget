//! Shared layout and feedback for the budget ledgers.

use leptoskit::native::EventOutcome;
use leptoskit::native::KeyPress;
use leptoskit::native::Live;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::NativeKind;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkScaling;

use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::theme::*;

/// The test id of a page's notice, which the budget shell moves into an
/// open sheet: the sheet covers the page, and the notice's Undo must stay in
/// sight and in reach.
pub(crate) const NOTICE: &str = "notice";

/// Where an open sheet takes the page's notice: under its header, beside
/// the figures the change touched and clear of its pinned action.
pub(crate) const SHEET_NOTICE: &str = "sheet-notice";

/// How a sheet sits on the screen.
///
/// Below 900 points every sheet rises from the bottom edge, no wider than
/// 35rem and centred, leaving a strip of the page showing above it; from 900
/// a fitted sheet is a card in the middle and the others are full-height
/// sheets along the right edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
	/// As tall as its content, up to the height the screen leaves: details,
	/// previews and short choices. From 900 points it is a card in the
	/// middle of the screen rather than a mostly empty full-height sheet.
	Fit,
	/// As tall as the screen leaves: forms with text fields, which keep them
	/// near the top, clear of a keyboard, and long lists.
	Full,
	/// As [`Form::Full`] below the table width, and from it a 720-point
	/// panel on the right: editors whose rows are laid out as a table.
	Wide,
	/// As [`Form::Fit`] below 900 points, and from there a small panel in
	/// the middle of the screen: one question about something that arrived
	/// from outside the page, such as a dropped file.
	Dialog,
}

impl Form {
	/// The panel's own size and corners, inside its [`frame`](Self::frame).
	fn panel(self) -> &'static str {
		match self {
			Self::Fit | Self::Dialog => "max-h-full min-h-0 min-w-0 w-full shrink rounded-2xl",
			Self::Full | Self::Wide => "h-full min-w-0 w-full rounded-2xl min-[900px]:rounded-none",
		}
	}

	/// The panel's edge. A drawer along the right side of a wide screen is
	/// ruled only where it meets the page, so no line runs round the
	/// window's own edges; a card or a phone's sheet is outlined all round.
	fn edge(self) -> Element {
		let edge = View().test_id("sheet-edge").aria_hidden(true);
		if matches!(self, Self::Full | Self::Wide) && crate::navigation::table_width() {
			return edge
				.class("absolute top-0 bottom-0 left-0 w-[2px]")
				.class(crate::theme::BG_BALLPOINT);
		}
		edge.class("absolute inset-0 border-2")
			.class(self.corners())
			.class(crate::theme::BORDER_BALLPOINT)
	}

	/// The panel's corners, which its edge follows.
	fn corners(self) -> &'static str {
		match self {
			Self::Fit | Self::Dialog => "rounded-2xl",
			Self::Full | Self::Wide => "rounded-2xl min-[900px]:rounded-none",
		}
	}

	/// The box the panel and its offset shadow share: the panel's size. The
	/// shadow reaches past it, as a sticker card's does.
	fn frame(self) -> &'static str {
		match self {
			Self::Fit => "relative min-w-0 max-h-full w-full max-w-[35rem] min-[900px]:w-[480px]",
			Self::Dialog => "relative min-w-0 max-h-full w-full max-w-[35rem] min-[900px]:w-[440px]",
			Self::Full => "relative min-w-0 h-full w-full max-w-[35rem] min-[900px]:w-[420px]",
			Self::Wide => {
				"relative min-w-0 h-full w-full max-w-[35rem] min-[900px]:w-[720px] min-[900px]:max-w-full"
			}
		}
	}

	/// The offset shadow behind a card in the middle of a wide screen, as a
	/// sticker card has. Drawers on the edge and phone sheets have none.
	fn shadow(self) -> Option<&'static str> {
		match self {
			Self::Fit | Self::Dialog if crate::navigation::table_width() => {
				Some("absolute top-[6px] left-[6px] -right-[6px] -bottom-[6px] rounded-2xl")
			}
			_ => None,
		}
	}

	/// Where the panel sits: at the bottom below 900 points, and from there
	/// on the right edge, or in the middle for a dialog.
	fn placement(self) -> &'static str {
		match self {
			Self::Dialog | Self::Fit => {
				"justify-end items-center pt-safe-offset-10 min-[900px]:justify-center min-[900px]:p-6"
			}
			Self::Full | Self::Wide => {
				"justify-end items-center pt-safe-offset-10 min-[900px]:items-end min-[900px]:pt-0"
			}
		}
	}
}

/// What a sheet shows: a header that stays put, a body that scrolls inside
/// the sheet, and a footer pinned to the bottom above the safe area, where
/// the sheet's primary action stays in reach however long the body is.
pub(crate) struct Parts {
	header: Option<Element>,
	body: Element,
	footer: Option<Element>,
	back: Option<Back>,
}

/// Steps back one level inside a sheet, such as closing a chooser it holds,
/// and says whether there was a level to step back from.
type Back = std::sync::Arc<dyn Fn() -> bool + Send + Sync>;

impl Parts {
	/// A body that scrolls inside the sheet; [`pane`] makes one.
	pub(crate) fn new(body: Element) -> Self {
		Self {
			header: None,
			body,
			footer: None,
			back: None,
		}
	}

	/// A body whose first child is its title row: that row becomes the
	/// header, which stays put, and the rest scrolls below it.
	pub(crate) fn titled(mut body: Element) -> Self {
		let header = (!body.children.is_empty()).then(|| body.children.remove(0));
		Self {
			header,
			body: pane(body),
			footer: None,
			back: None,
		}
	}

	/// The title row, with the sheet's close control.
	pub(crate) fn header(mut self, header: Element) -> Self {
		self.header = Some(header);
		self
	}

	/// The primary action and anything that must stay beside it.
	pub(crate) fn footer(mut self, footer: Element) -> Self {
		self.footer = Some(footer);
		self
	}

	/// What Escape does before it closes the sheet: `back` steps back one
	/// level, such as closing an open chooser, and returns whether it did.
	/// The sheet closes only when there is nothing to step back from.
	#[inline]
	pub(crate) fn back(mut self, back: impl Fn() -> bool + Send + Sync + 'static) -> Self {
		self.back = Some(std::sync::Arc::new(back));
		self
	}
}

impl From<Element> for Parts {
	fn from(body: Element) -> Self {
		Self::new(body)
	}
}

/// A sheet over the screen, closed by `close`.
///
/// On the web it is a [`Modal`]: the browser's top layer traps focus and
/// Escape closes it. Native hosts present a `Modal` as a platform form sheet
/// sized to what it holds, which cuts a tall sheet off on a phone, leaves a
/// short one half blank, and centres a card on a tablet. There the sheet is
/// drawn in the app instead, as a dialog the budget shell lifts above its
/// header and tab bar, so it takes the same form on every host. The last
/// sheet built is the topmost, and system Back closes it before anything
/// else.
#[inline]
pub(crate) fn sheet(
	title: &str,
	test_id: &str,
	form: Form,
	content: impl Into<Parts>,
	close: impl Fn() + Send + Sync + 'static,
) -> Element {
	sheet_inner(
		title,
		test_id,
		form,
		content.into(),
		std::sync::Arc::new(close),
	)
}

#[inline(never)]
fn sheet_inner(
	title: &str,
	test_id: &str,
	form: Form,
	content: Parts,
	close: std::sync::Arc<dyn Fn() + Send + Sync>,
) -> Element {
	let Parts {
		header,
		body,
		footer,
		back,
	} = content;
	// A full-height sheet's body takes the height its header and footer
	// leave, which keeps the footer on the bottom edge. A fitted bottom
	// sheet's body only shrinks: a growing one would fill the sheet's
	// maximum height on native hosts.
	let body = match form {
		Form::Full | Form::Wide => body.class("grow"),
		Form::Fit | Form::Dialog => body,
	};
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let close = close.clone();
		crate::navigation::on_sheet_back(move || close());
	}
	// While a text field in the sheet has focus on a native phone, a Done
	// bar under the header puts the system keyboard away: iOS's return key
	// submits but keeps the keyboard up, and a tap outside the field is what
	// lowers it. Native hosts report focus only for text fields; a phone
	// browser draws its own Done above its keyboard.
	//
	// The bar's place is always there. A child that comes and goes moves the
	// ones after it, and a native view that moves lets go of the keyboard
	// and of a press that has begun.
	let typing = remember_keyed(&(test_id, "typing"), || false);
	let done = if typing.get() && drawn_in_app() && !crate::navigation::table_width() {
		View()
			.class("relative shrink-0 flex-row justify-end px-4")
			.child(calm::row_rule(Rule::Light))
			.child(
				calm::action("Done")
					.test_id("sheet-done")
					.on_press(move || typing.set(false)),
			)
	} else {
		View().class("shrink-0")
	};
	let panel = View()
		.test_id(format!("{test_id}-panel"))
		.class(form.panel())
		.class("overflow-hidden")
		.class(crate::theme::BG_PAPER)
		// Closing a sheet moves focus out of it after its state is gone, so
		// focus and blur check the flag still exists before touching it.
		.on(NativeEventSlot::Focus, move |_| {
			if typing.try_get_untracked() == Some(false) {
				typing.set(true);
			}
			EventOutcome::Unhandled
		})
		.on(NativeEventSlot::Blur, move |_| {
			if typing.try_get_untracked() == Some(true) {
				typing.set(false);
			}
			EventOutcome::Unhandled
		})
		// The panel's own edge, in the app's ink, as a sticker card's is:
		// drawn first, under the content, so nothing inside moves for it.
		.child(form.edge())
		.children(header.map(docked_header))
		.child(done)
		.child(View().test_id(SHEET_NOTICE).class("shrink-0"))
		.child(body)
		.children(footer.map(|footer| {
			View()
				.test_id("sheet-footer")
				.class("relative shrink-0 gap-2 px-4 pt-3 pb-safe-offset-3")
				.child(calm::rule(Rule::Light).class("absolute top-0 left-0"))
				.child(footer)
		}));
	// Escape steps back one level, then closes the sheet, wherever focus is
	// inside it, on every host with a keyboard.
	let step_back = {
		let close = close.clone();
		move || {
			if !back.as_ref().is_some_and(|back| back()) {
				close();
			}
		}
	};
	let escape = {
		let step_back = step_back.clone();
		move |key: &KeyPress| {
			if key.key == "Escape" {
				step_back();
				EventOutcome::Handled
			} else {
				EventOutcome::Unhandled
			}
		}
	};
	if drawn_in_app() {
		return View()
			.role(Role::Dialog)
			.aria_modal(true)
			.aria_label(title.to_owned())
			.test_id(test_id.to_owned())
			.class("absolute inset-0")
			.class(form.placement())
			.child(
				Pressable("Dismiss")
					.aria_hidden(true)
					.class("absolute inset-0")
					.class(tone_class("bg", SCRIM))
					.on_press(move || close()),
			)
			.child(framed(form, panel.on_key(escape)));
	}
	// A browser's modal hears Escape itself, even when focus has left the
	// sheet's controls for the sheet, so its request to close steps back
	// first too. A press on the dimmed page behind asks the same way.
	Modal(true)
		.on_dismiss(step_back)
		.aria_label(title.to_owned())
		.test_id(test_id.to_owned())
		.class("p-0 border-0")
		.class(form.placement())
		.class(tone_class("bg", SCRIM))
		.child(framed(form, panel.on_key(escape)))
}

/// The panel in its frame, over its offset shadow.
fn framed(form: Form, panel: Element) -> Element {
	View()
		.class(form.frame())
		.children(form.shadow().map(|shadow| {
			View()
				.aria_hidden(true)
				.class(shadow)
				.class(crate::theme::BG_BALLPOINT)
		}))
		.child(panel)
}

/// Whether `element` is a sheet: a modal, or the modal dialog a native host
/// draws in its place. The budget shell lifts sheets to the top of the
/// screen, above its header and tab bar and outside the page's clip.
pub(crate) fn is_sheet(element: &Element) -> bool {
	match element.kind {
		NativeKind::Modal => true,
		NativeKind::View => element.props.aria().modal == Some(true),
		_ => false,
	}
}

#[cfg(test)]
thread_local! {
	/// Whether a test draws sheets as a native host does.
	pub(crate) static IN_APP_SHEETS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether sheets are drawn in the app rather than presented by the host.
fn drawn_in_app() -> bool {
	#[cfg(test)]
	{
		IN_APP_SHEETS.get()
	}
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "native",
		not(feature = "web")
	))]
	{
		true
	}
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "native", not(feature = "web")))
	))]
	{
		false
	}
}

/// The header of a docked inspector: it stays put above the scrolling body,
/// as a sheet's does.
pub(crate) fn docked_header(header: Element) -> Element {
	View()
		.class("relative shrink-0 px-4 pt-3 pb-2")
		.child(header)
		.child(calm::row_rule(Rule::Light))
}

/// A sheet's body: it scrolls inside the sheet once its content is taller
/// than the sheet allows.
pub(crate) fn pane(content: Element) -> Element {
	ScrollView()
		.class("min-h-0 shrink")
		.child(content.class("px-4 py-3"))
}

pub(crate) fn icon_button(label: &str, icon: Icon) -> Element {
	Pressable(label.to_owned())
		.class("size-11 shrink-0 items-center justify-center rounded-lg")
		.class(crate::theme::HOVER_BG_MIST_2)
		.child(icon.draw("size-5", INK_2).test_id("plan-button-icon"))
}

pub(crate) fn quiet_action(label: &str, icon: Icon) -> Element {
	toned_action(label, icon, BALLPOINT)
}

/// A [`quiet_action`] that removes something.
pub(crate) fn quiet_danger(label: &str, icon: Icon) -> Element {
	toned_action(label, icon, crate::theme::CORAL.pen)
}

fn toned_action(label: &str, icon: Icon, tone: leptoskit_skribble::Tone) -> Element {
	Pressable(label.to_owned())
		.class("min-h-11 max-w-full flex-row items-center gap-1.5 rounded-lg px-2")
		.class(crate::theme::HOVER_BG_MIST)
		.child(
			icon.draw("size-4 shrink-0", tone)
				.test_id("plan-button-icon"),
		)
		// A long label wraps on a narrow screen rather than running off it.
		.child(
			Text(label.to_owned())
				.class(BODY)
				.class("min-w-0 shrink text-base font-semibold")
				.class(tone_class("text", tone)),
		)
}

pub(crate) fn column(label: &str, class: &str, right: bool) -> Element {
	View()
		.role(Role::ColumnHeader)
		.class(class)
		.class(if right { "items-end pr-1" } else { "" })
		.child(Text(label.to_owned()).class("text-[0.8125rem] font-bold"))
}

pub(crate) fn chip(
	label: &str,
	accessible_label: String,
	selected: bool,
	badge: Option<Element>,
) -> Element {
	Pressable(accessible_label)
		.aria_pressed(selected)
		.class("min-h-11 max-w-full shrink-0 flex-row items-center justify-center rounded-lg min-[900px]:min-h-9")
		.child(
			View()
				.aria_hidden(true)
				.class("min-h-8 min-w-0 shrink flex-row items-center justify-center gap-1.5 rounded-md border px-2.5 py-1")
				.class(tone_class(
					"border",
					if selected { BALLPOINT } else { CONTROL },
				))
				.class(tone_class("bg", if selected { SELECT } else { PAPER }))
				.class(tone_class("hover:bg", if selected { SELECT } else { MIST }))
				.child(
					Text(label.to_owned())
						.class("min-w-0 shrink text-center text-[0.8125rem]")
						.class(if selected { "font-bold" } else { "font-semibold" })
						.class(tone_class("text", if selected { INK } else { INK_2 })),
				)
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

/// A screen's shape in pencil while its figures arrive. `name` gives the
/// test ids `{name}-pencil` and `{name}-pencil-slow`, which the chrome uses
/// to show nothing for the first 150 ms and to add `slow` only after 1.5 s;
/// hosts without the chrome show both at once. The sketch is named `label`.
pub(crate) fn sketch(name: &str, label: &str, slow: &str, shape: Element) -> Element {
	View()
		.test_id(format!("{name}-pencil"))
		.aria_label(label.to_owned())
		.class("w-full gap-3")
		.child(
			Status(slow.to_owned())
				.test_id(format!("{name}-pencil-slow"))
				.class("text-sm"),
		)
		.child(shape)
}

/// Pencil rows in a list's shape: a name and a figure above a rule.
pub(crate) fn sketch_rows(rows: usize) -> Element {
	let line = "M1 12 Q44 10 99 12";
	View().class("w-full gap-3").children((0..rows).map(|_| {
		View()
			.class("h-12 gap-2")
			.child(
				View()
					.class("flex-row justify-between")
					.child(pencil_mark(line, "h-3 w-1/3"))
					.child(pencil_mark(line, "h-3 w-1/6")),
			)
			.child(pencil_mark(line, "h-3 w-full"))
	}))
}

#[inline]
pub(crate) fn notice(
	message: String,
	progress: Option<Element>,
	action: Option<Element>,
	dismiss: impl Fn() + Send + Sync + 'static,
) -> Element {
	notice_with_art(message, None, progress, action, Box::new(dismiss))
}

#[inline(never)]
pub(crate) fn notice_with_art(
	message: String,
	art: Option<Element>,
	progress: Option<Element>,
	action: Option<Element>,
	dismiss: Box<dyn Fn() + Send + Sync>,
) -> Element {
	View()
		.test_id(NOTICE)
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
						.class(crate::theme::BG_MIST_2)
						.children(art)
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
