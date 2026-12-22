//! Drawing a widget, on the device or, to check one, on the server.

use std::collections::BTreeMap;

use leptoskit_agent_ui::AgentUi;
use leptoskit_agent_ui::Currency;
use leptoskit_agent_ui::Limits;
use leptoskit_agent_ui::Theme;
use leptoskit_agent_ui::Value;
use leptoskit_agent_ui::Widgets;
use leptoskit_native::Element;
use serde_json::Map;
use serde_json::Number;
use serde_json::Value as Json;

use crate::action::actions;
use crate::limits;

/// The deepest JSON a value holds.
const DEEPEST: usize = 6;
/// The most items and fields a value holds in all.
const MOST_VALUES: usize = 20_000;

/// The renderer every widget goes through, on both ends: OpenBudget's
/// actions, the budget's own currency, and room for a full dashboard.
#[must_use]
pub(crate) fn renderer(currency_code: &str) -> AgentUi {
	let decimals = openbudget_money::currency_decimals_for_code(currency_code);
	let symbol = openbudget_money::currency_symbol_for_code(currency_code);
	actions()
		.into_iter()
		.fold(AgentUi::new(), AgentUi::action)
		.currency(Currency::new(symbol).code(currency_code).decimals(decimals))
		.limits(Limits {
			max_source_bytes: limits::SOURCE,
			max_nodes: limits::ELEMENTS,
			max_depth: 16,
			max_variables: 48,
			max_list: 400,
			max_chart_points: 400,
			..Limits::default()
		})
}

/// What this build of the app can draw, for the server to write within: an
/// app installed last year is never sent a component it does not know.
#[must_use]
pub fn capabilities() -> String {
	renderer("GBP").capabilities().to_string()
}

/// A JSON value as a document reads it, unless it is too large or too deep.
#[must_use]
pub fn value_from_json(json: &Json) -> Option<Value> {
	fn convert(json: &Json, depth: usize, left: &mut usize) -> Option<Value> {
		*left = left.checked_sub(1)?;
		if depth > DEEPEST {
			return None;
		}
		Some(match json {
			Json::Null => Value::Null,
			Json::Bool(flag) => Value::Bool(*flag),
			Json::Number(number) => Value::Number(number.as_f64()?),
			Json::String(text) => Value::Text(text.clone()),
			Json::Array(items) => Value::List(
				items
					.iter()
					.map(|item| convert(item, depth + 1, left))
					.collect::<Option<_>>()?,
			),
			Json::Object(fields) => Value::Record(
				fields
					.iter()
					.map(|(name, field)| Some((name.clone(), convert(field, depth + 1, left)?)))
					.collect::<Option<BTreeMap<_, _>>>()?,
			),
		})
	}
	convert(json, 0, &mut MOST_VALUES.clone())
}

fn json_from_value(value: &Value) -> Json {
	match value {
		Value::Null => Json::Null,
		Value::Bool(flag) => Json::Bool(*flag),
		Value::Number(number) => Number::from_f64(*number).map_or(Json::Null, Json::Number),
		Value::Text(text) => Json::String(text.clone()),
		Value::List(items) => Json::Array(items.iter().map(json_from_value).collect()),
		Value::Record(fields) => Json::Object(
			fields
				.iter()
				.map(|(name, field)| (name.clone(), json_from_value(field)))
				.collect(),
		),
	}
}

/// One widget on screen. Keep it while the widget stays open: it holds what
/// the person typed and chose, which new figures do not reset.
#[derive(Clone)]
pub struct WidgetView {
	ui: AgentUi,
}

/// A widget's elements, and whether all of it could be drawn.
pub struct Drawn {
	pub element: Element,
	/// Whether something in it could not be drawn, such as a component this
	/// version of the app does not know.
	pub incomplete: bool,
}

impl WidgetView {
	/// A widget for a budget in `currency_code`, drawn in the app's `theme`.
	#[must_use]
	pub fn new(currency_code: &str, theme: Theme, widgets: Widgets) -> Self {
		Self {
			ui: renderer(currency_code)
				.theme(theme)
				.widgets(widgets)
				.show_errors(false),
		}
	}

	/// Opens long lists in the platform's own picker, where it has one.
	#[must_use]
	pub fn pickers(self, native: bool) -> Self {
		Self {
			ui: self.ui.pickers(native),
		}
	}

	/// Dresses a component the renderer drew, such as every `Button`.
	#[must_use]
	pub fn finish(
		self,
		name: &str,
		finish: impl Fn(Element, &leptoskit_agent_ui::Props) -> Element + Send + Sync + 'static,
	) -> Self {
		Self {
			ui: self.ui.finish(name, finish),
		}
	}

	/// Hears each press of a button that sends an action, with its value.
	/// The press has changed nothing.
	#[must_use]
	pub fn on_press(self, handler: impl Fn(String, Json) + Send + Sync + 'static) -> Self {
		Self {
			ui: self.ui.on_action(move |action| {
				handler(action.name.clone(), json_from_value(&action.value))
			}),
		}
	}

	/// Puts the server's figures in, or newer ones.
	pub fn set_data(&self, data: &Map<String, Json>) {
		for (name, json) in data {
			if let Some(value) = value_from_json(json) {
				self.ui.set_data(name, value);
			}
		}
	}

	/// Forgets what the person typed and chose, such as once it is saved.
	pub fn reset(&self) {
		self.ui.reset();
	}

	/// What an input or formula holds now.
	#[must_use]
	pub fn value(&self, name: &str) -> Option<Json> {
		self.ui.value(name).as_ref().map(json_from_value)
	}

	/// Draws `source`.
	#[must_use]
	pub fn draw(&self, source: &str) -> Drawn {
		let rendered = self.ui.render(source);
		Drawn {
			incomplete: rendered.partial || !rendered.diagnostics.is_empty(),
			element: rendered.element,
		}
	}
}
