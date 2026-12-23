//! Drawn frames for OpenBudget controls.
//!
//! Every control drawn here follows Skribble's focus rule: a focused control
//! redraws its own hand-drawn outline in the ballpoint at a heavier stroke,
//! and no browser or platform focus ring is drawn around it.
use std::hash::Hash;

use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::FocusOutline;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkShape;
use leptoskit_skribble::skribble_core::components;

use crate::theme::BALLPOINT;
use crate::theme::BODY;
use crate::theme::CONTROL;
use crate::theme::DISABLED_FILL;
use crate::theme::DISABLED_INK;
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

fn button_ink(variant: ButtonVariant, seed: i64, theme: leptoskit_skribble::Theme) -> Ink {
	use leptoskit_skribble::FillStyle;
	let canvas = Canvas::new(240.0, 48.0);
	match variant {
		ButtonVariant::Primary => Ink::outline(InkShape::Rectangle, canvas, seed, theme)
			.outlined(crate::theme::PRIMARY_OUTLINE)
			.filled(FillStyle::Solid, theme.accent()),
		ButtonVariant::Secondary => Ink::outline(InkShape::Rectangle, canvas, seed, theme)
			.outlined(crate::theme::SECONDARY_OUTLINE),
	}
}

fn cached_default_button(variant: ButtonVariant) -> &'static (Ink, leptoskit_skribble::InkDrawing) {
	use std::sync::LazyLock;
	static PRIMARY: LazyLock<(Ink, leptoskit_skribble::InkDrawing)> = LazyLock::new(|| {
		let ink = button_ink(ButtonVariant::Primary, 1, OPENBUDGET);
		let drawing = ink.drawing();
		(ink, drawing)
	});
	static SECONDARY: LazyLock<(Ink, leptoskit_skribble::InkDrawing)> = LazyLock::new(|| {
		let ink = button_ink(ButtonVariant::Secondary, 1, OPENBUDGET);
		let drawing = ink.drawing();
		(ink, drawing)
	});
	match variant {
		ButtonVariant::Primary => &PRIMARY,
		ButtonVariant::Secondary => &SECONDARY,
	}
}

fn button(label: String, variant: ButtonVariant) -> Element {
	let pressable = Pressable(label.clone()).class("w-full px-5");
	dressed(pressable, &label, variant, &label)
}

/// `button`, a plain host button that a widget's document made, drawn as one
/// of the app's own. It keeps what it does, its name and whether it can be
/// pressed. `key` tells it from others with the same label on the screen.
pub(crate) fn sketched(mut button: Element, variant: ButtonVariant, key: impl Hash) -> Element {
	let label = button.props.text.take().unwrap_or_default();
	button.kind = leptoskit::native::NativeKind::Pressable;
	if button.props.accessibility_label.is_none() {
		button.props.accessibility_label = Some(label.clone());
	}
	// The button comes with a colour of its own behind the words, for light
	// and for dark, which would show outside the drawn outline.
	let clear = tone_class("bg", crate::theme::CLEARED);
	let bare = button
		.class("min-w-0 rounded-none px-4")
		.class(&clear)
		.class(format!("dark:{clear}"));
	dressed(bare, &label, variant, key)
}

/// `pressable` with the look and the words of a button.
fn dressed(pressable: Element, label: &str, variant: ButtonVariant, key: impl Hash) -> Element {
	let (ink, drawing) = cached_default_button(variant);
	let pressable = pressable
		.class("items-center justify-center min-h-11 py-3")
		.class(BODY)
		.class(tone_class("text", ink.content_tone()));
	// The primary action sits on the page like a sticker, with the same
	// offset shadow as the cards. It is the control's first child, so the
	// button's own frame covers all of it but the edge that peeks out.
	let pressable = if matches!(variant, ButtonVariant::Primary) {
		pressable.child(primary_shadow())
	} else {
		pressable
	};
	drawn_control_with_drawing(
		pressable,
		ink,
		drawing,
		FocusIndicator::WhileFocusVisible,
		key,
	)
	.child(Text(label.to_owned()).class(LABEL))
}

/// The offset shadow behind a primary button: a filled hand-drawn rectangle
/// four pixels below and right of it.
pub(crate) fn primary_shadow() -> Element {
	use std::sync::LazyLock;
	use leptoskit_skribble::FillStyle;
	static SHADOW_DRAWING: LazyLock<leptoskit_skribble::InkDrawing> = LazyLock::new(|| {
		Ink::outline(InkShape::Rectangle, Canvas::new(240.0, 48.0), 7, OPENBUDGET)
			.outlined(crate::theme::PRIMARY_SHADOW)
			.filled(FillStyle::Solid, crate::theme::PRIMARY_SHADOW)
			.drawing()
	});
	// A disabled button lies flat on the page, so only an action that can be
	// taken looks lifted.
	View()
		.class("absolute top-[4px] left-[4px] -right-[4px] -bottom-[4px] disabled:opacity-0")
		.aria_hidden(true)
		.test_id("primary-shadow")
		.child(layer(&SHADOW_DRAWING))
}

/// `button`, an upstream hand-drawn primary button, lifted like a sticker
/// with [`primary_shadow`] behind it. `layout` is the button's own sizing
/// and placement, which the lifted wrapper takes over.
pub(crate) fn lifted(button: Element, layout: &str) -> Element {
	let pressable = button.props.enabled != Some(false);
	View()
		.class("relative")
		.class(layout)
		.child(primary_shadow().enabled(pressable))
		.child(button.class("relative w-full"))
}

fn drawn_control_with_drawing(
	control: Element,
	ink: &Ink,
	drawing: &leptoskit_skribble::InkDrawing,
	shows: FocusIndicator,
	key: impl Hash,
) -> Element {
	let focus = FocusOutline::new(ink, BALLPOINT, shows, key);
	focus.control(
		control
			.class(tone_class("disabled:text", DISABLED_INK))
			.child(resting_layer(drawing))
			.child(focus.indicator()),
	)
}

/// `drawing` as a control's frame, which goes pale while the control cannot
/// be pressed. In a browser the app's style sheet does this for every drawn
/// control; native apps have no style sheet to read.
fn resting_layer(drawing: &leptoskit_skribble::InkDrawing) -> Element {
	fn pale(mut part: Element) -> Element {
		let filled = part.props.drawing.as_ref().map(|drawing| {
			let mut paths = drawing.paths().iter();
			paths.any(|path| path.fill_paint().is_some())
		});
		match filled {
			Some(true) => part.class(tone_class("disabled:text", DISABLED_FILL)),
			Some(false) => part
				.class(tone_class("disabled:text", DISABLED_INK))
				.class("disabled:opacity-70"),
			None => {
				part.children = part.children.into_iter().map(pale).collect();
				part
			}
		}
	}
	pale(layer(drawing))
}

/// `control` framed by `ink`, with its focus drawn by hand: the frame's
/// outline is redrawn in the ballpoint at a heavier stroke while `shows`
/// says so, and the host draws no focus ring of its own. `key` names the
/// control on its screen; its accessible name is a good key.
///
/// The frame and its focus outline become the control's first children, so
/// add the rest after.
pub(crate) fn drawn_control(
	control: Element,
	ink: &Ink,
	shows: FocusIndicator,
	key: impl Hash,
) -> Element {
	let drawing = ink.drawing();
	drawn_control_with_drawing(control, ink, &drawing, shows, key)
}

/// `control`, which draws no outline at rest, with a hand-drawn `shape`
/// around it in the ballpoint at the heavier focus stroke when the keyboard
/// brings focus there, in place of a ring the host or the theme would draw.
/// `control` must be positioned, as `relative` makes it, for the outline to
/// cover it.
pub(crate) fn focus_drawn(control: Element, shape: InkShape, seed: i64, key: impl Hash) -> Element {
	let ink = Ink::outline(shape, Canvas::new(120.0, 40.0), seed, OPENBUDGET).outlined(BALLPOINT);
	let focus = FocusOutline::new(&ink, BALLPOINT, FocusIndicator::WhileFocusVisible, key);
	focus.control(control.child(focus.indicator()))
}

/// What names a framed field on its screen: its accessible name, else its
/// test id, else its placeholder.
fn field_key(field: &Element) -> String {
	let props = &field.props;
	props
		.accessibility_label
		.clone()
		.or_else(|| props.test_id().map(str::to_owned))
		.or_else(|| props.placeholder.clone())
		.unwrap_or_default()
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
/// It is the same white box with a firm edge as every labelled field, so
/// a screen never mixes two ways of drawing a place to type.
pub fn sketch_input(field: Element) -> Element {
	use std::sync::LazyLock;
	static DEFAULT_INPUT: LazyLock<Ink> = LazyLock::new(|| components::input(1, INPUT_THEME));
	let key = (1, field_key(&field));
	boxed_field(
		&DEFAULT_INPUT,
		// The field fills its box, so a tap anywhere inside it lands.
		field
			.class("min-h-11 w-full border-0 py-3 text-base")
			.class(tone_class("bg", TRANSPARENT))
			.class(BODY)
			.class(crate::theme::TEXT_INK),
		key,
	)
}

/// A single-line editor in the same box as [`sketch_input`].
pub fn sketch_editor(field: Element, seed: i64) -> Element {
	let ink = components::input(seed, INPUT_THEME);
	let key = (seed, field_key(&field));
	boxed_field(&ink, editor_input(field), key)
}

/// The white box behind a field, with the hand-drawn outline on focus.
fn boxed_field(ink: &Ink, field: Element, key: impl Hash) -> Element {
	let focus = FocusOutline::new(ink, BALLPOINT, FocusIndicator::WhileFocused, key);
	field_box()
		.class("justify-center px-3")
		.child(focus.indicator())
		.child(focus.control(field))
}

fn editor_input(field: Element) -> Element {
	// Android's EditText retains its insets after the background is removed.
	field
		.class("min-h-11 w-full border-0 py-3 text-base")
		.class(tone_class("bg", TRANSPARENT))
		.class(BODY)
		.class(tone_class("text", OPENBUDGET.ink()))
}

/// Every typed-in field is the same white box with a firm edge, on any
/// card colour, so a place to type never reads as a line of text. The
/// full Skribble outline is drawn round it on focus, also on native hosts.
fn field_box() -> Element {
	// The box is drawn behind the field rather than around it, so a boxed
	// field takes exactly the room an underlined one did.
	View().class("relative w-full").child(
		View()
			.aria_hidden(true)
			.class("absolute inset-0 rounded-lg border-2")
			.class(crate::theme::BORDER_CONTROL)
			.class(crate::theme::BG_PAPER),
	)
}

pub fn labeled_editor(label: &str, field: Element, seed: i64) -> Element {
	let ink = components::input(seed, INPUT_THEME);
	let focus = FocusOutline::new(&ink, BALLPOINT, FocusIndicator::WhileFocused, (seed, label));
	View()
		.class("gap-1")
		.child(Text(label).class("text-base font-semibold"))
		.child(
			field_box()
				.class("px-2")
				.child(focus.indicator())
				.child(focus.control(editor_input(field.aria_label(label)))),
		)
}

/// A labelled amount field with the currency's symbol written before the
/// figure, so an empty field already says what it holds.
pub fn labeled_money_editor(label: &str, symbol: &str, field: Element, seed: i64) -> Element {
	money_editor(label, symbol, field, seed, false)
}

/// As [`labeled_money_editor`], drawn as the one big figure a form is
/// about: a taller field with large figures.
pub fn hero_money_editor(label: &str, symbol: &str, field: Element, seed: i64) -> Element {
	money_editor(label, symbol, field, seed, true)
}

fn money_editor(label: &str, symbol: &str, field: Element, seed: i64, hero: bool) -> Element {
	let ink = components::input(seed, INPUT_THEME);
	let focus = FocusOutline::new(&ink, BALLPOINT, FocusIndicator::WhileFocused, (seed, label));
	let field = field
		.aria_label(label)
		.class("min-w-0 flex-1 border-0")
		.class(if hero { "min-h-14 py-2 text-2xl" } else { "min-h-11 py-3 text-base" })
		.class(tone_class("bg", TRANSPARENT))
		.class(if hero { crate::theme::FIGURES } else { BODY })
		.class(tone_class("text", OPENBUDGET.ink()));
	View()
		.class("gap-1")
		.child(Text(label).class("text-base font-semibold"))
		.child(
			field_box()
				.class("flex-row items-center gap-1.5 px-2")
				.child(focus.indicator())
				.child(
					Text(symbol.to_owned())
						.aria_hidden(true)
						.class(if hero { "text-2xl font-semibold" } else { "text-base font-semibold" })
						.class(tone_class("text", crate::theme::INK_3)),
				)
				.child(focus.control(field)),
		)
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
	let ink = button_ink(variant, seed, theme);
	let button = drawn_control(
		Pressable(label.clone())
			.class("self-start items-center justify-center min-h-11 px-5 py-3")
			.class(BODY)
			.class(tone_class("text", ink.content_tone()))
			.enabled(!disabled),
		&ink,
		FocusIndicator::WhileFocusVisible,
		(seed, &label),
	)
	.child(Text(label).class(LABEL))
	.on_press(on_press);
	match class {
		Some(class) => button.class(class),
		None => button,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A native app has no style sheet, so a button that cannot be pressed
	/// carries its own look: pale, and flat on the page.
	#[test]
	fn a_disabled_button_looks_disabled_in_a_native_app() {
		use leptoskit::native::tailwind::StyleContext;
		/// The colour of each drawn part and word, and the shadow's opacity.
		fn look(element: &Element, colours: &mut Vec<Option<leptoskit::native::Color>>) -> Option<f32> {
			if element.props.drawing.is_some() || element.props.text.is_some() {
				colours.push(element.props.color);
			}
			let own = (element.props.test_id() == Some("primary-shadow"))
				.then(|| element.props.opacity.unwrap_or(1.0));
			element
				.children
				.iter()
				.fold(own, |shadow, child| look(child, colours).or(shadow))
		}
		let drawn = |enabled: bool| {
			let button = SketchPrimary("Save").enabled(enabled);
			let mut colours = Vec::new();
			let shadow = look(&button.resolved(&StyleContext::default()), &mut colours);
			(colours, shadow)
		};
		let ((lit, lifted), (pale, flat)) = (drawn(true), drawn(false));
		assert_eq!((lifted, flat), (Some(1.0), Some(0.0)));
		assert_eq!(lit.len(), pale.len());
		assert!(lit.last() != pale.last(), "the label keeps its colour");
		assert!(lit.iter().zip(&pale).filter(|(lit, pale)| lit != pale).count() >= 3);
	}

	/// A widget's button comes with the brand's colour behind it, which would
	/// show outside the uneven outline drawn for it.
	#[test]
	fn a_widget_button_has_nothing_behind_its_drawing() {
		use leptoskit::native::tailwind::StyleContext;
		for dark in [false, true] {
			let host = Button("Save").class(tone_class("bg", crate::theme::BRAND));
			let drawn = sketched(host, ButtonVariant::Primary, "save");
			let context = StyleContext {
				dark,
				..StyleContext::default()
			};
			let behind = drawn.resolved(&context).props.background;
			assert_eq!(behind.map(|colour| colour.alpha()), Some(0));
		}
	}

	/// How many drawn focus indicators `element` holds, itself included.
	fn indicators(element: &Element) -> usize {
		usize::from(element.props.focus_indicator().is_some())
			+ element.children.iter().map(indicators).sum::<usize>()
	}

	/// Skribble's focus rule, for the controls this app draws: each turns the
	/// host's focus ring off and carries exactly one drawn indicator, which
	/// redraws its frame. It does not check what the indicator looks like
	/// (LeptosKit's own tests do) or that the browser hides its outline.
	#[test]
	fn drawn_controls_draw_their_own_focus() {
		let buttons = [
			("secondary", SketchButton("Cancel")),
			("primary", SketchPrimary("Sign in")),
			(
				"hand",
				HandButton::builder()
					.label("Continue")
					.on_press(|| {})
					.build(),
			),
			(
				"checkbox",
				crate::components::calm_forms::check("Keep", true, |_| {}),
			),
		];
		for (name, button) in buttons {
			assert!(button.props.draws_own_focus(), "{name} keeps the host ring");
			assert_eq!(indicators(&button), 1, "{name}");
		}

		let framed = sketch_input(TextInput().aria_label("Email"));
		let [frame, indicator, field] = framed.children.as_slice() else {
			panic!("a framed field is its frame, its focus outline and the field");
		};
		assert_eq!(frame.props.focus_indicator(), None);
		assert_eq!(
			indicator.props.focus_indicator(),
			Some(FocusIndicator::WhileFocused)
		);
		assert!(field.props.draws_own_focus());
		assert!(!framed.props.draws_own_focus());

		let labelled = labeled_editor("Project", TextInput(), 1);
		assert_eq!(indicators(&labelled), 1);
		let input = labelled.children.last().unwrap().children.last().unwrap();
		assert!(input.props.draws_own_focus());
		assert_eq!(input.props.accessibility_label.as_deref(), Some("Project"));
	}
}

/// A sticker card: `content` on a hand-drawn rectangle washed in `hue`,
/// outlined in the hue's pen, with a solid copy of it set a few points down
/// and right behind, like a cut-paper card lifted off the page. It gives a
/// surface depth without a shadow, which no host draws the same way.
///
/// `content` brings its own padding.
pub(crate) fn sticker(hue: crate::theme::Hue, seed: i64, content: Element) -> Element {
	sticker_sized(hue, seed, content, "")
}

/// A sticker as tall as its parent, so a row of them lines up even when
/// one says more than the others. The parent must have a height to fill,
/// such as a stretched item in a row.
pub(crate) fn tall_sticker(hue: crate::theme::Hue, seed: i64, content: Element) -> Element {
	sticker_sized(hue, seed, content, "h-full")
}

/// A sticker for a card taller than it is wide, such as a dated card on a
/// phone: drawn on a square canvas, so its wobbly edge stays at the rim
/// instead of stretching into the words. It is as tall as its words in a
/// column, and as its row in a grid of 900 points or more.
pub(crate) fn tall_card_sticker(hue: crate::theme::Hue, seed: i64, content: Element) -> Element {
	sticker_drawn(
		hue,
		seed,
		content,
		"min-[900px]:h-full",
		Canvas::new(320.0, 320.0),
	)
}

fn sticker_sized(hue: crate::theme::Hue, seed: i64, content: Element, size: &str) -> Element {
	sticker_drawn(hue, seed, content, size, Canvas::new(320.0, 120.0))
}

fn sticker_drawn(
	hue: crate::theme::Hue,
	seed: i64,
	content: Element,
	size: &str,
	canvas: Canvas,
) -> Element {
	use leptoskit_skribble::FillStyle;
	let shadow = Ink::outline(InkShape::Rectangle, canvas, seed + 1, OPENBUDGET)
		.outlined(hue.pen)
		.filled(FillStyle::Solid, hue.fill);
	let face = Ink::outline(InkShape::Rectangle, canvas, seed, OPENBUDGET)
		.outlined(hue.pen)
		.filled(FillStyle::Solid, hue.wash);
	View()
		.class("relative min-w-0 pb-[5px] pr-[5px]")
		.class(size)
		.child(
			View()
				.class("absolute top-[5px] left-[5px] right-0 bottom-0")
				.aria_hidden(true)
				.child(layer(&shadow.drawing())),
		)
		.child(
			View()
				.class("relative min-w-0")
				.class(size)
				.child(layer(&face.drawing()))
				.child(content),
		)
}

