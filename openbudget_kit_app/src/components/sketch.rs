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
	let bare = button
		.class("min-w-0 rounded-none px-4")
		.class(crate::theme::UNPAINTED);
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

/// `field` written on a ruled line in `line`, as a name is filled in on a
/// paper form: for a list of short answers, where a box round each would be
/// a wall of boxes. The full outline is drawn round it on focus. The field
/// brings the size and ink of its words.
pub(crate) fn ruled_editor(field: Element, line: leptoskit_skribble::Tone, seed: i64, key: impl Hash) -> Element {
	let ink = components::input(seed, INPUT_THEME);
	let focus = FocusOutline::new(&ink, BALLPOINT, FocusIndicator::WhileFocused, (seed, key));
	View()
		.class("relative min-w-0")
		.child(
			View()
				.aria_hidden(true)
				.class("absolute bottom-[7px] left-1 right-1 h-[2px] rounded-[1px]")
				.class(tone_class("bg", line)),
		)
		.child(focus.indicator())
		.child(
			focus.control(
				field
					.class("min-h-11 w-full border-0 px-1 py-2")
					.class(tone_class("bg", TRANSPARENT))
					.class(BODY),
			),
		)
}

/// `field` on a small paper tag outlined in `edge`, with `symbol` before
/// the figure and `end` after it: an amount beside the thing it is for.
///
/// `result`, what a sum in the field comes to, sits under the figure inside
/// the tag. The figure moves up for it, so the tag keeps its size and the
/// row it is in holds still.
pub(crate) fn amount_tag(
	symbol: &str,
	field: Element,
	result: Option<Element>,
	end: Element,
	edge: leptoskit_skribble::Tone,
	key: impl Hash,
) -> Element {
	let seed = 7;
	let ink = components::input(seed, INPUT_THEME);
	let focus = FocusOutline::new(&ink, BALLPOINT, FocusIndicator::WhileFocused, (seed, key));
	View()
		.class("relative w-full flex-row items-center py-[2px] pl-2 pr-1")
		.child(
			// Behind the field, so the focus outline is drawn over the edge
			// and not inside it.
			View()
				.aria_hidden(true)
				.class("absolute inset-0 rounded-xl border-2")
				.class(tone_class("border", edge))
				.class(crate::theme::BG_PAPER),
		)
		.child(focus.indicator())
		.child(
			Text(symbol.to_owned())
				.aria_hidden(true)
				.class("shrink-0 text-base font-semibold")
				.class(tone_class("text", edge)),
		)
		.child(
			focus.control(
				field
					.class("min-h-11 min-w-0 flex-1 border-0 px-0 text-base text-end")
					.class(if result.is_some() { "pt-1 pb-5" } else { "py-2" })
					.class(tone_class("bg", TRANSPARENT))
					.class(crate::theme::FIGURES)
					.class(crate::theme::TEXT_INK),
			),
		)
		.child(end)
		.child(
			View()
				.class("absolute bottom-[4px] left-2 right-8 items-end")
				.children(result),
		)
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
		.class("gap-2")
		.child(Text(label).class("text-base font-semibold"))
		.child(
			field_box()
				.class("px-2")
				.child(focus.indicator())
				.child(focus.control(editor_input(field.aria_label(label)))),
		)
}

/// How a number field is drawn.
#[derive(Clone, Copy)]
pub(crate) struct NumberLook<'a> {
	/// Written before the figure, or empty.
	pub(crate) symbol: &'a str,
	/// Whether it is the one big figure its form is about: taller, with
	/// large figures.
	pub(crate) hero: bool,
	pub(crate) seed: i64,
}

impl NumberLook<'_> {
	/// The plain box of [`labeled_editor`].
	pub(crate) const fn plain(seed: i64) -> Self {
		Self {
			symbol: "",
			hero: false,
			seed,
		}
	}
}

/// A labelled number field with `end`, such as its step buttons, inside the
/// box after the figure.
pub(crate) fn number_editor(
	label: &str,
	look: NumberLook<'_>,
	field: Element,
	end: Element,
) -> Element {
	money_editor(label, look.symbol, field, look.seed, look.hero, end)
}

fn money_editor(
	label: &str,
	symbol: &str,
	field: Element,
	seed: i64,
	hero: bool,
	end: Element,
) -> Element {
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
		.class("gap-2")
		.child(Text(label).class("text-base font-semibold"))
		.child(
			field_box()
				.class("flex-row items-center gap-1.5 px-2")
				.child(focus.indicator())
				.children((!symbol.is_empty()).then(|| {
					Text(symbol.to_owned())
						.aria_hidden(true)
						.class(if hero { "text-2xl font-semibold" } else { "text-base font-semibold" })
						.class(tone_class("text", crate::theme::INK_3))
				}))
				.child(focus.control(field))
				.child(end),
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

	/// Where a card and its outline are once laid out, in points from the
	/// top left of the window.
	struct Drawn {
		/// The card's face: the outline is drawn round it.
		face: leptoskit::native::Frame,
		/// What the card holds, inside its padding.
		content: leptoskit::native::Frame,
		/// How far into the face the outline reaches at most, from the
		/// nearest edge, with the pen's width.
		reach: f32,
	}

	/// `card`, a sticker whose content has the test id `card-content`, laid
	/// out in a window `width` points wide, and where its outline lies. What
	/// the card holds is the content's first child.
	fn drawn(card: impl Fn() -> Element + 'static, width: f32) -> Drawn {
		use leptoskit::native::Frame;
		use leptoskit::native::vector::PathCommand;
		use leptoskit::native::vector::Point;
		use leptoskit_testing::WidgetTester;

		let tester = WidgetTester::new(card, width, 900.0).unwrap();
		let surface = tester.surface();
		let mut frames = std::collections::HashMap::new();
		let mut pending: Vec<_> = surface.root().into_iter().map(|id| (id, 0.0, 0.0)).collect();
		while let Some((id, x, y)) = pending.pop() {
			let mut frame = surface.frame(id).unwrap();
			frame.x += x;
			frame.y += y;
			frames.insert(id, frame);
			pending.extend(surface.children(id).iter().map(|child| (*child, frame.x, frame.y)));
		}
		let content = *frames
			.keys()
			.find(|id| surface.props(**id).test_id() == Some("card-content"))
			.expect("the card holds its content");
		let face = surface.parent(content).unwrap();
		let face_frame: Frame = frames[&face];
		let inside = |point: Point| {
			[
				point.x - face_frame.x,
				face_frame.x + face_frame.width - point.x,
				point.y - face_frame.y,
				face_frame.y + face_frame.height - point.y,
			]
			.into_iter()
			.fold(f32::INFINITY, f32::min)
		};
		let mut reach = 0.0_f32;
		let mut outline = surface.children(face).to_vec();
		outline.retain(|id| *id != content);
		while let Some(id) = outline.pop() {
			outline.extend(surface.children(id));
			let Some(drawing) = &surface.props(id).drawing else {
				continue;
			};
			let at = frames[&id];
			let transform = drawing.transform(at.width, at.height);
			let place = |point: Point| {
				let point = transform.apply(point);
				Point::new(point.x + at.x, point.y + at.y)
			};
			// A fill covers the face; only the lines are the outline.
			for path in drawing.paths().iter().filter(|path| path.fill_paint().is_none()) {
				let mut from = Point::default();
				for command in path.data().commands() {
					let points: Vec<Point> = match *command {
						PathCommand::MoveTo(to) | PathCommand::LineTo(to) => vec![to],
						PathCommand::QuadTo { control, to } => {
							(1..=16)
								.map(|step| {
									let t = step as f32 / 16.0;
									let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * (1.0 - t) * t, t * t);
									Point::new(
										a * from.x + b * control.x + c * to.x,
										a * from.y + b * control.y + c * to.y,
									)
								})
								.collect()
						}
						PathCommand::CubicTo { control1, control2, to } => {
							(1..=16)
								.map(|step| {
									let t = step as f32 / 16.0;
									let u = 1.0 - t;
									let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
									Point::new(
										a * from.x + b * control1.x + c * control2.x + d * to.x,
										a * from.y + b * control1.y + c * control2.y + d * to.y,
									)
								})
								.collect()
						}
						PathCommand::Close => vec![],
					};
					if let Some(last) = points.last() {
						from = *last;
					}
					for point in points {
						reach = reach.max(inside(place(point)));
					}
				}
			}
		}
		Drawn {
			face: face_frame,
			content: frames[&surface.children(content)[0]],
			reach: reach + OPENBUDGET.stroke_width,
		}
	}

	/// A card's content: something `height` points tall, in a view named
	/// for [`drawn`] to find.
	fn content(height: u32) -> Element {
		View()
			.test_id("card-content")
			.class("w-full")
			.child(View().class(format!("w-full h-[{height}px]")))
	}

	/// A card that can grow long keeps its wobbly edge at its rim, however
	/// tall it grows: on a canvas stretched to the card, the wobble grew
	/// with it, and on a card as tall as a setup step ran through its words.
	#[test]
	fn a_tall_card_keeps_its_outline_at_the_rim() {
		let hue = crate::theme::GRAPE;
		type Sticker = fn(crate::theme::Hue, i64, Element) -> Element;
		let stickers: [(&str, Sticker); 3] = [
			("long", long_sticker),
			("tall", tall_sticker),
			("tall card", tall_card_sticker),
		];
		for (name, sticker) in stickers {
			for (width, height) in [(390.0, 300), (390.0, 1500), (1440.0, 1500), (1440.0, 4000)] {
				// A stretched row beside something as tall, which gives a card
				// that fills its row a height to fill. The sticker's shadow
				// takes five points of it.
				let card = drawn(
					move || {
						View()
							.class("w-full flex-row items-stretch")
							.child(
								View()
									.class("min-w-0 flex-1 basis-0")
									.child(sticker(hue, 81, content(height))),
							)
							.child(View().class(format!("w-2 h-[{}px]", height + 5)))
					},
					width,
				);
				assert!(
					card.face.height >= height as f32,
					"{name}: the card holds its content"
				);
				assert!(
					card.reach <= 8.0,
					"{name} at {width} by {height}: the outline reaches {:.1} points into the card",
					card.reach
				);
			}
		}
		// The measure sees the fault: one drawing stretched this tall does
		// reach the words.
		let stretched = drawn(move || sticker(hue, 81, content(1500)), 1440.0);
		assert!(stretched.reach > 20.0, "{:.1}", stretched.reach);
	}

	/// The card a sign-in, a sign-up or a setup step sits on leaves room
	/// clear of its outline above and below what it holds: 40 points on a
	/// wide screen and 24 on a phone, from the innermost edge of the line.
	#[test]
	fn an_entry_card_leaves_room_inside_its_outline() {
		for (width, least) in [(390.0, 24.0), (1440.0, 40.0)] {
			for height in [200, 1500] {
				let card = drawn(
					move || {
						crate::routes::index::entry_page(
							View().child(Text("Sign in")),
							content(height),
							None,
						)
					},
					width,
				);
				let words = card.content;
				let above = words.y - (card.face.y + card.reach);
				let below = (card.face.y + card.face.height - card.reach) - (words.y + words.height);
				assert!(
					above >= least && below >= least,
					"at {width} wide, {height} tall: {above:.1} points clear above and {below:.1} below"
				);
			}
		}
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

/// A sticker for a card that can run long, such as a form or a list: its
/// outline is drawn as a [`Edge::Framed`] frame, so however tall the card
/// grows, the wobble stays within a few points of its rim.
pub(crate) fn long_sticker(hue: crate::theme::Hue, seed: i64, content: Element) -> Element {
	sticker_drawn(hue, seed, content, "", Edge::Framed)
}

/// A sticker as tall as its parent, so a row of them lines up even when
/// one says more than the others. The parent must have a height to fill,
/// such as a stretched item in a row. Its height is the row's, so it is
/// framed like a [`long_sticker`].
pub(crate) fn tall_sticker(hue: crate::theme::Hue, seed: i64, content: Element) -> Element {
	sticker_drawn(hue, seed, content, "h-full", Edge::Framed)
}

/// A sticker for a card taller than it is wide, such as a dated card on a
/// phone, framed like a [`long_sticker`]. It is as tall as its words in a
/// column, and as its row in a grid of 900 points or more.
pub(crate) fn tall_card_sticker(hue: crate::theme::Hue, seed: i64, content: Element) -> Element {
	sticker_drawn(hue, seed, content, "min-[900px]:h-full", Edge::Framed)
}

fn sticker_sized(hue: crate::theme::Hue, seed: i64, content: Element, size: &str) -> Element {
	sticker_drawn(hue, seed, content, size, Edge::Stretched)
}

/// How a sticker's outline meets the size of its card.
#[derive(Clone, Copy)]
enum Edge {
	/// One drawing of the whole outline, stretched to the card. It is the
	/// lightest to draw, and right for a card about as wide and low as its
	/// 320 by 120 canvas, but on a tall card the wobble stretches with it,
	/// into the words.
	Stretched,
	/// The outline in pieces: corners drawn at their own size and edges
	/// that stretch only along their length, so the wobble keeps its size
	/// and stays at the rim. It takes about six times the elements.
	Framed,
}

/// The canvas a sticker is drawn on.
const STICKER_CANVAS: Canvas = Canvas::new(320.0, 120.0);

fn sticker_drawn(
	hue: crate::theme::Hue,
	seed: i64,
	content: Element,
	size: &str,
	edge: Edge,
) -> Element {
	cut_paper(
		Paper {
			outline: hue.pen,
			face: hue.wash,
			shadow_outline: hue.pen,
			shadow: hue.fill,
		},
		seed,
		content,
		size,
		edge,
	)
}

/// A sheet of writing paper: white, inked round the edge and lifted off the
/// page like a [`sticker`]. It fills its parent's height, so sheets side by
/// side line up, and it is framed like a [`long_sticker`]. `content` brings its
/// own padding.
pub(crate) fn paper(seed: i64, content: Element) -> Element {
	cut_paper(
		Paper {
			outline: crate::theme::SECONDARY_OUTLINE,
			face: crate::theme::SHEET,
			shadow_outline: crate::theme::PRIMARY_SHADOW,
			shadow: crate::theme::PRIMARY_SHADOW,
		},
		seed,
		content,
		"h-full",
		Edge::Framed,
	)
}

/// The tones of a piece of cut paper and of the copy behind it.
struct Paper {
	outline: leptoskit_skribble::Tone,
	face: leptoskit_skribble::Tone,
	shadow_outline: leptoskit_skribble::Tone,
	shadow: leptoskit_skribble::Tone,
}

fn cut_paper(paper: Paper, seed: i64, content: Element, size: &str, edge: Edge) -> Element {
	use leptoskit_skribble::FillStyle;
	let shadow = Ink::outline(InkShape::Rectangle, STICKER_CANVAS, seed + 1, OPENBUDGET)
		.outlined(paper.shadow_outline)
		.filled(FillStyle::Solid, paper.shadow);
	let face = Ink::outline(InkShape::Rectangle, STICKER_CANVAS, seed, OPENBUDGET)
		.outlined(paper.outline)
		.filled(FillStyle::Solid, paper.face);
	let draw = |ink: &Ink| match edge {
		Edge::Stretched => layer(&ink.drawing()),
		Edge::Framed => leptoskit_skribble::ink::frame(ink),
	};
	View()
		.class("relative min-w-0 pb-[5px] pr-[5px]")
		.class(size)
		.child(
			View()
				.class("absolute top-[5px] left-[5px] right-0 bottom-0")
				.aria_hidden(true)
				.child(draw(&shadow)),
		)
		.child(
			View()
				.class("relative min-w-0")
				.class(size)
				.child(draw(&face))
				.child(content),
		)
}

