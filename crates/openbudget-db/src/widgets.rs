//! Widgets a person keeps, the dashboards they are on, the changes their
//! buttons asked for, and the gallery widgets are shared through.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Id;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

use crate::budgeting::Entity;

/// A widget a person keeps for one of their budgets. It is theirs alone:
/// other members of the budget do not see it.
#[table(
	name = "widget",
	index(user_id, entity_id, updated_at),
	index(entity_id),
	index(listing_id)
)]
#[derive(Clone)]
pub struct Widget {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub title: String,
	/// The checked `WidgetSpec`, as JSON. It holds no figures and no ids.
	pub spec_json: String,
	/// What the person chose for its settings, as JSON.
	pub settings_json: String,
	/// Counts up each time the widget itself changes.
	pub revision: i32,
	/// The gallery widget it was copied from. Such a widget holds someone
	/// else's words, so it is never given to an AI that can act.
	#[db(on_delete = set_null)]
	pub listing_id: Option<Id<GalleryListing>>,
	/// Which version of it was copied.
	pub listing_version: Option<i32>,
	/// Whether it holds someone else's words. Stays true when the gallery
	/// widget it came from is gone.
	#[db(default = false)]
	pub from_gallery: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// How a widget was before a change, to go back to.
#[table(name = "widget_revision", unique(widget_id, revision))]
#[derive(Clone)]
pub struct WidgetRevision {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub widget_id: Id<Widget>,
	pub revision: i32,
	pub spec_json: String,
	/// What the person asked for, when an AI made this revision.
	pub request: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// A page of widgets, for one person and one budget.
#[table(
	name = "dashboard",
	index(user_id, entity_id, sort_order),
	index(entity_id)
)]
#[derive(Clone)]
pub struct Dashboard {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub title: String,
	/// The widgets in order, each with its width, as JSON.
	pub items_json: String,
	pub sort_order: i32,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// A change a widget's button asked for. The person is shown `summary`, and
/// confirming turns `waiting` into `applied` once and only once.
#[table(
	name = "widget_edit",
	index(user_id, created_at),
	index(entity_id),
	index(widget_id)
)]
#[derive(Clone)]
pub struct WidgetEdit {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = set_null)]
	pub widget_id: Option<Id<Widget>>,
	pub action: String,
	/// The value the button sent, as JSON.
	pub value_json: String,
	/// What the server told the person would change.
	pub summary: String,
	/// The figures that summary was worked out from. A confirmation after
	/// they moved is refused.
	pub basis: String,
	#[db(default = "waiting")]
	pub status: String,
	#[db(created_at)]
	pub created_at: Timestamp,
	pub expires_at: Timestamp,
	pub applied_at: Option<Timestamp>,
}

/// A widget or dashboard someone shares with everyone.
#[table(
	name = "gallery_listing",
	index(status, added, updated_at),
	index(user_id),
	index(content_hash)
)]
#[derive(Clone)]
pub struct GalleryListing {
	pub id: Id<Self>,
	/// Who shared it. Never sent to anyone else.
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// `widget` or `dashboard`.
	pub kind: String,
	pub title: String,
	pub summary: String,
	/// The name the person chose to be shown under.
	pub publisher: String,
	/// The checked widgets, as JSON.
	pub content_json: String,
	/// SHA-256 of `content_json`: what a person agreed to when they added it.
	pub content_hash: String,
	/// What the widgets read and can ask to change, worked out from them.
	pub permissions_json: String,
	/// Counts up each time its author shares a new version.
	pub version: i32,
	/// `listed`, `held` until someone looks at it, or `withdrawn`.
	#[db(default = "listed")]
	pub status: String,
	/// How many people added it.
	#[db(default = 0)]
	pub added: i32,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Someone saying a shared widget is not right. One a person.
#[table(
	name = "gallery_report",
	unique(listing_id, user_id),
	index(user_id),
	on_account_merge = custom
)]
#[derive(Clone)]
pub struct GalleryReport {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub listing_id: Id<GalleryListing>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// `misleading`, `offensive`, `broken` or `other`.
	pub reason: String,
	pub note: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Someone who does not want to see anything another person shares.
#[table(
	name = "gallery_block",
	unique(user_id, blocked_user_id),
	index(blocked_user_id),
	on_account_merge = custom
)]
#[derive(Clone)]
pub struct GalleryBlock {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub blocked_user_id: Id<AuthAccount>,
	#[db(created_at)]
	pub created_at: Timestamp,
}
