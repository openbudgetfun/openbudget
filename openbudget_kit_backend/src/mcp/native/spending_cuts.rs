//! `review_spending_cuts` and the monthly target it is measured against.
//!
//! "Saved from spending" is a cut relative to a baseline, never money moved
//! into savings. OpenBudget reads no email: the review hands the merchant
//! names to the AI app, which may search the person's own inbox.

use openbudget_core::guidance::GUIDANCE_DISCLAIMER;
use openbudget_core::guidance::SPENDING_CUTS_EMAIL_PRIVACY_NOTE;
use openbudget_core::spending_cuts::SpendingCutsReview;
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::SpendingCutTarget;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::currency_symbol_for_code;
use openbudget_money::format_minor_for_code;
use serde_json::Value;
use serde_json::json;

use super::Call;
use super::confirm::Confirmation;
use super::entity_arg;
use super::s_opt;
use crate::api::agent::create_proposal;
use crate::api::budget::Removal;
use crate::api::codec::ApiError;
use crate::api::guide::proposals;
use crate::api::spending_cuts::compute_review_for_entity;
use crate::api::spending_cuts::set_target_for_entity;
use crate::api::state::RoleLevel;

pub(super) const TOOLS: [&str; 3] = [
	"review_spending_cuts",
	"propose_set_spending_cut_target",
	"set_spending_cut_target",
];

pub(super) async fn run(call: &Call<'_>, name: &str, args: &Value) -> Result<Value, ApiError> {
	let id = entity_arg(args)?;
	match name {
		"review_spending_cuts" => review(call, id, args).await,
		"propose_set_spending_cut_target" => {
			call.require_propose()?;
			propose_target(call, id, args).await
		}
		_ => {
			call.require_write()?;
			set_target(call, id, args).await
		}
	}
}

fn days(args: &Value, key: &str) -> Result<Option<i32>, ApiError> {
	match args.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(value) => value
			.as_i64()
			.and_then(|v| i32::try_from(v).ok())
			.map(Some)
			.ok_or_else(|| ApiError::validation(format!("{key} must be a whole number of days."))),
	}
}

fn monthly_target(args: &Value) -> Result<i64, ApiError> {
	args.get("monthlyTargetMinor")
		.and_then(Value::as_i64)
		.filter(|&v| v > 0)
		.ok_or_else(|| ApiError::validation("monthlyTargetMinor must be positive."))
}

async fn review(call: &Call<'_>, id: Id<Entity>, args: &Value) -> Result<Value, ApiError> {
	let (entity, _) = call.state.require_entity(call.user, id, RoleLevel::Viewer).await?;
	let review = compute_review_for_entity(call.state, &entity, days(args, "lookbackDays")?).await?;
	let (document, data) = view(&review);
	let title = view_title(&entity.name);
	let mut out = serde_json::to_value(&review).map_err(|e| ApiError::internal(e.to_string()))?;
	call.show(&mut out, Some(id), &title, document, data).await?;
	let money = |minor| format_minor_for_code(minor, &review.currency_code);
	out["summaryText"] = json!(format!(
		"Spending cuts review for {} ({}): saved {} / month vs baseline; {} / month of potential cuts surfaced ({} recurring charges, {} possible duplicates, {} frequent-spend habits). View in OpenBudget: {}\n\n{}\n{}",
		review.entity_name,
		review.currency_code,
		money(review.progress.saved_per_month_minor),
		money(review.progress.potential_monthly_cuts_minor),
		review.recurring_charges.len(),
		review.possible_duplicates.len(),
		review.frequent_spend.len(),
		out["url"].as_str().unwrap_or_default(),
		review.email_privacy_note,
		review.disclaimer,
	));
	Ok(out)
}

/// The saved view's title. A budget's name may be longer than a view title
/// allows, so it is cut rather than refused.
fn view_title(entity_name: &str) -> String {
	super::clip(&format!("Spending cuts — {entity_name}"))
}

async fn propose_target(call: &Call<'_>, id: Id<Entity>, args: &Value) -> Result<Value, ApiError> {
	let (entity, _) = call.state.require_entity(call.user, id, RoleLevel::Editor).await?;
	let target = format_minor_for_code(monthly_target(args)?, &entity.base_currency_code);
	let summary = format!(
		"Set monthly spending-cut target to {target}/month ({})",
		entity.base_currency_code
	);
	let proposal =
		create_proposal(call.state, call.user, id, None, "setSpendingCutTarget", args, &summary).await?;
	Ok(json!({
		"proposalId": proposal.id.to_string(),
		"proposal": proposals::json(&proposal),
		"summaryText": format!("Created pending proposal: {summary}. Review and apply it in OpenBudget."),
		"disclaimer": GUIDANCE_DISCLAIMER,
		"emailPrivacyNote": SPENDING_CUTS_EMAIL_PRIVACY_NOTE,
	}))
}

async fn set_target(call: &Call<'_>, id: Id<Entity>, args: &Value) -> Result<Value, ApiError> {
	let (entity, _) = call.state.require_entity(call.user, id, RoleLevel::Editor).await?;
	let target = monthly_target(args)?;
	let window = days(args, "baselineWindowDays")?;
	let reset = args.get("resetBaseline").and_then(Value::as_bool).unwrap_or(false);
	if reset && let Some(ask) = confirm_reset(call, "set_spending_cut_target", id, args).await? {
		return Ok(ask);
	}
	let review = set_target_for_entity(
		call.state,
		&entity,
		target,
		window,
		reset,
		s_opt(args, "note").map(str::to_owned),
	)
	.await?;
	let mut out = serde_json::to_value(&review).map_err(|e| ApiError::internal(e.to_string()))?;
	out["summaryText"] = json!(format!(
		"Saved monthly spending-cut target of {}/month for {}.",
		format_minor_for_code(target, &entity.base_currency_code),
		entity.name
	));
	Ok(out)
}

/// Asks before a new starting figure replaces the one savings have been
/// measured from. OpenBudget does not keep the earlier one, so nothing can put
/// it back. `None` when there is none yet or the call carries a good code.
async fn confirm_reset(
	call: &Call<'_>,
	tool: &str,
	entity: Id<Entity>,
	args: &Value,
) -> Result<Option<Value>, ApiError> {
	let Some(target) = SpendingCutTarget::query()
		.filter(|t| t.entity_id.eq(entity))
		.first(&call.state.db)
		.await?
	else {
		return Ok(None);
	};
	let confirmation = Confirmation::read(call.state, call.user, tool, args);
	let going = json!({
		"startingFigure": {
			"baselineMonthlySpendMinor": target.baseline_monthly_spend_minor,
			"currencyCode": target.currency_code,
			"baselineWindowDays": target.baseline_window_days,
			"baselineSetAt": target.baseline_set_at.to_rfc3339(),
		},
	});
	let rows = json!([target.id, args.get("proposalId")]);
	let removal = Removal::new(going, &rows, confirmation.expected());
	Ok((!removal.done).then(|| confirmation.ask(&removal)))
}

/// [`confirm_reset`] for applying a suggestion that takes a new starting
/// figure. Every other suggestion can be put back by hand.
pub(super) async fn confirm_proposal(
	call: &Call<'_>,
	proposal: &AgentProposal,
	args: &Value,
) -> Result<Option<Value>, ApiError> {
	let resets = proposal.kind == "setSpendingCutTarget"
		&& proposal.status == proposals::PENDING
		&& serde_json::from_str::<Value>(&proposal.payload_json).is_ok_and(|p| p["resetBaseline"] == true);
	if !resets {
		return Ok(None);
	}
	call.state
		.require_entity(call.user, proposal.entity_id, RoleLevel::Editor)
		.await?;
	confirm_reset(call, "apply_proposal", proposal.entity_id, args).await
}

/// Builds the interactive `leptoskit_agent_ui` view for `review_spending_cuts`.
/// All user-supplied strings stay inside `data` (never interpolated into markdown).
fn view(review: &SpendingCutsReview) -> (String, Value) {
	let symbol = currency_symbol_for_code(&review.currency_code);
	let document = format!(
		r#"# Monthly Spending Cuts — {{entityName}}

Amounts in {{currencyCode}}.

<Row equal>

<Stat label="Saved from spending / mo" value={{savedPerMonth}} format="money" symbol="{symbol}" />
<Stat label="Monthly cut target" value={{monthlyTarget}} format="money" symbol="{symbol}" />
<Stat label="Remaining gap / mo" value={{remainingGap}} format="money" symbol="{symbol}" />
<Stat label="Potential cuts surfaced" value={{potentialCuts}} format="money" symbol="{symbol}" />

</Row>

<Chart type="bar" title="Baseline vs recent 30-day spending" labels={{barLabels}} format="money" symbol="{symbol}">
  <Series name="Monthly spend" values={{barValues}} />
</Chart>

<Callout kind="note" title="Findings summary">

Recurring charges spotted: {{recurringCount}}. Possible duplicate or overlapping charges: {{duplicateCount}}. Frequent habit merchants: {{frequentCount}}.

</Callout>

<Callout kind="note" title="Email privacy boundary">

OpenBudget never connects to your email or reads your inbox. An email-enabled AI app connected over MCP can cross-check the returned merchant names and dates against your inbox on your side. This is guidance, not regulated financial advice.

</Callout>
"#
	);

	let scale = 10_f64.powi(i32::from(currency_decimals_for_code(&review.currency_code)));
	let to_major = |m: i64| (m as f64) / scale;
	let target_minor = review
		.progress
		.target
		.as_ref()
		.map_or(0, |t| t.monthly_target_minor);

	let data = json!({
		"entityName": review.entity_name,
		"currencyCode": review.currency_code,
		"savedPerMonth": to_major(review.progress.saved_per_month_minor),
		"monthlyTarget": to_major(target_minor),
		"remainingGap": to_major(review.progress.remaining_gap_minor),
		"potentialCuts": to_major(review.progress.potential_monthly_cuts_minor),
		"barLabels": ["Baseline / mo", "Recent 30d"],
		"barValues": [
			to_major(review.progress.baseline_monthly_spend_minor),
			to_major(review.progress.recent_monthly_spend_minor),
		],
		"recurringCount": review.recurring_charges.len(),
		"duplicateCount": review.possible_duplicates.len(),
		"frequentCount": review.frequent_spend.len(),
	});

	(document, data)
}
