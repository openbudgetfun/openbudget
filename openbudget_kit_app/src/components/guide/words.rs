//! The guide's fixed words: what each tool it used looked at, and the
//! information-only line under a reply that touches tax or investments.

use openbudget_messages::En;
use openbudget_messages::Messages;

/// The words for one tool the guide used while answering, so a turn shows
/// what it read without naming any internal tool.
pub(crate) fn tool(name: &str) -> &'static str {
	match name {
		"list_entities" => En.guide_tool_list_entities(),
		"list_envelopes" => En.guide_tool_list_envelopes(),
		"search_transactions" => En.guide_tool_search_transactions(),
		"get_tax_report" => En.guide_tool_get_tax_report(),
		"get_tax_summary" => En.guide_tool_get_tax_summary(),
		"get_tax_calendar" => En.guide_tool_get_tax_calendar(),
		"list_tax_categories" => En.guide_tool_list_tax_categories(),
		"get_spending_summary" => En.guide_tool_get_spending_summary(),
		"get_net_worth" => En.guide_tool_get_net_worth(),
		"search_knowledge" => En.guide_tool_search_knowledge(),
		"list_unsorted" => En.guide_tool_list_unsorted(),
		"propose_file_payments" => En.guide_tool_propose_file_payments(),
		"propose_move_money" => En.guide_tool_propose_move_money(),
		"propose_transaction_tax_category" => En.guide_tool_propose_transaction_tax(),
		"propose_envelope_tax_category" => En.guide_tool_propose_envelope_tax(),
		"compose_budget_view" => En.guide_tool_compose_view(),
		"ask_budget_question" => En.guide_tool_ask_question(),
		"get_agent_ui_reference" => En.guide_tool_view_reference(),
		"make_widget" => En.guide_tool_make_widget(),
		"show_widget" => En.guide_tool_show_widget(),
		"offer_screens" => En.guide_tool_offer_screens(),
		"list_notices" => En.guide_tool_notices(),
		"review_fines_and_fees" => En.guide_tool_fines_and_fees(),
		"plan_home_purchase" | "plan_car_purchase" => En.guide_tool_purchase(),
		"get_house_price_trend" => En.guide_tool_house_prices(),
		"list_preferences" => En.guide_tool_preferences(),
		"propose_remember_preference" => En.guide_tool_propose_preference(),
		"list_goal_templates" | "plan_goal" | "list_life_goals" | "get_income_ideas" => En.guide_tool_goals(),
		"propose_set_goal" => En.guide_tool_propose_goal(),
		"list_imagine_ideas" | "imagine_future" => En.guide_tool_futures(),
		"estimate_take_home" => En.guide_tool_take_home(),
		"project_baseline" | "forecast_project" | "save_project" => En.guide_tool_projects(),
		_ => En.guide_tool_unknown(),
	}
}

/// The information-only line under a reply that touches tax or
/// investments, in the words for the budget's country. A country without
/// its own wording gets the general line, which never repeats the guidance
/// line beside the message box.
pub(crate) fn disclaimer(country: &str) -> &'static str {
	match country {
		"GB" => En.guide_reply_disclaimer_gb(),
		"US" => En.guide_reply_disclaimer_us(),
		"DE" => En.guide_reply_disclaimer_de(),
		"NG" => En.guide_reply_disclaimer_ng(),
		_ => En.guide_reply_disclaimer_generic(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Every tool the server offers the guide has its own words; only a name
	/// the app has never seen falls back. The list is `GUIDE_TOOLS` in
	/// `openbudget_kit_backend/src/api/guide/tools.rs`.
	#[test]
	fn labels_every_server_tool_with_its_own_words() {
		const SERVER_TOOLS: [&str; 39] = [
			"project_baseline", "forecast_project", "save_project", "compose_budget_view",
			"ask_budget_question", "get_agent_ui_reference", "list_entities", "list_envelopes",
			"search_transactions", "get_tax_report", "list_tax_categories", "search_knowledge",
			"get_net_worth", "get_spending_summary", "get_tax_calendar", "list_notices",
			"review_fines_and_fees", "get_tax_summary", "plan_home_purchase", "plan_car_purchase",
			"get_house_price_trend", "list_preferences", "propose_remember_preference",
			"list_goal_templates", "plan_goal", "list_life_goals", "get_income_ideas",
			"propose_set_goal", "list_imagine_ideas", "imagine_future", "estimate_take_home",
			"propose_move_money", "propose_transaction_tax_category", "propose_envelope_tax_category",
			"make_widget", "show_widget", "offer_screens", "list_unsorted", "propose_file_payments",
		];
		for name in SERVER_TOOLS {
			assert_ne!(tool(name), En.guide_tool_unknown(), "{name}");
		}
		assert_eq!(tool("list_entities"), "Looked at your budgets");
		assert_eq!(tool("search_knowledge"), "Checked the sourced rules");
		assert_eq!(tool("get_spending_summary"), "Looked at your spending");
		assert_eq!(tool("get_tax_calendar"), "Checked your tax deadlines");
		assert_eq!(tool("get_tax_summary"), "Looked at your tax summary");
		assert_eq!(tool("get_net_worth"), "Looked at your net worth");
		assert_eq!(tool("something_new"), "Looked something up");
	}

	#[test]
	fn each_tax_country_has_its_own_disclaimer_and_others_the_general_one() {
		assert!(disclaimer("GB").contains("ISA product"));
		assert!(disclaimer("US").contains("not a written federal tax opinion"));
		assert!(disclaimer("DE").contains("Lohnsteuerhilfeverein"));
		assert!(disclaimer("NG").contains("registered tax practitioner"));
		assert_eq!(
			disclaimer("KE"),
			"Information only, not tax, legal or investment advice. Rules change, so check with a qualified professional before you act on it."
		);
	}

	/// Guidance, not advice: none of the guide's own words prescribe,
	/// promise or rank.
	#[test]
	fn the_guide_words_never_prescribe_or_promise() {
		const CATALOGUE: &str = include_str!("../../../../crates/messages/catalog/app_en.arb");
		const BANNED: [&str; 7] = ["you should", "you must", "we recommend", "best", "optimal", "guaranteed", "loophole"];
		let catalogue: serde_json::Map<String, serde_json::Value> =
			serde_json::from_str(CATALOGUE).expect("the catalogue is JSON");
		let mut read = 0;
		for (key, value) in &catalogue {
			let (true, Some(text)) = (key.starts_with("guide"), value.as_str()) else {
				continue;
			};
			read += 1;
			let lower = text.to_lowercase();
			for phrase in BANNED {
				let found = lower.match_indices(phrase).any(|(at, _)| {
					let before = lower[..at].chars().next_back();
					let after = lower[at + phrase.len()..].chars().next();
					!before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
				});
				assert!(!found, "{key} says {phrase:?}: {text}");
			}
		}
		assert!(read > 100, "only {read} guide messages read");
	}
}
