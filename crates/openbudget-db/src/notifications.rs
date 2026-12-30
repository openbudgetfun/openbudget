//! What each person was told, and what they want to be told.
//!
//! Neither table holds words, amounts or names: a notification is a topic and
//! ids, and what it says is looked up from the topic.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Id;
use leptoskit_db::Json;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

use crate::budgeting::Entity;

/// One thing one person was told. The unique key is what makes it once: two
/// servers, or one that restarts, write the same key.
#[table(
	name = "notification",
	on_account_merge = custom,
	unique(user_id, event_key),
	index(entity_id),
	index(user_id, created_at),
	index(created_at)
)]
#[derive(Clone)]
pub struct Notification {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// The budget it is about. It goes with the budget.
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// What it says, as `openbudget_api::NotificationTopic` is written.
	pub topic: String,
	/// The bill, notice, envelope, connection, invitation or member it is
	/// about. None when it is about the budget as a whole.
	pub subject_id: Option<uuid::Uuid>,
	/// Names the event, from ids and dates alone, such as
	/// `bill:<budget>:2026-12-31`.
	pub event_key: String,
	pub created_at: Timestamp,
	/// When they read it. None until they do.
	pub read_at: Option<Timestamp>,
}

/// Whether one person wants one kind of notification. No row until they say.
#[table(
	name = "notification_choice",
	on_account_merge = custom,
	unique(user_id, kind)
)]
#[derive(Clone)]
pub struct NotificationChoice {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// As `openbudget_api::NotificationKind` is written.
	pub kind: String,
	pub is_on: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Which of a budget's envelopes were over when it was last looked at, so
/// going over can be told from being over.
#[table(name = "over_budget_look")]
#[derive(Clone)]
pub struct OverBudgetLook {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// The month looked at (`YYYYMM`), in the budget's time zone.
	pub month: i32,
	/// The budget's change count then. While it is the same, so is the month.
	pub changes: i64,
	pub over: Json<Vec<uuid::Uuid>>,
}
