//! A budget card's counts. Overspent envelopes, recurring schedules due and
//! pending proposals come from one summaries read shared by every card;
//! when that read fails, or the server leaves a count out, each budget reads
//! its own instead, so a failure hides just that count. Transactions
//! without a category are always counted on their own: the summary counts
//! only this month's outflows, and the card counts every one.
use chrono::Datelike;
use leptoskit::prelude::*;
use openbudget_api::Entity;
use openbudget_api::EntitySummary;
use openbudget_api::TransactionQuery;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::worth::Read;
use super::worth::read_at;
use crate::services::live::Area;
use crate::services::live::stamp;
use crate::services::entity_today;
use crate::services::session::Session;

#[cfg(test)]
thread_local! {pub(super) static ENABLED:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};}

/// The three counts the summary carries for one budget, when it has them.
fn from_summary(summaries: &[EntitySummary], id: &str) -> Option<[usize; 3]> {
	let summary = summaries
		.iter()
		.find(|summary| summary.entity.id.as_deref() == Some(id))?;
	let count = |value: Option<i64>| usize::try_from(value?).ok();
	Some([
		count(summary.overspent_envelope_count)?,
		count(summary.due_recurring_count)?,
		count(summary.pending_proposal_count)?,
	])
}

/// `revision` covers every listed budget's plan, recurring and proposal
/// counters, so one change re-reads the one shared summary.
pub(super) fn counts(session: &Session, budget: &Entity, revision: &[[i64; 5]]) -> Option<Element> {
	#[cfg(test)]
	if !ENABLED.get() {
		return None;
	}
	let id = budget.id.clone()?;
	let today = entity_today(&budget.time_zone)?;
	let month = today.year() * 100 + today.month() as i32;
	let (summaries, _) = read_at("summaries", session, revision, async |client, token| {
		client.list_entity_summaries(&token).await
	});
	let [overspent, due, pending] = match &summaries {
		Read::Loading => [Read::Loading, Read::Loading, Read::Loading],
		Read::Ready(list) => match from_summary(list, &id) {
			Some(counts) => counts.map(Read::Ready),
			None => own_counts(session, &id, month, today),
		},
		Read::Failed => own_counts(session, &id, month, today),
	};
	let (unassigned, _) = read_at(
		("unassigned", id.clone()),
		session,
		stamp(&id, Area::Register),
		async move |client, token| {
			let mut query = TransactionQuery::new(id.clone());
			query.uncategorized_only = true;
			query.limit = 200;
			let mut count = 0;
			loop {
				let page = client.list_transactions(&token, &query).await?;
				count += page.items.len();
				if page.next_cursor.is_none() {
					return Ok(count);
				}
				if page.next_cursor == query.cursor || page.items.is_empty() {
					return Err(openbudget_api::Error::InvalidPayload);
				}
				query.cursor = page.next_cursor;
			}
		},
	);
	let labels = [
		(overspent, En.prefs_overspent()),
		(unassigned, En.prefs_unassigned()),
		(due, En.prefs_due()),
		(pending, En.prefs_pending()),
	];
	Some(
		View()
			.class("flex-row flex-wrap gap-2")
			.children(labels.into_iter().filter_map(|(value, label)| {
				match value {
					Read::Ready(n) if n > 0 => Some(
						View()
							.class("flex-row items-center gap-1")
							.children((label == En.prefs_overspent()).then(|| {
								crate::components::ledger_icons::Icon::Alert
									.draw("size-4 shrink-0", crate::theme::OVERSPENT_PEN)
									.test_id("overspent-warning")
							}))
							.child(Text(format!("{n} {label}")).class("text-sm font-semibold")),
					),
					_ => None,
				}
			})),
	)
}

/// The three summary counts, read for one budget alone.
fn own_counts(
	session: &Session,
	id: &str,
	month: i32,
	today: chrono::NaiveDate,
) -> [Read<usize>; 3] {
	let (overspent, _) = read_at(("overspent", id, month), session, stamp(id, Area::Plan), {
		let id = id.to_owned();
		async move |client, token| {
			Ok(client
				.budget_month(&token, &id, month)
				.await?
				.envelopes
				.iter()
				.filter(|row| row.available_minor < 0)
				.count())
		}
	});
	let (due, _) = read_at(("due", id, today), session, stamp(id, Area::Recurring), {
		let id = id.to_owned();
		async move |client, token| {
			let date =
				|wire: &str| chrono::NaiveDate::parse_from_str(wire.get(..10)?, "%Y-%m-%d").ok();
			Ok(client
				.list_recurring(&token, &id)
				.await?
				.iter()
				.filter(|row| {
					row.is_active
						&& date(&row.next_date).is_some_and(|day| {
							day <= today
								&& row
									.end_date
									.as_deref()
									.is_none_or(|end| date(end).is_some_and(|end| day <= end))
						})
				})
				.count())
		}
	});
	let (pending, _) = read_at(("pending", id), session, stamp(id, Area::Proposals), {
		let id = id.to_owned();
		async move |client, token| Ok(client.list_agent_proposals(&token, &id, true).await?.len())
	});
	[overspent, due, pending]
}
