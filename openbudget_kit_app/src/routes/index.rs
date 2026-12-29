//! The welcome for people who are signed out, and their default personal budget.
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::HighlightKind;
use leptoskit_skribble::WiredHighlight;

use crate::components::budget_picker;
use crate::components::calm;
use crate::components::envelope_demo::envelope_demo;
use crate::components::nest::Reaction;
use crate::components::nest::lockup;
use crate::components::nest::wordmark;
use crate::components::sketch::HandButton;
use crate::components::welcome_word::welcome_word;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Register;
use crate::services::session;
use crate::theme::BODY;
use crate::theme::DISPLAY;
use crate::theme::FUNDED_MARKER;
use crate::theme::OPENBUDGET;
use crate::theme::paper_ground;

#[cfg(test)]
#[path = "../../tests/entry/flows.rs"]
mod tests;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Home;

/// A quiet action with a decorative chevron. Give it `Role::Link` when
/// it leads to another screen.
pub(crate) fn onward(label: &str) -> Element {
	Pressable(label.to_owned())
		.class(BODY)
		.class("min-h-11 min-w-11 max-w-full flex-row items-center gap-1.5 self-center md:self-start")
		.child(
			Text(label.to_owned())
				.class("min-w-0 shrink text-center text-base max-[360px]:text-sm"),
		)
		.child(crate::components::calm::chevron())
}

#[track_caller]
pub(crate) fn entry_title(text: &str) -> Element {
	Heading(1, text)
		.class(DISPLAY)
		.focus_on(calm::on_arrival(text, FocusRequest::new()))
}

/// The logo and name over the heading, as on the welcome. A phone has no
/// height to spare above a form, so there the way back shares their row.
#[track_caller]
pub(crate) fn branded_title(back: Option<Element>, text: &str, large: &str) -> Element {
	View()
		.class("gap-2 md:gap-4")
		.child(
			View()
				.class("flex-row items-center justify-between md:flex-col md:items-start md:gap-4")
				.children(back)
				.child(lockup()),
		)
		.child(
			entry_title(text)
				.class("text-3xl max-[360px]:text-2xl md:text-4xl")
				.class(large)
				.class(crate::theme::LARGE_LEADING),
		)
}

/// The welcome headline with its last words on the funded highlighter, the
/// mark of money with a job. The heading is named by the whole sentence and
/// its pieces are hidden, so it is read once.
#[track_caller]
fn marked_title(lead: &str, marked: &str, class: &str) -> Element {
	let sentence = format!("{lead} money {marked}");
	let words = |text: &str| Text(text.to_owned()).class(DISPLAY).class(class);
	// Two lines at every width: the lead and the changing currency code,
	// then the marked words.
	View()
		.role(Role::Heading)
		.aria_level(1)
		.aria_label(sentence.clone())
		.focus_on(calm::on_arrival(&sentence, FocusRequest::new()))
		.class("items-start")
		.child(
			View()
				.class("flex-row items-end gap-x-3")
				.aria_hidden(true)
				.child(words(lead))
				.child(
					// The bold face sits higher on its line than the regular
					// one: lowered, the two share a baseline.
					View()
						.class("-mb-1 lg:-mb-1.5 xl:-mb-2")
						.child(welcome_word(&format!(
							"font-[var(--display)] {class} {}",
							leptoskit_skribble::ink::tone_class("text", crate::theme::GRAPE.pen)
						))),
				),
		)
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
	entry_page_in(crate::theme::GRAPE, intro, main, actions)
}

/// As [`entry_page`], with the form's card in `hue`.
pub(crate) fn entry_page_in(
	hue: crate::theme::Hue,
	intro: Element,
	main: Element,
	actions: Option<Element>,
) -> Element {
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
				.class("min-h-screen w-full items-center px-3 pb-3 md:justify-center md:px-12 md:py-12")
				// A form starts at the top of a phone, under its back link, so
				// the keyboard leaves its button in view; the welcome, which
				// has no back link, keeps its breathing room and its centre.
				.class(if actions.is_some() { "justify-center pt-6" } else { "justify-start pt-1" })
				.child(
					View()
						.class(
							"w-full max-w-[440px] md:grid md:max-w-[1120px] md:grid-cols-[5fr_6fr] \
						 md:gap-x-12 md:gap-y-8 lg:gap-x-20",
						)
						// On a phone a form's card sits close under its title, so
						// its button stays in view above the keyboard.
						.class(if actions.is_some() { "gap-4" } else { "gap-2" })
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
								crate::components::sketch::long_sticker(
									hue,
									81,
									main.class("px-5 py-8 md:px-8 md:py-12"),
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

/// Where a three-step form is: "Step 2 of 3" over three numbered tiles
/// joined by a line, the steps done ticked in mint and the current one
/// filled in grape, so the way to the end is drawn, not only counted.
pub(crate) fn step_ribbon(number: usize, names: [&str; 3]) -> Element {
	use leptoskit_skribble::ink::tone_class;
	let current = names.get(number.saturating_sub(1)).copied().unwrap_or_default();
	let mut row = View().class("flex-row items-center gap-2").aria_hidden(true);
	for (index, name) in names.iter().enumerate() {
		let step = index + 1;
		let (hue, mark) = if step < number {
			(crate::theme::MINT, "✓".to_owned())
		} else {
			(crate::theme::GRAPE, step.to_string())
		};
		let tile = View()
			.class("size-7 shrink-0 items-center justify-center rounded-lg border-2")
			.class(tone_class("border", hue.pen))
			.class(tone_class("bg", if step == number { hue.fill } else { hue.wash }))
			.child(
				Text(mark)
					.class(crate::theme::FIGURES)
					.class("text-sm")
					.class(tone_class("text", if step == number { crate::theme::PAPER } else { hue.pen })),
			);
		if index > 0 {
			row = row.child(
				View()
					.class("h-0.5 w-4 shrink-0 md:w-6")
					.class(tone_class("bg", if step <= number { crate::theme::MINT.pen } else { crate::theme::INK_3 })),
			);
		}
		row = row.child(
			View()
				.class("flex-row items-center gap-1.5")
				.child(tile)
				.child(
					Text((*name).to_owned())
						.class("text-sm")
						// A phone has room for the current step's name only.
						.class(if step == number { "font-bold" } else { "max-[599px]:hidden" })
						.class(tone_class("text", if step == number { crate::theme::INK } else { crate::theme::INK_2 })),
				),
		);
	}
	View()
		.role(Role::Group)
		.aria_label(format!("Step {number} of 3: {current}"))
		.test_id("entry-steps")
		.class("gap-2")
		.child(Text(format!("Step {number} of 3")).class("text-sm font-bold"))
		.child(row)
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

/// The mark and name that open the welcome. The waving mark needs room for
/// its paw and ears, so its box is a quarter larger than the logo inside it
/// and the name sits on the logo's baseline.
fn masthead() -> Element {
	View()
		.class("flex-row items-end")
		.child(
			Reaction::Hello
				.show("-ml-[5px] size-[50px] md:-ml-[7px] md:size-[70px]")
				.test_id("brand-mark"),
		)
		.child(wordmark(
			"-ml-[5px] mb-0.5 h-10 w-[166px] md:-ml-[7px] md:mb-[3px] md:h-14 md:w-[232px]",
		))
}

/// The welcome screen for people who are signed out, or the session error
/// banner when no session could be initialized.
///
/// Kept separate from [`Page`] so Wasm code splitting can render signed-out `/`
/// in the initial entry chunk without linking `budget_picker`.
pub(crate) fn signed_out_page(navigation: &Navigation) -> Element {
	if session::current().is_none() {
		return calm::disabled_reason(session::unavailable_message())
			.role(Role::Alert)
			.class("p-6");
	}

	let to_login = navigation.clone();
	let to_register = navigation.clone();
	let intro = View()
		.class("gap-2 md:gap-4")
		.child(masthead())
		.child(marked_title(
			"Give your",
			"a job.",
			"text-[1.875rem] leading-[2.625rem] md:text-[2rem] md:leading-[2.75rem] lg:text-[2.75rem] lg:leading-[3.75rem] xl:text-[3.5rem] xl:leading-[4.75rem]",
		))
		.child(
			Text(
				"Split what you earn into envelopes until nothing is left over, so you always \
				 know what your money is for.",
			)
			.class("text-base md:text-lg lg:text-xl"),
		);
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

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	if let Some(session) = session::current().filter(session::Session::is_signed_in) {
		return budget_picker::page(session, navigation, true);
	}

	signed_out_page(navigation)
}
