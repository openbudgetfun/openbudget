//! A month's envelopes grouped by category.

use std::collections::BTreeMap;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::WiredDivider;
use openbudget_money::CURRENCIES;
use openbudget_money::currency_for_code;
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

fn measure(label: &str, minor: i64, currency_code: &str) -> Element {
	View()
		.class("min-w-[76px] max-w-full grow")
		.child(Text(label).class("text-xs leading-4"))
		.child(
			Text(budget_amount(minor, currency_code))
				.class(FIGURES)
				.class("leading-5")
				.class("text-sm"),
		)
}

/// Include the code when another supported currency uses the same symbol.
pub(crate) fn budget_amount(minor: i64, code: &str) -> String {
	let formatted = format_minor_for_code(minor, code);
	let ambiguous = currency_for_code(code).is_some_and(|currency| {
		CURRENCIES
			.iter()
			.any(|other| other.code != currency.code && other.symbol == currency.symbol)
	});

	if ambiguous {
		return format!("{code} {formatted}");
	}

	formatted
}

fn envelope_row(row: &EnvelopeMonth, currency_code: &str) -> Element {
	let available = budget_amount(row.available_minor, currency_code);
	let details = [
		("Assigned", row.allocated_minor),
		("Activity", row.activity_minor),
	];

	View()
		.role(Role::ListItem)
		.class("gap-1.5 border-b border-[#72668138] py-2.5")
		.child(
			View()
				.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1")
				.child(
					Text(row.envelope.name.clone())
						.class("min-w-[104px] grow text-base font-semibold"),
				)
				.child(Text(available).class(FIGURES).class("text-lg font-bold")),
		)
		.child(
			View()
				.class("flex-row flex-wrap gap-x-3 gap-y-1")
				.children(details.map(|(label, minor)| measure(label, minor, currency_code))),
		)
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
		Heading(2, "Available by category")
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
		return list.child(Text("No categories yet."));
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
