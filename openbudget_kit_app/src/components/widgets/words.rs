//! What a widget can see and do, in the app's own words.
//!
//! The server works these out from the widget itself. What the widget or its
//! author says about it plays no part.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Permissions;

use crate::components::ledger_icons::Icon;
use crate::theme::*;

fn reads(source: &str) -> &'static str {
	match source {
		"budget" => En.widgets_reads_budget(),
		"envelopes" => En.widgets_reads_envelopes(),
		"groups" => En.widgets_reads_groups(),
		"accounts" => En.widgets_reads_accounts(),
		"spending" => En.widgets_reads_spending(),
		"dailySpending" => En.widgets_reads_daily_spending(),
		"months" => En.widgets_reads_months(),
		"envelopeMonths" => En.widgets_reads_envelope_months(),
		"netWorth" => En.widgets_reads_net_worth(),
		"transactions" => En.widgets_reads_transactions(),
		"upcoming" => En.widgets_reads_upcoming(),
		_ => En.widgets_reads_other(),
	}
}

fn edits(action: &str) -> &'static str {
	match action {
		"move_money" => En.widgets_edits_move_money(),
		"assign_money" => En.widgets_edits_assign_money(),
		"set_budgets" => En.widgets_edits_set_budgets(),
		"set_goal" => En.widgets_edits_set_goal(),
		"remove_goal" => En.widgets_edits_remove_goal(),
		"add_spending" => En.widgets_edits_add_spending(),
		"add_income" => En.widgets_edits_add_income(),
		"categorise" => En.widgets_edits_categorise(),
		_ => En.widgets_edits_other(),
	}
}

/// The names joined as a sentence would: `a, b and c`.
fn joined(names: impl IntoIterator<Item = &'static str>) -> String {
	let mut names: Vec<_> = names.into_iter().collect();
	names.dedup();
	match names.split_last() {
		None => String::new(),
		Some((only, [])) => (*only).to_owned(),
		Some((last, rest)) => En.widgets_and(&rest.join(", "), last),
	}
}

/// Each thing the widget can see or do, a sentence each.
pub(crate) fn sentences(permissions: &Permissions) -> Vec<(Icon, String)> {
	let mut lines = Vec::new();
	if !permissions.reads.is_empty() {
		let names = joined(permissions.reads.iter().map(|source| reads(source)));
		lines.push((Icon::Search, En.widgets_can_read(&names)));
	}
	if !permissions.edits.is_empty() {
		let names = joined(permissions.edits.iter().map(|action| edits(action)));
		lines.push((Icon::Pen, En.widgets_can_edit(&names)));
	}
	if permissions.opens {
		lines.push((Icon::ArrowRight, En.widgets_can_open().to_owned()));
	}
	if permissions.asks {
		lines.push((Icon::Guide, En.widgets_can_ask().to_owned()));
	}
	if permissions.edits.is_empty() {
		lines.push((Icon::Lock, En.widgets_changes_nothing().to_owned()));
	}
	lines
}

/// The list under "What it can do".
pub(crate) fn list(title: &str, permissions: &Permissions) -> Element {
	View()
		.class("w-full gap-1.5")
		.child(Heading(3, title.to_owned()).class("text-base font-bold"))
		.child(
			View()
				.test_id("widget-permissions")
				.role(Role::List)
				.aria_label(title.to_owned())
				.class("w-full gap-1.5")
				.children(sentences(permissions).into_iter().map(|(icon, line)| {
					View()
						.role(Role::ListItem)
						.class("w-full flex-row items-start gap-2")
						.child(
							View()
								.aria_hidden(true)
								.class("pt-0.5")
								.child(icon.draw("size-4 shrink-0", INK_2)),
						)
						.child(
							Text(line)
								.class("min-w-0 flex-1 text-[0.9375rem]")
								.class(LARGE_LEADING),
						)
				})),
		)
}

#[cfg(test)]
mod tests {
	use openbudget_widgets::SOURCES;
	use openbudget_widgets::actions;
	use openbudget_widgets::is_edit;

	use super::*;

	/// Someone deciding whether to add a widget sees everything it can do.
	/// "Something else" is only for a widget from a newer server.
	#[test]
	fn every_source_and_change_has_words_of_its_own() {
		for source in SOURCES {
			assert_ne!(reads(source.name), En.widgets_reads_other(), "{}", source.name);
		}
		for action in actions() {
			if is_edit(action.name()) {
				assert_ne!(edits(action.name()), En.widgets_edits_other(), "{}", action.name());
			}
		}
	}
}
