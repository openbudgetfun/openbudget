//! The Money guide's rules, prompts and resources for an outside model.
//!
//! The in-app guide runs on OpenBudget's own model with the rules in
//! [`STATIC_RULES`]. An outside model gets the same rules here, with the
//! parts about in-app views swapped for what an MCP client can do and a
//! Changes section that matches the connection's access level. That way
//! every connected AI app answers the way the in-app guide would, cites the
//! same knowledge cards and stops at the same lines.

use std::fmt::Write;

use leptoskit_auth::Account as AuthAccount;
use openbudget_core::guidance::NEVER_SUGGEST;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use super::s_opt;
use crate::api::codec::ApiError;
use crate::api::guide::knowledge::KnowledgeCard;
use crate::api::guide::knowledge::shipped_card;
use crate::api::guide::prompt::STATIC_RULES;
use crate::api::guide::tools::month_arg;
use crate::api::guide::turn::entity_brief;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;
use crate::mcp::AccessLevel;
use crate::mcp::catalog::CATALOG_DATA;

const RULES_URI: &str = "openbudget://guide/rules";
const NEVER_SUGGEST_URI: &str = "openbudget://guide/never-suggest";
const KNOWLEDGE_PREFIX: &str = "openbudget://knowledge/";

const BUDGETING: &str = "\
Budgeting
- OpenBudget uses zero-based envelope budgeting: every unit of income is
  assigned to an envelope, and money can move between envelopes at any time.
  Ready to Assign is income not yet given a job.
- For the plan call list_envelopes; for accounts list_accounts; for the
  structure and ids list_categories.
- You may suggest options plainly for the envelope plan. When a move would
  help, say what you would move and why.
- If an answer needs a detail you do not have, such as which month or which
  account, ask one short question instead of guessing.
- To show figures or a chart, read get_view_guide once, then call show_view,
  forecast_what_if or imagine_future. Views take major units: divide minor
  units first and label the currency. A what-if is an estimate, not a
  balance. Give the person the view's link.

Monthly spending cuts
- For spending less, call review_spending_cuts. \"Saved from spending\" means
  spending less than the baseline; keep it apart from money moved into
  savings.
- OpenBudget never connects to email or reads an inbox. If this AI app has the
  person's email, search it for the merchants in emailSearchTerms and
  suggestedEmailQueries; otherwise leave that step out.
- Respect what the person marked as enjoyed or first to cut.

Debts
- For debts (credit cards, loans, buy-now-pay-later, car finance, mortgages)
  show the strategies side by side, such as highest rate first and smallest
  balance first, with the arithmetic for each. Let the person pick; do not
  say which one they should use.
- If the person mentions missed payments, bailiffs, court letters or not
  being able to afford essentials, point them to free debt advice in their
  country before anything else.";

const CHANGES_READ: &str = "\
Changes
- This connection is read only. You cannot change anything. Say what the
  person could change in OpenBudget, step by step.";

const CHANGES_PROPOSE: &str = "\
Changes
- You cannot change data directly. propose_move_money and the other
  propose_* tools create suggestions the person applies or dismisses in
  OpenBudget. Say what you proposed. Never claim a change was made.
- For changes no propose tool covers, such as adding a transaction, tell the
  person exactly what to enter.";

const CHANGES_WRITE: &str = "\
Changes
- This connection has full control: the create_*, update_*, delete_*,
  assign_money and move_money tools change data immediately.
- Change only what the person asked for. Before a change, say in one line
  what you will do; for a delete or anything affecting more than a few
  items, wait for a yes.
- After a change, report exactly what changed, with the amounts and the
  account or envelope names the tool returned.
- Prefer propose_* tools when the person asked for ideas rather than an
  action, so they can review them in OpenBudget.";

/// The in-app guide draws with minor units; `show_view` takes major units,
/// which the Budgeting section above says.
const IN_APP_CHART: &str = "\
- To draw a plan, use the result's numbers in a <Chart> document: label it
  with the currency and \"minor units\", and say it is an estimate.
";

/// `STATIC_RULES` from the line `from` up to the line `to`, or to the end.
fn section(from: Option<&str>, to: Option<&str>) -> &'static str {
	let at = |heading: &str| {
		STATIC_RULES
			.find(&format!("\n{heading}\n"))
			.unwrap_or_else(|| panic!("the guide's rules have a {heading} section"))
	};
	STATIC_RULES[from.map_or(0, at)..to.map_or(STATIC_RULES.len(), at)].trim()
}

/// The rules for an outside model at `level`.
fn rules(level: AccessLevel) -> String {
	let changes_write = format!("{CHANGES_WRITE}\n- {}", CATALOG_DATA.instructions.ask_which);
	[
		section(None, Some("Budgeting")),
		BUDGETING,
		&section(Some("Dated project decisions"), Some("Changes")).replace(IN_APP_CHART, ""),
		match level {
			AccessLevel::Read => CHANGES_READ,
			AccessLevel::Propose => CHANGES_PROPOSE,
			AccessLevel::Write => changes_write.as_str(),
		},
		section(Some("Style"), None),
	]
	.join("\n\n")
}

/// What to do with an agreed change at `level`, given the tool that makes it
/// and the one that suggests it.
fn action_line(level: AccessLevel, write_tool: &str, propose_tool: Option<&str>) -> String {
	match (level, propose_tool) {
		(AccessLevel::Write, _) => format!(
			"Say what you will change, wait for a yes, then call {write_tool} and report what changed."
		),
		(AccessLevel::Propose, Some(propose_tool)) => format!(
			"Call {propose_tool} for each change the person agrees to; they apply it in OpenBudget."
		),
		_ => "This connection cannot make that change: list exactly what the person can enter in OpenBudget."
			.to_owned(),
	}
}

fn required<'a>(args: &'a Value, key: &str) -> Result<&'a str, ApiError> {
	s_opt(args, key).ok_or_else(|| ApiError::validation(format!("{key} is required.")))
}

/// The budget a prompt names, as an id: prompt arguments go into the prompt's
/// text, so only a real id may.
fn budget(args: &Value) -> Result<Id<Entity>, ApiError> {
	parse_id(required(args, "entityId")?, "entityId")
}

async fn brief(state: &BackendState, user: Id<AuthAccount>, id: Id<Entity>) -> Result<String, ApiError> {
	let (entity, _) = state.require_entity(user, id, RoleLevel::Viewer).await?;
	entity_brief(state, &entity).await
}

/// The message of prompt `name`.
///
/// # Errors
///
/// When the prompt is unknown, an argument is missing or not valid, or the
/// budget is not one the caller can read.
pub(super) async fn render(
	state: &BackendState,
	user: Id<AuthAccount>,
	level: AccessLevel,
	name: &str,
	args: &Value,
) -> Result<Value, ApiError> {
	let follow = format!("Follow the OpenBudget Money guide rules ({RULES_URI})");
	let text = match name {
		"money_guide" => {
			let brief = match s_opt(args, "entityId") {
				Some(_) => {
					let id = budget(args)?;
					format!("Budget {id}.\n{}", brief(state, user, id).await?)
				}
				None => "No budget chosen yet: call list_entities and ask which budget the person \
				         means, then read the brief resource for it."
					.to_owned(),
			};
			format!("{}\n\nBrief\n{brief}", rules(level))
		}
		"monthly_check_in" => {
			let id = budget(args)?;
			let when = match s_opt(args, "month") {
				None => "this month".to_owned(),
				Some(raw) => {
					let month = raw.parse::<i64>().map_or_else(|_| json!(raw), |month| json!(month));
					format!("in month {}", month_arg(&month, "month")?)
				}
			};
			format!(
				"{follow}.\n\
				 Do a monthly check-in for budget {id} {when}:\n\
				 1. Call list_envelopes and report Ready to Assign.\n\
				 2. List overspent envelopes (available below zero), then underfunded goals, largest first.\n\
				 3. Lay out moves that would cover them from envelopes with spare money or from Ready to \
				 Assign. {}\n\
				 4. Call review_spending_cuts and say in one line where spending is above or below its \
				 baseline.\n\
				 5. End with one line on what is left to assign.",
				action_line(level, "move_money", Some("propose_move_money")),
			)
		}
		"record_spending" => {
			let id = budget(args)?;
			let said = required(args, "text")?;
			format!(
				"{follow}.\n\
				 The person said: \"{said}\"\n\
				 1. Call list_accounts and list_categories for budget {id}.\n\
				 2. Work out the account, date (today unless said), signed amount in minor units, payee and \
				 envelope. If the account or envelope is ambiguous, ask one short question.\n\
				 3. {}",
				action_line(level, "create_transaction", None),
			)
		}
		"tidy_transactions" => {
			let id = budget(args)?;
			format!(
				"{follow}.\n\
				 1. Call search_transactions for budget {id} for the last 60 days and pick the ones whose \
				 lines have no envelope.\n\
				 2. Call list_categories and match each to an envelope by payee and description. Group them \
				 in a short table with your match and how sure you are.\n\
				 3. {}",
				action_line(level, "update_transaction", None),
			)
		}
		"debt_overview" => {
			let id = budget(args)?;
			format!(
				"{follow}, especially Debts.\n\
				 1. Call list_accounts for budget {id} and pick the debts: creditCard, loan, mortgage and \
				 otherLiability.\n\
				 2. Show each balance with its currency. Ask for any interest rate or minimum payment you \
				 do not have.\n\
				 3. Lay out at least two payoff orders side by side (highest rate first, smallest balance \
				 first) with the months and interest each takes, showing the arithmetic. Do not pick one \
				 for the person.\n\
				 4. If they describe arrears or court action, point them to free debt advice first."
			)
		}
		"tax_year_check" => {
			let id = budget(args)?;
			format!(
				"{follow}, especially \"Tax, investments and crypto\".\n\
				 1. Call get_tax_summary, get_tax_report and get_tax_calendar for budget {id}.\n\
				 2. Explain the figures and the next deadlines. Call search_knowledge before stating any \
				 rule and cite cards as [^key].\n\
				 3. Say once that this is guidance, not advice, and name the professional from the brief \
				 (openbudget://budgets/{id}/brief) for anything reserved."
			)
		}
		"cut_spending" => cut_spending(level, args)?,
		other => return Err(ApiError::validation(format!("Unknown prompt: {other}"))),
	};
	let description = CATALOG_DATA
		.prompts
		.iter()
		.find(|prompt| prompt.name == name)
		.map(|prompt| prompt.title.as_str());
	Ok(json!({
		"description": description,
		"messages": [{ "role": "user", "content": { "type": "text", "text": text } }],
	}))
}

fn cut_spending(level: AccessLevel, args: &Value) -> Result<String, ApiError> {
	let which = match s_opt(args, "entityId") {
		Some(_) => format!("Call review_spending_cuts for budget {}.", budget(args)?),
		None => "Call list_entities, ask which budget if there is more than one, then call \
		         review_spending_cuts."
			.to_owned(),
	};
	let target = s_opt(args, "monthlyTarget")
		.map(|target| format!(" The person's target is to spend \"{target}\" less a month."))
		.unwrap_or_default();
	Ok(format!(
		"Follow the OpenBudget Money guide rules ({RULES_URI}), especially Monthly spending cuts.\n\
		 Help the person spend less each month.{target}\n\
		 1. {which}\n\
		 2. Show what is already saved from spending against the baseline, and the envelopes and merchants \
		 already reduced.\n\
		 3. Email check, only if this AI app has the person's email (OpenBudget never connects to email): use \
		 emailSearchTerms, recurringCharges, possibleDuplicates and suggestedEmailQueries to look for renewal \
		 notices, price rises, duplicate receipts (the same amount under different emails or accounts) and \
		 forgotten subscriptions.\n\
		 4. Separate recurring bills from frequent small spending, such as coffee shops, and respect envelopes \
		 marked enjoy or cutFirst.\n\
		 5. If the person asks to save a monthly target: {}\n\
		 6. Give the arithmetic, not a verdict, and the saved view's link.",
		action_line(level, "set_spending_cut_target", Some("propose_set_spending_cut_target")),
	))
}

/// One resource, or `None` when `uri` names none.
///
/// # Errors
///
/// When the budget of a brief is not one the caller can read.
pub(super) async fn read(
	state: &BackendState,
	user: Id<AuthAccount>,
	level: AccessLevel,
	uri: &str,
) -> Result<Option<Value>, ApiError> {
	let (mime, text) = if uri == RULES_URI {
		("text/markdown", rules(level))
	} else if uri == NEVER_SUGGEST_URI {
		("text/markdown", never_suggest())
	} else if let Some(card) = uri.strip_prefix(KNOWLEDGE_PREFIX).and_then(shipped_card) {
		("text/markdown", card_markdown(card))
	} else if let Some(raw) = uri
		.strip_prefix("openbudget://budgets/")
		.and_then(|rest| rest.strip_suffix("/brief"))
	{
		("text/plain", brief(state, user, parse_id(raw, "entityId")?).await?)
	} else {
		return Ok(None);
	};
	Ok(Some(json!({ "contents": [{ "uri": uri, "mimeType": mime, "text": text }] })))
}

fn never_suggest() -> String {
	let mut out = "# Never suggest\n\nDecline these once, plainly, and say why.\n\n".to_owned();
	for item in NEVER_SUGGEST {
		writeln!(out, "- {} ({})", item.pattern, item.why).expect("writing to a string");
	}
	out
}

/// One knowledge card as Markdown, with the key to cite it by, how far it is
/// checked, and its sources.
fn card_markdown(card: &KnowledgeCard) -> String {
	let mut out = format!(
		"# {}\n\nCite as [^{}]. Country: {}. Grade: {}. Verified {}, recheck by {}.",
		card.title,
		card.cite_as(),
		card.country_code,
		card.grade.name(),
		card.verified_on,
		card.recheck_by,
	);
	if card.announced {
		out.push_str(" Announced, not yet law.");
	}
	if card.needs_evidence {
		out.push_str(" Ask for evidence before relying on it.");
	}
	write!(out, "\n\n{}\n\nSources:\n", card.body.trim()).expect("writing to a string");
	for source in &card.sources {
		writeln!(out, "- [{}]({})", source.title, source.url).expect("writing to a string");
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_rules_match_the_connection_and_leave_out_in_app_tools() {
		for (level, says) in [
			(AccessLevel::Read, "This connection is read only."),
			(AccessLevel::Propose, "You cannot change data directly."),
			(AccessLevel::Write, "This connection has full control"),
		] {
			let rules = rules(level);
			assert!(rules.contains(says));
			let asks_which = rules.contains(&CATALOG_DATA.instructions.ask_which);
			assert_eq!(asks_which, level == AccessLevel::Write);
			assert_eq!(rules.matches("\nChanges\n").count(), 1);
			for heading in ["Facts", "Budgeting", "Monthly spending cuts", "Debts", "Life goals", "Style"] {
				assert_eq!(rules.matches(&format!("\n{heading}\n")).count(), 1, "{heading}");
			}
			assert!(!rules.contains("compose_budget_view"));
			assert!(!rules.contains("\"minor units\", and say"));
			assert!(rules.contains("never connects to email"));
		}
	}

	#[test]
	fn a_card_carries_its_key_grade_dates_and_sources() {
		let card = shipped_card("gb-company-ct-marginal-relief").unwrap();
		let text = card_markdown(card);
		assert!(text.contains("Cite as [^gb-company-ct-marginal-relief]."));
		assert!(text.contains("Grade: ") && text.contains("Verified 20"));
		assert!(text.contains("Sources:\n- ["));
		assert!(!text.contains("---\n"), "front matter is not shown");
	}

	#[test]
	fn the_never_suggest_list_is_the_core_one() {
		let text = never_suggest();
		assert_eq!(text.lines().filter(|line| line.starts_with("- ")).count(), NEVER_SUGGEST.len());
	}
}
