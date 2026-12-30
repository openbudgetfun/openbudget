//! Unframed page structure and rows for the paper interface.
use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Reveal;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::prelude::*;
use leptoskit_skribble::HighlightKind;
use leptoskit_skribble::WiredDivider;
use leptoskit_skribble::WiredHighlight;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;

use crate::components::ledger_icons::Icon;
use crate::navigation::return_to;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::theme::BG_CONTROL;
use crate::theme::BG_PAPER;
use crate::theme::BG_RULE;
use crate::theme::BODY;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::FUNDED_PEN;
use crate::theme::HOVER_BG_MIST;
use crate::theme::INK;
use crate::theme::INK_3;
use crate::theme::MoneyState;
use crate::theme::OPENBUDGET;
use crate::theme::TEXT_BALLPOINT;
use crate::theme::TEXT_FUNDED_PEN;
use crate::theme::TEXT_INK_2;
use crate::theme::TEXT_INK_3;

/// How heavy a ruled line is: quiet between rows, firmer around totals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
	/// The hairline between rows.
	Light,
	/// The stronger line above and below a total.
	Strong,
}

/// A ruled line across the column: a one-point view filled with the rule's
/// colour.
///
/// Rules are fills, not `border-b`. The Android, iOS and macOS hosts paint
/// only a border on all four sides and drop a one-sided one, so a bottom
/// border vanishes there; every host paints a background.
pub(crate) fn rule(weight: Rule) -> Element {
	rule_fill(weight).class("h-px w-full")
}

fn rule_fill(weight: Rule) -> Element {
	let class = match weight {
		Rule::Light => BG_RULE,
		Rule::Strong => BG_CONTROL,
	};
	View()
		.aria_hidden(true)
		.class("shrink-0")
		.class(class)
}

/// A rule along the trailing edge of a navigation column.
pub(crate) fn column_rule(weight: Rule) -> Element {
	rule_fill(weight).class("absolute top-0 right-0 bottom-0 w-px")
}

/// A rule along the bottom edge of the row it is added to, laid over the
/// row's padding so the row keeps its height.
pub(crate) fn row_rule(weight: Rule) -> Element {
	rule(weight).class("absolute bottom-0 left-0")
}

/// The size of a line of text that must stay on one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
	/// Captions, statuses and table metadata.
	Small,
	/// Table cells, names and amounts.
	Body,
}

impl Line {
	fn classes(self) -> (&'static str, &'static str) {
		match self {
			Self::Small => ("text-[0.8125rem] leading-4", "h-4"),
			Self::Body => ("text-sm leading-5", "h-5"),
		}
	}
}

/// Text that stays on one line on every host, cut at its end and never
/// part-way through a glyph.
///
/// The web draws an ellipsis. The native hosts ignore `truncate` and wrap a
/// label at word boundaries; a label squeezed shorter than its lines is
/// drawn centred, which cuts both lines in half. So the label keeps the
/// height of all its lines and sits at the top of a frame exactly one line
/// tall that clips the rest: a long name shows its first words, never half
/// a line. The full text stays the label's accessible name.
///
/// `style` dresses the text (face, weight, colour, alignment); classes added
/// to the returned frame place it (`flex-1`, `items-end`).
pub(crate) fn one_line(text: impl Into<String>, size: Line, style: &str) -> Element {
	let (text_classes, height) = size.classes();
	View()
		.class("min-w-0 shrink overflow-hidden justify-start")
		.class(height)
		.child(
			Text(text.into())
				.class("max-w-full shrink-0 truncate")
				.class(text_classes)
				.class(style),
		)
}

/// A name or an amount on one line, cut at its end. As [`one_line`] at [`Line::Body`], in
/// a frame as tall as a line of the reader's text: a fixed one cuts larger
/// letters in half on a phone. Padding belongs on the returned frame: in
/// `style` it would open a gap for the unseen letter that sets the height.
pub(crate) fn name_line(name: &str, style: &str) -> Element {
	let line = |text: &str| {
		Text(text.to_owned())
			.class("text-sm leading-5")
			.class(style)
	};
	View()
		.class("min-w-0 shrink flex-row items-start overflow-hidden")
		.child(line("x").aria_hidden(true).class("w-0 overflow-hidden"))
		// Lines after the first take no room, and are clipped.
		.child(line(name).class("-mb-96 min-w-0 shrink truncate"))
}

/// Escape pressed anywhere inside `content` closes what `close` closes and
/// sends focus back to `opener`, the control that opened it. `close` says
/// whether anything was open, so an Escape with nothing to close is left for
/// the page.
pub(crate) fn closes_on_escape(
	content: Element,
	opener: Option<FocusRequest>,
	close: impl Fn() -> bool + Send + Sync + 'static,
) -> Element {
	content.on_key(move |key| {
		let plain = !(key.ctrl || key.alt || key.meta || key.shift);
		if key.key != "Escape" || !plain || !close() {
			return EventOutcome::Unhandled;
		}
		if let Some(opener) = opener {
			opener.request();
		}
		EventOutcome::Handled
	})
}

/// A quiet action with a 44-point touch target and unmistakable ballpoint
/// interactive affordance. Its padding bleeds into the margin, so its words
/// line up with the text around it while the hover wash keeps its room.
pub(crate) fn action(label: impl Into<String>) -> Element {
	let label = label.into();
	Pressable(label.clone())
		.class(BODY)
		.class("-mx-2 min-h-11 min-w-11 justify-center rounded-lg px-2")
		.class(HOVER_BG_MIST)
		.child(
			Text(label)
				.class("text-base font-semibold")
				.class(TEXT_BALLPOINT),
		)
}

/// A quiet action that removes or closes something, in the danger red, so
/// it never looks like the harmless actions beside it.
pub(crate) fn danger_action(label: impl Into<String>) -> Element {
	let label = label.into();
	Pressable(label.clone())
		.class(BODY)
		.class("-mx-2 min-h-11 min-w-11 justify-center self-start rounded-lg px-2")
		.class(HOVER_BG_MIST)
		.child(
			Text(label)
				.class("text-base font-semibold")
				.class(tone_class("text", crate::theme::CORAL.pen)),
		)
}

/// A destructive action drawn as a button: a coral outline and label on
/// paper, for the one place a page's main action removes something.
pub(crate) fn danger_button(label: impl Into<String>) -> Element {
	let label = label.into();
	Pressable(label.clone())
		.class(BODY)
		.class("min-h-11 min-w-11 justify-center self-start rounded-lg border-2 px-4")
		.class(tone_class("border", crate::theme::CORAL.pen))
		.class(crate::theme::BG_PAPER)
		.child(
			Text(label)
				.class("text-base font-bold")
				.class(tone_class("text", crate::theme::CORAL.pen)),
		)
}

/// Numbered steps, each with an icon in its hue: what happens after an
/// empty page's first action. With `row`, a row on wide screens; stacked
/// on a phone and always in a narrow sheet.
pub(crate) fn steps(items: &[(Icon, crate::theme::Hue, &str, &str)], row: bool) -> Element {
	View()
		.role(Role::List)
		.class("w-full gap-3")
		.class(if row { "min-[900px]:flex-row" } else { "" })
		.children(items.iter().enumerate().map(|(index, (icon, hue, title, body))| {
			let (fill, ink) = hue.badge();
			View()
				.role(Role::ListItem)
				.class("min-w-0 flex-row items-start gap-3")
				.class(if row { "min-[900px]:flex-1" } else { "" })
				.child(
					View()
						.aria_hidden(true)
						.class("size-9 shrink-0 items-center justify-center rounded-lg")
						.class(tone_class("bg", fill))
						.child(icon.draw("size-5", ink)),
				)
				.child(
					View()
						.class("min-w-0 flex-1 gap-0.5")
						.child(Text(format!("{}. {title}", index + 1)).class("text-base font-semibold"))
						.child(Text((*body).to_owned()).class("text-sm").class(crate::theme::TEXT_INK_2)),
				)
		}))
}

/// A quiet action that ends in a drawn chevron, for one that opens more:
/// "Open model page" and the chevron after it.
pub(crate) fn forward_action(label: impl Into<String>) -> Element {
	let label = label.into();
	Pressable(label.clone())
		.class(BODY)
		.class("min-h-11 min-w-11 flex-row items-center gap-0.5")
		.child(Text(label).class("min-w-0 shrink text-base"))
		.child(Icon::Right.draw("size-4", INK).test_id("plan-button-icon"))
}

/// A quiet action that leads with a drawn chevron back to `label`, named
/// "Back to `label`" so a screen reader says where it goes.
pub(crate) fn back_action(label: &str) -> Element {
	Pressable(format!("Back to {label}"))
		.class(BODY)
		.class("min-h-11 min-w-11 flex-row items-center gap-0.5")
		.child(Icon::Left.draw("size-5", INK).test_id("plan-button-icon"))
		.child(Text(label.to_owned()).class("min-w-0 shrink text-base"))
}

/// The drawn chevron at the end of a row that leads on. It is decoration:
/// the row carries the name.
pub(crate) fn chevron() -> Element {
	Icon::Right
		.draw("size-5 shrink-0", INK_3)
		.test_id("plan-button-icon")
}

/// A ruled navigation row with an accessible name independent of its chevron.
pub(crate) fn navigation_row(label: impl Into<String>) -> Element {
	let label = label.into();
	Pressable(label.clone())
		.class(BODY)
		.class("min-h-11 flex-row items-center justify-between py-2")
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(Text(label).class("min-w-0 flex-1 text-base"))
		.child(chevron())
}

/// Return to a typed parent, preserving the router's return policy.
pub(crate) fn back(navigation: &Navigation, label: &str, parent: impl Into<Route>) -> Element {
	let navigation = navigation.clone();
	let parent = parent.into();
	back_action(label).on_press(move || return_to(&navigation, parent.clone()))
}

thread_local! {
	/// The page most recently reached. It outlives builds, so a page that
	/// briefly renders without its title (while loading, or while a chooser
	/// replaces its content) does not count as reached again.
	static REACHED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Requests `focus` once when the page named `key` is reached, so keyboard
/// and screen-reader users start at the top of the new page rather than on
/// the control that led there. Rebuilds of the same page leave focus where
/// the person put it.
pub(crate) fn on_arrival(key: &str, focus: FocusRequest) -> FocusRequest {
	let arrived = REACHED.with_borrow_mut(|reached| {
		if reached == key {
			return false;
		}
		key.clone_into(reached);
		true
	});
	if arrived {
		focus.request();
	}
	focus
}

/// `element`, given focus and scrolled into view once each time the part
/// of the page that holds it comes into view, such as a confirmation that
/// replaces a form: keyboard and screen-reader users land on it, and a
/// native scroll view the longer form had scrolled does not leave it out
/// of sight. While it stays in view, rebuilds leave focus and scrolling
/// where the person put them.
#[track_caller]
pub(crate) fn arrives(element: Element) -> Element {
	let focus = FocusRequest::new();
	let reveal = Reveal::new();
	let shown = remember(|| false);
	if !shown.get_untracked() {
		shown.set(true);
		focus.request();
		reveal.request();
	}
	element
		.focus_on(focus)
		.reveal_on(reveal, ScrollAlign::Nearest)
}

/// A page title that takes focus when the page is reached. Hosts give a
/// heading that is asked for focus a `-1` tab index, so it stays out of the
/// Tab order.
#[track_caller]
pub(crate) fn title(text: &str) -> Element {
	title_in(text, crate::theme::PINK)
}

/// A page title with its section's squiggle in `hue` under it.
#[track_caller]
pub(crate) fn title_in(text: &str, hue: crate::theme::Hue) -> Element {
	with_squiggle(
		Heading(1, text)
			.class(DISPLAY)
			.class(crate::theme::TITLE)
			.focus_on(on_arrival(text, FocusRequest::new())),
		hue,
	)
}

/// A page heading with its section's squiggle under it.
pub(crate) fn with_squiggle(heading: Element, hue: crate::theme::Hue) -> Element {
	View()
		.class("min-w-0 gap-1 pb-1")
		.child(heading)
		.child(squiggle(hue.pen))
}

/// A short wavy line drawn by hand under a page title, in `pen`.
pub(crate) fn squiggle(pen: leptoskit_skribble::Tone) -> Element {
	use leptoskit_skribble::InkDrawing;
	use leptoskit_skribble::skribble_core::InkScaling;
	let mut drawing = InkDrawing::new(64.0, 10.0, InkScaling::Stretch);
	drawing.push_stroke(
		"M2 6 Q7 1.5 12 5.5 Q17 9.5 22 5.2 Q27 1 32 5.4 Q37 9.6 42 5.3 Q47 1.2 52 5.6 Q57 9.2 62 4.6"
			.into(),
		pen,
		2.4,
	);
	View()
		.class("relative h-2.5 w-16")
		.aria_hidden(true)
		.child(leptoskit_skribble::ink::layer(&drawing))
}

/// A sheet's title. It takes focus once each time the sheet opens, so
/// keyboard and screen-reader users start inside the sheet, and then leaves
/// focus where the person puts it.
///
/// It stays out of [`on_arrival`], which follows one page at a time: a sheet
/// over a page would build two arrivals in every build, each taking focus
/// back from the other and rebuilding the screen again, so Tab could never
/// leave the sheet's title.
///
/// It shares a row with the sheet's close control. It fills the space the
/// control leaves and wraps inside it. Without that, a browser lays a heading
/// out at its one-line width, and nothing in a web row shrinks unless it says
/// so: a long title on a phone pushed past the sheet, and taking focus slid
/// the sheet's content sideways after it. A zero basis rather than a plain
/// `shrink` keeps native layout from measuring the title at exactly its
/// one-line width and breaking it onto a second line by a rounding error.
#[track_caller]
pub(crate) fn sheet_title(text: &str) -> Element {
	arrives(
		Heading(1, text)
			.class(DISPLAY)
			.class(crate::theme::SHEET_TITLE)
			.class("min-w-0 flex-1"),
	)
}

/// The top of every page: the way back, when there is one, then the title
/// with its squiggle. Every page draws it the same way, so the back link
/// and the title sit at the same height and the same distance apart on
/// Settings, Taxes, Receipts and the pages under them.
pub(crate) fn page_head(back: Option<Element>, title: Element) -> Element {
	// A phone keeps the way back close to the title, so the page's own
	// content starts higher.
	View()
		.class("w-full items-start gap-1 min-[600px]:gap-4")
		.children(back)
		.child(title)
}

/// A scrollable page with the standard width, spacing and title.
pub(crate) fn page(
	back: Option<Element>,
	eyebrow: Option<&str>,
	title: &str,
	content: Element,
) -> Element {
	ScrollView().class("h-screen w-full shrink-0").child(
		column("max-w-md")
			.class("gap-4")
			.children(eyebrow.map(|label| Text(label.to_owned()).class("text-base")))
			.child(page_head(back, self::title(title)))
			.child(content),
	)
}

/// A page's column inside its scroll view, no wider than `max_width`. On a
/// phone or tablet it centres itself; from 900 points, where the sidebar
/// sits beside it, it starts at the same left edge on every page, as an
/// admin screen's content does.
pub(crate) fn column(max_width: &str) -> Element {
	View()
		.class("w-full self-center pt-4 pb-8 min-[600px]:pt-8 min-[900px]:self-start")
		.class(max_width)
		.class(crate::theme::GUTTER)
}

/// A section title one step below the page title.
pub(crate) fn section_heading(label: &str) -> Element {
	Heading(2, label).class(DISPLAY).class("text-xl")
}

/// The one headline figure on a screen: unframed, because a drawn box means
/// "press this", with a light ballpoint swipe behind its label, the mark a
/// hand leaves on what matters, and an ink rule beneath. Long figures step
/// down a size so they stay on one line on a phone.
pub(crate) fn headline(label: &str, figure: &str) -> Element {
	// The label is a quiet heading: a marker stroke behind it read as a
	// text selection, and the figure under it is what the eye should find.
	let marked = Heading(2, label)
		.class("self-start text-base")
		.class(DISPLAY)
		.class(crate::theme::TEXT_INK_2);
	headline_parts(
		marked,
		Text(figure.to_owned())
			.class(FIGURES)
			.class(headline_size(figure))
			.class(crate::theme::LARGE_LEADING),
	)
}

/// A headline money figure set on the highlighter of its state, with the
/// state's mark beside it: Ready to assign on Plan. At zero, `finished`
/// says in the funded pen that every unit has a job.
/// A headline amount on the marker of its state. Its figure is read as one
/// `phrase` that says the state in words, so the colour and icon are never
/// the only way to tell it.
pub(crate) fn money_headline(
	label: &str,
	figure: &str,
	state: MoneyState,
	finished: Option<String>,
	phrase: String,
) -> Element {
	let figure = money_marker(state, figure, headline_size(figure), "size-6", 23);
	let figure = match finished {
		Some(line) => {
			View()
				.class("flex-row flex-wrap items-center gap-x-3 gap-y-1")
				.child(figure)
				.child(
					View()
						.test_id("every-unit-has-a-job")
						.class("flex-row items-center gap-1")
						.child(Icon::Check.draw("size-5", FUNDED_PEN))
						.child(
							Text(line)
								.class("text-base font-bold")
								.class(TEXT_FUNDED_PEN),
						),
				)
		}
		None => figure.class("self-start"),
	};
	let figure = spoken(View().role(Role::Group).child(figure), phrase);
	headline_parts(Heading(2, label).class("text-base").class(DISPLAY), figure)
}

fn headline_size(figure: &str) -> &'static str {
	match figure.chars().count() {
		0..=12 => "text-[2rem]",
		13..=16 => "text-2xl",
		17..=22 => "text-lg",
		_ => "text-sm",
	}
}

fn headline_parts(label: Element, figure: Element) -> Element {
	View().class("gap-1").child(label).child(figure).child(
		WiredDivider::builder()
			.theme(OPENBUDGET)
			.seed(24)
			.class("h-2")
			.build()
			.aria_hidden(true),
	)
}

/// A money figure on the highlighter of its state, led by the state's mark:
/// a tick when funded, an arrow when it needs money, a warning when
/// overspent and nothing when there is nothing left. The figure is drawn in
/// the ink that reads on the highlighter, so the colour is never the only
/// signal.
pub(crate) fn money_marker(
	state: MoneyState,
	figure: &str,
	size: &str,
	icon_size: &str,
	seed: i64,
) -> Element {
	marker_with(state, figure, size, icon_size, seed, true)
}

/// A money figure on its state's highlighter with no tick: money that is
/// there but has no job yet, such as Ready to assign above zero. The tick
/// means "done", which money still waiting to be given a job is not.
pub(crate) fn money_marker_unticked(
	state: MoneyState,
	figure: &str,
	size: &str,
	icon_size: &str,
	seed: i64,
) -> Element {
	marker_with(state, figure, size, icon_size, seed, false)
}

/// What a [`money_marker`] adds to its figure in rem, in a table row's sizes:
/// the highlighter's padding, the figure's own, the mark and the gap after it.
pub(crate) const MARKER_SPACE: f32 = 0.75 + 0.5 + 0.875 + 0.25;

fn marker_with(
	state: MoneyState,
	figure: &str,
	size: &str,
	icon_size: &str,
	seed: i64,
	tick: bool,
) -> Element {
	// Mint means done, so money still waiting for a job wears the coin's
	// yellow instead.
	let marker = match state {
		MoneyState::Funded if !tick => crate::theme::WAITING_MARKER,
		_ => state.marker(),
	};
	let ink = OPENBUDGET.on(marker);
	let icon = match state {
		MoneyState::Funded if tick => Some(Icon::Check),
		MoneyState::Funded => None,
		MoneyState::NeedsMoney => Some(Icon::Up),
		MoneyState::Overspent => Some(Icon::Alert),
		MoneyState::NothingLeft => None,
	};
	WiredHighlight::builder()
		.theme(OPENBUDGET)
		.kind(HighlightKind::Marker)
		.color(marker)
		.seed(seed)
		.children(
			Fragment::new().with(
				View()
					.test_id(format!("money-{}", state.name()))
					.class("flex-row items-center gap-1 px-1")
					.children(icon.map(|icon| icon.draw(icon_size, ink)))
					.child(
						// An amount never wraps.
						Text(figure.to_owned())
							.class("shrink-0")
							.class(FIGURES)
							.class(size)
							.class(crate::theme::LARGE_LEADING)
							.class(tone_class("text", ink)),
					),
			),
		)
		.build()
}

/// A loading line: a short pen stroke drawn beside the message, so a screen
/// that is still fetching never reads as an empty one.
pub(crate) fn status(message: impl Into<String>) -> Element {
	use std::sync::LazyLock;
	static DIVIDER: LazyLock<leptoskit_skribble::InkDrawing> =
		LazyLock::new(|| components::divider(7, OPENBUDGET).drawing());
	View()
		.class("min-h-11 flex-row flex-wrap items-center gap-x-2")
		.child(
			View()
				.aria_hidden(true)
				.class("h-3 w-6 shrink-0 animate-pulse")
				.child(layer(&DIVIDER)),
		)
		.child(Status(message.into()).class("min-w-0 shrink text-base"))
}

/// What went wrong, with a quiet Retry beside it and nowhere else.
pub(crate) fn error_retry(
	message: impl Into<String>,
	on_retry: impl Fn() + Send + Sync + 'static,
) -> Element {
	View()
		.class("flex-row flex-wrap items-center gap-x-3")
		.child(Alert(message.into()).class("min-w-0 shrink text-base"))
		.child(action("Retry").on_press(on_retry))
}

/// The reason a primary action cannot be pressed yet, set under it.
pub(crate) fn disabled_reason(reason: impl Into<String>) -> Element {
	Text(reason.into())
		.class("text-sm")
		.class(TEXT_INK_3)
}

/// A control that cannot be used right now, disabled with the reason it
/// cannot, which assistive technology reads with the control. A primary
/// action also shows its reason, with [`primary_with_reason`].
pub(crate) trait Unavailable {
	/// Disables the control with `reason` when there is one, and leaves it
	/// as it is otherwise.
	fn unavailable(self, reason: Option<impl Into<String>>) -> Self;
}

impl Unavailable for Element {
	fn unavailable(self, reason: Option<impl Into<String>>) -> Self {
		match reason {
			Some(reason) => self.enabled(false).aria_description(reason.into()),
			None => self,
		}
	}
}

/// Fails when a control the reader can reach is disabled without saying
/// why: every disabled control carries its reason as its description.
#[cfg(test)]
pub(crate) fn assert_disabled_controls_say_why(tester: &leptoskit_testing::WidgetTester) {
	use leptoskit::native::NativeKind;

	let surface = tester.surface();
	let mut pending: Vec<_> = surface.root().into_iter().collect();
	while let Some(id) = pending.pop() {
		let props = surface.props(id);
		if props.aria().hidden == Some(true) {
			continue;
		}
		let control = matches!(
			surface.kind(id),
			NativeKind::Pressable
				| NativeKind::TextInput
				| NativeKind::TextArea
				| NativeKind::PasswordInput
		);
		if control && props.enabled == Some(false) {
			assert!(
				props
					.aria()
					.description
					.as_deref()
					.is_some_and(|why| !why.is_empty()),
				"{:?} is disabled without a reason",
				props.accessibility_label
			);
		}
		pending.extend(surface.children(id).iter().copied());
	}
}

/// A primary action followed, while it is disabled, by the reason why.
pub(crate) fn primary_with_reason(button: Element, reason: Option<String>) -> Element {
	match reason {
		Some(reason) => {
			View()
				.class("gap-1")
				.child(button.enabled(false).aria_description(reason.clone()))
				.child(disabled_reason(reason))
		}
		None => button,
	}
}

/// A screen's empty state on a sticker card in `hue`: the screen's icon on a
/// drawn disc, one sentence, and the one action that fixes it. Use it where
/// a whole screen or section has nothing yet; [`empty`] stays for a quiet
/// line inside a list.
pub(crate) fn empty_card(
	icon: Icon,
	hue: crate::theme::Hue,
	sentence: impl Into<String>,
	fix: Option<Element>,
) -> Element {
	use leptoskit_skribble::FillStyle;
	use leptoskit_skribble::skribble_core::Canvas;
	use leptoskit_skribble::skribble_core::Ink;
	use leptoskit_skribble::skribble_core::InkShape;
	let disc = Ink::outline(InkShape::Ellipse, Canvas::new(64.0, 64.0), 71, OPENBUDGET)
		.outlined(hue.pen)
		.filled(FillStyle::Hachure, hue.pen);
	let art = View()
		.class("relative size-16 shrink-0 items-center justify-center")
		.aria_hidden(true)
		.child(layer(&disc.drawing()))
		.child(
			View()
				.class("relative size-11 items-center justify-center rounded-[22px]")
				.class(BG_PAPER)
				.child(icon.draw("size-7", hue.pen)),
		);
	empty_card_with_art(art, hue, sentence, fix)
}

pub(crate) fn empty_card_with_art(
	art: Element,
	hue: crate::theme::Hue,
	sentence: impl Into<String>,
	fix: Option<Element>,
) -> Element {
	let content = View()
		.class("gap-3 px-5 py-5 min-[600px]:flex-row min-[600px]:items-center min-[600px]:gap-5")
		.child(art)
		.child(
			View()
				.class("min-w-0 flex-1 gap-3")
				.child(Text(sentence.into()).class("text-lg").class(crate::theme::LARGE_LEADING))
				.children(fix),
		);
	View()
		.class("w-full max-w-2xl py-2")
		.child(crate::components::sketch::sticker(hue, 73, content))
}

/// What a screen will show once it has something, for [`empty_hero`]: an
/// icon, a short name and one line about it.
pub(crate) type Preview = (Icon, &'static str, &'static str);

/// A whole screen's empty state, designed rather than left blank: a large
/// drawn disc with the screen's icon, a headline, one sentence, the action
/// that fills the screen, and up to three cards that show what will appear
/// here, each in its own hue so the empty page is still bright.
pub(crate) fn empty_hero(
	icon: Icon,
	hue: crate::theme::Hue,
	headline: &str,
	sentence: impl Into<String>,
	fix: Option<Element>,
	previews: &[Preview],
) -> Element {
	hero_in("max-w-4xl", false, icon, hue, headline, sentence.into(), fix, previews)
}

/// [`empty_hero`] as a low strip across the whole column, for a screen
/// that sets more cards under it at full width: the cards are the news.
pub(crate) fn empty_hero_full(
	icon: Icon,
	hue: crate::theme::Hue,
	headline: &str,
	sentence: impl Into<String>,
	fix: Option<Element>,
) -> Element {
	hero_in("", true, icon, hue, headline, sentence.into(), fix, &[])
}

#[allow(clippy::too_many_arguments)]
fn hero_in(
	width: &str,
	strip: bool,
	icon: Icon,
	hue: crate::theme::Hue,
	headline: &str,
	sentence: String,
	fix: Option<Element>,
	previews: &[Preview],
) -> Element {
	use leptoskit_skribble::FillStyle;
	use leptoskit_skribble::skribble_core::Canvas;
	use leptoskit_skribble::skribble_core::Ink;
	use leptoskit_skribble::skribble_core::InkShape;
	let disc = Ink::outline(InkShape::Ellipse, Canvas::new(112.0, 112.0), 83, OPENBUDGET)
		.outlined(hue.pen)
		.filled(FillStyle::Hachure, hue.pen);
	// A phone sets a smaller disc beside the words rather than above them,
	// in classes only, so a page drawn on the server matches the browser's.
	let art = View()
		.class(if strip {
			"relative size-16 shrink-0 items-center justify-center"
		} else {
			"relative size-16 shrink-0 items-center justify-center min-[600px]:size-28"
		})
		.aria_hidden(true)
		.child(layer(&disc.drawing()))
		.child(
			View()
				.class(if strip {
					"relative size-11 items-center justify-center rounded-[22px]"
				} else {
					"relative size-11 items-center justify-center rounded-[22px] min-[600px]:size-[4.5rem] min-[600px]:rounded-[32px]"
				})
				.class(BG_PAPER)
				.child(icon.draw(
					if strip {
						"size-6"
					} else {
						"size-6 min-[600px]:size-10"
					},
					hue.pen,
				)),
		);
	let heading = Heading(2, headline)
		.class(DISPLAY)
		.class("text-2xl")
		.class(crate::theme::LEADING);
	let sentence = Text(sentence)
		.class("text-base")
		.class(crate::theme::LARGE_LEADING);
	let words = View().class("min-w-0 flex-1 gap-2").child(heading).child(sentence);
	// A strip keeps its action at the right end of the same row.
	let content = if strip {
		View()
			.class("flex-row items-center gap-5 px-6 py-4")
			.child(art)
			.child(words)
			.children(fix.map(|fix| View().class("shrink-0 items-end").child(fix)))
	} else {
		View()
			.class("flex-row items-start gap-4 px-5 py-5 min-[600px]:items-center min-[600px]:gap-7 min-[600px]:px-8 min-[600px]:py-8")
			.child(art)
			.child(words.children(fix.map(|fix| View().class("mt-2 items-start").child(fix))))
	};
	View()
		.class("w-full gap-5 py-2")
		.class(width)
		.child(crate::components::sketch::long_sticker(hue, 79, content))
		.children((!previews.is_empty()).then(|| self::previews(hue, previews)))
}

/// Cards that show what a screen will hold once it has something, each
/// tinted in a hue other than the screen's own.
pub(crate) fn previews(hue: crate::theme::Hue, previews: &[Preview]) -> Element {
	let others: Vec<_> = crate::theme::HUES
		.iter()
		.copied()
		.filter(|other| *other != hue)
		.collect();
	let cards = previews.iter().enumerate().map(|(index, (icon, name, line))| {
		let tint = others[(index * 2 + 1) % others.len()];
		let face = View()
			.class("w-full flex-row items-start gap-3 px-4 py-3")
			.child(
				View()
					.class("size-10 shrink-0 items-center justify-center rounded-xl")
					.class(BG_PAPER)
					.aria_hidden(true)
					.child(icon.draw("size-5", tint.pen)),
			)
			.child(
				View()
					.class("min-w-0 flex-1 gap-0.5")
					.child(Text(*name).class("text-base font-bold"))
					.child(
						Text(*line)
							.class("text-sm")
							.class(crate::theme::LARGE_LEADING)
							.class(TEXT_INK_2),
					),
			);
		// Drawn cards like the rest of the screen; side by side they share
		// one height.
		let seed = 91 + index as i64;
		View()
			.class("min-w-0 min-[900px]:flex-1")
			.child(if crate::navigation::full_sidebar_width() {
				crate::components::sketch::tall_sticker(tint, seed, face)
			} else {
				crate::components::sketch::sticker(tint, seed, face)
			})
	});
	View()
		.class("w-full gap-3")
		.child(
			Text("What you'll see here")
				.class("text-sm font-bold tracking-wide")
				.class(TEXT_INK_2),
		)
		.child(View().class("gap-4 min-[900px]:flex-row min-[900px]:items-stretch").children(cards))
}

/// A choice drawn as a sticker card in its name's hue: a badge with `icon`,
/// the name, one detail line, an optional figure on the right and a chevron.
/// The whole card is the button.
pub(crate) fn choice_card(
	icon: Icon,
	name: &str,
	detail: &str,
	figure: Option<String>,
	enabled: bool,
	press: impl Fn() + Send + Sync + 'static,
) -> Element {
	choice_card_in(crate::theme::hue_for(name), icon, name, detail, figure, enabled, press)
}

/// A choice card in a chosen hue, for a set of choices that must each look
/// different.
pub(crate) fn choice_card_in(
	hue: crate::theme::Hue,
	icon: Icon,
	name: &str,
	detail: &str,
	figure: Option<String>,
	enabled: bool,
	press: impl Fn() + Send + Sync + 'static,
) -> Element {
	// Keep a crisp paper-ground icon tile ringed in the hue's pen in both
	// light and dark appearances so dark cards avoid harsh solid neon squares.
	let row = Pressable(name.to_owned())
		.enabled(enabled)
		.on_press(press)
		.class("relative min-h-14 w-full flex-row items-center gap-3 px-3 py-2")
		.child(
			View()
				.class("size-9 shrink-0 items-center justify-center rounded-lg border-2")
				.class(BG_PAPER)
				.class(tone_class("border", hue.pen))
				.aria_hidden(true)
				.child(icon.draw("size-5", hue.pen).test_id("plan-button-icon")),
		)
		.child(
			View()
				.class("min-w-0 flex-1")
				.child(Text(name.to_owned()).class("text-base font-semibold").class(crate::theme::LEADING))
				.child(
					Text(detail.to_owned())
						.class("text-sm")
						.class(crate::theme::LEADING)
						.class(TEXT_INK_2),
				),
		)
		.children(figure.map(|figure| Text(figure).class(FIGURES).class("shrink-0 text-base font-bold")))
		.child(Icon::Right.draw("size-4 shrink-0", hue.pen).test_id("plan-button-icon"));
	View()
		.class("w-full max-w-2xl")
		.child(crate::components::sketch::sticker(hue, 37 + name.len() as i64, row))
}

/// What an account's stored kind is called in words.
pub(crate) fn account_kind_name(kind: &str) -> &'static str {
	match kind {
		"checking" => "Current account",
		"savings" => "Savings",
		"creditCard" => "Credit card",
		"investment" => "Investment",
		"cash" => "Cash",
		"loan" => "Loan",
		"mortgage" => "Mortgage",
		_ => "Account",
	}
}

/// An empty state: one sentence, and the one action that fixes it.
pub(crate) fn empty(sentence: impl Into<String>, fix: Option<Element>) -> Element {
	View()
		.class("gap-2")
		.child(Text(sentence.into()).class("text-base"))
		.children(fix)
}

/// A read-only ruled row with its value aligned to the right.
/// Has assistive technology read a row of figures as one phrase, such as
/// "Groceries, available £394.00, activity minus £6.00", instead of a run
/// of unlabelled numbers. The row's parts are hidden from it so the row is
/// read once.
pub(crate) fn spoken(mut row: Element, phrase: impl Into<String>) -> Element {
	row.children = row
		.children
		.into_iter()
		.map(|part| part.aria_hidden(true))
		.collect();
	row.aria_label(phrase)
}

/// An amount as it is said: a leading minus is read as "minus".
pub(crate) fn spoken_amount(amount: &str) -> String {
	amount.replacen('-', "minus ", 1)
}

/// What a balance below zero means, said in words rather than left to the
/// minus sign: "overdrawn by £1.23". Nothing for zero or more.
pub(crate) fn overdrawn(minor: i64, currency_code: &str) -> Option<String> {
	(minor < 0).then(|| {
		let owed = i64::try_from(minor.unsigned_abs()).unwrap_or(i64::MAX);
		format!(
			"overdrawn by {}",
			openbudget_money::format_minor_for_code(owed, currency_code)
		)
	})
}

pub(crate) fn data_row(label: &str, secondary: Option<Element>, value: &str) -> Element {
	data_row_with(
		label,
		secondary,
		Text(value.to_owned())
			.class(FIGURES)
			.class("text-lg font-bold"),
	)
}

fn data_row_with(label: &str, secondary: Option<Element>, value: Element) -> Element {
	View()
		.role(Role::ListItem)
		.class("gap-1.5 py-2.5")
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(
			View()
				.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1")
				// Browsers keep a flex item at its max-content width unless it
				// may shrink, so a long name wraps only with `min-w-0 shrink`.
				.child(
					Text(label.to_owned())
						.class("min-w-0 shrink grow basis-[6.5rem] text-base font-semibold"),
				)
				.child(value),
		)
		.children(secondary)
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;
	use std::sync::atomic::AtomicBool;
	use std::sync::atomic::Ordering;

	use leptoskit_router::Routable;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;

	use super::*;
	use crate::routes::Budgets;
	use crate::routes::Home;

	#[test]
	fn quiet_controls_keep_names_callbacks_and_parent() {
		let pressed = Arc::new(AtomicBool::new(false));
		let callback = pressed.clone();
		let navigation = Navigation::new(Home);
		navigation.navigate(Budgets::new());
		let screen_navigation = navigation.clone();
		let mut tester = WidgetTester::new(
			move || {
				View()
					.child(action("Sign out").on_press({
						let callback = callback.clone();
						move || callback.store(true, Ordering::SeqCst)
					}))
					.child(back(&screen_navigation, "Home", Home))
			},
			390.0,
			844.0,
		)
		.unwrap();
		let action = Finder::aria_role(Role::Button, "Sign out");
		assert!(tester.find(&action).unwrap().frame.height >= 44.0);
		tester.tap(&action).unwrap();
		assert!(pressed.load(Ordering::SeqCst));
		tester
			.tap(&Finder::aria_role(Role::Button, "Back to Home"))
			.unwrap();
		assert_eq!(navigation.current(), Home.into());
	}

	#[test]
	fn loading_error_empty_and_disabled_states_each_have_one_shape() {
		let retries = Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let counter = retries.clone();
		let mut tester = WidgetTester::new(
			move || {
				let counter = counter.clone();
				View()
					.child(status("Loading accounts…"))
					.child(error_retry("Could not load accounts.", move || {
						counter.fetch_add(1, Ordering::SeqCst);
					}))
					.child(empty("No accounts yet.", Some(action("Add account"))))
					.child(primary_with_reason(
						crate::components::sketch::SketchPrimary("Save transfer"),
						Some("Choose the account to move money to.".into()),
					))
					.child(primary_with_reason(
						crate::components::sketch::SketchPrimary("Save spending"),
						None,
					))
			},
			390.0,
			844.0,
		)
		.unwrap();

		let loading = tester
			.find(&Finder::aria_role(Role::Status, "Loading accounts…"))
			.unwrap();
		assert!(loading.frame.height > 0.0);
		tester
			.find(&Finder::aria_role(Role::Alert, "Could not load accounts."))
			.unwrap();
		let retry = Finder::aria_role(Role::Button, "Retry");
		assert!(tester.find(&retry).unwrap().frame.height >= 44.0);
		tester.tap(&retry).unwrap();
		tester.tap(&retry).unwrap();
		assert_eq!(retries.load(Ordering::SeqCst), 2);
		tester.find(&Finder::text("No accounts yet.")).unwrap();
		tester
			.find(&Finder::aria_role(Role::Button, "Add account"))
			.unwrap();

		let blocked = tester
			.find(&Finder::aria_role(Role::Button, "Save transfer"))
			.unwrap();
		assert_eq!(blocked.props.enabled, Some(false));
		assert_eq!(
			blocked.props.aria().description.as_deref(),
			Some("Choose the account to move money to.")
		);
		let reason = tester
			.find(&Finder::text("Choose the account to move money to."))
			.unwrap();
		assert!(reason.frame.y >= blocked.frame.y + blocked.frame.height);
		let ready = tester
			.find(&Finder::aria_role(Role::Button, "Save spending"))
			.unwrap();
		assert_ne!(ready.props.enabled, Some(false));
	}

	#[test]
	fn not_found_offers_one_way_back_to_the_budgets() {
		let navigation = Navigation::new(Budgets::new());
		navigation.navigate(crate::routes::Route::parse("/nowhere/at/all").unwrap());
		let screen = navigation.clone();
		let mut tester = WidgetTester::new(
			move || crate::routes::not_found::Page(&screen),
			390.0,
			844.0,
		)
		.unwrap();
		let title = tester
			.find(&Finder::aria_role(Role::Heading, "Page not found"))
			.unwrap();
		assert!(title.frame.y < 200.0, "not found is top-aligned: {title:?}");
		assert!(tester.find_all(&Finder::aria_role(Role::Button, "Back to Your budgets")).is_empty());
		tester
			.tap(&Finder::aria_role(Role::Button, "Back to your budgets"))
			.unwrap();
		assert_eq!(navigation.current(), Budgets::new().into());
	}

	/// Every rule is a filled view (which every host paints) along the bottom
	/// of its row and as wide as it, never a one-sided border (which the
	/// Android, iOS and macOS hosts drop).
	#[test]
	fn rules_are_filled_lines_along_the_bottom_of_each_row() {
		let tester = WidgetTester::new(
			|| {
				View()
					.child(navigation_row("Entries"))
					.child(data_row("Total liability", None, "£12.00"))
					.child(crate::components::calm_ledger::table_row(
						"1000 Bank current account".into(),
						"£128.75".into(),
						String::new(),
						false,
					))
					.child(crate::components::calm_ledger::table_row(
						"Totals".into(),
						"£128.75".into(),
						"£128.75".into(),
						true,
					))
			},
			390.0,
			844.0,
		)
		.unwrap();
		let surface = tester.surface();
		let mut rules = Vec::new();
		let mut pending = vec![(surface.root().unwrap(), None)];
		while let Some((id, parent)) = pending.pop() {
			let props = surface.props(id);
			assert!(
				props.border_widths.is_none(),
				"a one-sided border does not render natively: {props:?}"
			);
			let frame = surface.frame(id).unwrap();
			if props.background.is_some() && props.aria().hidden == Some(true) {
				rules.push((frame, parent));
			}
			pending.extend(
				surface
					.children(id)
					.iter()
					.map(|&child| (child, Some(frame))),
			);
		}
		// One under each row, plus the strong rule above the totals.
		assert_eq!(rules.len(), 5, "{rules:?}");
		for (rule, parent) in rules {
			let parent = parent.unwrap();
			assert!(rule.height >= 1.0 && rule.height < 2.0, "{rule:?}");
			assert_eq!(rule.width, parent.width, "{rule:?} in {parent:?}");
			assert!(
				rule.y == 0.0 || (rule.y + rule.height - parent.height).abs() < 0.5,
				"a rule sits on the top or bottom edge: {rule:?} in {parent:?}"
			);
		}
	}

	#[test]
	fn a_headline_figure_is_large_unframed_and_not_pressable() {
		let tester =
			WidgetTester::new(|| headline("Ready to assign", "£1,234.56"), 390.0, 844.0).unwrap();
		let label = tester
			.find(&Finder::aria_role(Role::Heading, "Ready to assign"))
			.unwrap();
		let figure = tester.find(&Finder::text("£1,234.56")).unwrap();
		assert!(figure.frame.y >= label.frame.y + label.frame.height);
		assert!(
			figure.frame.height > label.frame.height,
			"the figure is the largest thing in the summary: {figure:?} {label:?}"
		);
		let tree = tester.tree();
		assert!(
			!tree.contains("Pressable") && !tree.contains("Button"),
			"a summary figure has no pressable frame: {tree}"
		);
	}

	#[test]
	fn long_navigation_labels_fit_the_available_width() {
		let label = "A long conversation title that should wrap inside the navigation row";
		let tester = WidgetTester::new(move || navigation_row(label), 320.0, 844.0).unwrap();
		let text = tester.find(&Finder::text(label)).unwrap();
		assert!(text.frame.width <= 320.0, "{:?}", text.frame);
	}

	#[test]
	fn a_sheet_title_fills_the_space_beside_its_close_control() {
		use leptoskit::native::NativeProps;
		use leptoskit::native::StyleContext;
		use leptoskit::yoga::Dimension;
		use leptoskit::yoga::Size;
		use leptoskit::yoga::Style;

		// Native layout wraps text in the space its siblings leave, but a
		// browser lays a heading out at its one-line width, so on the web
		// only the title's own style lets it wrap on a phone: a zero basis
		// that may shrink below its longest line.
		let owner = leptoskit::reactive::Owner::new();
		let state = owner.with(leptoskit::remember::ScreenState::new);
		let title = owner.with(|| {
			state.provide();
			state.build(|| sheet_title("Add a spending account"))
		});
		for width in [320.0, 390.0, 430.0, 1440.0] {
			let mut style = Style::default();
			let mut props = NativeProps::default();
			let context = StyleContext {
				viewport: Size {
					width,
					height: 844.0,
				},
				..StyleContext::default()
			};
			title.classes().apply(&mut style, &mut props, &context);
			assert_eq!(style.flex_basis, Dimension::Percent(0.0), "width: {width}");
			assert_eq!(style.flex_grow, 1.0, "width: {width}");
			assert_eq!(style.flex_shrink, 1.0, "width: {width}");
			assert_eq!(style.min_width, Dimension::Points(0.0), "width: {width}");
		}
	}

	/// Builds `screen` inside a remembering screen, the way the renderers do.
	fn remembering(
		screen: impl Fn() -> Element + Send + Sync + 'static,
	) -> (WidgetTester, leptoskit::reactive::Owner) {
		use leptoskit::remember::ScreenState;
		let owner = leptoskit::reactive::Owner::new();
		let state = owner.with(ScreenState::new);
		let build = owner.clone();
		let tester = WidgetTester::new(
			move || {
				build.with(|| {
					state.provide();
					state.build(&screen)
				})
			},
			390.0,
			844.0,
		)
		.unwrap();
		(tester, owner)
	}

	#[test]
	fn the_title_takes_focus_once_when_a_page_is_reached() {
		use leptoskit::reactive::RwSignal;
		use leptoskit::reactive::Get;
		use leptoskit::reactive::Set;

		let owner = leptoskit::reactive::Owner::new();
		let page = owner.with(|| RwSignal::new("Accounts"));
		let redraws = owner.with(|| RwSignal::new(0));
		let loading = owner.with(|| RwSignal::new(false));
		let (mut tester, _owner) = remembering(move || {
			let _ = redraws.get();
			View()
				.children((!loading.get()).then(|| title(page.get())))
				.child(action("Redraw").on_press(move || redraws.set(1)))
		});
		let request = |tester: &WidgetTester, name: &str| {
			tester
				.find(&Finder::aria_role(Role::Heading, name))
				.unwrap()
				.props
				.focus_request
		};
		let arrived = request(&tester, "Accounts");
		assert!(arrived.is_some(), "the first title takes focus");

		// A rebuild of the same page leaves focus alone.
		tester
			.tap(&Finder::aria_role(Role::Button, "Redraw"))
			.unwrap();
		assert_eq!(request(&tester, "Accounts"), arrived);

		// A build without the title, such as a loading state, does not make
		// the page new again.
		loading.set(true);
		tester.pump();
		loading.set(false);
		tester.pump();
		let after_loading = request(&tester, "Accounts");
		assert!(
			after_loading.is_none() || after_loading == arrived,
			"{after_loading:?}"
		);

		// Reaching another page asks again.
		page.set("Transfer");
		tester.pump();
		assert!(request(&tester, "Transfer") > arrived);
	}

	#[test]
	fn escape_closes_what_is_open_then_is_left_for_the_page() {
		use leptoskit::native::KeyPress;
		use leptoskit::reactive::RwSignal;
		use leptoskit::reactive::Get;
		use leptoskit::reactive::GetUntracked;
		use leptoskit::reactive::Set;

		let owner = leptoskit::reactive::Owner::new();
		let open = owner.with(|| RwSignal::new(true));
		let (mut tester, _owner) = remembering(move || {
			let opener = FocusRequest::new();
			let form = View()
				.child(action("Add account").focus_on(opener))
				.children(open.get().then(|| Text("Name")));
			closes_on_escape(form, Some(opener), move || {
				let was_open = open.get_untracked();
				open.set(false);
				was_open
			})
		});
		let opener = Finder::aria_role(Role::Button, "Add account");
		let before = tester.find(&opener).unwrap().props.focus_request;

		// A modified Escape is not a close.
		let mut shifted = KeyPress::new("Escape");
		shifted.shift = true;
		assert!(tester.press_key(&opener, shifted).is_err());
		assert!(open.get_untracked());

		tester.press_key(&opener, KeyPress::new("Escape")).unwrap();
		assert!(!open.get_untracked());
		assert!(tester.find(&opener).unwrap().props.focus_request > before);
		assert!(tester.press_key(&opener, KeyPress::new("Escape")).is_err());
	}

	/// Headline figures and page titles carry an explicit line height, so a
	/// native label centres the hand-drawn glyphs in a line tall enough for
	/// them instead of cutting their tops off.
	#[test]
	fn large_text_leaves_room_above_its_glyphs() {
		use leptoskit::native::LineHeight;
		let tester = WidgetTester::new(
			|| {
				View()
					.child(super::title("Taxes"))
					.child(super::headline("Balance due", "£1,234.56"))
			},
			390.0,
			844.0,
		)
		.unwrap();
		for text in ["Taxes", "£1,234.56"] {
			let found = tester.find(&Finder::text(text)).unwrap();
			assert_eq!(
				found.props.line_height,
				Some(LineHeight::Relative(1.375)),
				"{text}"
			);
			assert!(
				found.frame.height >= found.props.font_size.unwrap() * 1.375 - 0.5,
				"{text}: {:?}",
				found.frame
			);
		}
	}

	/// Chevrons, "Load" and other quiet actions meet the 44-point target in
	/// both directions, even when a row sizes them to their glyph.
	#[test]
	fn quiet_actions_are_at_least_44_points_square() {
		let tester = WidgetTester::new(
			|| {
				View()
					.class("flex-row items-center")
					.child(back_action("Home").class("shrink-0"))
					.child(
						crate::components::ledger_layout::icon_button("Previous year", Icon::Left)
							.class("shrink-0 items-center"),
					)
					.child(Text("2026–27"))
					.child(action("Load"))
			},
			320.0,
			568.0,
		)
		.unwrap();
		for name in ["Back to Home", "Previous year", "Load"] {
			let frame = tester
				.find(&Finder::aria_role(Role::Button, name))
				.unwrap()
				.frame;
			assert!(
				frame.width >= 44.0 && frame.height >= 44.0,
				"{name}: {frame:?}"
			);
		}
	}

	/// A field fills its sketched frame, so a tap anywhere on the frame
	/// lands in it.
	#[test]
	fn a_framed_field_fills_its_frame() {
		let tester = WidgetTester::new(
			|| {
				crate::components::sketch::sketch_input(
					TextInput().aria_label("Associated companies"),
				)
			},
			390.0,
			844.0,
		)
		.unwrap();
		let field = tester
			.find(&Finder::label("Associated companies"))
			.unwrap()
			.frame;
		assert!(field.height >= 44.0, "{field:?}");
	}

	/// Ledger rows and envelope rows are read as one phrase naming each
	/// figure; the column header is for sighted readers only.
	#[test]
	fn figures_are_read_with_their_names() {
		use crate::components::calm_ledger;

		let tester = WidgetTester::new(
			|| {
				View()
					.child(calm_ledger::table_header())
					.child(calm_ledger::table_row(
						"1000 Bank current account".into(),
						"£128.75".into(),
						String::new(),
						false,
					))
					.child(calm_ledger::table_row(
						"Totals".into(),
						"£128.75".into(),
						"£128.75".into(),
						true,
					))
					.child(calm_ledger::report_row(
						"Balance due",
						Some("Box 9"),
						"-£12.00",
					))
			},
			390.0,
			844.0,
		)
		.unwrap();
		for phrase in [
			"1000 Bank current account, debit £128.75",
			"Totals, debit £128.75, credit £128.75",
			"Balance due, Box 9, minus £12.00",
		] {
			tester
				.find(&Finder::aria_role(Role::Group, phrase))
				.unwrap();
		}
		let semantics = tester.semantics();
		// Only the three phrases: no header, and no loose figures.
		assert_eq!(semantics.lines().count(), 3, "{semantics}");
	}
}
