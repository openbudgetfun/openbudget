use std::cmp::Reverse;
use std::collections::HashMap;

use chrono::Datelike;
use chrono::Duration;
use chrono::Months;
use chrono::NaiveDate;
use openbudget_api::NoticeAction as Action;
use openbudget_api::NoticeDeadline as Deadline;
use openbudget_api::NoticeStage as Stage;
use openbudget_core::notices::FeePayment;
use openbudget_core::notices::NoticeKind;
use openbudget_core::notices::NoticeStatus;
use openbudget_core::notices::TrackedNotice;
use openbudget_core::notices::fee_saving_assumption;
use openbudget_core::notices::review_fines_and_fees;
use openbudget_db::Account;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Json;
use openbudget_db::NewNotice;
use openbudget_db::Notice;
use openbudget_db::Payee;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::Tx;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_units;
use serde_json::Value;
use serde_json::json;

use super::ApiError;
use super::BackendState;
use super::RoleLevel;
use super::parse_id;
use super::service::*;
use crate::api::budget::parse_timestamp;

fn civil(raw: &str) -> Result<Time> {
	let d = parse_timestamp(raw)?;
	if d != midnight(d.date_naive()) || !(1..=9999).contains(&d.year()) {
		return Err(ApiError::validation(
			"Expected a calendar date at UTC midnight",
		));
	}
	Ok(d)
}
fn amount(n: i64) -> Result<i64> {
	range(n, "amount", 0, MAX_SAFE_MINOR)
}
fn optional(v: &Value, key: &str, max: usize) -> Result<Option<String>> {
	if v[key].is_null() {
		return Ok(None);
	}
	let t = text(v, key)?.trim();
	if t.encode_utf16().count() > max {
		return Err(ApiError::validation(format!("{key} is longer than {max}")));
	}
	Ok((!t.is_empty()).then(|| t.into()))
}
fn active(n: &Notice) -> bool {
	matches!(n.status.as_str(), "open" | "challenged")
}
fn view(n: &Notice) -> Value {
	json!({
		"id": n.id.to_string(),
		"entityId": n.entity_id.to_string(),
		"kind": n.kind,
		"status": n.status,
		"issuer": n.issuer,
		"reference": n.reference,
		"currencyCode": n.currency_code,
		"fullAmountMinor": n.full_amount_minor,
		"issuedOn": n.issued_on,
		"offenceOn": n.offence_on,
		"stages": n.stages.0,
		"deadlines": n.deadlines.0,
		"appealTo": n.appeal_to,
		"steps": n.steps.as_ref().map(|s|&s.0),
		"paidMinor": n.paid_minor,
		"paidOn": n.paid_on,
		"remindByEmail": n.remind_by_email,
		"lastRemindedOn": n.last_reminded_on,
		"note": n.note,
		"createdAt": n.created_at,
		"updatedAt": n.updated_at
	})
}

fn schedule(
	d: &Value,
	kind: NoticeKind,
	issued: Time,
	full: i64,
) -> Result<(Vec<Stage>, Vec<Deadline>)> {
	let reduced: Option<i64> = decode(&d["reducedAmountMinor"])?;
	if let Some(r) = reduced {
		range(r, "reducedAmountMinor", 0, full)?;
	}
	let mut stages: Vec<Stage> = decode::<Option<_>>(&d["stages"])?.unwrap_or_default();
	let mut dates: Vec<Deadline> = decode::<Option<_>>(&d["deadlines"])?.unwrap_or_default();
	if stages.len() > 12 || dates.len() > 12 {
		return Err(ApiError::validation("Too many stages or deadlines"));
	}
	for st in &mut stages {
		amount(st.amount_minor)?;
		if let Some(t) = &mut st.until {
			*t = civil(t)?.to_rfc3339()
		}
	}
	for date in &mut dates {
		date.due_on = civil(&date.due_on)?.to_rfc3339();
		date.from_letter = true
	}
	let day = |days| (issued + Duration::days(days - 1)).to_rfc3339();
	let mut deadline = |action, days| {
		if !dates.iter().any(|d| d.action == action) {
			dates.push(Deadline {
				action,
				due_on: day(days),
				from_letter: false,
			})
		}
	};
	let printed = !stages.is_empty();
	let mut stage = |amount_minor, days: Option<i64>| {
		if !printed {
			stages.push(Stage {
				amount_minor,
				until: days.map(day),
				up_to: false,
			})
		}
	};
	let increased = full + (full + 1) / 2;
	match kind {
		NoticeKind::CouncilPcn => {
			let days = if decode::<Option<bool>>(&d["byPost"])?.unwrap_or(false) {
				21
			} else {
				14
			};
			stage(reduced.unwrap_or((full + 1) / 2), Some(days));
			stage(full, Some(28));
			stage(increased, None);
			deadline(Action::PayReduced, days);
			deadline(Action::Challenge, 28);
			deadline(Action::Pay, 28)
		}
		NoticeKind::PrivateParkingCharge => {
			stage(reduced.unwrap_or((3 * full + 4) / 5), Some(14));
			stage(full, None);
			deadline(Action::PayReduced, 14);
			deadline(Action::Challenge, 28)
		}
		NoticeKind::SpeedingNotice => deadline(Action::NameDriver, 28),
		NoticeKind::FixedPenalty => {
			stage(full, Some(28));
			stage(increased, None);
			deadline(Action::Pay, 28)
		}
		_ => {
			if let Some(r) = reduced.filter(|r| *r < full) {
				stage(r, None)
			}
		}
	}
	stages.sort_by(|a, b| (a.until.is_none(), &a.until).cmp(&(b.until.is_none(), &b.until)));
	dates.sort_by(|a, b| (&a.due_on, a.action as u8).cmp(&(&b.due_on, b.action as u8)));
	Ok((stages, dates))
}
async fn create(s: &BackendState, e: &Entity, d: &Value) -> Result<Value> {
	if e.archived_at.is_some() {
		return Err(ApiError::validation(
			"An archived entity rejects new notices",
		));
	}
	let issuer = optional(d, "issuer", 200)?
		.ok_or_else(|| ApiError::validation("issuer must be 1 to 200 characters"))?;
	let reference = optional(d, "reference", 64)?;
	let appeal_to = optional(d, "appealTo", 200)?;
	let note = optional(d, "note", 2000)?;
	let kind: NoticeKind = decode(&d["kind"])?;
	let currency_code = currency_for_code(text(d, "currencyCode")?)
		.ok_or_else(|| ApiError::validation("Unsupported currency"))?
		.code
		.to_owned();
	let full_amount_minor = amount(decode(&d["fullAmountMinor"])?)?;
	let issued_on = civil(text(d, "issuedOn")?)?;
	let offence_on = decode::<Option<String>>(&d["offenceOn"])?
		.as_deref()
		.map(civil)
		.transpose()?;
	let (stages, deadlines) = schedule(d, kind, issued_on, full_amount_minor)?;
	let mut steps = decode::<Option<Vec<String>>>(&d["steps"])?.unwrap_or_default();
	if steps.len() > 8 {
		return Err(ApiError::validation("Too many steps"));
	}
	for step in &mut steps {
		*step = step.trim().into();
		if step.is_empty() || step.encode_utf16().count() > 240 {
			return Err(ApiError::validation("step must be 1 to 240 characters"));
		}
	}
	let steps = (!steps.is_empty()).then(|| Json(json!(steps)));
	let kind = kind.as_camel().to_string();
	let rows = Notice::query()
		.filter(|n| n.entity_id.eq(e.id) & n.kind.eq(kind.clone()))
		.all(&s.db)
		.await?;
	if let Some(mut n) = rows.into_iter().find(|n| {
		active(n)
			&& match (&reference, &n.reference) {
				(Some(a), Some(b)) => a.to_lowercase() == b.trim().to_lowercase(),
				_ => {
					issuer.to_lowercase() == n.issuer.trim().to_lowercase()
						&& issued_on == n.issued_on
				}
			}
	}) {
		// Same letter again: update it under the reminder's row lock.
		let tx = s.db.begin().await?;
		let Some(mut n) = locked(&tx, n.id, e.id).await? else {
			return Err(ApiError::validation("The notice changed. Try again."));
		};
		n.issuer = issuer;
		n.reference = reference.or(n.reference);
		n.currency_code = currency_code;
		n.full_amount_minor = full_amount_minor;
		n.issued_on = issued_on;
		n.offence_on = offence_on.or(n.offence_on);
		n.stages = Json(json!(stages));
		n.deadlines = Json(json!(deadlines));
		n.appeal_to = appeal_to.or(n.appeal_to);
		n.steps = steps.or(n.steps);
		n.save(&tx).await?;
		tx.commit().await?;
		return Ok(view(&n));
	}
	let n = NewNotice {
		entity_id: e.id,
		kind,
		status: "open".into(),
		issuer,
		reference,
		currency_code,
		full_amount_minor,
		issued_on,
		offence_on,
		stages: Json(json!(stages)),
		deadlines: Json(json!(deadlines)),
		appeal_to,
		steps,
		paid_minor: None,
		paid_on: None,
		remind_by_email: decode::<Option<bool>>(&d["remindByEmail"])?.unwrap_or(true),
		last_reminded_on: None,
		note,
	}
	.insert(&s.db)
	.await?;
	Ok(view(&n))
}
pub(super) async fn edit(s: &BackendState, user: User, m: &str, v: &Value) -> Result<Value> {
	let id = parse_id::<Notice>(text(v, "noticeId")?, "noticeId")?;
	let missing = || ApiError::not_found("Notice not found");
	let scope = if v["entityId"].is_null() {
		None
	} else {
		let scope = parse_id::<Entity>(text(v, "entityId")?, "entityId")?;
		s.require_entity(user, scope, RoleLevel::Editor).await?;
		Some(scope)
	};
	let n = Notice::query()
		.filter(|n| n.id.eq(id))
		.first(&s.db)
		.await?
		.ok_or_else(missing)?;
	match scope {
		Some(id) if id != n.entity_id => return Err(missing()),
		None => {
			s.require_entity(user, n.entity_id, RoleLevel::Editor)
				.await?;
		}
		_ => {}
	}
	let tx = s.db.begin().await?;
	let mut n = locked(&tx, n.id, n.entity_id).await?.ok_or_else(missing)?;
	if m == "delete" {
		let out = view(&n);
		n.destroy(&tx).await?;
		tx.commit().await?;
		return Ok(out);
	}
	let v = v.get("update").unwrap_or(v);
	if !v["status"].is_null() {
		let _: NoticeStatus = decode(&v["status"])?;
		n.status = text(v, "status")?.into()
	}
	if !v["paidMinor"].is_null() {
		n.paid_minor = Some(amount(decode(&v["paidMinor"])?)?)
	}
	if n.status == "paid" && n.paid_minor.is_none() {
		return Err(ApiError::validation("A paid notice needs paidMinor"));
	}
	if !v["paidOn"].is_null() {
		n.paid_on = Some(civil(text(v, "paidOn")?)?)
	}
	if !v["remindByEmail"].is_null() {
		n.remind_by_email = decode(&v["remindByEmail"])?
	}
	n.note = if v["clearNote"] == true {
		None
	} else {
		optional(v, "note", 2000)?.or(n.note)
	};
	n.save(&tx).await?;
	tx.commit().await?;
	Ok(view(&n))
}

/// Re-reads a notice under the row lock the reminder sweep takes
/// (`background/notice_reminders.rs`), so a whole-row save made here can
/// never put back a `last_reminded_on` the sweep stamped in between, which
/// would let a second reminder go out the same day. SQLite has one writer.
async fn locked(tx: &Tx, id: Id<Notice>, entity: Id<Entity>) -> Result<Option<Notice>> {
	if tx.dialect() == Dialect::Postgres {
		tx.execute(Statement {
			sql: "SELECT id FROM notice WHERE id=$1 FOR UPDATE".into(),
			args: vec![openbudget_db::Value::Uuid(id.uuid())],
		})
		.await?;
	}
	Ok(Notice::query()
		.filter(|n| n.id.eq(id) & n.entity_id.eq(entity))
		.first(tx)
		.await?)
}
pub(super) async fn handle(s: &BackendState, e: &Entity, m: &str, v: &Value) -> Result<Value> {
	if m == "create" {
		return create(s, e, &v["draft"]).await;
	}
	let mut rows = Notice::query()
		.filter(|n| n.entity_id.eq(e.id))
		.all(&s.db)
		.await?;
	let to = today(e)?;
	if m == "list" {
		rows.retain(|n| active(n) || v["includeClosed"] == true);
		rows.sort_by_cached_key(|n| {
			let next = n
				.deadlines
				.0
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(|d| civil(d["dueOn"].as_str()?).ok())
				.map(|d| d.date_naive())
				.filter(|d| *d >= to && active(n))
				.min();
			(!active(n), next.is_none(), next, Reverse(n.issued_on))
		});
		return Ok(Value::Array(rows.iter().map(view).collect()));
	}
	if m != "review" {
		return Err(ApiError::not_found("Unknown notice method"));
	}
	let months = range(number(v, "months", 12)?, "months", 1, 36)?;
	let from =
		to.with_day(1).unwrap() - Months::new(months as u32) + Duration::days(to.day().into());
	let db = &s.db;
	let (txs, accounts, payees) = tokio::try_join!(
		Transaction::query()
			.filter(|t| {
				t.entity_id.eq(e.id)
					& t.date.gte(midnight(from))
					& t.date.lte(midnight(to))
					& t.amount_minor.lt(0)
			})
			.all(db),
		Account::query().filter(|a| a.entity_id.eq(e.id)).all(db),
		Payee::query().filter(|p| p.entity_id.eq(e.id)).all(db)
	)?;
	let currencies: HashMap<_, _> = accounts
		.into_iter()
		.map(|a| (a.id, a.currency_code))
		.collect();
	let names: HashMap<_, _> = payees.into_iter().map(|p| (p.id, p.name)).collect();
	let payments: Vec<_> = txs
		.into_iter()
		.filter_map(|t| {
			Some(FeePayment {
				date: t.date.date_naive(),
				amount_minor: t.amount_minor.checked_neg()?,
				currency_code: currencies.get(&t.account_id)?.clone(),
				text: format!(
					"{} {} {}",
					t.description,
					t.payee_id
						.and_then(|id| names.get(&id))
						.map(String::as_str)
						.unwrap_or(""),
					t.memo.unwrap_or_default()
				),
			})
		})
		.collect();
	let tracked: Vec<_> = rows
		.into_iter()
		.map(|n| {
			TrackedNotice {
				kind: NoticeKind::parse(&n.kind),
				status: NoticeStatus::parse(&n.status),
				currency_code: n.currency_code,
				full_amount_minor: n.full_amount_minor,
				paid_minor: n.paid_minor,
				issued_on: n.issued_on.date_naive(),
				paid_on: n.paid_on.map(|d| d.date_naive()),
			}
		})
		.collect();
	let currencies: Vec<_> = review_fines_and_fees(&payments, &tracked, from, to)
		.into_iter()
		.map(|mut r| {
			r.lines.sort_by_key(|l| Reverse(l.spent_minor));
			let mut out = json!(r);
			out["monthlyUpToMinor"] = json!(r.monthly_up_to_minor(months));
			for (i, line) in r.lines.iter().enumerate() {
				out["lines"][i]["assumption"] = json!(fee_saving_assumption(line.kind))
			}
			out
		})
		.collect();
	Ok(json!({
		"from": midnight(from),
		"to": midnight(to),
		"months": months,
		"currencies": currencies,
		"disclaimerKey": "guidance.general",
		"assumptions": [
			"Payments are found by their description and payee, so a fine or fee with an unusual description is missed.", "Savings are ceilings: a payment alone does not show whether it was already the reduced amount.", "What tracked notices kept counts reductions taken and charges cancelled, against each notice's full amount."]
	}))
}

#[derive(Debug)]
pub struct Reminder {
	pub subject: String,
	pub text: String,
}
pub(super) fn compose(n: &Notice, today: NaiveDate) -> Option<Reminder> {
	let dates: Vec<Deadline> = decode(&n.deadlines.0).ok()?;
	let stages: Vec<Stage> = decode(&n.stages.0).ok()?;
	let (action, date, days) = dates.iter().find_map(|d| {
		let date = civil(&d.due_on).ok()?.date_naive();
		let days = (date - today).num_days();
		matches!(days, 0 | 1 | 3 | 7).then_some((d.action, date, days))
	})?;
	let when = match days {
		0 => "today".into(),
		1 => "tomorrow".into(),
		_ => format!("in {days} days"),
	};
	let label = match action {
		Action::PayReduced => "Pay the reduced amount",
		Action::Challenge => "Challenge or appeal",
		Action::Appeal => "Appeal to the independent tribunal",
		Action::NameDriver => "Return the Section 172 notice",
		Action::Respond => "Respond",
		Action::Complain => "Complain to the business",
		Action::Ombudsman => "Take the complaint to the ombudsman",
		Action::Pay => "Pay",
	};
	let date = date.format("%a %-d %b %Y");
	let subject = format!("{label} by {date}: {}", n.issuer.replace(['\r', '\n'], " "));
	let mut lines = vec![format!("{label} {when}, by {date}.")];
	let code = &n.currency_code;
	let decimals = currency_for_code(code)?.decimals;
	let money = |n| format!("{} {code}", format_minor_units(n, decimals));
	let price = |st: &Stage| {
		format!(
			"{}{}",
			if st.up_to { "up to " } else { "" },
			money(st.amount_minor)
		)
	};
	let mut left = stages.iter().skip_while(|st| {
		st.until
			.as_deref()
			.and_then(|d| civil(d).ok())
			.is_some_and(|d| d.date_naive() < today)
	});
	if let Some(st) = left.next() {
		lines.push(format!("Due now: {}.", price(st)));
		if let Some(next) = left.next()
			&& next.amount_minor > st.amount_minor
			&& let Some(end) = &st.until
		{
			lines.push(format!(
				"After {} it becomes {}: missing the date costs {}.",
				civil(end).ok()?.format("%a %-d %b %Y"),
				price(next),
				money(next.amount_minor - st.amount_minor)
			))
		}
	}
	if action == Action::NameDriver {
		lines.push("Not returning the Section 172 notice can mean 6 penalty points (MS90) and a court case.".into())
	}
	if action == Action::Challenge {
		lines.push("Paying ends a challenge, so a challenge goes in before any payment.".into())
	}
	if let Some(r) = &n.reference {
		lines.push(format!("Reference: {r}."))
	}
	lines.push("\nOpenBudget shows the step-by-step guide on the notice. It never pays or submits anything for you.\n\nYou get this email because you asked OpenBudget to remind you about this notice. Turn reminders off on the notice to stop them.\nThis is guidance, not legal advice. Citizens Advice can help with your case for free.".into());
	Some(Reminder {
		subject,
		text: lines.join("\n"),
	})
}
/// The reminder `n` earns at `now`, with the civil day it is for, or `None`.
/// Sent from 08:00 in the budget's time zone, once a day, only while the
/// notice is open or challenged, reminders are on and the budget is not
/// archived. `crate::background::notice_reminders` sends it.
pub(crate) fn select(n: &Notice, e: &Entity, now: Time) -> Option<(Time, Reminder)> {
	let (day, hour) = local(e, now).ok()?;
	if !active(n)
		|| !n.remind_by_email
		|| e.archived_at.is_some()
		|| hour < 8
		|| n.last_reminded_on == Some(midnight(day))
	{
		return None;
	}
	Some((midnight(day), compose(n, day)?))
}
