//! Emails customers the reminders due on issued, unpaid invoices, as the
//! earlier server's hourly sweep did: three days before the due date, on the
//! day, then one, two and four weeks late (`openbudget_core::invoicing::
//! due_invoice_reminder`). Missed steps are skipped together rather than
//! sent as a burst, and a step on or before the issue date is skipped
//! because the invoice itself told the customer.
//!
//! Never for a draft, paid or void invoice, one whose reminders are off, one
//! that was never sent, one without a customer address, or one in an
//! archived budget (`api::books::invoice::reminder`).
//!
//! Delivery order follows the earlier server: send, record the delivery,
//! then advance `reminders_sent`. A refused send is recorded as a failed
//! delivery and does not advance, so the next run tries the step again. The
//! only repeat is the bookkeeping failing after the provider accepted the
//! email; a webhook provider deduplicates it by the idempotency key
//! `invoice-reminder:<invoice>:<step>`. Each invoice is re-read under its
//! row lock on PostgreSQL, so a second runner waits and then finds the step
//! already counted.

use chrono::Duration;
use chrono::NaiveDate;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Invoice;
use openbudget_db::InvoiceProfile;
use openbudget_db::NewInvoiceDelivery;
use openbudget_db::Statement;

use super::Now;
use super::Outcome;
use super::Report;
use super::notice_reminders::lock;
use crate::BackendState;
use crate::api::books::delivery;
use crate::api::books::invoice;
use crate::mail::Mail;
use crate::mail::template;

/// How many invoices one run looks at, as before.
const BATCH: u64 = 500;

/// The civil date in the budget's time zone at `now`.
pub(crate) fn local_day(e: &Entity, now: Now) -> Option<NaiveDate> {
	let z = jiff::Timestamp::from_second(now.timestamp())
		.ok()?
		.in_tz(&e.time_zone)
		.ok()?;
	NaiveDate::from_ymd_opt(z.year().into(), z.month() as u32, z.day() as u32)
}

/// One sweep at `now`. Without a mail sender that really delivers, it
/// sends nothing and records nothing.
pub(crate) async fn run(state: &BackendState, now: Now) -> Outcome {
	let Some(mailer) = state.auth_mailer.clone() else {
		return Err("mail is not configured");
	};
	// The earliest step is three days before the due date; a day of slack
	// covers every time zone.
	let horizon = (now.date_naive() + Duration::days(4))
		.and_hms_opt(0, 0, 0)
		.expect("midnight")
		.and_utc();
	let rows = Invoice::query()
		.filter(|i| {
			i.status.eq("issued".to_owned())
				& i.reminders_enabled.eq(true)
				& i.customer_email.is_not_null()
				& i.first_sent_at.is_not_null()
				& i.due_date.lte(horizon)
		})
		.limit(BATCH)
		.all(&state.db)
		.await
		.map_err(|_| "database unavailable")?;
	let mut report = Report::default();
	for i in rows {
		match remind(state, mailer.as_ref(), i, now).await {
			Ok(Step::Sent) => report.done += 1,
			Ok(Step::Nothing | Step::Skipped) => report.skipped += 1,
			Err(()) => report.failed += 1,
		}
	}
	Ok(report)
}

enum Step {
	Nothing,
	/// A step counted without an email (it fell on or before issue).
	Skipped,
	Sent,
}

/// The reminder email for `i`, worded as the earlier server's.
pub(crate) fn email(
	state: &BackendState,
	i: &Invoice,
	p: &InvoiceProfile,
	today: NaiveDate,
) -> Option<Mail> {
	let midnight = today.and_hms_opt(0, 0, 0)?.and_utc();
	let mut data = delivery::message(state, i, p, midnight, None).ok()?;
	data.kind = template::Kind::Reminder;
	data.subject = if data.invoice.late {
		format!(
			"Overdue: invoice {} from {}",
			data.invoice.number, data.brand.name
		)
	} else {
		format!(
			"Reminder: invoice {} is due on {}",
			data.invoice.number, data.invoice.due_date
		)
	};
	data.validate().ok()?;
	let (subject, rendered) = template::render(&data);
	Some(Mail {
		to: data.to.trim().to_owned(),
		reply_to: data
			.reply_to
			.as_deref()
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.map(str::to_owned),
		subject,
		text: rendered.text,
		html: rendered.html,
	})
}

async fn remind(
	state: &BackendState,
	mailer: &dyn crate::mail::Sender,
	i: Invoice,
	now: Now,
) -> Result<Step, ()> {
	let e = Entity::query()
		.filter(|e| e.id.eq(i.entity_id))
		.first(&state.db)
		.await
		.map_err(|_| ())?;
	let Some(e) = e else { return Ok(Step::Nothing) };
	let Some(today) = local_day(&e, now) else {
		return Err(());
	};
	if invoice::reminder(&i, e.archived_at.is_some(), today).is_none() {
		return Ok(Step::Nothing);
	}
	let tx = state.db.begin().await.map_err(|_| ())?;
	lock(&tx, "invoice", i.id.uuid()).await?;
	// Re-read under the lock: paid, voided, reminders turned off, address
	// removed or the step already counted by another runner all end here.
	let fresh = Invoice::query()
		.filter(|r| r.id.eq(i.id) & r.entity_id.eq(e.id))
		.first(&tx)
		.await
		.map_err(|_| ())?;
	let e = Entity::query()
		.filter(|r| r.id.eq(i.entity_id))
		.first(&tx)
		.await
		.map_err(|_| ())?;
	let (Some(fresh), Some(e)) = (fresh, e) else {
		let _ = tx.rollback().await;
		return Ok(Step::Nothing);
	};
	let Some(step) = invoice::reminder(&fresh, e.archived_at.is_some(), today) else {
		let _ = tx.rollback().await;
		return Ok(Step::Nothing);
	};
	let postgres = tx.dialect() == Dialect::Postgres;
	let mut outcome = Step::Skipped;
	if step.send {
		let profile = InvoiceProfile::query()
			.filter(|p| p.entity_id.eq(e.id))
			.first(&tx)
			.await
			.map_err(|_| ())?
			.unwrap_or_else(|| invoice::default_profile(&e));
		let Some(mail) = email(state, &fresh, &profile, today) else {
			// No public link or an address the mail check refuses: nothing
			// can be sent, as before, and the step stays due.
			let _ = tx.rollback().await;
			return Err(());
		};
		let (to, subject) = (mail.to.clone(), mail.subject.clone());
		let key = format!("invoice-reminder:{}:{}", fresh.id, step.sent_count_after);
		let succeeded = mailer.send_once(mail, &key).await.is_ok();
		NewInvoiceDelivery {
			invoice_id: fresh.id,
			kind: "reminder".into(),
			to_email: Some(to),
			subject: Some(subject),
			succeeded,
			failure: (!succeeded).then(|| "Mail delivery failed.".into()),
			pdf_sha256: fresh.pdf_sha256.clone(),
		}
		.insert(&tx)
		.await
		.map_err(|_| ())?;
		if !succeeded {
			tx.commit().await.map_err(|_| ())?;
			return Err(());
		}
		outcome = Step::Sent;
	}
	let count = i64::try_from(step.sent_count_after).map_err(|_| ())?;
	let (sql, args) = if step.send {
		(
			"UPDATE invoice SET reminders_sent=$1, last_reminder_at=$2 WHERE id=$3",
			vec![
				openbudget_db::Value::Int(count),
				openbudget_db::Value::Timestamp(now),
				openbudget_db::Value::Uuid(fresh.id.uuid()),
			],
		)
	} else {
		(
			"UPDATE invoice SET reminders_sent=$1 WHERE id=$2",
			vec![
				openbudget_db::Value::Int(count),
				openbudget_db::Value::Uuid(fresh.id.uuid()),
			],
		)
	};
	let sql = if postgres {
		sql.to_owned()
	} else {
		sql.replace('$', "?")
	};
	tx.execute(Statement { sql, args }).await.map_err(|_| ())?;
	tx.commit().await.map_err(|_| ())?;
	Ok(outcome)
}
