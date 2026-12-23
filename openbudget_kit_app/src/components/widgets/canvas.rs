//! Draws a widget's document in OpenBudget's colours, with the person's own
//! figures in it.

use std::sync::Arc;

use leptoskit::native::Color;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit::reactive::UpdateUntracked as _;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::Tone;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Figures;
use openbudget_widgets::SettingKind;
use openbudget_widgets::Theme;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::WidgetView;
use openbudget_widgets::Widgets;
use serde_json::Map;
use serde_json::Value;

use super::desk::Desk;
use super::desk::Subject;
use crate::components::calm::Unavailable as _;
use crate::components::ledger_icons::Icon;
use crate::components::sketch::SketchButton;
use crate::components::sketch::sketched;
use crate::remember_keyed;
use crate::theme::*;

/// The colours a document's roles stand for. The series start with hues
/// that stay apart for colour-blind readers, one light and one dark.
fn theme() -> Theme {
	const ROLES: [(&str, Tone); 16] = [
		("accent", BRAND),
		("on-accent", PAPER),
		("positive", FUNDED_PEN),
		("warning", NEEDS_MONEY_PEN),
		("negative", OVERSPENT_PEN),
		("surface", MIST),
		("line", RULE),
		("muted", INK_2),
		("series-1", GRAPE.fill),
		("series-2", SUN.fill),
		("series-3", TEAL.fill),
		("series-4", PINK.fill),
		("series-5", SKY.fill),
		("series-6", LIME.fill),
		("series-7", CORAL.fill),
		("series-8", SLATE.fill),
	];
	let colour = |ink: leptoskit_skribble::colorway::Rgba| {
		Color::rgba(ink.red, ink.green, ink.blue, ink.alpha)
	};
	ROLES
		.into_iter()
		.fold(Theme::default(), |theme, (role, tone)| {
			theme.color(role, colour(tone.light), colour(tone.dark), "")
		})
}

/// A renderer with OpenBudget's look and the app's own size of control.
/// A picture (`look`) keeps its controls out of reach, so the Tab key moves
/// from card to card rather than through every control it draws.
fn view(currency_code: &str, look: bool) -> WidgetView {
	// A thumb needs 44 points, which a document cannot take away.
	const CONTROL: &str = "min-h-11";
	const SIZED: [&str; 3] = ["Select", "DateField", "Tab"];
	// Every part of the grammar a person can press, type in or move.
	const REACHABLE: [&str; 17] = [
		"Button",
		"Pressable",
		"Select",
		"DateField",
		"Tabs",
		"Tab",
		"Details",
		"Slider",
		"NumberField",
		"TextField",
		"Toggle",
		"Stepper",
		"Choice",
		"Checklist",
		"EditList",
		"Envelope",
		"DataTable",
	];
	let view = WidgetView::new(currency_code, theme(), Widgets::All)
		.pickers(cfg!(all(target_arch = "wasm32", feature = "web")));
	REACHABLE.into_iter().fold(view, move |view, name| {
		let sized = SIZED.contains(&name);
		view.finish(name, move |control, props| {
			let finish = |control: Element| {
				let control = if sized {
					control.class(CONTROL)
				} else {
					control
				};
				drawn_edge(name, control, props)
			};
			// The size and the edge belong to a field's box. A label over it
			// and a currency's symbol beside it each hold it as their last.
			let field = matches!(name, "Select" | "DateField" | "TextField" | "NumberField");
			let around = usize::from(field && props.has("label"))
				+ usize::from(name == "NumberField" && props.text_or("format", "") == "money");
			let control = on_last(control, around, finish);
			if look {
				out_of_tab_order(control).enabled(false)
			} else {
				control
			}
		})
	})
}

/// The app's own look on a widget's controls: its hand-drawn buttons, and a
/// firm outline around a field, the same whether it is typed in or opens a
/// list or a calendar.
fn drawn_edge(name: &str, control: Element, props: &openbudget_widgets::Props) -> Element {
	match name {
		"Button" => {
			let variant = if props.text_or("variant", "primary") == "secondary" {
				ButtonVariant::Secondary
			} else {
				ButtonVariant::Primary
			};
			let key = (props.get("value").to_json(), props.get("to").to_json());
			let label = control.props.text.clone();
			// The document leaves a button waiting until what it needs has
			// been chosen or typed.
			let waiting = control.props.enabled == Some(false);
			sketched(control, variant, ("widget", label, key))
				.unavailable(waiting.then(|| En.widgets_press_incomplete()))
		}
		"Select" | "DateField" | "TextField" | "NumberField" => {
			control.class("border-2").class(BORDER_CONTROL)
		}
		_ => control,
	}
}

/// `element` with what is last inside it, `around` levels down, put through
/// `finish`.
fn on_last(
	mut element: Element,
	around: usize,
	finish: impl FnOnce(Element) -> Element,
) -> Element {
	if around == 0 {
		return finish(element);
	}
	if let Some(last) = element.children.pop() {
		element.children.push(on_last(last, around - 1, finish));
	}
	element
}

/// Opens the settings of a widget.
pub(crate) type Choose = Arc<dyn Fn() + Send + Sync>;

/// Draws `spec` with `figures`, or says why it cannot be drawn. One that
/// waits to hear which envelope or account it is for offers `choose`.
///
/// `key` names the widget's place on the screen. What the person typed into
/// it is kept while that place shows the same document, and forgotten once a
/// change it asked for is made.
#[track_caller]
pub(crate) fn canvas(
	desk: &Desk,
	key: &str,
	subject: Subject,
	spec: &WidgetSpec,
	figures: Option<&Figures>,
	choose: Option<Choose>,
) -> Element {
	let waits =
		figures.is_some_and(|figures| figures.missing.is_none() && !figures.unanswered.is_empty());
	if waits && !matches!(subject, Subject::Look) {
		return instead(
			Icon::Settings,
			En.widgets_choose_first(),
			choose.map(|choose| SketchButton(En.widgets_choose()).on_press(move || choose())),
		);
	}
	drawn_canvas(desk, key, subject, spec, figures, false)
}

/// A card's picture of a widget: drawn like [`canvas`], with its controls
/// switched off and out of the Tab order, since the card is what is pressed.
#[track_caller]
pub(crate) fn picture(desk: &Desk, key: &str, spec: &WidgetSpec, figures: &Figures) -> Element {
	drawn_canvas(desk, key, Subject::Look, spec, Some(figures), true)
}

#[track_caller]
fn drawn_canvas(
	desk: &Desk,
	key: &str,
	subject: Subject,
	spec: &WidgetSpec,
	figures: Option<&Figures>,
	inert: bool,
) -> Element {
	let Some(figures) = figures else {
		return instead(Icon::Refresh, En.widgets_too_new(), None);
	};
	if crate::services::display::get().money.hidden {
		// The app hides amounts it wrote. In a widget an amount can be a
		// bar's height or a number with no currency, so none of it shows.
		return instead(Icon::Lock, En.widgets_hidden(), None);
	}
	if let Some(missing) = figures.missing {
		return needs(desk, missing);
	}
	let currency = figures.currency_code.as_str();
	let decimals = openbudget_money::currency_decimals_for_code(currency);
	let can_edit = figures.can_edit;
	let (changed, made) = desk.made();
	let kept = remember_keyed(&(key, &spec.source, currency, can_edit), || {
		let desk = desk.clone();
		let place = key.to_owned();
		let view = view(currency, inert).on_press(move |action, value| {
			desk.press(&place, &subject, can_edit, decimals, action, value);
		});
		(view, Map::<String, Value>::new(), made)
	});
	let view = kept.with_untracked(|(view, data, seen)| {
		if *seen != made && changed == key {
			view.reset();
		}
		if *data != figures.data {
			view.set_data(&figures.data);
		}
		view.clone()
	});
	kept.update_untracked(|(_, data, seen)| {
		if *data != figures.data {
			data.clone_from(&figures.data);
		}
		*seen = made;
	});
	let mut drawn = view.draw(&spec.source);
	if inert {
		drawn.element = out_of_tab_order(drawn.element);
	}
	View()
		.test_id("widget-canvas")
		// Where the widget's words begin and end, for someone who hears the
		// screen rather than sees its frame.
		.role(Role::Group)
		.aria_label(En.widgets_canvas(&spec.title))
		.class("w-full min-w-0 gap-3")
		.child(drawn.element)
		.children(drawn.incomplete.then(|| {
			Text(En.widgets_incomplete())
				.class("text-sm")
				.class(TEXT_INK_2)
		}))
}

/// Takes every part of a picture out of the Tab order, whatever the widget
/// draws (a "How this is worked out" fold is a button too).
fn out_of_tab_order(mut element: Element) -> Element {
	element.children = element.children.into_iter().map(out_of_tab_order).collect();
	element.tab_index(-1)
}

/// What a widget needs before it can show anything.
fn needs(desk: &Desk, missing: SettingKind) -> Element {
	let entity_id = desk.entity_id.clone();
	let navigation = desk.navigation.clone();
	if missing == SettingKind::Account {
		return instead(
			Icon::Accounts,
			En.widgets_needs_account(),
			Some(SketchButton(En.widgets_open_accounts()).on_press(move || {
				navigation.navigate(crate::routes::Accounts::new(entity_id.clone()));
			})),
		);
	}
	instead(
		Icon::Plan,
		En.widgets_needs_envelope(),
		Some(SketchButton(En.widgets_open_plan()).on_press(move || {
			navigation.navigate(crate::routes::Plan::new(entity_id.clone()));
		})),
	)
}

/// A sentence where the widget would be, and the step that helps.
fn instead(icon: Icon, sentence: &str, fix: Option<Element>) -> Element {
	View()
		.test_id("widget-instead")
		.class("w-full items-start gap-3 rounded-lg px-3 py-3")
		.class(BG_MIST)
		.child(
			View()
				.class("w-full flex-row items-start gap-2")
				.child(
					View()
						.aria_hidden(true)
						.class("pt-0.5")
						.child(icon.draw("size-5 shrink-0", INK_2)),
				)
				.child(
					Text(sentence.to_owned())
						.class("min-w-0 flex-1 text-base")
						.class(LARGE_LEADING),
				),
		)
		.children(fix)
}

#[cfg(test)]
mod tests {
	use leptoskit::native::tailwind::StyleContext;

	use super::*;

	/// A widget's button comes with a colour behind it, which would show
	/// outside the uneven outline that is drawn for it.
	#[test]
	fn a_widget_button_has_nothing_behind_its_drawing() {
		fn buttons(element: &Element, found: &mut Vec<Option<u8>>) {
			if element.props.accessibility_label.as_deref() == Some("Save") {
				found.push(element.props.background.map(|colour| colour.alpha()));
			}
			element
				.children
				.iter()
				.for_each(|child| buttons(child, found));
		}
		let source = r#"<Button action="ask" value="a">Save</Button>
<Button action="ask" value="b" variant="secondary">Save</Button>"#;
		let drawn = view("GBP", false).on_press(|_, _| {}).draw(source);
		assert!(!drawn.incomplete);
		for dark in [false, true] {
			let context = StyleContext {
				dark,
				..StyleContext::default()
			};
			let mut found = Vec::new();
			buttons(&drawn.element.resolved(&context), &mut found);
			assert_eq!(found, [Some(0), Some(0)], "dark: {dark}");
		}
	}
}
