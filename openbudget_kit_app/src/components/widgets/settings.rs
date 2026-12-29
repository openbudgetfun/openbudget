//! The questions a widget asks, such as which envelope it follows.

use std::collections::BTreeMap;

use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Choices;
use openbudget_widgets::Figures;
use openbudget_widgets::Setting;
use openbudget_widgets::SettingKind;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::limits;
use serde_json::Value;
use serde_json::json;

use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::labeled_editor;
use crate::theme::*;

/// What the person has answered so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Answers {
	/// The id of a row, or one of a setting's choices.
	picked: BTreeMap<String, String>,
	/// Amounts, numbers and texts as they are typed.
	typed: BTreeMap<String, String>,
	/// The list that is open.
	open: Option<String>,
}

impl Answers {
	/// The settings in effect, ready to change.
	pub(crate) fn of(spec: &WidgetSpec, chosen: &Choices) -> Self {
		let mut answers = Self::default();
		for setting in &spec.settings {
			// The `default` of a row says where the server starts; it is no row.
			let default = setting.default.as_ref().filter(|_| !setting.kind.is_row());
			let value = chosen.get(&setting.name).or(default);
			match setting.kind {
				SettingKind::Amount | SettingKind::Number | SettingKind::Text => {
					// Nothing said yet comes as a zero, and shows as a gap.
					let said = value.filter(|value| {
						setting.default.is_some() || value.as_f64().is_none_or(|n| n != 0.0)
					});
					answers
						.typed
						.insert(setting.name.clone(), said.map(written).unwrap_or_default());
				}
				_ => {
					if let Some(id) = value.and_then(Value::as_str) {
						answers.picked.insert(setting.name.clone(), id.to_owned());
					}
				}
			}
		}
		// The first question without an answer shows what it can be.
		answers.open = spec
			.settings
			.iter()
			.find(|setting| setting.kind.is_row() && !answers.picked.contains_key(&setting.name))
			.map(|setting| setting.name.clone());
		answers
	}

	/// The answers as the server takes them, or what to say about the first
	/// that is not one.
	pub(crate) fn read(&self, spec: &WidgetSpec, currency_code: &str) -> Result<Choices, String> {
		let mut choices = Choices::new();
		for setting in &spec.settings {
			let typed = || self.typed.get(&setting.name).map_or("", |text| text.trim());
			let value = match setting.kind {
				// Left empty, it starts again on what the widget says.
				SettingKind::Amount | SettingKind::Number if typed().is_empty() => continue,
				SettingKind::Amount => {
					let decimals = openbudget_money::currency_decimals_for_code(currency_code);
					number_field::amount(typed(), decimals, false)
						.and_then(|minor| whole_units(minor, decimals))
						.ok_or_else(|| En.widgets_setting_amount(&setting.label))?
				}
				SettingKind::Number => number_field::worked_out(typed(), &number_kind())
					.parse::<f64>()
					.ok()
					.filter(|number| number.is_finite())
					.map(|number| json!(number))
					.ok_or_else(|| En.widgets_setting_number(&setting.label))?,
				SettingKind::Text => {
					if typed().chars().count() > limits::SETTING_TEXT {
						return Err(En.widgets_setting_text(&setting.label));
					}
					json!(typed())
				}
				_ => match self.picked.get(&setting.name) {
					Some(id) => json!(id),
					// The server picks one, as it did before.
					None => continue,
				},
			};
			choices.insert(setting.name.clone(), value);
		}
		Ok(choices)
	}
}

/// Why the settings cannot be used yet: a question only the person can
/// answer has no answer.
pub(crate) fn still_asks(figures: &Figures, answers: RwSignal<Answers>) -> Option<&'static str> {
	let answered = |name: &String| answers.with(|answers| answers.picked.contains_key(name));
	(!figures.unanswered.iter().all(answered)).then(|| En.widgets_choose_an_answer())
}

/// A stored value as the person would type it.
fn written(value: &Value) -> String {
	match value {
		Value::String(text) => text.clone(),
		Value::Number(number) => {
			let text = number.to_string();
			text.strip_suffix(".0").unwrap_or(&text).to_owned()
		}
		_ => String::new(),
	}
}

/// Minor units as the decimal number a widget's setting holds.
fn whole_units(minor: i64, decimals: u8) -> Option<Value> {
	let digits = usize::from(decimals);
	let text = format!("{minor:0>width$}", width = digits + 1);
	let (whole, part) = text.split_at(text.len() - digits);
	let number: f64 = format!("{whole}.{part}0").parse().ok()?;
	Some(json!(number))
}

/// What a row or choice setting offers, as `(value, name)`.
fn offered(setting: &Setting, figures: &Figures) -> Vec<(String, String)> {
	if setting.kind == SettingKind::Choice {
		return setting
			.choices
			.iter()
			.map(|choice| (choice.clone(), choice.clone()))
			.collect();
	}
	figures
		.options
		.get(setting.kind.name())
		.into_iter()
		.flatten()
		.map(|row| (row.id.clone(), row.name.clone()))
		.collect()
}

/// Any number a widget may ask for, above or below zero.
fn number_kind() -> Kind {
	Kind::number(6, Sign::Signed, "")
}

/// A field for each of the widget's questions.
pub(crate) fn form(spec: &WidgetSpec, figures: &Figures, answers: RwSignal<Answers>) -> Element {
	let now = answers.get();
	View()
		.test_id("widget-settings")
		.class("w-full gap-4")
		.children(spec.settings.iter().enumerate().map(|(index, setting)| {
			let name = setting.name.clone();
			if setting.kind.is_row() || setting.kind == SettingKind::Choice {
				return pick(setting, &offered(setting, figures), &now, answers);
			}
			let kind = match setting.kind {
				SettingKind::Amount => Some(Kind::money(&figures.currency_code, Sign::Unsigned)),
				SettingKind::Number => Some(number_kind()),
				_ => None,
			};
			let label = if setting.kind == SettingKind::Amount {
				En.widgets_setting_in(&setting.label, &figures.currency_code)
			} else {
				setting.label.clone()
			};
			let seed = 700 + index as i64;
			let typed = now.typed.get(&setting.name).cloned().unwrap_or_default();
			let write = move |text: String| {
				answers.update(|answers| {
					answers.typed.insert(name.clone(), text);
				});
			};
			match kind {
				Some(kind) => {
					NumberField::of(&("widget-setting", index), kind, &typed, write).field(
						&label,
						NumberLook::plain(seed),
						&typed,
						"",
						None,
						None,
					)
				}
				None => labeled_editor(
					&label,
					TextInput()
						.value(typed)
						.on_change(move |text| write(text.to_owned())),
					seed,
				),
			}
		}))
		.children(still_asks(figures, answers).map(calm::disabled_reason))
}

/// A question answered from a list: its answer on one row, which opens the
/// list below it.
fn pick(
	setting: &Setting,
	offered: &[(String, String)],
	now: &Answers,
	answers: RwSignal<Answers>,
) -> Element {
	let picked = now.picked.get(&setting.name);
	let shown = picked
		.and_then(|id| offered.iter().find(|(value, _)| value == id))
		.map_or(En.widgets_setting_none(), |(_, name)| name.as_str());
	let open = now.open.as_deref() == Some(setting.name.as_str());
	let row = {
		let name = setting.name.clone();
		calm_forms::picker_row(&setting.label, shown)
			.aria_expanded(open)
			.on_press(move || {
				answers.update(|answers| {
					answers.open = (!open).then(|| name.clone());
				});
			})
	};
	View()
		.class("w-full gap-1")
		.child(row.class("relative"))
		.children(open.then(|| {
			View()
				.class("w-full rounded-lg px-3 py-1")
				.class(BG_MIST)
				.child(calm_forms::radio_group(
					setting.label.clone(),
					"w-full",
					offered.iter().map(|(value, name)| {
						let (setting, value) = (setting.name.clone(), value.clone());
						calm_forms::choice(name, picked == Some(&value)).on_press(move || {
							answers.update(|answers| {
								answers.picked.insert(setting.clone(), value.clone());
								answers.open = None;
							});
						})
					}),
				))
		}))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn spec() -> WidgetSpec {
		serde_json::from_value(json!({
			"title": "Pot", "source": "x",
			"settings": [
				{"name": "pot", "label": "Which envelope?", "kind": "envelope"},
				{"name": "target", "label": "How much?", "kind": "amount", "default": 250},
				{"name": "times", "label": "How many?", "kind": "number"},
				{"name": "note", "label": "A note", "kind": "text"},
			],
		}))
		.unwrap()
	}

	#[test]
	fn answers_go_out_as_they_came_in() {
		let chosen = Choices::from([
			("pot".to_owned(), json!("env-1")),
			("target".to_owned(), json!(19.99)),
			("times".to_owned(), json!(3)),
			("note".to_owned(), json!("Hello")),
		]);
		let answers = Answers::of(&spec(), &chosen);
		assert_eq!(answers.typed["target"], "19.99");
		let read = answers.read(&spec(), "GBP").unwrap();
		assert_eq!(read["pot"], "env-1");
		assert_eq!(read["target"], 19.99);
		assert_eq!(read["times"], 3.0);
		assert_eq!(read["note"], "Hello");
		// A default shows until something is chosen.
		assert_eq!(Answers::of(&spec(), &Choices::new()).typed["target"], "250");
	}

	#[test]
	fn an_amount_keeps_its_digits() {
		assert_eq!(whole_units(5, 2), Some(json!(0.05)));
		assert_eq!(whole_units(1999, 2), Some(json!(19.99)));
		assert_eq!(whole_units(1200, 0), Some(json!(1200.0)));
	}

	#[test]
	fn what_is_not_an_amount_says_which_question() {
		let mut answers = Answers::of(&spec(), &Choices::new());
		answers.typed.insert("target".into(), "lots".into());
		let problem = answers.read(&spec(), "GBP").unwrap_err();
		assert!(problem.contains("How much?"), "{problem}");
	}
}
