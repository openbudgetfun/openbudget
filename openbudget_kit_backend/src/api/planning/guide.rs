//! Planning tools share the RPC authorization and calculations.
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_units;
use serde_json::Value;
use serde_json::json;

use super::ApiError;
use super::BackendState;
use super::RoleLevel;
use super::parse_id;
use super::service::*;
use crate::api::agent::create_proposal;
const READ: &[&str] = &[
	"list_goal_templates",
	"plan_goal",
	"list_life_goals",
	"get_income_ideas",
	"list_imagine_ideas",
	"imagine_future",
	"estimate_take_home",
	"plan_home_purchase",
	"plan_car_purchase",
	"get_house_price_trend",
	"list_preferences",
	"list_notices",
	"review_fines_and_fees",
];
const PROPOSE: &[&str] = &["propose_set_goal", "propose_remember_preference"];
pub fn guide_names(can_propose: bool) -> impl Iterator<Item = &'static str> {
	READ.iter()
		.chain(PROPOSE.iter().filter(move |_| can_propose))
		.copied()
}

/// Runs a planning tool for the guide and MCP, which check the token's tool
/// permissions and entity scope first. No tool applies a change.
pub async fn guide_call(
	s: &BackendState,
	user: openbudget_db::Id<leptoskit_auth::Account>,
	can_propose: bool,
	name: &str,
	args: &Value,
) -> Result<Value> {
	if !guide_names(can_propose).any(|n| n == name) {
		return Err(ApiError::forbidden("Tool not available."));
	}
	let (ep, m) = match name {
		"list_goal_templates" => ("goal", "start"),
		"plan_goal" | "propose_set_goal" => ("goal", "plan"),
		"list_life_goals" => ("goal", "list"),
		"get_income_ideas" => ("goal", "incomeIdeas"),
		"list_imagine_ideas" => ("imagine", "start"),
		"imagine_future" => ("imagine", "future"),
		"estimate_take_home" => ("imagine", "takeHome"),
		"plan_home_purchase" => ("purchase", "planHome"),
		"plan_car_purchase" => ("purchase", "planCar"),
		"get_house_price_trend" => ("purchase", "housePriceTrend"),
		"list_preferences" => ("purchase", "listPreferences"),
		"list_notices" => ("notice", "list"),
		"review_fines_and_fees" => ("notice", "review"),
		"propose_remember_preference" => ("purchase", "listPreferences"),
		_ => return Err(ApiError::not_found("Unknown tool.")),
	};
	let mut input = args.clone();
	let mut request = args.clone();
	if let Some(map) = request.as_object_mut() {
		map.remove("entityId");
	}
	if m == "future"
		&& let Some(changes) = request["changes"].as_array_mut()
	{
		for c in changes {
			let obj = c
				.as_object_mut()
				.ok_or_else(|| ApiError::validation("Each change must be an object."))?;
			let _: openbudget_api::ImagineChangeKind =
				decode(obj.get("kind").unwrap_or(&Value::Null))
					.map_err(|_| ApiError::validation("Unknown change kind."))?;
			for (k, d) in [
				("work", json!("employed")),
				("essential", json!(false)),
				("keepsValue", json!(false)),
				("amountMinor", json!(0)),
				("bps", json!(0)),
				("startMonth", json!(0)),
			] {
				obj.entry(k).or_insert(d);
			}
		}
	}
	if matches!(m, "plan" | "future" | "planHome" | "planCar") {
		input = json!({"entityId":args["entityId"],"request":request})
	}
	let mut out = Box::pin(call(s, user, ep, m, &input)).await?;
	if PROPOSE.contains(&name) {
		let id = parse_id::<Entity>(text(args, "entityId")?, "entityId")?;
		s.require_entity(user, id, RoleLevel::Editor).await?;
		let (kind, payload, summary) = if m == "plan" {
			let code = text(&out, "currencyCode")?;
			let money = |key: &str| format_minor_for_code(out[key].as_i64().unwrap_or(0), code);
			let months = match out["months"].as_i64() {
				Some(1) => "1 month".to_owned(),
				_ => format!("{} months", out["months"]),
			};
			(
				"setGoal",
				json!({"request":request}),
				format!(
					"Set the goal \"{}\": {} in {months}, saving {} a month.",
					text(&out, "title")?,
					money("targetMinor"),
					money("monthlyNeededMinor"),
				),
			)
		} else {
			let _: openbudget_api::LifePreferenceTopic = field(args, "topic")?;
			let statement = text(args, "statement")?.trim();
			if !(1..=280).contains(&statement.encode_utf16().count()) {
				return Err(ApiError::validation("Invalid statement."));
			}
			let importance = range(field(args, "importance")?, "importance", 0, 5)?;
			(
				"rememberPreference",
				json!({"topic":args["topic"],"statement":statement,"importance":importance}),
				format!("Remember \"{statement}\" ({importance} of 5)."),
			)
		};
		let p = create_proposal(s, user, id, None, kind, &payload, &summary).await?;
		return Ok(json!({"proposalId":p.id.to_string(),"summary":summary,"status":p.status}));
	}
	match name {
		"list_life_goals" => {
			// What is saved so far is in the goal's own currency.
			for row in out.as_array_mut().into_iter().flatten() {
				row["currencyCode"] = row["goal"]["currencyCode"].clone();
			}
			return Ok(json!({"goals":out}));
		}
		"list_preferences" => return Ok(json!({"preferences":out})),
		"list_notices" => {
			let (e, _) = s
				.require_entity(
					user,
					parse_id(text(args, "entityId")?, "entityId")?,
					RoleLevel::Viewer,
				)
				.await?;
			let today = today(&e)?;
			for n in out.as_array_mut().unwrap() {
				let code = text(n, "currencyCode")?.to_owned();
				let decimals = currency_for_code(&code)
					.ok_or_else(|| ApiError::validation("Unsupported currency"))?
					.decimals;
				let money = |v| format!("{} {code}", format_minor_units(v, decimals));
				let mut stages = n["stages"].as_array().unwrap().iter().skip_while(|st| {
					st["until"]
						.as_str()
						.and_then(|d| crate::api::budget::parse_timestamp(d).ok())
						.is_some_and(|d| d.date_naive() < today)
				});
				let due = stages.next().and_then(|v| v["amountMinor"].as_i64());
				let next = stages.next().and_then(|v| v["amountMinor"].as_i64());
				n["dueNow"] = json!(due.map(money));
				n["missingThatDateCosts"] = json!(
					next.zip(due)
						.filter(|(a, b)| a > b)
						.map(|(a, b)| money(a - b))
				);
				n["stepsReadFromLetter"] = if n["steps"].is_null() {
					json!([])
				} else {
					n["steps"].clone()
				};
			}
			return Ok(json!({
				"notices": out,
				"guidance": {
					"disclaimerKey": "guidance.general", "text": "This is guidance, not legal advice. Citizens Advice can help for free."}
			}));
		}
		"plan_home_purchase" | "plan_car_purchase" => {
			if let Some(rows) = out["whatIf"]["months"].as_array_mut() {
				rows.retain(|r| r["month"].as_i64().unwrap() % 12 == 0)
			}
			if m == "planHome" {
				for case in out["growthCases"].as_array_mut().unwrap() {
					case["years"]
						.as_array_mut()
						.unwrap()
						.retain(|r| r["year"] == 2 || r["year"].as_i64().unwrap() % 5 == 0)
				}
				out["rentVsBuy"]
					.as_array_mut()
					.unwrap()
					.retain(|r| r["year"].as_i64().unwrap() % 2 == 1);
			}
		}
		"get_house_price_trend" => {
			out["currencyCode"] = json!("GBP");
			out["sources"] = json!([{"title":"HM Land Registry UK HPI","url":out["sourceUrl"]}])
		}
		_ => {}
	}
	Ok(out)
}

/// The `setGoal` and `rememberPreference` arms of applying a proposal. The
/// caller, `agent::apply_proposal_record`, owns the pending-to-applied step.
pub async fn apply_planning_proposal(
	s: &BackendState,
	user: openbudget_db::Id<leptoskit_auth::Account>,
	p: &AgentProposal,
) -> Result<()> {
	if p.user_id != user || p.status != "pending" {
		return Err(ApiError::not_found("Pending proposal not found"));
	}
	let payload: Value = serde_json::from_str(&p.payload_json)
		.map_err(|_| ApiError::validation("Invalid proposal payload."))?;
	let (ep, m, body) = match p.kind.as_str() {
		"setGoal" => {
			(
				"goal",
				"save",
				json!({
					"entityId": p.entity_id.to_string(),
					"request": payload.get("request").unwrap_or(&payload)
				}),
			)
		}
		"rememberPreference" => {
			(
				"purchase",
				"savePreference",
				json!({
					"entityId": p.entity_id.to_string(),
					"topic": payload["topic"],
					"statement": payload["statement"],
					"importance": payload["importance"]
				}),
			)
		}
		_ => return Err(ApiError::validation("Unknown planning proposal.")),
	};
	Box::pin(call(s, user, ep, m, &body)).await?;
	Ok(())
}
