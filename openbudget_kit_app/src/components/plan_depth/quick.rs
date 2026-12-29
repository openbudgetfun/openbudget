//! Quick budget: one category's amounts from the three months before the
//! one on show, each a choice that assigns it.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::BudgetMonth;
use openbudget_api::EnvelopeMonth;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Read;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::plan_money::Money;
use crate::components::plan_money::Transfer;
use crate::components::plan_table::Selection;
use crate::remember_keyed;
use crate::routes::budgets::entity_id::plan::adjacent;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::FIGURES;
use crate::theme::HOVER_BG_MIST_2;
use crate::theme::TEXT_INK_2;

/// How many earlier months the averages cover, as in the earlier app.
const MONTHS: i64 = 3;

/// What one category was given and spent before, in the plan's minor units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Suggestion {
	pub(crate) last_assigned_minor: i64,
	pub(crate) last_spent_minor: i64,
	pub(crate) average_assigned_minor: i64,
	pub(crate) average_spent_minor: i64,
}

impl Suggestion {
	/// The suggestion for `envelope` from `months`, the months before the
	/// one on show, latest first. A month without the category counts as
	/// nothing, and the averages always divide by three, truncating toward
	/// zero, as the earlier app's provider did. Spending is the size of the
	/// month's activity, with what was spent before an account's opening
	/// balance.
	pub(crate) fn from_months(months: &[Option<BudgetMonth>], envelope: &str) -> Self {
		let mut assigned: i128 = 0;
		let mut spent: i128 = 0;
		let mut suggestion = Self::default();
		for (index, month) in months.iter().take(MONTHS as usize).enumerate() {
			let Some(row) = month.as_ref().and_then(|month| {
				month
					.envelopes
					.iter()
					.find(|row| row.envelope.id.as_deref() == Some(envelope))
			}) else {
				continue;
			};
			let size = (i128::from(row.activity_minor) + i128::from(row.history_minor)).abs();
			if index == 0 {
				suggestion.last_assigned_minor = row.allocated_minor;
				suggestion.last_spent_minor = clamp(size);
			}
			assigned += i128::from(row.allocated_minor);
			spent += size;
		}
		suggestion.average_assigned_minor = clamp(assigned / i128::from(MONTHS));
		suggestion.average_spent_minor = clamp(spent / i128::from(MONTHS));
		suggestion
	}
}

fn clamp(value: i128) -> i64 {
	i64::try_from(value).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX })
}

/// Reads the three months before `month`, latest first, one after another.
async fn read(
	session: Session,
	entity: String,
	month: i32,
) -> Result<Vec<Option<BudgetMonth>>, ()> {
	let mut months = Vec::new();
	let mut key = month;
	for _ in 0..MONTHS {
		let Some(previous) = adjacent(key, -1) else {
			months.push(None);
			continue;
		};
		key = previous;
		let entity = entity.clone();
		let read = session
			.request(move |client, token| {
				let entity = entity.clone();
				async move { client.budget_month(&token, &entity, previous).await }
			})
			.await
			.map_err(drop)?;
		if read.month != previous {
			return Err(());
		}
		months.push(Some(read));
	}
	Ok(months)
}

pub(super) fn sheet(
	session: &Session,
	selection: &Selection,
	month: &BudgetMonth,
	row: &EnvelopeMonth,
	money: &Money,
) -> Element {
	let Some(id) = row.envelope.id.clone() else {
		return View();
	};
	let key = (
		session.generation(),
		&month.entity_id,
		month.month,
		&id,
		"plan-quick",
	);
	let state = remember_keyed(&key, Read::<Suggestion>::default);
	let said = remember_keyed(&(&key, "said"), String::new);
	let load = {
		let session = session.clone();
		let entity = month.entity_id.clone();
		let shown = month.month;
		let id = id.clone();
		move || {
			state.set(Read::Reading);
			let (session, entity, id) = (session.clone(), entity.clone(), id.clone());
			tasks::spawn(async move {
				let result = read(session, entity, shown).await;
				let _ = state.try_set(match result {
					Ok(months) => Read::Done(Suggestion::from_months(&months, &id)),
					Err(()) => Read::Failed,
				});
			});
		}
	};
	if matches!(state.get_untracked(), Read::Unread) {
		load();
	}
	let suggestion = match state.get() {
		Read::Unread | Read::Reading => return calm::status(En.plan_quick_loading()),
		Read::Failed => return calm::error_retry(En.plan_quick_failed(), load),
		Read::Done(suggestion) => suggestion,
	};
	let currency = &month.currency_code;
	let reason = if money.read_only {
		Some(En.plan_write_closed().to_owned())
	} else if money.blocked() {
		Some(En.plan_write_waiting().to_owned())
	} else {
		None
	};
	let options = [
		(
			En.plan_quick_last_assigned(),
			suggestion.last_assigned_minor,
		),
		(En.plan_quick_last_spent(), suggestion.last_spent_minor),
		(
			En.plan_quick_average_assigned(),
			suggestion.average_assigned_minor,
		),
		(
			En.plan_quick_average_spent(),
			suggestion.average_spent_minor,
		),
	];
	let list = View()
		.role(Role::List)
		.aria_label(En.plan_quick_open())
		.children(options.map(|(label, minor)| {
			let amount = budget_amount(minor, currency);
			let money = money.clone();
			let selection = selection.clone();
			let selected = row.clone();
			let id = id.clone();
			Pressable(En.plan_quick_option_named(label, &amount))
				.test_id("plan-quick-option")
				.class("relative min-h-11 flex-row items-center gap-3 rounded-lg px-2 py-1")
				.class(HOVER_BG_MIST_2)
				.child(
					Text(label.to_owned())
						.aria_hidden(true)
						.class("min-w-0 flex-1 text-base"),
				)
				.child(
					Text(amount.clone())
						.aria_hidden(true)
						.class(FIGURES)
						.class("shrink-0 text-base font-bold"),
				)
				.unavailable(reason.clone())
				.on_press(move || {
					match Transfer::for_assignment(&id, selected.allocated_minor, minor) {
						Some(transfer) => {
							money.assign(&selected.envelope.name, transfer);
							selection.close_sheet();
						}
						None => said.set(En.plan_quick_already(&selected.envelope.name, &amount)),
					}
				})
		}));
	let said = said.get();
	View()
		.class("gap-2")
		.child(
			Text(En.plan_quick_hint())
				.class("text-sm")
				.class(TEXT_INK_2),
		)
		.child(list)
		.children(reason.map(calm::disabled_reason))
		.children((!said.is_empty()).then(|| Text(said).role(Role::Status).class("text-sm")))
}
