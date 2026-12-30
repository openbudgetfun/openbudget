//! What OpenBudget tells people outside the screen they are on, and once.
//!
//! Everything that is worth telling someone goes through here:
//!
//! - an [`Event`] says what happened, in ids and dates only;
//! - [`record`] keeps it for each person who may know and wants to, at most
//!   once each, in the transaction of whatever happened;
//! - [`sweep`] looks hourly for what comes with time rather than with a
//!   request;
//! - [`choices`] keeps each person's six switches;
//! - [`inbox`] is where they read it in the app;
//! - [`deliver`] is where phones and browsers plug in.
//!
//! # No words of anyone's own
//!
//! A message shows on lock screens and passes through Apple, Google or a
//! browser vendor. So it never holds an amount or a name. The types see to
//! it: an [`Event`] and a [`Message`] are `Copy`, which nothing holding a
//! `String` can be, and [`words`] answers `&'static str`, which the
//! catalogue gives only for a message without placeholders.
//!
//! # Once
//!
//! An event has a key made of ids and dates, and `notification` holds one
//! row for each person and key. A restart, a second server or a change that
//! is undone and made again all write the same key.
//!
//! # Access
//!
//! Who may know is read from the budget's members while the budget is held,
//! the same hold that removing a member takes. So once someone is removed,
//! nothing more is kept for them. What was kept before is checked again each
//! time it is read.

pub(crate) mod choices;
pub(crate) mod inbox;
pub(crate) mod sweep;
#[cfg(test)]
mod tests;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::NaiveDate;
use leptoskit_auth::Account as AuthAccount;
use openbudget_api::NotificationKind as Kind;
use openbudget_api::NotificationTopic as Topic;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::EntityInvite;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::Notice;
use openbudget_db::Notification;
use openbudget_db::RecurringTransaction;
use openbudget_db::Statement;
use openbudget_db::Timestamp;
use openbudget_db::Tx;
use openbudget_db::Value;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

type User = Id<AuthAccount>;
type Result<T> = std::result::Result<T, ApiError>;

#[derive(Deserialize)]
struct Switch {
	kind: Kind,
	on: bool,
}

/// The one row a call names.
#[derive(Deserialize)]
struct Row {
	id: Id<Notification>,
}

/// Answers one method of `notification`, for the signed-in person's own
/// switches and inbox.
///
/// # Errors
///
/// `AuthRequired` without a session, and `ValidationException` for arguments
/// that are missing or a kind that has no switch.
pub(crate) async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response> {
	let user = state.authenticate(headers).await?;
	let format = WireFormat::negotiate(headers);
	match method {
		"getChoices" => {}
		"setChoice" => {
			let change: Switch = arguments(headers, body, "kind and on are required.")?;
			choices::set(&state.db, user, change.kind, change.on).await?;
		}
		"list" => return Ok(encode_response(format, &inbox::read(state, user).await?)),
		"getUnread" => {
			return Ok(encode_response(
				format,
				&inbox::read(state, user).await?.unread,
			));
		}
		"markRead" => {
			let row: Row = arguments(headers, body, "id is required.")?;
			inbox::mark(&state.db, user, row.id).await?;
			return Ok(encode_response(
				format,
				&inbox::read(state, user).await?.unread,
			));
		}
		"markAllRead" => {
			let newest: Row = arguments(headers, body, "id is required.")?;
			inbox::mark_through(&state.db, user, newest.id).await?;
			return Ok(encode_response(
				format,
				&inbox::read(state, user).await?.unread,
			));
		}
		_ => {
			return Err(ApiError::not_found(format!(
				"Unknown endpoint: /notification/{method}"
			)));
		}
	}
	let choices = choices::all(&state.db, user).await?;
	Ok(encode_response(format, &choices))
}

fn arguments<T: DeserializeOwned>(headers: &HeaderMap, body: &Bytes, missing: &str) -> Result<T> {
	let args: serde_json::Value = decode_body(headers, body)?;
	serde_json::from_value(args).map_err(|_| ApiError::validation(missing))
}

/// Something worth telling someone: which thing, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
	/// Bills are due on a day. One message covers every bill of that day,
	/// since they would all read the same; it opens the first.
	BillDue {
		bill: Id<RecurringTransaction>,
		on: NaiveDate,
	},
	/// A fine or fee has a deadline coming up, told on `day`.
	FineDeadline { notice: Id<Notice>, day: NaiveDate },
	/// An envelope went over in a month (`YYYYMM`).
	OverBudget { envelope: Id<Envelope>, month: i32 },
	/// Transactions arrived that have no envelope.
	ToSort { day: NaiveDate },
	/// A bank connection has not worked since `since`.
	BankStopped { connection: Uuid, since: Timestamp },
	/// Someone was invited to the budget.
	Invited { invite: Id<EntityInvite> },
	/// Someone joined the budget.
	Joined { member: Id<EntityMember> },
	/// It is the day of the weekly look at the budget.
	WeeklyReview { day: NaiveDate },
}

impl Event {
	#[must_use]
	pub fn topic(self) -> Topic {
		match self {
			Self::BillDue { .. } => Topic::BillDue,
			Self::FineDeadline { .. } => Topic::FineDeadline,
			Self::OverBudget { .. } => Topic::OverBudget,
			Self::ToSort { .. } => Topic::ToSort,
			Self::BankStopped { .. } => Topic::BankStopped,
			Self::Invited { .. } => Topic::Invited,
			Self::Joined { .. } => Topic::Joined,
			Self::WeeklyReview { .. } => Topic::WeeklyReview,
		}
	}

	/// The row it opens, when it is about one.
	fn subject(self) -> Option<Uuid> {
		match self {
			Self::BillDue { bill, .. } => Some(bill.uuid()),
			Self::FineDeadline { notice, .. } => Some(notice.uuid()),
			Self::OverBudget { envelope, .. } => Some(envelope.uuid()),
			Self::BankStopped { connection, .. } => Some(connection),
			Self::Invited { invite } => Some(invite.uuid()),
			Self::Joined { member } => Some(member.uuid()),
			Self::ToSort { .. } | Self::WeeklyReview { .. } => None,
		}
	}

	/// What makes it the same event another time. Sorting and the weekly
	/// review leave the budget out: each person gets one, however many
	/// budgets they have.
	fn key(self, budget: Id<Entity>) -> String {
		match self {
			Self::BillDue { on, .. } => format!("bill:{budget}:{on}"),
			Self::FineDeadline { notice, day } => format!("fine:{notice}:{day}"),
			Self::OverBudget { envelope, month } => format!("over:{envelope}:{month}"),
			Self::ToSort { day } => format!("sort:{day}"),
			Self::BankStopped { connection, since } => {
				format!("bank:{connection}:{}", since.timestamp())
			}
			Self::Invited { invite } => format!("invited:{invite}"),
			Self::Joined { member } => format!("joined:{member}"),
			Self::WeeklyReview { day } => format!("review:{day}"),
		}
	}
}

/// What a budget's members need to be allowed to be told. Sorting and bank
/// connections are only for those who can do something about them.
fn needs(topic: Topic) -> RoleLevel {
	match topic {
		Topic::ToSort | Topic::BankStopped => RoleLevel::Editor,
		_ => RoleLevel::Viewer,
	}
}

/// One notification for one person, on its way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
	pub to: User,
	/// All that says which screen to open: the app looks the rest up, as the
	/// person who is signed in.
	pub notification: Id<Notification>,
	pub topic: Topic,
}

/// What a notification says.
#[must_use]
pub fn words(topic: Topic) -> &'static str {
	match topic {
		Topic::BillDue => En.notification_bill_due(),
		Topic::FineDeadline => En.notification_fine_deadline(),
		Topic::OverBudget => En.notification_over_budget(),
		Topic::ToSort => En.notification_to_sort(),
		Topic::BankStopped => En.notification_bank_stopped(),
		Topic::Invited => En.notification_invited(),
		Topic::Joined => En.notification_joined(),
		Topic::WeeklyReview => En.notification_weekly_review(),
		Topic::Other => En.notification_other(),
	}
}

/// Sends what was just recorded to people's phones and browsers. Called once
/// for each [`Message`], after the transaction that recorded it committed.
///
/// It sends nothing yet: delivery is LeptosKit's notifications service, and
/// this is the one place that calls it once OpenBudget has it.
pub async fn deliver(_state: &BackendState, _told: &[Message]) {}

/// Who an event is for, among those who may know.
#[derive(Clone, Copy)]
pub(crate) enum For {
	Everyone,
	One(User),
}

/// Records `event` for the people of `budget`, then delivers it. Answers how
/// many were told: none when the budget is gone or archived, or everyone
/// already was.
pub(crate) async fn tell(
	state: &BackendState,
	budget: Id<Entity>,
	event: Event,
	whom: For,
	now: Timestamp,
) -> Result<usize> {
	let told = state
		.db
		.transaction(async |tx| {
			let Some(entity) = crate::api::budget::held_entity(tx, budget).await? else {
				return Ok(vec![]);
			};
			record_for(tx, &entity, event, whom, now).await
		})
		.await?;
	deliver(state, &told).await;
	Ok(told.len())
}

/// Records `event` for the people of `entity`, which `tx` holds.
pub(crate) async fn record_for(
	tx: &Tx,
	entity: &Entity,
	event: Event,
	whom: For,
	now: Timestamp,
) -> Result<Vec<Message>> {
	if entity.archived_at.is_some() {
		return Ok(vec![]);
	}
	let mut people = crate::api::budget::people_with(tx, entity, needs(event.topic())).await?;
	if let For::One(user) = whom {
		people.retain(|person| *person == user);
	}
	record(tx, entity.id, event, people, now).await
}

/// Records `event` for each of `people` who wants its kind and was not told
/// already. The caller says who may know. Deliver the answer once `tx` has
/// committed.
pub(crate) async fn record(
	tx: &Tx,
	budget: Id<Entity>,
	event: Event,
	people: Vec<User>,
	now: Timestamp,
) -> Result<Vec<Message>> {
	let topic = event.topic();
	let mut told = Vec::new();
	for to in choices::wanting(tx, topic.kind(), people).await? {
		let notification = Id::from_uuid(Uuid::now_v7());
		let sql = "INSERT INTO notification \
			(id, user_id, entity_id, topic, subject_id, event_key, created_at) \
			VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (user_id, event_key) DO NOTHING";
		let kept = tx
			.execute(numbered(
				tx,
				sql,
				vec![
					Value::Uuid(notification.uuid()),
					Value::Uuid(to.uuid()),
					Value::Uuid(budget.uuid()),
					Value::Text(topic.as_str().to_owned()),
					event.subject().map_or(Value::Null, Value::Uuid),
					Value::Text(event.key(budget)),
					Value::Timestamp(now),
				],
			))
			.await?;
		if kept == 1 {
			told.push(Message {
				to,
				notification,
				topic,
			});
		}
	}
	Ok(told)
}

/// A statement written with PostgreSQL's placeholders, for either database.
fn numbered(db: &impl Connection, sql: &str, args: Vec<Value>) -> Statement {
	Statement {
		sql: match db.dialect() {
			Dialect::Postgres => sql.to_owned(),
			Dialect::Sqlite => sql.replace('$', "?"),
		},
		args,
	}
}
