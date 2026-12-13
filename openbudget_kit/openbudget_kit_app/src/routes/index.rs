//! The welcome for people who are signed out, and their default personal budget.
use std::sync::LazyLock;

use leptoskit::native::Color;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::native::vector::Affine;
use leptoskit::native::vector::Drawing;
use leptoskit::native::vector::LineJoin;
use leptoskit::native::vector::PathData;
use leptoskit::native::vector::Stroke;
use leptoskit::native::vector::StrokeScaling;
use leptoskit::native::vector::VectorPath;
use leptoskit::native::vector::ViewBox;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::HighlightKind;
use leptoskit_skribble::WiredHighlight;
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
use crate::theme::OPENBUDGET;
use crate::theme::paper_ground;

#[cfg(test)]
#[path = "../../tests/entry/flows.rs"]
mod tests;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Home;

/// Builds the OpenBudget mark directly so the SVG XML parser (`roxmltree` via
/// `leptoskit/svg`) is not linked into the client bundle. Matches
/// `brand/mark.svg` and `brand/mark-night.svg` path-for-path.
fn build_mark(ink: Color, halo: Option<Color>) -> Drawing {
	const TEAL: Color = Color::rgba(0, 194, 168, 255);
	const LINING: Color = Color::rgba(255, 209, 228, 255);
	const COIN_GOLD: Color = Color::rgba(255, 196, 0, 255);
	const POCKET_PINK: Color = Color::rgba(255, 61, 139, 255);

	let view_box = ViewBox::new(0.0, 0.0, 128.0, 128.0).expect("valid mark viewBox");
	let pocket = PathData::parse(
		"M12.5 60.5C36 59 86 60.5 111.5 59.2Q115.6 59.1 115.4 63.3C114.8 77 115.6 95 115 109.2Q114.8 114.3 109.7 114.2C84 114.9 40 113.6 14.4 114.6Q9.4 114.7 9.5 109.6C9.9 95 8.9 77 9.3 64.4Q9.4 60.6 12.5 60.5Z",
	)
	.expect("valid mark pocket path");
	let pocket_shadow = pocket.transform(Affine::translate(4.5, 5.0));
	let flap = PathData::parse(
		"M10.2 60.4C26 47 45 27 61.2 8.6Q62.6 7.4 64 8.6C80 26 97 46 114.4 59.4Z",
	)
	.expect("valid mark flap path");
	let coin = PathData::parse(
		"M62.6 21.4C77 21.6 87.4 32.8 87 47C86.6 60.6 75.6 71.8 61.6 71.6C47.6 71.4 36.8 60.4 37.1 46.4C37.4 32.4 48.4 21.2 62.6 21.4Z",
	)
	.expect("valid mark coin path");
	let coin_ring = PathData::parse(
		"M62.3 30.2C71.6 30.4 78.4 37.6 78.2 46.8C78 55.8 70.8 63 61.8 62.8C52.8 62.6 45.8 55.4 46 46.4C46.2 37.4 53.2 30 62.3 30.2Z",
	)
	.expect("valid mark coin ring path");
	let fold = PathData::parse(
		"M11.8 112.6C28 103 45 92.5 62.3 82.8C79 92 96 102.6 113 112.4",
	)
	.expect("valid mark fold path");

	let round_stroke = |color: Color, width: f32| {
		Stroke::new(color, width)
			.expect("valid stroke width")
			.join(LineJoin::Round)
			.scaling(StrokeScaling::Drawing)
	};
	let miter_stroke = |color: Color, width: f32| {
		Stroke::new(color, width)
			.expect("valid stroke width")
			.scaling(StrokeScaling::Drawing)
	};

	let mut drawing = Drawing::new(view_box);
	if let Some(chalk) = halo {
		let halo_stroke = round_stroke(chalk, 12.0);
		for data in [&pocket_shadow, &flap, &coin, &pocket] {
			drawing.push(
				VectorPath::new(data.clone())
					.fill(chalk)
					.stroke(halo_stroke.clone()),
			);
		}
	}

	drawing
		.path(VectorPath::new(pocket_shadow).fill(TEAL))
		.path(
			VectorPath::new(flap)
				.fill(LINING)
				.stroke(round_stroke(ink, 5.0)),
		)
		.path(
			VectorPath::new(coin)
				.fill(COIN_GOLD)
				.stroke(miter_stroke(ink, 5.0)),
		)
		.path(VectorPath::new(coin_ring).stroke(miter_stroke(ink, 3.2)))
		.path(
			VectorPath::new(pocket)
				.fill(POCKET_PINK)
				.stroke(round_stroke(ink, 5.0)),
		)
		.path(
			VectorPath::new(fold).stroke(
				Stroke::new(ink, 4.5)
					.expect("valid stroke width")
					.round()
					.scaling(StrokeScaling::Drawing),
			),
		)
}

static MARK: LazyLock<Drawing> =
	LazyLock::new(|| build_mark(Color::rgba(21, 19, 29, 255), None));

static MARK_NIGHT: LazyLock<Drawing> = LazyLock::new(|| {
	build_mark(
		Color::rgba(26, 18, 51, 255),
		Some(Color::rgba(255, 246, 229, 255)),
	)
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
				.class("size-full")
				.test_id("brand-mark-light"),
		)
		.child(
			Vector(MARK_NIGHT.view_box())
				.drawing(MARK_NIGHT.clone())
				.class("size-full")
				.test_id("brand-mark-dark"),
		)
}

/// A quiet action that leads to another screen. The chevron is drawn for
/// sight only, so the accessible name is the label alone.
/// A quiet way on: a link where it leads to another screen (give it
/// `Role::Link`), a button where it acts here.
pub(crate) fn onward(label: &str) -> Element {
	Pressable(label.to_owned())
		.class(BODY)
		.class("min-h-11 min-w-11 flex-row items-center gap-1.5 self-center md:self-start")
		.child(Text(label.to_owned()).class("text-base"))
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
				.class("min-h-screen w-full items-center px-3 pb-3 md:justify-center md:px-12 md:py-12")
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
									crate::theme::GRAPE,
									81,
									main.class("px-3 pt-5 pb-4 md:px-8 md:py-8"),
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
			"Give your money",
			"a job.",
			"text-[1.875rem] leading-[2.25rem] md:text-[2rem] md:leading-[2.5rem] lg:text-[2.75rem] lg:leading-[3.25rem] xl:text-[3.5rem] xl:leading-[4.25rem]",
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
