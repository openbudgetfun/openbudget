//! Compact ledger presentation shared by books screens.
use leptoskit::prelude::*;

use crate::components::calm::Rule;
use crate::components::calm::row_rule;
use crate::components::calm::rule;
use crate::theme::FIGURES;

pub(crate) fn display_kind(value: &str) -> &str {
	match value {
		"draft" => "Draft",
		"posted" => "Posted",
		"asset" => "Asset",
		"liability" => "Liability",
		"equity" => "Equity",
		"income" => "Income",
		"expense" => "Expense",
		_ => value,
	}
}

pub(crate) fn navigation_description(label: &str, description: &str) -> Element {
	Pressable(label.to_owned())
		.class("min-h-11 flex-row items-center justify-between gap-2 py-2")
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(
			View()
				.class("min-w-0 flex-1 gap-1")
				.child(Text(label.to_owned()))
				.child(Text(description.to_owned()).class("text-sm")),
		)
		.child(Text("›").aria_hidden(true))
}

pub(crate) fn report_row(label: &str, secondary: Option<&str>, value: &str) -> Element {
	View()
		.class("min-h-11 flex-row items-center gap-3 py-2")
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(
			View()
				.class("flex-1 min-w-0 gap-1")
				.child(Text(label.to_owned()).class("text-base font-semibold"))
				.children(secondary.map(|text| Text(text.to_owned()).class("text-sm"))),
		)
		.child(Text(value.to_owned()).class(FIGURES).class("text-lg"))
}

/// The account column keeps at least this much room before the figures wrap
/// under it, so every row of one table wraps at the same width.
const ACCOUNT: &str = "min-w-0 grow basis-[9rem]";

/// The debit and credit columns, sized in `rem` so they grow with the text
/// and keep right edges that line up from row to row.
const FIGURE: &str = "min-w-[5.5rem] text-end";

pub(crate) fn table_header() -> Element {
	View()
		.class("flex-row flex-wrap items-center gap-x-2 py-2")
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(Text("Account").class(ACCOUNT))
		.child(figures("Debit".into(), "Credit".into(), false))
}

fn figures(debit: String, credit: String, numeric: bool) -> Element {
	let column = |value: String| {
		let text = Text(value).class(FIGURE);
		if numeric { text.class(FIGURES) } else { text }
	};
	View()
		.class("ml-auto flex-row gap-x-2")
		.child(column(debit))
		.child(column(credit))
}

pub(crate) fn table_row(label: String, debit: String, credit: String, total: bool) -> Element {
	let weight = if total { Rule::Strong } else { Rule::Light };
	let row = View()
		.class("flex-row flex-wrap items-center gap-x-2 py-2")
		.child(row_rule(weight))
		.child(Text(label).class(ACCOUNT))
		.child(figures(debit, credit, true));
	if total {
		View().child(rule(Rule::Strong)).child(row)
	} else {
		row
	}
}
