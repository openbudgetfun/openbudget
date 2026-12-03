//! Compact ledger presentation shared by books screens.
use leptoskit::native::Role;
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
	let phrase = [
		Some(label),
		secondary,
		Some(&crate::components::calm::spoken_amount(value)),
	]
	.into_iter()
	.flatten()
	.collect::<Vec<_>>()
	.join(", ");
	let row = View()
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
		.child(
			Text(value.to_owned())
				.class(FIGURES)
				.class("text-lg")
				.class(crate::theme::LARGE_LEADING),
		);
	crate::components::calm::spoken(row.role(Role::Group), phrase)
}

/// The account column keeps at least this much room before the figures wrap
/// under it, so every row of one table wraps at the same width.
const ACCOUNT: &str = "min-w-0 grow basis-[9rem]";

/// The debit and credit columns, sized in `rem` so they grow with the text
/// and keep right edges that line up from row to row.
const FIGURE: &str = "min-w-[5.5rem] text-end";

/// The column names, for sighted readers: each row already says which
/// figure is the debit and which the credit, so assistive technology skips
/// this line.
pub(crate) fn table_header() -> Element {
	View()
		.aria_hidden(true)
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
	// When the text is large and the screen narrow, Credit drops under Debit
	// rather than running off the right edge.
	View()
		.class("ml-auto min-w-0 shrink flex-row flex-wrap justify-end gap-x-2")
		.child(column(debit))
		.child(column(credit))
}

/// One ledger line, read as "account, debit amount, credit amount" with an
/// empty side left out.
pub(crate) fn table_row(label: String, debit: String, credit: String, total: bool) -> Element {
	let weight = if total { Rule::Strong } else { Rule::Light };
	let mut phrase = label.clone();
	for (side, amount) in [("debit", &debit), ("credit", &credit)] {
		if !amount.is_empty() {
			let amount = crate::components::calm::spoken_amount(amount);
			phrase.push_str(&format!(", {side} {amount}"));
		}
	}
	let row = View()
		.class("flex-row flex-wrap items-center gap-x-2 py-2")
		.child(row_rule(weight))
		.child(Text(label).class(ACCOUNT))
		.child(figures(debit, credit, true));
	let row = crate::components::calm::spoken(row.role(Role::Group), phrase);
	if total {
		View().child(rule(Rule::Strong)).child(row)
	} else {
		row
	}
}

/// The narrow figure columns of [`line_row`], in `rem` so they grow with
/// the text.
const LINE_FIGURE: &str = "w-[5.5rem] shrink-0 items-end";

/// The column names of a journal's lines, for sighted readers; each row
/// already says which figure is which.
pub(crate) fn line_header() -> Element {
	View()
		.aria_hidden(true)
		.class("relative flex-row items-end gap-2 py-2")
		.child(row_rule(Rule::Light))
		.child(Text("Account").class("min-w-0 flex-1 text-sm font-bold"))
		.child(
			View()
				.class(LINE_FIGURE)
				.child(Text("Debit").class("text-sm font-bold")),
		)
		.child(
			View()
				.class(LINE_FIGURE)
				.child(Text("Credit").class("text-sm font-bold")),
		)
}

/// One line of a journal in a narrow column: the account takes what the
/// figures leave and wraps, so the debit and credit columns stay straight
/// down the table. Read as "account, debit amount, credit amount".
pub(crate) fn line_row(
	label: String,
	note: Option<Element>,
	debit: String,
	credit: String,
	total: bool,
) -> Element {
	let mut phrase = label.clone();
	for (side, amount) in [("debit", &debit), ("credit", &credit)] {
		if !amount.is_empty() {
			let amount = crate::components::calm::spoken_amount(amount);
			phrase.push_str(&format!(", {side} {amount}"));
		}
	}
	let figure = |value: String| {
		View()
			.class(LINE_FIGURE)
			.child(Text(value).class(FIGURES).class(if total {
				"text-base font-bold"
			} else {
				"text-base"
			}))
	};
	let row = View()
		.role(Role::Row)
		.class("relative flex-row items-start gap-2 py-2")
		.child(row_rule(if total { Rule::Strong } else { Rule::Light }))
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(label).class(if total {
					"text-base font-bold"
				} else {
					"text-base"
				}))
				.children(note),
		)
		.child(figure(debit))
		.child(figure(credit));
	let row = crate::components::calm::spoken(row, phrase);
	if total {
		View().child(rule(Rule::Strong)).child(row)
	} else {
		row
	}
}
