//! A month's envelopes grouped by category.

use std::collections::BTreeMap;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::WiredDivider;
use openbudget_money::format_minor_for_code;
use openbudget_serverpod_client::BudgetMonth;
use openbudget_serverpod_client::EnvelopeMonth;

use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::HAND;
use crate::theme::OPENBUDGET;

/// The state supplied by the monthly data owner.
pub enum BalanceState<'a> {
	Loading,
	Failed,
	Ready {
		month: &'a BudgetMonth,
		currency_code: &'a str,
	},
}

fn measure(label: &str, minor: i64, currency_code: &str, emphasis: bool) -> Element {
	View()
		.class("min-w-[76px] max-w-full grow")
		.child(Text(label).class("text-xs leading-4"))
		.child(
			Text(format_minor_for_code(minor, currency_code))
				.class(FIGURES)
				.class("leading-5")
				.class(if emphasis { "text-base" } else { "text-sm" }),
		)
}

fn envelope_row(row: &EnvelopeMonth, currency_code: &str) -> Element {
	let figures = [
		("Assigned", row.allocated_minor, false),
		("Activity", row.activity_minor, false),
		("Available", row.available_minor, true),
	];

	View()
		.role(Role::ListItem)
		.class("gap-1.5 border-b border-[#72668138] py-2.5")
		.child(Text(row.envelope.name.clone()).class("text-base font-semibold"))
		.child(View().class("flex-row flex-wrap gap-x-3 gap-y-2").children(
			figures.map(|(label, minor, emphasis)| measure(label, minor, currency_code, emphasis)),
		))
}

fn category_group(name: &str, rows: impl IntoIterator<Item = Element>, seed: i64) -> Element {
	View()
		.class("gap-0.5")
		.child(Heading(3, name).class(DISPLAY).class("text-lg"))
		.child(
			WiredDivider::builder()
				.theme(OPENBUDGET)
				.seed(seed)
				.class("h-2")
				.build(),
		)
		.child(View().role(Role::List).children(rows))
}

/// Shows assigned, activity, and available amounts in the entity's currency.
#[component]
pub fn BalanceList(state: BalanceState<'_>) -> Element {
	let list = View().class(HAND).class("gap-3").child(
		Heading(2, "Envelope balances")
			.class(DISPLAY)
			.class("text-xl"),
	);

	let (month, currency_code) = match state {
		BalanceState::Loading => {
			return list.child(Text("Loading balances…").role(Role::Status));
		}
		BalanceState::Failed => {
			return list
				.child(Text("Could not load balances. Please try again.").role(Role::Alert));
		}
		BalanceState::Ready {
			month,
			currency_code,
		} => (month, currency_code),
	};

	let mut grouped = BTreeMap::<&str, Vec<_>>::new();

	for row in month.envelopes.iter().filter(|row| !row.envelope.is_hidden) {
		grouped
			.entry(row.envelope.category_id.as_str())
			.or_default()
			.push(row);
	}

	if grouped.is_empty() {
		return list.child(Text("No envelopes for this month yet."));
	}

	let mut groups = Vec::new();

	for category in &month.categories {
		let Some(rows) = category.id.as_deref().and_then(|id| grouped.remove(id)) else {
			continue;
		};

		groups.push(category_group(
			&category.name,
			rows.into_iter().map(|row| envelope_row(row, currency_code)),
			40 + groups.len() as i64,
		));
	}

	if !grouped.is_empty() {
		groups.push(category_group(
			"Uncategorized",
			month
				.envelopes
				.iter()
				.filter(|row| {
					!row.envelope.is_hidden
						&& grouped.contains_key(row.envelope.category_id.as_str())
				})
				.map(|row| envelope_row(row, currency_code)),
			40 + groups.len() as i64,
		));
	}

	list.child(View().class("gap-4").children(groups))
}
