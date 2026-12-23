//! What the app and the server say to each other about widgets.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use serde::Deserialize;
use serde::Serialize;
use serde_json::Map;
use serde_json::Value as Json;

use crate::SettingKind;
use crate::WidgetSpec;

/// What a person chose for a widget's settings, by name: the id of an
/// envelope, group or account, an amount, a number or a text.
pub type Choices = BTreeMap<String, Json>;

/// What a widget reads and can ask to change, worked out from the widget
/// itself and never from what it says about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Permissions {
	/// The sources it reads, by name.
	pub reads: BTreeSet<String>,
	/// The changes its buttons can ask for, by action name.
	pub edits: BTreeSet<String>,
	/// Whether a button opens another screen.
	pub opens: bool,
	/// Whether a button asks the Money guide something.
	pub asks: bool,
}

impl Permissions {
	/// What `self` can do that `before` could not.
	#[must_use]
	pub fn beyond(&self, before: &Self) -> Self {
		Self {
			reads: self.reads.difference(&before.reads).cloned().collect(),
			edits: self.edits.difference(&before.edits).cloned().collect(),
			opens: self.opens && !before.opens,
			asks: self.asks && !before.asks,
		}
	}

	/// Whether there is nothing here.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		*self == Self::default()
	}

	/// Everything either can do.
	#[must_use]
	pub fn and(mut self, other: &Self) -> Self {
		self.reads.extend(other.reads.iter().cloned());
		self.edits.extend(other.edits.iter().cloned());
		self.opens |= other.opens;
		self.asks |= other.asks;
		self
	}
}

/// A row a setting can be: an envelope, a group or an account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
	pub id: String,
	pub name: String,
}

/// A widget's figures, read from the person's own budget just now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Figures {
	pub currency_code: String,
	/// What its document reads: each query's rows, and `settings`.
	pub data: Map<String, Json>,
	/// The settings in effect, those the server picked included and those in
	/// `unanswered` left out.
	pub settings: Choices,
	/// What an envelope, group or account setting can be, by kind.
	pub options: BTreeMap<String, Vec<Row>>,
	/// What the budget has none of yet and a setting needs, such as an
	/// envelope. The app asks for one instead of drawing the widget.
	pub missing: Option<SettingKind>,
	/// The settings only the person can answer: the widget changes the budget,
	/// and nothing says which envelope or account it is meant for. The app
	/// asks instead of drawing the widget. `data` reads the first there is.
	pub unanswered: Vec<String>,
	/// Whether the person may change this budget.
	pub can_edit: bool,
}

/// A widget someone keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedWidget {
	pub id: String,
	pub entity_id: String,
	pub spec: WidgetSpec,
	#[serde(default)]
	pub settings: Choices,
	/// Counts up each time the widget itself changes.
	pub revision: i32,
	#[serde(default)]
	pub permissions: Permissions,
	/// Whether it came from the gallery, so its words are someone else's.
	#[serde(default)]
	pub from_gallery: bool,
	/// A newer version its author shared, waiting for the person's yes.
	#[serde(default)]
	pub update: Option<GalleryUpdate>,
	pub updated_at: String,
}

/// A newer version of a widget from the gallery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryUpdate {
	pub version: i32,
	/// Names the exact content the person agrees to.
	pub hash: String,
	/// What it can do that the version they have cannot.
	pub adds: Permissions,
}

/// A saved widget and its figures.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenWidget {
	pub widget: SavedWidget,
	/// Nothing when this app cannot draw all of it.
	pub figures: Option<Figures>,
}

/// A saved widget in a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetEntry {
	pub id: String,
	pub title: String,
	pub summary: String,
	pub from_gallery: bool,
	pub updated_at: String,
}

/// How a widget was before a change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetVersion {
	pub revision: i32,
	pub title: String,
	/// What the person asked for, when an AI made it.
	#[serde(default)]
	pub request: Option<String>,
	pub created_at: String,
}

/// What the builder made of a request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Composed {
	pub spec: WidgetSpec,
	pub permissions: Permissions,
	pub figures: Figures,
}

/// A change a button asked for, in the server's own words. Nothing has
/// changed yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditPreview {
	pub id: String,
	/// `Move £20.00 from Groceries to Eating out`.
	pub title: String,
	/// What it does to each figure.
	pub changes: Vec<Change>,
	/// Something to know first, such as an envelope going below zero.
	#[serde(default)]
	pub warnings: Vec<String>,
}

/// One figure before and after.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
	pub label: String,
	/// Nothing for something new.
	#[serde(default)]
	pub before: Option<String>,
	pub after: String,
}

/// How wide a widget is on a wide dashboard. A phone shows each full width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Width {
	#[default]
	Half,
	Full,
}

/// A widget's place on a dashboard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Placed {
	pub widget_id: String,
	#[serde(default)]
	pub width: Width,
}

/// A page of widgets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedDashboard {
	pub id: String,
	pub title: String,
	pub items: Vec<Placed>,
}

/// Everything the dashboards screen shows, in one answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDashboards {
	/// Every dashboard of the budget, in order.
	pub dashboards: Vec<SavedDashboard>,
	/// The one that is open.
	#[serde(default)]
	pub open: Option<String>,
	/// The open one's widgets, with their figures.
	pub widgets: Vec<OpenWidget>,
	/// Every widget the person keeps for the budget, newest first.
	pub library: Vec<WidgetEntry>,
	pub can_edit: bool,
}

/// What a gallery entry is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ListingKind {
	#[default]
	Widget,
	Dashboard,
}

/// Where a shared widget stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ListingStatus {
	/// Everyone sees it.
	#[default]
	Listed,
	/// Only its author sees it, until someone at OpenBudget has looked.
	Held,
	/// Its author took it back.
	Withdrawn,
}

/// A widget or dashboard in the gallery, in a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListingEntry {
	pub id: String,
	pub kind: ListingKind,
	pub title: String,
	pub summary: String,
	/// The name its author chose, or nothing for one that ships with
	/// OpenBudget.
	#[serde(default)]
	pub publisher: Option<String>,
	pub permissions: Permissions,
	/// How many people added it.
	pub added: i32,
	/// Whether the person asking shared it.
	#[serde(default)]
	pub mine: bool,
	#[serde(default)]
	pub status: ListingStatus,
}

/// What a gallery card draws: an entry's first widget with made-up
/// figures, so a card shows its look without reading anyone's budget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListingPreview {
	pub spec: WidgetSpec,
	/// Each query's made-up rows, and `settings`.
	pub data: Map<String, Json>,
}

/// One gallery page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GalleryPage {
	pub entries: Vec<ListingEntry>,
	/// Each entry's look, by entry id. An entry whose widgets cannot be
	/// read has none.
	pub previews: BTreeMap<String, ListingPreview>,
	/// Asks for the next page.
	pub next: Option<u32>,
	/// Whether people can share here.
	pub can_share: bool,
}

/// A widget as it is shared: nothing of its author's budget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SharedWidget {
	pub spec: WidgetSpec,
	#[serde(default)]
	pub width: Width,
}

/// A gallery entry in full.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
	pub entry: ListingEntry,
	pub version: i32,
	/// Names this exact content: adding it sends this back, so what is added
	/// is what was looked at.
	pub hash: String,
	pub widgets: Vec<SharedWidget>,
}

/// Whether something can be shared, asked before it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShareCheck {
	/// What has to change first.
	pub problems: Vec<String>,
	/// Names from the person's own budget the widget shows to everyone.
	pub mentions: Vec<String>,
	pub permissions: Permissions,
	/// Whether it goes live at once, or waits for someone to look at it.
	pub reviewed: bool,
}

/// What adding a gallery entry made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
	pub widget_ids: Vec<String>,
	/// The dashboard they are on.
	pub dashboard_id: String,
}

/// Someone whose widgets the person does not want to see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
	pub id: String,
	/// The name they last shared under.
	pub publisher: String,
}
