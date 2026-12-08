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

use crate::components::calm;
use crate::theme::BODY;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::MoneyState;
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
		.class("min-w-[4.75rem] max-w-full grow")
		.child(Text(label).class("text-[0.8125rem] leading-4"))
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

/// An account's balance as people say it: what a credit card owes reads
/// "£120.00 owed" rather than "-£120.00". Other balances keep their sign.
pub(crate) fn account_figure(kind: &str, minor: i64, code: &str) -> String {
	owed_or(kind, minor, code, budget_amount)
}

/// [`account_figure`] with the amount written by `format`.
pub(crate) fn owed_or(kind: &str, minor: i64, code: &str, format: fn(i64, &str) -> String) -> String {
	if kind == "creditCard" && minor < 0 {
		format!("{} owed", format(minor.saturating_neg(), code))
	} else {
		format(minor, code)
	}
}

/// An amount that always names its currency, "USD $1,240.00": for money
/// held outside the budget, which may be in any currency.
pub(crate) fn named_amount(minor: i64, code: &str) -> String {
	let amount = budget_amount(minor, code);
	if amount.contains(code) {
		amount
	} else {
		format!("{code} {amount}")
	}
}

/// Activity as the app shows it everywhere: spending as the plain figure,
/// with no minus sign, and money coming back in marked "+".
pub(crate) fn activity_amount(minor: i64, currency_code: &str) -> String {
	if minor > 0 {
		format!("+{}", budget_amount(minor, currency_code))
	} else {
		budget_amount(minor.saturating_neg(), currency_code)
	}
}

fn envelope_row(row: &EnvelopeMonth, currency_code: &str) -> Element {
	let available = budget_amount(row.available_minor, currency_code);
	let details = [
		("Assigned", row.allocated_minor),
		("Activity", row.activity_minor),
	];

	let state = MoneyState::of_envelope(row.available_minor, row.goal_underfunded_minor);
	let in_words = match state {
		MoneyState::Funded => "funded".to_owned(),
		MoneyState::NeedsMoney => {
			format!(
				"needs {} more",
				budget_amount(row.goal_underfunded_minor, currency_code)
			)
		}
		MoneyState::Overspent => {
			format!(
				"overspent by {}",
				budget_amount(row.available_minor.saturating_neg(), currency_code)
			)
		}
		MoneyState::NothingLeft => "nothing left".to_owned(),
	};
	let mut phrase = format!(
		"{}, {} available, {in_words}",
		row.envelope.name,
		calm::spoken_amount(&available)
	);
	for (label, minor) in details {
		let amount = calm::spoken_amount(&budget_amount(minor, currency_code));
		phrase.push_str(&format!(", {} {amount}", label.to_lowercase()));
	}

	calm::spoken(
		calm::money_row(
			&row.envelope.name,
			Some(
				View()
					.class("flex-row flex-wrap gap-x-3 gap-y-1")
					.children(details.map(|(label, minor)| measure(label, minor, currency_code))),
			),
			&available,
			state,
			60 + i64::from(row.envelope.sort_order),
		),
		phrase,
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
	let list = View()
		.class(BODY)
		.class("gap-3")
		.child(calm::section_heading("Available by category"));

	let (month, currency_code) = match state {
		BalanceState::Loading => {
			return list.child(calm::status("Loading balances…"));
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
			"Uncategorised",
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
