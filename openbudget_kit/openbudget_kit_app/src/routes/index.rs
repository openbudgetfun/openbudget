//! The welcome for people who are signed out, and their default personal budget.
use std::sync::LazyLock;

use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::native::vector::Drawing;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::HighlightKind;
use leptoskit_skribble::WiredHighlight;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::budget_picker;
use crate::components::calm;
use crate::components::envelope_demo::envelope_demo;
use crate::components::sketch::HandButton;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Register;
use crate::services::session;
use crate::theme::BODY;
use crate::theme::DISPLAY;
use crate::theme::FUNDED_MARKER;
use crate::theme::GRAPE;
use crate::theme::INK;
use crate::theme::MINT;
use crate::theme::OPENBUDGET;
use crate::theme::paper_ground;

#[cfg(test)]
#[path = "../../tests/entry/flows.rs"]
mod tests;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Home;

static MARK: LazyLock<Drawing> = LazyLock::new(|| {
	Drawing::parse_svg(include_str!("../../../../brand/mark.svg"))
		.expect("the OpenBudget mark is a supported SVG")
});

static MARK_NIGHT: LazyLock<Drawing> = LazyLock::new(|| {
	Drawing::parse_svg(include_str!("../../../../brand/mark-night.svg"))
		.expect("the OpenBudget night mark is a supported SVG")
});

/// The OpenBudget mark, decorative beside the name or title it sits with.
/// Uses the chalk-halo night mark in dark appearance per `docs/branding.md`.
pub(crate) fn brand_mark(size: &str) -> Element {
	View()
		.class("relative shrink-0")
		.class(size)
		.aria_hidden(true)
		.test_id("brand-mark")
		.child(
			Vector(MARK.view_box())
				.drawing(MARK.clone())
				.class("size-full dark:hidden")
				.test_id("brand-mark-light"),
		)
		.child(
			Vector(MARK_NIGHT.view_box())
				.drawing(MARK_NIGHT.clone())
				.class("hidden size-full dark:flex")
				.test_id("brand-mark-dark"),
		)
}

/// A quiet action. Give it `Role::Link` when it leads to another screen.
pub(crate) fn onward(label: &str) -> Element {
	Pressable(label.to_owned())
		.class(BODY)
		.class(
			"min-h-11 min-w-11 max-w-full flex-row items-center gap-1.5 self-center md:self-start",
		)
		.child(
			Text(label.to_owned())
				.class("min-w-0 shrink text-base font-semibold")
				.class(tone_class("text", INK)),
		)
		.child(crate::components::calm::chevron())
}

#[track_caller]
pub(crate) fn entry_title(text: &str) -> Element {
	Heading(1, text)
		.class(DISPLAY)
		.focus_on(calm::on_arrival(text, FocusRequest::new()))
}

/// The welcome headline with its last words on the funded highlighter, the
/// mark of money with a job. The heading is named by the whole sentence and
/// its pieces are hidden, so it is read once.
#[track_caller]
fn marked_title(lead: &str, marked: &str, class: &str) -> Element {
	let sentence = format!("{lead} {marked}");
	let words = |text: &str| Text(text.to_owned()).class(DISPLAY).class(class);
	View()
		.role(Role::Heading)
		.aria_level(1)
		.aria_label(sentence.clone())
		.focus_on(calm::on_arrival(&sentence, FocusRequest::new()))
		.class("flex-row flex-wrap items-end gap-x-3")
		.child(words(lead).aria_hidden(true))
		.child(
			WiredHighlight::builder()
				.theme(OPENBUDGET)
				.kind(HighlightKind::Marker)
				.color(FUNDED_MARKER)
				.seed(19)
				.children(Fragment::new().with(words(marked).class("px-1.5 pb-0.5")))
				.build()
				.aria_hidden(true)
				.test_id("welcome-marked-words"),
		)
}

/// The composition shared by the welcome, sign-in, and registration screens.
///
/// Narrow windows stack the introduction, the main piece, and the actions in
/// one centred column. From the `md` breakpoint the introduction and actions
/// share the left column and the main piece takes the right, the pair centred
/// in the window. The breakpoint resolves against the viewport width on every
/// host, so the same tree adapts in a browser, a popup, and a native window.
pub(crate) fn entry_page(intro: Element, main: Element, actions: Option<Element>) -> Element {
	let main_place = if actions.is_some() {
		"md:col-start-2 md:row-start-1 md:row-span-2 md:self-center"
	} else {
		"md:col-start-2 md:row-start-1"
	};
	let intro_place = if actions.is_some() {
		"md:col-start-1 md:row-start-1 md:self-end"
	} else {
		"md:col-start-1 md:row-start-1"
	};

	ScrollView()
		.class("h-screen w-full shrink-0")
		.class(paper_ground())
		.child(
			View()
				.class(crate::theme::BODY)
				.class(
					"min-h-screen w-full items-center px-3 pb-3 md:justify-center md:px-6 md:py-12 lg:px-12",
				)
				// A form starts at the top of a phone, under its back link, so
				// the keyboard leaves its button in view; the welcome, which
				// has no back link, keeps its breathing room and its centre.
				.class(if actions.is_some() { "justify-center pt-6" } else { "justify-start pt-1" })
				.child(
					View()
						.class(
							"w-full max-w-[440px] gap-4 md:grid md:max-w-[1120px] md:grid-cols-[5fr_6fr] \
						 md:gap-x-12 md:gap-y-8 lg:gap-x-20",
						)
						// A form's title lines up with the top of its card; the
						// welcome's envelopes sit centred beside its words.
						.class(if actions.is_some() { "md:items-center" } else { "md:items-start" })
						.child(intro.class("w-full").class(intro_place))
						.child(
							// A form sits on a sticker card; the welcome's
							// envelopes draw their own.
							if actions.is_some() {
								main
							} else {
								crate::components::sketch::sticker(
									GRAPE,
									81,
									main.class("px-3 pt-5 pb-4 md:px-5 md:py-8 lg:px-8"),
								)
							}
							.class("w-full")
							.class(main_place),
						)
						.children(actions.map(|actions| {
							actions
								.class("w-full")
								.class("md:col-start-1 md:row-start-2 md:self-start")
						})),
				),
		)
}

/// Three stamps and one caption. The introduction can be narrower on a
/// split-screen tablet than on a phone, so only the current step is named.
pub(crate) fn step_ribbon(number: usize, names: [&str; 3]) -> Element {
	let current = names
		.get(number.saturating_sub(1))
		.copied()
		.unwrap_or_default();
	let progress = En.auth_step_progress(number as i64, 3);
	let mut row = View()
		.class("flex-row items-center gap-1")
		.aria_hidden(true);
	for step in 1..=3 {
		if step > 1 {
			row = row.child(View().class("h-0.5 w-3 lg:w-5").class(tone_class(
				"bg",
				if step <= number {
					MINT.pen
				} else {
					crate::theme::CONTROL
				},
			)));
		}
		let (pen, fill, words) = if step < number {
			(MINT.pen, MINT.wash, MINT.pen)
		} else if step == number {
			(GRAPE.pen, GRAPE.pen, OPENBUDGET.on(GRAPE.pen))
		} else {
			(GRAPE.pen, GRAPE.wash, INK)
		};
		let stamp = Ink::outline(
			InkShape::Ellipse,
			Canvas::new(32.0, 32.0).inset(2.0),
			step as i64,
			OPENBUDGET,
		)
		.outlined(pen)
		.filled(FillStyle::Solid, fill);
		let mark = if step < number {
			crate::components::ledger_icons::Icon::Check.draw("size-4", words)
		} else {
			Text(step.to_string())
				.class(crate::theme::FIGURES)
				.class("text-sm")
				.class(tone_class("text", words))
		};
		row = row.child(
			View()
				.class("relative size-8 items-center justify-center")
				.child(layer(&stamp.drawing()))
				.child(mark),
		);
	}
	View()
		.role(Role::Group)
		.aria_label(format!("{progress}: {current}"))
		.test_id("entry-steps")
		.class("flex-row items-center gap-3")
		.child(row)
		.child(
			View()
				.aria_hidden(true)
				.class("min-w-0 flex-1")
				.child(
					Text(progress)
						.class("text-sm")
						.class(tone_class("text", crate::theme::INK_2)),
				)
				.child(Text(current.to_owned()).class("text-base font-bold")),
		)
}

/// Three little envelopes beside a sign-in or sign-up form, each a sticker in
/// its own hue: a reminder of what is waiting inside. Wide windows only.
pub(crate) fn entry_doodle() -> Element {
	let envelope = |hue: crate::theme::Hue, seed: i64, name: &str, state: &str| {
		crate::components::sketch::sticker(
			hue,
			seed,
			View()
				.class("gap-0.5 px-3 py-2")
				.child(Text(name.to_owned()).class("text-base font-bold"))
				.child(
					Text(state.to_owned())
						.class("text-sm")
						.class(leptoskit_skribble::ink::tone_class("text", hue.pen)),
				),
		)
	};
	View()
		.class("hidden flex-row flex-wrap gap-3 pt-2 md:flex")
		.aria_hidden(true)
		.child(envelope(crate::theme::MINT, 91, "Rent", "Paid"))
		.child(envelope(crate::theme::SUN, 93, "Holiday", "Saving up"))
		.child(envelope(crate::theme::PINK, 95, "Fun", "Ready to spend"))
}

/// The mark and name that open the welcome.
fn masthead() -> Element {
	View()
		.class("flex-row items-center gap-2.5")
		.child(brand_mark("size-8 md:size-10"))
		.child(
			Text(En.app_title())
				.class(DISPLAY)
				.class("text-xl md:text-2xl"),
		)
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return calm::disabled_reason(session::unavailable_message())
			.role(Role::Alert)
			.class("p-6");
	};

	if session.is_signed_in() {
		return budget_picker::page(session, navigation, true);
	}

	let to_login = navigation.clone();
	let to_register = navigation.clone();
	let intro = View()
		.class("gap-2 md:gap-4")
		.child(masthead())
		.child(marked_title(
			"Give your money",
			"a job.",
			"text-[1.875rem] leading-[2.25rem] md:text-[2rem] md:leading-[2.5rem] lg:text-[2.75rem] lg:leading-[3.25rem] xl:text-[3.5rem] xl:leading-[4.25rem]",
		))
		.child(Text(En.home_practice_payday()).class("text-base md:text-lg lg:text-xl"));
	let actions = View()
		.class("gap-1")
		.child(
			crate::components::sketch::lifted(
				HandButton::builder()
					.label("Create account")
					.theme(OPENBUDGET)
					.variant(ButtonVariant::Primary)
					.class(format!("{BODY} min-h-11 md:px-10"))
					.on_press(move || to_register.navigate(Register))
					.build()
					.test_id("primary-action"),
				"w-full md:w-auto md:self-start",
			),
		)
		.child(
			onward("I already have an account")
				.role(Role::Link)
				.on_press(move || to_login.navigate(Login)),
		);

	entry_page(intro, envelope_demo(), Some(actions))
}
