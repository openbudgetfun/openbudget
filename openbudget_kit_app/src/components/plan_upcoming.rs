//! "Coming up" on the Plan's wide rail: the next bills the schedules will
//! post, each against the category it is paid from, so the plan and the
//! bills read together.

#[cfg(test)]
use std::cell::Cell;

use chrono::Datelike;
use chrono::Days;
use chrono::NaiveDate;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Account;
use openbudget_api::BudgetMonth;

use crate::components::balances::budget_amount;
use crate::routes::budgets::entity_id::more::recurring::calendar::Schedule;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// How far ahead the rail looks, and how many bills it lists.
const DAYS_AHEAD: u64 = 30;
const SHOWN: usize = 5;

#[cfg(test)]
thread_local! {
	/// Tests opt in to the schedules read: the fakes answer strictly.
	pub(crate) static READS_UPCOMING: Cell<bool> = const { Cell::new(false) };
	/// Tests opt in to the tax dates read for a business budget.
	pub(crate) static READS_TAX_DATES: Cell<bool> = const { Cell::new(false) };
}

fn reads_tax_dates() -> bool {
	#[cfg(test)]
	return READS_TAX_DATES.get();
	#[cfg(not(test))]
	true
}

/// How far ahead a business budget's tax dates are listed, and how many.
const TAX_DAYS_AHEAD: i64 = 45;
const TAX_SHOWN: usize = 3;

#[derive(Clone, Default)]
enum TaxRead {
	#[default]
	Unread,
	Reading,
	Done(std::sync::Arc<Vec<openbudget_api::tax::Deadline>>),
	Failed,
}

/// A business budget's filing and payment dates in the next
/// [`TAX_DAYS_AHEAD`] days, soonest first, read once on a wide screen.
fn tax_dates(month: &BudgetMonth, session: &Session) -> Option<Element> {
	let business = session
		.budget_entity(&month.entity_id)
		.is_some_and(|entity| entity.kind != openbudget_api::EntityKind::Individual);
	if !business || !reads_tax_dates() {
		return None;
	}
	let state = remember_keyed(&(session.generation(), &month.entity_id, "plan-tax-dates"), TaxRead::default);
	if matches!(state.get_untracked(), TaxRead::Unread) {
		state.set(TaxRead::Reading);
		let session = session.clone();
		let entity = month.entity_id.clone();
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.tax_deadlines(&token, &entity).await }
				})
				.await;
			let _ = state.try_set(match result {
				Ok(rows) => TaxRead::Done(std::sync::Arc::new(rows)),
				Err(_) => TaxRead::Failed,
			});
		});
	}
	let TaxRead::Done(rows) = state.get() else {
		return None;
	};
	let mut soon: Vec<_> = rows
		.iter()
		.filter(|row| (0..=TAX_DAYS_AHEAD).contains(&row.days_left))
		.filter_map(|row| {
			let day = NaiveDate::parse_from_str(row.due_date.get(..10)?, "%Y-%m-%d").ok()?;
			Some((day, row))
		})
		.collect();
	if soon.is_empty() {
		return None;
	}
	soon.sort_by(|a, b| (a.0, &a.1.title).cmp(&(b.0, &b.1.title)));
	soon.truncate(TAX_SHOWN);
	let mut block = View()
		.test_id("plan-tax-dates")
		.class("gap-2")
		.child(Heading(3, "Tax dates").class(DISPLAY).class("text-lg"));
	for (day, row) in soon {
		let when = match row.days_left {
			0 => "Due today".to_owned(),
			1 => "Due tomorrow".to_owned(),
			n => format!("In {n} days"),
		};
		let ink = if row.days_left <= 1 { CORAL.pen } else { INK_2 };
		block = block.child(
			View()
				.role(leptoskit::native::Role::Group)
				.aria_label(format!(
					"{} on {}, {when}",
					row.title,
					crate::services::display::date(day).unwrap_or_else(|| day.format("%-d %B").to_string()),
				))
				.class("flex-row items-start gap-2")
				.child(
					View()
						.aria_hidden(true)
						.class("w-14 shrink-0 items-center rounded-md px-1 py-0.5")
						.class(tone_class("bg", ORANGE.wash))
						.child(
							Text(day.format("%a").to_string())
								.class("text-[0.8125rem]")
								.class(tone_class("text", ORANGE.pen)),
						)
						.child(
							Text(crate::components::calendar::day_month(day))
								.class("text-[0.8125rem] font-bold")
								.class(tone_class("text", ORANGE.pen)),
						),
				)
				.child(
					View()
						.aria_hidden(true)
						.class("min-w-0 flex-1 gap-0.5")
						.child(Text(row.title.clone()).class("text-sm font-semibold"))
						.child(Text(when).class("text-[0.8125rem]").class(tone_class("text", ink))),
				),
		);
	}
	Some(block)
}

fn reads_upcoming() -> bool {
	#[cfg(test)]
	return READS_UPCOMING.get();
	#[cfg(not(test))]
	true
}

#[derive(Clone, Default)]
enum Read {
	#[default]
	Unread,
	Reading,
	Done(std::sync::Arc<Vec<Schedule>>),
	Failed,
}

/// One bill on its way: what, when, how much, and from which category.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Due {
	pub(crate) name: String,
	pub(crate) date: NaiveDate,
	pub(crate) amount_minor: i64,
	pub(crate) currency: String,
	pub(crate) envelope_id: Option<String>,
}

/// The money going out over the next [`DAYS_AHEAD`] days from `today`,
/// soonest first, at most [`SHOWN`] of them.
pub(crate) fn coming(schedules: &[Schedule], accounts: &[Account], fallback: &str, today: NaiveDate) -> Vec<Due> {
	let last = today.checked_add_days(Days::new(DAYS_AHEAD)).unwrap_or(today);
	let mut due: Vec<Due> = schedules
		.iter()
		.filter(|schedule| schedule.row.is_active && schedule.row.amount_minor < 0)
		.flat_map(|schedule| {
			let currency = accounts
				.iter()
				.find(|account| account.id.as_deref() == Some(schedule.row.account_id.as_str()))
				.map_or_else(|| fallback.to_owned(), |account| account.currency_code.clone());
			schedule
				.dates(today, last)
				.map(|date| Due {
					name: schedule.row.description.trim().to_owned(),
					date,
					amount_minor: schedule.row.amount_minor.saturating_neg(),
					currency: currency.clone(),
					envelope_id: schedule.row.envelope_id.clone(),
				})
				.collect::<Vec<_>>()
		})
		.collect();
	due.sort_by(|a, b| (a.date, &a.name).cmp(&(b.date, &b.name)));
	due.truncate(SHOWN);
	due
}

/// What the category it is paid from says about a bill due in the month
/// on show: whether this month's money covers it. A bill in another month
/// is that month's plan, so it says nothing.
fn cover(due: &Due, month: &BudgetMonth) -> Option<(String, Tone)> {
	let shown = month.month;
	if due.date.year() * 100 + due.date.month() as i32 != shown || due.currency != month.currency_code {
		return None;
	}
	let row = month
		.envelopes
		.iter()
		.find(|row| row.envelope.id.is_some() && row.envelope.id == due.envelope_id)?;
	let short = due.amount_minor.saturating_sub(row.available_minor.max(0));
	Some(if short > 0 {
		(format!("{} short in {}", budget_amount(short, &due.currency), row.envelope.name), NEEDS_MONEY_PEN)
	} else {
		(format!("✓ Covered by {}", row.envelope.name), MINT.pen)
	})
}

/// The rail's "Coming up" block, once the schedules are read. It reads them
/// the first time it is drawn on a wide screen.
pub(crate) fn tile(month: &BudgetMonth, session: &Session, today: Option<NaiveDate>) -> Option<Element> {
	let taxes = tax_dates(month, session);
	let bills = bills(month, session, today);
	match (bills, taxes) {
		(None, None) => None,
		(Some(one), None) | (None, Some(one)) => Some(one),
		(Some(bills), Some(taxes)) => Some(View().class("gap-5").child(bills).child(taxes)),
	}
}

fn bills(month: &BudgetMonth, session: &Session, today: Option<NaiveDate>) -> Option<Element> {
	let today = today?;
	let state = remember_keyed(&(session.generation(), &month.entity_id, "plan-upcoming"), Read::default);
	if matches!(state.get_untracked(), Read::Unread) && reads_upcoming() {
		state.set(Read::Reading);
		let session = session.clone();
		let entity = month.entity_id.clone();
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.list_recurring(&token, &entity).await }
				})
				.await;
			let _ = state.try_set(match result {
				Ok(rows) => Read::Done(std::sync::Arc::new(
					rows.into_iter().filter_map(|row| Schedule::parse(row).ok()).collect(),
				)),
				Err(_) => Read::Failed,
			});
		});
	}
	let Read::Done(schedules) = state.get() else {
		return None;
	};
	if schedules.is_empty() {
		return None;
	}
	let accounts = match BudgetAccounts::for_budget(session, &month.entity_id).state() {
		AccountsState::Ready(accounts) => accounts,
		_ => Vec::new(),
	};
	let due = coming(&schedules, &accounts, &month.currency_code, today);
	let mut block = View()
		.test_id("plan-upcoming")
		.class("gap-2")
		.child(Heading(3, "Coming up").class(DISPLAY).class("text-lg"));
	if due.is_empty() {
		return Some(block.child(
			Text(format!("No bills in the next {DAYS_AHEAD} days."))
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		));
	}
	for bill in &due {
		let note = cover(bill, month);
		block = block.child(
			View()
				.role(leptoskit::native::Role::Group)
				.aria_label(format!(
					"{} on {}, {}{}",
					bill.name,
					crate::services::display::date(bill.date)
						.unwrap_or_else(|| bill.date.format("%-d %B").to_string()),
					budget_amount(bill.amount_minor, &bill.currency),
					note.as_ref().map(|(words, _)| format!(", {words}")).unwrap_or_default(),
				))
				.class("flex-row items-start gap-2")
				.child(
					View()
						.aria_hidden(true)
						.class("w-12 shrink-0 items-center rounded-md px-1 py-0.5")
						.class(crate::theme::BG_SUN_WASH)
						.child(
							Text(bill.date.format("%a").to_string())
								.class("text-[0.8125rem]")
								.class(crate::theme::TEXT_SUN_PEN),
						)
						.child(
							Text(crate::components::calendar::day_month(bill.date))
								.class("text-[0.8125rem] font-bold")
								.class(crate::theme::TEXT_SUN_PEN),
						),
				)
				.child(
					View()
						.aria_hidden(true)
						.class("min-w-0 flex-1 gap-0.5")
						.child(Text(bill.name.clone()).class("text-sm font-semibold"))
						.children(note.map(|(words, ink)| {
							Text(words).class("text-[0.8125rem]").class(tone_class("text", ink))
						})),
				)
				.child(
					Text(budget_amount(bill.amount_minor, &bill.currency))
						.aria_hidden(true)
						.class(FIGURES)
						.class("shrink-0 text-sm"),
				),
		);
	}
	Some(block)
}

#[cfg(test)]
mod tests {
	use openbudget_api::RecurrenceFrequency;
	use openbudget_api::RecurringTransaction;

	use super::*;

	fn bill(name: &str, amount_minor: i64, next: &str, frequency: RecurrenceFrequency) -> RecurringTransaction {
		RecurringTransaction {
			id: Some(name.to_owned()),
			entity_id: "e".into(),
			account_id: "a".into(),
			description: name.into(),
			amount_minor,
			frequency,
			next_date: format!("{next}T00:00:00.000Z"),
			payee_id: None,
			envelope_id: Some(format!("cat-{name}")),
			memo: None,
			end_date: None,
			is_active: true,
			created_at: None,
		}
	}

	#[test]
	fn coming_lists_money_going_out_soonest_first() {
		let today = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
		let rows: Vec<_> = [
			bill("Rent", -125_000, "2027-01-02", RecurrenceFrequency::Monthly),
			bill("Salary", 300_000, "2026-12-28", RecurrenceFrequency::Monthly),
			bill("Gym", -3_000, "2026-12-15", RecurrenceFrequency::Weekly),
			bill("Later", -1_000, "2027-03-01", RecurrenceFrequency::Monthly),
		]
		.into_iter()
		.map(|row| Schedule::parse(row).unwrap())
		.collect();
		let due = coming(&rows, &[], "GBP", today);
		let names: Vec<_> = due.iter().map(|due| (due.name.as_str(), due.date.day())).collect();
		assert_eq!(
			names,
			[("Gym", 15), ("Gym", 22), ("Gym", 29), ("Rent", 2), ("Gym", 5)],
			"weekly bills repeat, income and far-off bills are left out, five at most",
		);
		assert_eq!(due[3].amount_minor, 125_000);
		assert_eq!(due[3].currency, "GBP");
	}
}
