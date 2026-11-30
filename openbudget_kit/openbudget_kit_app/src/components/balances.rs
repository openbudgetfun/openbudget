//! Compact, portable display of a month's envelope balances.

use leptoskit::prelude::*;
use openbudget_money::format_minor_for_code;
use openbudget_serverpod_client::BudgetMonth;

/// The state supplied by the monthly data owner.
pub enum BalanceState<'a> {
	Loading,
	Failed,
	Ready {
		month: &'a BudgetMonth,
		currency_code: &'a str,
	},
}

/// Shows available amounts in the selected entity's currency.
#[component]
pub fn BalanceList(state: BalanceState<'_>) -> Element {
	let mut list = View()
		.class("gap-3")
		.child(Heading(2, "Envelope balances").class("text-xl font-semibold text-[#1A1233]"));
	match state {
		BalanceState::Loading => list.child(Text("Loading balances…")),
		BalanceState::Failed => list.child(Text("Could not load balances. Please try again.")),
		BalanceState::Ready {
			month,
			currency_code,
		} => {
			let mut count = 0;
			for row in month.envelopes.iter().filter(|row| !row.envelope.is_hidden) {
				count += 1;
				list = list.child(
					View()
						.class("flex-row justify-between gap-3 rounded-xl bg-white p-3")
						.child(Text(row.envelope.name.clone()).class("text-[#1A1233]"))
						.child(
							Text(format_minor_for_code(row.available_minor, currency_code))
								.class("font-semibold text-[#1A1233]"),
						),
				);
			}
			if count == 0 {
				list.child(Text("No envelopes for this month yet."))
			} else {
				list
			}
		}
	}
}
