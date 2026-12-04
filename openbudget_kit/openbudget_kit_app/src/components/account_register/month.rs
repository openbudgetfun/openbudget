//! The payoff sheet's view of how last month went: this month's amount for
//! debts moved by an underspend or an overspend, and free advice when the
//! figures show signs of difficulty.

use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_debt::adapt;
use openbudget_debt::help;
use openbudget_debt::plan::Repayment;
use openbudget_serverpod_client::BudgetSummary;

use super::Context;
use super::debt;
use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::services::account_terms;
use crate::services::tasks;
use crate::theme::*;

/// The budget's last three finished months, newest last.
#[derive(Clone, Default)]
pub(super) enum Recent {
	#[default]
	Initial,
	Loading,
	Ready(Vec<BudgetSummary>),
	Failed,
}

/// `yyyymm` for the month `back` months before `today`'s.
fn month_number(today: NaiveDate, back: u32) -> Option<i32> {
	let date = today
		.with_day(1)?
		.checked_sub_months(chrono::Months::new(back))?;
	Some(date.year() * 100 + date.month() as i32)
}

/// Last month and the two before it, read once for the sheet.
pub(super) fn recent(ctx: &Context, today: Option<NaiveDate>) -> RwSignal<Recent> {
	let state = remember_keyed(
		&(
			ctx.session.generation(),
			&ctx.route.entity_id,
			"recent-months",
		),
		Recent::default,
	);
	let (Some(from), Some(to)) = (
		today.and_then(|today| month_number(today, 3)),
		today.and_then(|today| month_number(today, 1)),
	) else {
		return state;
	};
	if account_terms::reads() && matches!(state.get_untracked(), Recent::Initial) {
		state.set(Recent::Loading);
		let session = ctx.session.clone();
		let generation = session.generation();
		let entity = ctx.route.entity_id.clone();
		tasks::spawn(async move {
			let result = session
				.request(|client, token| {
					let entity = entity.clone();
					async move {
						client
							.report_month_summaries(&token, &entity, from, to)
							.await
					}
				})
				.await;
			if session.generation() != generation {
				return;
			}
			let _ = state.try_set(match result {
				Ok(mut months) => {
					months.sort_by_key(|month| month.month);
					Recent::Ready(months)
				}
				Err(_) => Recent::Failed,
			});
		});
	}
	state
}

/// Last month as assigned against spent. Spending is the envelopes'
/// activity, which is negative for money out.
fn last(months: &[BudgetSummary]) -> Option<adapt::Month> {
	let month = months.last()?;
	(month.allocated_minor > 0).then(|| adapt::Month {
		assigned_minor: month.allocated_minor,
		spent_minor: -month.activity_minor,
	})
}

/// Months in a row, up to last month, spent over what was assigned.
fn overspent_run(months: &[BudgetSummary]) -> u32 {
	months
		.iter()
		.rev()
		.take_while(|month| month.allocated_minor + month.activity_minor < 0)
		.count() as u32
}

/// What the app can see in this group's figures.
pub(super) fn situation(group: &debt::Group, monthly: i64, recent: &Recent) -> help::Situation {
	let below_interest = group
		.debts
		.iter()
		.filter(|debt| match debt.repayment {
			Repayment::Instalment { minor } => {
				minor < openbudget_debt::plan::interest(debt.owed_minor, debt.rate_bps)
			}
			_ => false,
		})
		.count() as u32;
	help::Situation {
		short_minor: (group.required() - monthly).max(0),
		below_interest,
		missed_payments: 0,
		months_overspent: match recent {
			Recent::Ready(months) => overspent_run(months),
			_ => 0,
		},
	}
}

/// This month's amount for the group's debts after last month, with what
/// the change does to each way of paying.
pub(super) fn this_month(
	group: &debt::Group,
	monthly: i64,
	recent: &Recent,
	base_currency: &str,
	month: &dyn Fn(u32) -> String,
) -> Option<Element> {
	// The budget's figures are in its base currency only.
	if group.currency != base_currency {
		return None;
	}
	let Recent::Ready(months) = recent else {
		return None;
	};
	let last = last(months)?;
	let suggestion = adapt::suggest(&group.debts, last, adapt::Rule::halves(monthly));
	let amount = |minor: i64| openbudget_money::format_minor_for_code(minor, &group.currency);
	let said = match suggestion.why {
		adapt::Why::AsPlanned => return None,
		adapt::Why::Underspent { by, added, .. } => format!(
			"Last month you spent {} less than you assigned. Half of what was left, {}, could go to debts this month: {} in all.",
			amount(by),
			amount(added),
			amount(suggestion.pay_minor)
		),
		adapt::Why::Overspent { by, taken, held } if held > 0 => format!(
			"Last month you spent {} more than you assigned. Only {} can come off this month, because the lenders ask for {}.",
			amount(by),
			amount(taken),
			amount(suggestion.required_minor)
		),
		adapt::Why::Overspent { by, .. } => format!(
			"Last month you spent {} more than you assigned. Taking half of that off leaves {} for debts this month, which still covers what the lenders ask.",
			amount(by),
			amount(suggestion.pay_minor)
		),
	};
	let effects = adapt::effects(&group.debts, &suggestion);
	let lines = effects.into_iter().filter_map(|effect| {
		let months = effect.months_after?;
		let sooner = effect
			.months_before
			.map_or(0, |before| i64::from(before) - i64::from(months));
		let when = match sooner {
			0 => String::new(),
			1 => ", 1 month sooner".into(),
			-1 => ", 1 month later".into(),
			n if n > 0 => format!(", {n} months sooner"),
			n => format!(", {} months later", -n),
		};
		let saved = effect.interest_saved_minor();
		let interest = match saved {
			0 => "the same interest".into(),
			n if n > 0 => format!("{} less interest", amount(n)),
			n => format!("{} more interest", amount(-n)),
		};
		Some(format!(
			"{}: debt-free by {}{when}, {interest}",
			debt::strategy_name(&effect.strategy),
			month(months)
		))
	});
	Some(
		View()
			.test_id(format!("payoff-month-{}", group.currency))
			.role(Role::Group)
			.aria_label("This month")
			.class("gap-1 rounded-lg p-3")
			.class(tone_class("bg", MIST))
			.child(Text("This month").class("text-sm font-bold"))
			.child(Text(said).class("text-sm"))
			.children(lines.map(|line| Text(line).class("text-sm")))
			.child(
				Text("Moving half of a month's difference is a setting to try, not a rule. What you pay is your choice.")
					.class("text-xs")
					.class(tone_class("text", INK_3)),
			),
	)
}

/// Free, independent advice, shown when the figures show signs of
/// difficulty. It names what was seen and recommends no debt solution.
pub(super) fn signposts(country: &str, signs: &[help::Sign]) -> Option<Element> {
	if signs.is_empty() {
		return None;
	}
	let advisers = help::free_advice(country);
	let mut section = View()
		.test_id("payoff-help")
		.role(Role::Group)
		.aria_label("Free help with debts")
		.class("gap-2 rounded-lg p-3")
		.class(tone_class("bg", MIST_2))
		.child(calm::section_heading("Free help with debts"))
		.children(signs.iter().map(|sign| {
			View()
				.class("flex-row items-start gap-1")
				.child(Icon::Alert.draw("size-4 shrink-0", OVERSPENT_PEN))
				.child(Text(sign.says()).class("min-w-0 text-sm"))
		}))
		.child(
			Text(
				"Free, independent debt advisers look at your whole situation and explain every option, including ones this app cannot.",
			)
			.class("text-sm"),
		);
	if advisers.is_empty() {
		section = section.child(
			Text("Look for a free, non-profit debt advice service where you live.")
				.class("text-sm"),
		);
	}
	for adviser in advisers {
		let url = adviser.url;
		section = section.child(
			View()
				.class("gap-0.5")
				.child(
					ledger_layout::quiet_action(
						&format!("Open {}", adviser.name),
						Icon::ArrowRight,
					)
					.on_press(move || {
						tasks::spawn(async move {
							let _ = crate::receipt_entry::open_page(url).await;
						});
					}),
				)
				.child(Text(adviser.offers).class("text-xs")),
		);
	}
	Some(section)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn summary(month: i32, allocated: i64, activity: i64) -> BudgetSummary {
		serde_json::from_value(serde_json::json!({
			"month": month, "incomeMinor": 0, "uncategorizedMinor": 0, "fxDifferenceMinor": 0,
			"allocatedMinor": allocated, "activityMinor": activity, "overspentLastMonthMinor": 0,
			"assignedInFutureMinor": 0, "readyToAssignMinor": 0, "availableMinor": 0,
		}))
		.unwrap()
	}

	#[test]
	fn months_count_back_across_a_year() {
		let today = NaiveDate::from_ymd_opt(2027, 2, 14).unwrap();
		assert_eq!(month_number(today, 1), Some(202_701));
		assert_eq!(month_number(today, 3), Some(202_611));
	}

	#[test]
	fn an_overspent_run_counts_back_from_last_month() {
		let months = [
			summary(202_609, 100, -150),
			summary(202_610, 100, -90),
			summary(202_611, 100, -120),
		];
		assert_eq!(overspent_run(&months), 1);
		let months = [summary(202_610, 100, -101), summary(202_611, 100, -120)];
		assert_eq!(overspent_run(&months), 2);
		assert_eq!(
			last(&months),
			Some(adapt::Month {
				assigned_minor: 100,
				spent_minor: 120,
			})
		);
		// Nothing assigned is no plan to compare against.
		assert_eq!(last(&[summary(202_611, 0, -120)]), None);
	}
}
