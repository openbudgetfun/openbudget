//! The month summary (the earlier app's Spotlight and its "Cost to be me")
//! and the ready to assign breakdown, drawn from the month read alone.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::BudgetMonth;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::balances::activity_amount;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::plan_table;
use crate::components::plan_table::Selection;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::HOVER_BG_MIST_2;
use crate::theme::TEXT_INK_2;

/// How many priorities the summary lists.
const PRIORITIES: usize = 3;

/// Every shown category's target amount added together, as the earlier
/// app's edit-plan screen did: the "Cost to be me". Goal amounts are in the
/// plan's own currency, so the sum never mixes currencies.
pub(crate) fn monthly_targets(month: &BudgetMonth) -> i64 {
	plan_table::rows(month)
		.filter_map(|row| row.goal.as_ref())
		.map(|goal| goal.amount_minor)
		.fold(0_i64, i64::saturating_add)
}

/// The categories furthest from their targets this month, largest
/// shortfall first, then by name: `(id, name, still needed)`.
pub(crate) fn priorities(month: &BudgetMonth) -> Vec<(String, String, i64)> {
	let mut short: Vec<_> = plan_table::rows(month)
		.filter(|row| row.goal_underfunded_minor > 0)
		.filter_map(|row| {
			Some((
				row.envelope.id.clone()?,
				row.envelope.name.clone(),
				row.goal_underfunded_minor,
			))
		})
		.collect();
	short.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
	short.truncate(PRIORITIES);
	short
}

/// The share of `income` the targets take, as a whole percent rounded
/// down, in integer arithmetic. None without income to compare.
pub(crate) fn share_percent(targets: i64, income: i64) -> Option<i128> {
	(income > 0).then(|| i128::from(targets.max(0)) * 100 / i128::from(income))
}

pub(super) fn summary(month: &BudgetMonth, selection: &Selection) -> Element {
	let currency = &month.currency_code;
	let targets = monthly_targets(month);
	let underfunded = plan_table::rows(month)
		.map(|row| row.goal_underfunded_minor.max(0))
		.fold(0_i64, i64::saturating_add);
	let priorities = priorities(month);
	let mut list = View()
		.role(Role::List)
		.aria_label(En.plan_summary_priorities());
	if priorities.is_empty() {
		list = list.child(Text(En.plan_summary_priorities_none()).class("text-sm"));
	}
	for (id, name, needed) in priorities {
		let amount = budget_amount(needed, currency);
		let select = selection.clone();
		list = list.child(
			Pressable(En.plan_summary_priority_named(&name, &amount))
				.test_id("plan-priority")
				.class("min-h-11 flex-row items-center gap-3 rounded-lg px-2 py-1")
				.class(HOVER_BG_MIST_2)
				.child(
					Text(name)
						.aria_hidden(true)
						.class("min-w-0 flex-1 text-base font-semibold"),
				)
				.child(
					Text(amount)
						.aria_hidden(true)
						.class(FIGURES)
						.class("shrink-0 text-base"),
				)
				.on_press(move || {
					let id = id.clone();
					select.navigation.replace(crate::routes::Plan {
						cat: Some(id.clone()),
						sheet: None,
						..select.route.clone()
					});
					select.focused.set(Some(id));
					select.focus.request();
				}),
		);
	}
	let income = month.summary.earned_minor();
	// While amounts are hidden, the share would tell the targets from the
	// income, so it stays out.
	let hidden = crate::services::display::get().money.hidden;
	let share = match share_percent(targets, income) {
		_ if hidden => None,
		Some(percent) => Some(En.plan_cost_share(&percent.to_string())),
		None => Some(En.plan_cost_no_income().to_owned()),
	};
	View()
		.class("gap-2")
		.child(
			Heading(3, En.plan_summary_priorities())
				.class(DISPLAY)
				.class("text-lg"),
		)
		.child(
			Text(En.plan_summary_priorities_hint())
				.class("text-sm")
				.class(TEXT_INK_2),
		)
		.child(list)
		.child(calm::rule(Rule::Light))
		.child(View().role(Role::List).children([
			calm::data_row(
				En.plan_summary_total_targets(),
				None,
				&budget_amount(targets, currency),
			),
			calm::data_row(
				En.plan_summary_underfunded(),
				None,
				&budget_amount(underfunded, currency),
			),
			calm::data_row(
				En.plan_summary_assigned(),
				None,
				&budget_amount(month.summary.allocated_minor, currency),
			),
			calm::data_row(
				En.plan_summary_spent(),
				None,
				&activity_amount(month.summary.activity_minor, currency),
			),
		]))
		.child(calm::rule(Rule::Light))
		.child(
			Heading(3, En.plan_cost_title())
				.class(DISPLAY)
				.class("text-lg"),
		)
		.child(Text(En.plan_cost_body()).class("text-sm").class(TEXT_INK_2))
		.child(View().role(Role::List).children([
			calm::data_row(
				En.plan_cost_targets(),
				None,
				&budget_amount(targets, currency),
			),
			calm::data_row(
				En.plan_cost_income(),
				None,
				&budget_amount(income, currency),
			),
		]))
		.children(share.map(|share| Text(share).test_id("plan-cost-share").class("text-sm")))
}

/// Every figure of the month's summary that goes into ready to assign,
/// in the earlier app's order. Starting balances and the exchange-rate
/// difference show only when there are some.
pub(super) fn breakdown(month: &BudgetMonth) -> Element {
	let currency = &month.currency_code;
	let summary = &month.summary;
	let mut rows = vec![
		(
			En.plan_breakdown_income(),
			budget_amount(summary.earned_minor(), currency),
		),
		(
			En.plan_breakdown_uncategorised(),
			budget_amount(summary.uncategorized_minor.saturating_neg(), currency),
		),
	];
	if summary.starting_minor != 0 {
		rows.insert(
			1,
			(
				En.plan_breakdown_starting(),
				budget_amount(summary.starting_minor, currency),
			),
		);
	}
	if summary.fx_difference_minor != 0 {
		rows.push((
			En.plan_breakdown_fx(),
			budget_amount(summary.fx_difference_minor, currency),
		));
	}
	rows.extend([
		(
			En.plan_breakdown_assigned(),
			budget_amount(summary.allocated_minor, currency),
		),
		(
			En.plan_breakdown_activity(),
			activity_amount(summary.activity_minor, currency),
		),
		(
			En.plan_breakdown_overspent_last_month(),
			budget_amount(
				summary.overspent_last_month_minor.saturating_neg(),
				currency,
			),
		),
		(
			En.plan_breakdown_assigned_in_future(),
			budget_amount(summary.assigned_in_future_minor.saturating_neg(), currency),
		),
		(
			En.plan_breakdown_available(),
			budget_amount(summary.available_minor, currency),
		),
		(
			En.plan_breakdown_ready(),
			budget_amount(summary.ready_to_assign_minor, currency),
		),
	]);
	View()
		.class("gap-2")
		.child(
			Text(En.plan_breakdown_note())
				.class("text-sm")
				.class(TEXT_INK_2),
		)
		.child(
			View().role(Role::List).test_id("plan-breakdown").children(
				rows.into_iter()
					.map(|(label, value)| calm::data_row(label, None, &value)),
			),
		)
}
