//! A saved widget.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::Serialize;

use crate::Query;

/// How large a widget may be.
pub mod limits {
	/// The longest title, in characters.
	pub const TITLE: usize = 60;
	/// The longest summary, in characters.
	pub const SUMMARY: usize = 200;
	/// The longest document, in bytes.
	pub const SOURCE: usize = 16 * 1024;
	/// The most queries.
	pub const QUERIES: usize = 6;
	/// The most settings.
	pub const SETTINGS: usize = 6;
	/// The longest setting label, choice or text value, in characters.
	pub const SETTING_TEXT: usize = 60;
	/// The most choices a setting offers.
	pub const CHOICES: usize = 12;
	/// The most elements a widget draws. A native screen holds 4096, so a
	/// full dashboard leaves room for the app around it.
	pub const ELEMENTS: usize = 420;
	/// The most widgets on one dashboard.
	pub const ON_DASHBOARD: usize = 8;
}

/// A widget: its document, the figures it reads and what the person chooses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WidgetSpec {
	pub title: String,
	/// One line on what it shows, for lists and the gallery.
	#[serde(default)]
	pub summary: String,
	/// The Agent UI document.
	pub source: String,
	/// The data the document reads, by the name it uses for it.
	#[serde(default)]
	pub queries: BTreeMap<String, Query>,
	/// What the person chooses, in the order it is asked.
	#[serde(default)]
	pub settings: Vec<Setting>,
}

/// Something the person chooses for a widget, read in its document as
/// `settings.<name>`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Setting {
	pub name: String,
	/// What the app asks, such as `Which envelope?`.
	pub label: String,
	pub kind: SettingKind,
	/// What a `choice` offers.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub choices: Vec<String>,
	/// The starting value of an `amount`, `number`, `text` or `choice`. An
	/// amount is in whole currency units, such as 250.
	///
	/// A row of the budget starts on the first whose name has one of these
	/// words, tried in order and split by commas: `food, groceries`. An
	/// envelope can start on [`WITH_GOAL`] instead. It is only a start, so
	/// one that finds nothing starts on the first there is.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub default: Option<serde_json::Value>,
}

/// The `default` of an `envelope` setting that starts on the first envelope
/// with a goal.
pub const WITH_GOAL: &str = "goal";

/// What a [`Setting`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingKind {
	/// One of the budget's envelopes; reads as `{id, name}`.
	Envelope,
	/// One of its groups of envelopes; reads as `{id, name}`.
	Group,
	/// One of its accounts; reads as `{id, name}`.
	Account,
	/// An amount of money.
	Amount,
	Number,
	Text,
	/// One of the setting's `choices`.
	Choice,
}

impl SettingKind {
	pub const ALL: [Self; 7] = [
		Self::Envelope,
		Self::Group,
		Self::Account,
		Self::Amount,
		Self::Number,
		Self::Text,
		Self::Choice,
	];

	/// The name in a spec.
	#[must_use]
	pub const fn name(self) -> &'static str {
		match self {
			Self::Envelope => "envelope",
			Self::Group => "group",
			Self::Account => "account",
			Self::Amount => "amount",
			Self::Number => "number",
			Self::Text => "text",
			Self::Choice => "choice",
		}
	}

	/// Whether it names a row of the budget by id.
	#[must_use]
	pub const fn is_row(self) -> bool {
		matches!(self, Self::Envelope | Self::Group | Self::Account)
	}
}

impl WidgetSpec {
	/// The setting called `name`.
	#[must_use]
	pub fn setting(&self, name: &str) -> Option<&Setting> {
		self.settings.iter().find(|setting| setting.name == name)
	}
}
