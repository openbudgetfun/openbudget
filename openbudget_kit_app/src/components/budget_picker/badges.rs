//! The summary endpoint on this revision only includes the entity, role and
//! month. Read each count separately so missing permissions hide just that count.
use chrono::Datelike;
use leptoskit::prelude::*;
use openbudget_api::Entity;
use openbudget_api::TransactionQuery;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::worth::Read;
use super::worth::read;
use crate::services::entity_today;
use crate::services::session::Session;

#[cfg(test)]
thread_local! {pub(super) static ENABLED:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};}

pub(super) fn counts(session: &Session, budget: &Entity) -> Option<Element> {
	#[cfg(test)]
	if !ENABLED.get() {
		return None;
	}
	let id = budget.id.clone()?;
	let today = entity_today(&budget.time_zone)?;
	let month = today.year() * 100 + today.month() as i32;
	let (overspent, _) = read(("overspent", &id, month), session, {
		let id = id.clone();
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
	let (due, _) = read(("due", &id, today), session, {
		let id = id.clone();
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
	let (pending, _) = read(("pending", &id), session, {
		let id = id.clone();
		async move |client, token| Ok(client.list_agent_proposals(&token, &id, true).await?.len())
	});
	let (unassigned, _) = read(
		("unassigned", id.clone()),
		session,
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
