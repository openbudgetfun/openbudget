//! What a person has been told, to read in the app.
//!
//! A row says who was told, not who may still know. So each read looks up
//! which budgets the person belongs to now, and with what role: someone
//! removed from a budget, or whose role became too small, finds none of its
//! rows. An archived budget's rows wait until it is brought back.
//!
//! An invitation is for someone who does not belong yet. Its row shows while
//! the person could accept it by its id, under the same rules
//! (`members::open_to`).

use std::collections::HashMap;
use std::collections::HashSet;

use openbudget_api::Notification as Item;
use openbudget_api::NotificationInbox;
use openbudget_db::Connection;
use openbudget_db::Read;

use super::*;

/// Most rows shown, newest first. Rows go after 90 days.
const SHOWN: u64 = 200;

/// Everything `user` was told and may still know, newest first.
///
/// `unread` counts the rows shown, so the count and the list always agree.
pub(super) async fn read(state: &BackendState, user: User) -> Result<NotificationInbox> {
	let db = &state.db;
	let roles: HashMap<Id<Entity>, String> = EntityMember::query()
		.filter(|m| m.user_id.eq(user))
		.all(db)
		.await?
		.into_iter()
		.map(|m| (m.entity_id, m.role))
		.collect();
	let member_of: Vec<_> = roles.keys().copied().collect();
	let budgets: HashMap<Id<Entity>, Entity> = Entity::query()
		.filter(|e| (e.owner_id.eq(user) | e.id.in_list(member_of)) & e.archived_at.is_null())
		.all(db)
		.await?
		.into_iter()
		.map(|e| (e.id, e))
		.collect();
	let belongs: Vec<_> = budgets.keys().copied().collect();
	let invited = Topic::Invited.as_str().to_owned();
	let rows = Notification::query()
		.filter(|n| n.user_id.eq(user) & (n.entity_id.in_list(belongs) | n.topic.eq(invited)))
		.order_by(|n| n.created_at.desc())
		.order_by(|n| n.id.desc())
		.limit(SHOWN)
		.all(db)
		.await?;
	let invites = rows
		.iter()
		.filter(|row| topic_of(row) == Topic::Invited)
		.filter_map(|row| row.subject_id.map(Id::from_uuid))
		.collect();
	let open: HashSet<Id<EntityInvite>> = crate::api::budget::open_to(state, user, invites).await?;
	let here = still_here(db, &rows).await?;
	let items: Vec<Item> = rows
		.into_iter()
		.filter_map(|row| {
			let topic = topic_of(&row);
			let budget = budgets.get(&row.entity_id);
			let may = match (budget, topic) {
				(Some(budget), _) if budget.owner_id == user => true,
				(Some(_), _) => {
					roles
						.get(&row.entity_id)
						.is_some_and(|role| needs(topic).granted_to_member(role))
				}
				(None, Topic::Invited) => {
					row.subject_id
						.is_some_and(|id| open.contains(&Id::from_uuid(id)))
				}
				(None, _) => false,
			};
			may.then(|| {
				Item {
					id: row.id.to_string(),
					topic,
					// An invitation opens by its own id until it is accepted.
					entity_id: budget.map(|budget| budget.id.to_string()),
					entity_name: budget.map(|budget| budget.name.clone()),
					subject_id: row
						.subject_id
						.filter(|id| {
							!matches!(topic, Topic::BillDue | Topic::OverBudget)
								|| here.contains(id)
						})
						.map(|id| id.to_string()),
					created_at: row.created_at.to_rfc3339(),
					read: row.read_at.is_some(),
				}
			})
		})
		.collect();
	Ok(NotificationInbox {
		unread: items.iter().filter(|item| !item.read).count() as u32,
		items,
	})
}

/// The bills and envelopes of `rows` that have not been deleted since. Their
/// screens open on one of them; without it, they open as they are.
async fn still_here(db: &impl Read, rows: &[Notification]) -> Result<HashSet<Uuid>> {
	let about = |topic: Topic| -> Vec<Uuid> {
		rows.iter()
			.filter(|row| topic_of(row) == topic)
			.filter_map(|row| row.subject_id)
			.collect()
	};
	let mut here = HashSet::new();
	let bills = about(Topic::BillDue);
	if !bills.is_empty() {
		let bills: Vec<_> = bills.into_iter().map(Id::from_uuid).collect();
		let found = RecurringTransaction::query()
			.filter(|r| r.id.in_list(bills))
			.all(db)
			.await?;
		here.extend(found.into_iter().map(|bill| bill.id.uuid()));
	}
	let envelopes = about(Topic::OverBudget);
	if !envelopes.is_empty() {
		let envelopes: Vec<_> = envelopes.into_iter().map(Id::from_uuid).collect();
		let found = Envelope::query()
			.filter(|e| e.id.in_list(envelopes))
			.all(db)
			.await?;
		here.extend(found.into_iter().map(|envelope| envelope.id.uuid()));
	}
	Ok(here)
}

/// Marks one of `user`'s rows read. Someone else's, or one that is gone, is
/// left alone without saying so.
pub(super) async fn mark(db: &impl Connection, user: User, id: Id<Notification>) -> Result<()> {
	Notification::update()
		.filter(|n| n.id.eq(id) & n.user_id.eq(user) & n.read_at.is_null())
		.set(|n| n.read_at, Some(leptoskit_db::now()))
		.run(db)
		.await?;
	Ok(())
}

/// Marks everything `user` was told read, up to the row `newest`. What came
/// after the list was read has not been seen, and stays unread.
pub(super) async fn mark_through(
	db: &(impl Read + Connection),
	user: User,
	newest: Id<Notification>,
) -> Result<()> {
	let Some(newest) = Notification::query()
		.filter(|n| n.id.eq(newest) & n.user_id.eq(user))
		.first(db)
		.await?
	else {
		return Ok(());
	};
	Notification::update()
		.filter(|n| n.user_id.eq(user) & n.created_at.lte(newest.created_at) & n.read_at.is_null())
		.set(|n| n.read_at, Some(leptoskit_db::now()))
		.run(db)
		.await?;
	Ok(())
}

/// Marks what told `user` about `invite` read: they have answered it.
pub(crate) async fn answered(tx: &Tx, user: User, invite: Id<EntityInvite>) -> Result<()> {
	let topic = Topic::Invited.as_str().to_owned();
	Notification::update()
		.filter(|n| {
			n.user_id.eq(user)
				& n.topic.eq(topic)
				& n.subject_id.eq(invite.uuid())
				& n.read_at.is_null()
		})
		.set(|n| n.read_at, Some(leptoskit_db::now()))
		.run(tx)
		.await?;
	Ok(())
}

/// A topic this version does not know reads as `Other`.
fn topic_of(row: &Notification) -> Topic {
	serde_json::from_value(serde_json::Value::String(row.topic.clone())).unwrap_or(Topic::Other)
}
