//! Emails the deadline reminders people turned on for tracked notices
//! (parking, fines, fees), as the earlier server's hourly sweep did: 7, 3
//! and 1 days before a deadline and on the day, from 08:00 in the budget's
//! time zone, at most one email per notice per day, to the budget owner's
//! confirmed address.
//!
//! Delivery order follows the earlier server: send, then stamp
//! `last_reminded_on`. A reminder is therefore never lost, and the only way
//! it can repeat is the stamp failing after the provider accepted it (or the
//! process dying in between); a webhook provider deduplicates that repeat by
//! the idempotency key `notice-reminder:<notice>:<day>`. Two runners cannot
//! both send: on PostgreSQL each notice is re-read under its row lock, so
//! the second runner waits and then sees the first one's stamp. A failed
//! send stamps nothing, so the next hourly run tries again.

use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Notice;
use openbudget_db::Statement;
use openbudget_db::Tx;
use openbudget_mail::letters;

use super::Now;
use super::Outcome;
use super::Report;
use crate::BackendState;
use crate::api::planning::notice_reminder;
use crate::mail::Mail;
use crate::mail::reminders;

/// One sweep at `now`. Without a mail sender that really delivers, it
/// sends nothing and stamps nothing.
pub(crate) async fn run(state: &BackendState, now: Now) -> Outcome {
	let Some(mailer) = state.auth_mailer.clone() else {
		return Err("mail is not configured");
	};
	let rows = Notice::query()
		.filter(|n| {
			n.remind_by_email.eq(true)
				& (n.status.eq("open".to_owned()) | n.status.eq("challenged".to_owned()))
		})
		.all(&state.db)
		.await
		.map_err(|_| "database unavailable")?;
	let mut report = Report::default();
	for n in rows {
		match remind(state, mailer.as_ref(), n, now).await {
			Ok(true) => report.done += 1,
			Ok(false) => report.skipped += 1,
			Err(()) => report.failed += 1,
		}
	}
	Ok(report)
}

async fn entity(db: &impl openbudget_db::Read, n: &Notice) -> Result<Option<Entity>, ()> {
	Entity::query()
		.filter(|e| e.id.eq(n.entity_id))
		.first(db)
		.await
		.map_err(|_| ())
}

/// Row lock on PostgreSQL. SQLite has one writer and one instance.
pub(super) async fn lock(tx: &Tx, table: &'static str, key: uuid::Uuid) -> Result<(), ()> {
	if tx.dialect() == Dialect::Postgres {
		tx.execute(Statement {
			sql: format!("SELECT id FROM \"{table}\" WHERE id=$1 FOR UPDATE"),
			args: vec![openbudget_db::Value::Uuid(key)],
		})
		.await
		.map_err(|_| ())?;
	}
	Ok(())
}

/// `Ok(true)` sent, `Ok(false)` nothing due, `Err` a failure worth counting.
async fn remind(
	state: &BackendState,
	mailer: &dyn crate::mail::Sender,
	n: Notice,
	now: Now,
) -> Result<bool, ()> {
	// A cheap check without locks first: most notices earn nothing today.
	let Some(e) = entity(&state.db, &n).await? else {
		return Ok(false);
	};
	if notice_reminder(&n, &e, now).is_none() {
		return Ok(false);
	}
	// Only the budget owner is written to, as before: never other members.
	let Some(to) = reminders::recipient(&state.db, e.owner_id).await else {
		return Ok(false);
	};
	let tx = state.db.begin().await.map_err(|_| ())?;
	lock(&tx, "notice", n.id.uuid()).await?;
	// Re-read under the lock: paid, cancelled, deleted, turned off or already
	// reminded by another runner since the first read all end here.
	let fresh = Notice::query()
		.filter(|r| r.id.eq(n.id) & r.entity_id.eq(e.id))
		.first(&tx)
		.await
		.map_err(|_| ())?;
	let (Some(fresh), Some(e)) = (fresh, entity(&tx, &n).await?) else {
		let _ = tx.rollback().await;
		return Ok(false);
	};
	let Some((day, reminder)) = notice_reminder(&fresh, &e, now) else {
		let _ = tx.rollback().await;
		return Ok(false);
	};
	let mail = Mail::new(to, letters::notice_reminder(&reminder, &e.id.to_string()));
	let key = format!("notice-reminder:{}:{}", fresh.id, day.date_naive());
	if mailer.send_once(mail, &key).await.is_err() {
		let _ = tx.rollback().await;
		return Err(());
	}
	// Only this column changes, so an edit saved meanwhile keeps its fields.
	let sql = if tx.dialect() == Dialect::Postgres {
		"UPDATE notice SET last_reminded_on=$1 WHERE id=$2"
	} else {
		"UPDATE notice SET last_reminded_on=?1 WHERE id=?2"
	};
	tx.execute(Statement {
		sql: sql.into(),
		args: vec![
			openbudget_db::Value::Timestamp(day),
			openbudget_db::Value::Uuid(fresh.id.uuid()),
		],
	})
	.await
	.map_err(|_| ())?;
	tx.commit().await.map_err(|_| ())?;
	Ok(true)
}
