//! The guide's read and propose tools for one entity-scoped conversation.
//!
//! The definitions are the earlier server's, in its order: the project
//! tools, the three view tools, the reads, the purchase, goal and imagine
//! tools, then the propose tools. Their names, descriptions and schemas come
//! from the MCP catalogue, which carries the same text, so the guide and an
//! outside AI app see one tool surface.
//!
//! Tools never apply a change. A propose tool inserts a pending proposal the
//! person applies or dismisses. A bad argument, an unknown tool or a
//! failure becomes `{"error": "..."}` so the model can correct itself.

use std::sync::LazyLock;

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentConversation;
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;

use super::guidance;
use super::jurisdiction;
use super::jurisdiction::EntityShape;
use super::jurisdiction::Jurisdiction;
use super::knowledge;
use super::views;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::envelope_in;
use crate::api::state::transaction_line_with_header;
use crate::mcp::AccessLevel;
use crate::mcp::native::run_native_tool;

pub const CATALOG: &str = include_str!("../../mcp/catalog.json");

/// The earlier server's guide tools, in its order. `save_project` and the
/// propose tools are offered only when the conversation may propose.
const GUIDE_TOOLS: [&str; 34] = [
	"project_baseline",
	"forecast_project",
	"save_project",
	"compose_budget_view",
	"ask_budget_question",
	"get_agent_ui_reference",
	"list_entities",
	"list_envelopes",
	"search_transactions",
	"get_tax_report",
	"list_tax_categories",
	"search_knowledge",
	"get_net_worth",
	"get_spending_summary",
	"get_tax_calendar",
	"list_notices",
	"review_fines_and_fees",
	"get_tax_summary",
	"plan_home_purchase",
	"plan_car_purchase",
	"get_house_price_trend",
	"list_preferences",
	"propose_remember_preference",
	"list_goal_templates",
	"plan_goal",
	"list_life_goals",
	"get_income_ideas",
	"propose_set_goal",
	"list_imagine_ideas",
	"imagine_future",
	"estimate_take_home",
	"propose_move_money",
	"propose_transaction_tax_category",
	"propose_envelope_tax_category",
];

const PROPOSE_TOOLS: [&str; 6] = [
	"save_project",
	"propose_remember_preference",
	"propose_set_goal",
	"propose_move_money",
	"propose_transaction_tax_category",
	"propose_envelope_tax_category",
];

/// Tools that default `entityId` to the conversation's entity.
const SCOPED_DEFAULTS: [&str; 1] = ["search_knowledge"];

const TAX_TOOLS: [&str; 4] = ["get_tax_report", "get_tax_summary", "get_tax_calendar", "list_tax_categories"];

fn tool(name: &str, description: &str, properties: Value, required: Vec<&str>) -> Value {
	json!({
		"type": "function",
		"function": {
			"name": name,
			"description": description,
			"parameters": {
				"type": "object",
				"properties": properties,
				"required": required,
				"additionalProperties": false,
			},
		},
	})
}

fn string_schema(description: &str) -> Value {
	json!({"type": "string", "description": description})
}

fn view_tools() -> [Value; 3] {
	[
		tool(
			"compose_budget_view",
			"Build a server-resolved envelope funding dataset and attach an optional untrusted Agent UI Markdown document. Bind the rows as envelopes.",
			json!({
				"dataset": {"type": "string", "enum": ["envelope_funding"]},
				"fields": {
					"type": "array",
					"items": {"type": "string", "enum": ["assignedMinor", "availableMinor", "goalUnderfundedMinor"]},
					"minItems": 1,
					"maxItems": 3,
					"uniqueItems": true,
				},
				"month": {"type": "integer", "description": "Plan month as yyyymm; omit for current month."},
				"filter": {"type": "string", "enum": ["all", "underfunded"]},
				"order": {"type": "string", "enum": ["name", "underfundedDescending"]},
				"document": string_schema("Optional Agent UI Markdown, with no invented financial facts. Example: <DataTable rows={envelopes} />"),
			}),
			vec!["dataset", "fields", "filter", "order"],
		),
		tool(
			"ask_budget_question",
			"Ask one short question with buttons when a chart or budget answer needs a detail you do not have, such as which month to show, or when you need evidence to classify a receipt or payment. Put one suggested reply per <Button action=\"ask\" value=\"...\"> or <Pressable action=\"ask\" ...> in document; the app sends the pressed value back as the next message. Use textFallback when the document cannot render.",
			json!({
				"question": string_schema("The one question, in the person's language. Keep it short."),
				"document": string_schema("Agent UI Markdown with one or more <Button action=\"ask\" value=\"...\"> answers. Example: <Row><Button action=\"ask\" value=\"2026-11\">November 2026</Button><Button action=\"ask\" value=\"2026-10\">October 2026</Button></Row>"),
				"textFallback": string_schema("Plain text with the same question and choices, shown when the document cannot render."),
			}),
			vec!["question", "document", "textFallback"],
		),
		tool(
			"get_agent_ui_reference",
			"Read the complete Agent UI Markdown language reference before composing a custom document.",
			json!({}),
			Vec::new(),
		),
	]
}

static CATALOG_TOOLS: LazyLock<Vec<Value>> = LazyLock::new(|| {
	let catalog: Value = serde_json::from_str(CATALOG).expect("catalog.json is valid");
	catalog["tools"].as_array().cloned().unwrap_or_default()
});

fn catalog_tool(name: &str) -> Option<Value> {
	let entry = CATALOG_TOOLS.iter().find(|t| t["name"] == name)?;
	let mut parameters = entry["inputSchema"].clone();
	if SCOPED_DEFAULTS.contains(&name) {
		if let Some(required) = parameters.get_mut("required").and_then(Value::as_array_mut) {
			required.retain(|r| r != "entityId");
		}
		if let Some(entity) = parameters.pointer_mut("/properties/entityId/description") {
			*entity = json!("Defaults to the current entity.");
		}
	}
	Some(json!({
		"type": "function",
		"function": {
			"name": name,
			"description": entry["description"],
			"parameters": parameters,
		},
	}))
}

/// The OpenAI function-tool definitions for an entity-scoped conversation.
#[must_use]
pub fn definitions(can_propose: bool) -> Vec<Value> {
	let views = view_tools();
	GUIDE_TOOLS
		.iter()
		.filter(|name| can_propose || !PROPOSE_TOOLS.contains(name))
		.filter_map(|name| match *name {
			"compose_budget_view" => Some(views[0].clone()),
			"ask_budget_question" => Some(views[1].clone()),
			"get_agent_ui_reference" => Some(views[2].clone()),
			other => catalog_tool(other),
		})
		.collect()
}

/// Whether `name` is offered to the guide at all.
#[must_use]
pub fn is_guide_tool(name: &str) -> bool {
	GUIDE_TOOLS.contains(&name)
}

/// What every tool may read or write for one turn. `user_id` is the only
/// authority the tools trust.
#[derive(Clone, Copy, Debug)]
pub struct ToolContext {
	pub user_id: Id<AuthAccount>,
	pub entity_id: Id<Entity>,
	pub conversation_id: Option<Id<AgentConversation>>,
	pub can_propose: bool,
}

fn error_json(message: &str) -> String {
	json!({"error": message}).to_string()
}

/// Runs one tool and returns compact JSON.
pub async fn call(state: &BackendState, context: ToolContext, name: &str, args: Value) -> String {
	if !is_guide_tool(name) {
		return error_json(&format!("Unknown tool \"{name}\"."));
	}
	if PROPOSE_TOOLS.contains(&name) && !context.can_propose {
		return error_json("The propose tools are not available.");
	}
	match Box::pin(dispatch(state, context, name, args)).await {
		Ok(value) => value.to_string(),
		Err(error) => error_json(model_error(&error)),
	}
}

/// A budget the caller cannot read answers as missing, in the earlier
/// server's words, so a tool never confirms that someone else's budget
/// exists.
fn model_error(message: &str) -> &str {
	match message {
		"Budget not found." | "You do not have access to this budget." => "Entity not found",
		other => other,
	}
}

async fn dispatch(state: &BackendState, context: ToolContext, name: &str, mut args: Value) -> Result<Value, String> {
	let api = |e: ApiError| e.message;
	let user = context.user_id;
	let entity = context.entity_id;
	match name {
		"compose_budget_view" => views::compose_budget_view(state, user, entity, &args).await.map_err(api),
		"ask_budget_question" => views::ask_budget_question(state, user, entity, &args).await.map_err(api),
		"get_agent_ui_reference" => views::ui_reference(state, user, entity, &args).await.map_err(api),
		"search_knowledge" => search_knowledge(state, context, &args).await.map_err(api),
		"search_transactions" => super::search::search_transactions(state, context, &args).await.map_err(api),
		"get_spending_summary" => {
			let entity_id: Id<Entity> = require_uuid(&args, "entityId").map_err(api)?;
			super::spending::summary(state, user, entity_id, &args).await.map_err(api)
		}
		"propose_move_money" => propose_move_money(state, context, &args).await.map_err(api),
		"propose_transaction_tax_category" => propose_transaction_tax(state, context, &args).await.map_err(api),
		"propose_envelope_tax_category" => propose_envelope_tax(state, context, &args).await.map_err(api),
		_ if crate::api::planning::guide_names(true).any(|n| n == name) => planning_tool(state, context, name, args).await.map_err(api),
		_ => {
			if !args.is_object() {
				args = json!({});
			}
			if (SCOPED_DEFAULTS.contains(&name) || name.starts_with("project_") || name.ends_with("_project"))
				&& args.get("entityId").is_none_or(Value::is_null)
			{
				args["entityId"] = json!(entity.to_string());
			}
			let target = args.get("entityId").and_then(Value::as_str).map(str::to_owned);
			if target.as_deref().is_some_and(|raw| uuid::Uuid::parse_str(raw.trim()).is_err()) {
				return Err("Argument \"entityId\" must be a UUID.".to_owned());
			}
			// PARITY-SEAM: the tax tools run through the native MCP
			// implementations until the tax workstream merges; they use the
			// self-employment totals only and list no `sources`.
			let mut out = run_native_tool(state, user, AccessLevel::Propose, name, args).await?;
			if TAX_TOOLS.contains(&name) {
				with_guidance(state, user, target.as_deref(), name, &mut out).await?;
			}
			Ok(out)
		}
	}
}

/// The goal, imagine, purchase and notice tools, through the planning
/// module's own reads and calculations, so the guide answers with what
/// `goal/plan`, `imagine/future` and the rest answer. The tool's budget
/// defaults to the conversation's, and planning checks the caller's role.
async fn planning_tool(state: &BackendState, context: ToolContext, name: &str, mut args: Value) -> Result<Value, ApiError> {
	if !args.is_object() {
		args = json!({});
	}
	if args.get("entityId").is_none_or(Value::is_null) {
		args["entityId"] = json!(context.entity_id.to_string());
	}
	let out = Box::pin(crate::api::planning::guide_call(state, context.user_id, context.can_propose, name, &args)).await?;
	if out.get("proposalId").is_some() {
		attach_conversation(state, &out, context).await;
	}
	Ok(out)
}

/// The planning propose tools create a proposal without a conversation; the
/// guide's proposals carry the conversation that suggested them.
async fn attach_conversation(state: &BackendState, out: &Value, context: ToolContext) {
	let Some(conversation) = context.conversation_id else { return };
	let Some(id) = out.get("proposalId").and_then(Value::as_str) else { return };
	let Ok(id) = crate::api::state::parse_id::<AgentProposal>(id, "proposalId") else { return };
	if let Ok(Some(mut row)) = AgentProposal::query()
		.filter(|p| p.id.eq(id) & p.user_id.eq(context.user_id))
		.first(&state.db)
		.await
	{
		row.conversation_id = Some(conversation);
		let _ = row.save(&state.db).await;
	}
}

/// Guardrails travel with the data: every tax result carries the guidance
/// block, and a country without a pack answers with a pointer to the
/// country-neutral summary instead of a computed report.
async fn with_guidance(
	state: &BackendState,
	user: Id<AuthAccount>,
	entity: Option<&str>,
	name: &str,
	out: &mut Value,
) -> Result<(), String> {
	let Some(raw) = entity else { return Ok(()) };
	let id = crate::api::state::parse_id::<Entity>(raw, "entityId").map_err(|e| e.message)?;
	let (row, _) = state.require_entity(user, id, RoleLevel::Viewer).await.map_err(|e| e.message)?;
	let shape = EntityShape::from(&row);
	let year = jurisdiction::start_year_for(&shape, super::clock::now(state)).ok();
	let block = guidance::block(
		&row.country_code,
		year.and_then(|y| guidance::rules_version_for(&row.country_code, y)).as_deref(),
		None,
		false,
	);
	if name == "get_tax_report" && Jurisdiction::from_country_code(&row.country_code).is_none() {
		*out = json!({
			"jurisdictionState": "universal",
			"use": "get_tax_summary",
			"note": "No rule pack serves this country. Read get_tax_summary for the country-neutral totals.",
			"guidance": block,
		});
		return Ok(());
	}
	if let Some(object) = out.as_object_mut() {
		object.insert("guidance".into(), block);
		// A report or summary is citable only with authority pages to cite.
		// PARITY-SEAM: the native tax tools do not list `sources` yet, so
		// until they do neither result carries a `citeAs`.
		let prefix = match name {
			"get_tax_report" => Some("report"),
			"get_tax_summary" => Some("summary"),
			_ => None,
		};
		let has_sources = object.get("sources").and_then(Value::as_array).is_some_and(|s| !s.is_empty());
		let start_year = object.get("startYear").and_then(Value::as_i64);
		if let (Some(prefix), true, Some(year)) = (prefix, has_sources, start_year) {
			object.insert("citeAs".into(), json!(format!("{prefix}-{year}")));
		}
	}
	Ok(())
}

async fn search_knowledge(state: &BackendState, context: ToolContext, args: &Value) -> Result<Value, ApiError> {
	let entity_id = match optional_string(args, "entityId")? {
		Some(raw) => crate::api::state::parse_id::<Entity>(&raw, "entityId")
			.map_err(|_| ApiError::validation("Argument \"entityId\" must be a UUID."))?,
		None => context.entity_id,
	};
	let (entity, _) = state.require_entity(context.user_id, entity_id, RoleLevel::Viewer).await?;
	knowledge::search_knowledge_result(&EntityShape::from(&entity), args, super::clock::now(state))
}

/// The entity's current plan month, yyyymm, on its local date.
#[must_use]
pub fn current_month(entity: &Entity) -> i32 {
	let today = jurisdiction::entity_today(&entity.time_zone, Utc::now());
	use chrono::Datelike;
	today.year() * 100 + i32::try_from(today.month()).unwrap_or(1)
}

fn optional_string(args: &Value, key: &str) -> Result<Option<String>, ApiError> {
	match args.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::String(s)) => Ok(Some(s.trim().to_owned()).filter(|s| !s.is_empty())),
		Some(_) => Err(ApiError::validation(format!("Argument \"{key}\" must be a string."))),
	}
}

fn require_string(args: &Value, key: &str) -> Result<String, ApiError> {
	match args.get(key) {
		Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_owned()),
		_ => Err(ApiError::validation(format!("Argument \"{key}\" must be a non-empty string."))),
	}
}

fn optional_int(args: &Value, key: &str) -> Result<Option<i64>, ApiError> {
	match args.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(value) => int_of(value).map(Some).ok_or_else(|| ApiError::validation(format!("Argument \"{key}\" must be an integer."))),
	}
}

fn int_of(value: &Value) -> Option<i64> {
	if let Some(n) = value.as_i64() {
		return Some(n);
	}
	let f = value.as_f64()?;
	#[allow(clippy::cast_possible_truncation)]
	(f.fract() == 0.0 && f.abs() < 9.0e15).then_some(f as i64)
}

fn require_int(args: &Value, key: &str) -> Result<i64, ApiError> {
	optional_int(args, key)?.ok_or_else(|| ApiError::validation(format!("Argument \"{key}\" is required.")))
}

fn require_uuid<T>(args: &Value, key: &str) -> Result<Id<T>, ApiError> {
	let raw = optional_string(args, key)?.ok_or_else(|| ApiError::validation(format!("Argument \"{key}\" is required.")))?;
	crate::api::state::parse_id(&raw, key).map_err(|_| ApiError::validation(format!("Argument \"{key}\" must be a UUID.")))
}

/// A month argument, checked as a real yyyymm calendar month.
///
/// # Errors
///
/// `ValidationException` naming the argument.
pub fn month_arg(value: &Value, key: &str) -> Result<i32, ApiError> {
	let bad = || ApiError::validation(format!("Argument \"{key}\" must be yyyymm."));
	let month = int_of(value).ok_or_else(|| ApiError::validation(format!("Argument \"{key}\" must be an integer.")))?;
	let month = i32::try_from(month).map_err(|_| bad())?;
	openbudget_core::budgeting::validate_month_key(month).map_err(|_| bad())?;
	Ok(month)
}

async fn insert_proposal(
	state: &BackendState,
	context: ToolContext,
	entity_id: Id<Entity>,
	kind: &str,
	payload: &Value,
	summary: &str,
	rules_version: Option<String>,
) -> Result<Value, ApiError> {
	let row = super::proposals::create(state, context.user_id, entity_id, context.conversation_id, kind, payload, summary, rules_version).await?;
	Ok(json!({"proposalId": row.id.to_string(), "summary": row.summary, "status": row.status}))
}

/// The tax rule version a tax proposal about `entity` was made under.
/// The rules version of the entity's pack for the tax year today falls in.
///
/// # Errors
///
/// `ValidationException` outside the four packs or their years.
pub fn tax_rules_version(entity: &Entity) -> Result<String, ApiError> {
	let pack = Jurisdiction::from_country_code(&entity.country_code)
		.ok_or_else(|| ApiError::validation(format!("No tax rules are available for {}.", entity.country_code)))?;
	let today = jurisdiction::entity_today(&entity.time_zone, Utc::now());
	let year = pack.tax_year_for(today)?;
	pack.rules_version(year.start_year)
		.ok_or_else(|| ApiError::validation(format!("No tax rules are available for {}.", entity.country_code)))
}

async fn require_tax_category(state: &BackendState, user: Id<AuthAccount>, entity: Id<Entity>, code: &str) -> Result<(), ApiError> {
	// PARITY-SEAM: the tax category list belongs to the tax workstream; the
	// native list_tax_categories tool does not return codes yet, so a code
	// is checked only when the list carries one.
	let listed = run_native_tool(state, user, AccessLevel::Read, "list_tax_categories", json!({"entityId": entity.to_string()}))
		.await
		.ok();
	let codes: Vec<String> = listed
		.as_ref()
		.and_then(|v| v.get("categories").and_then(Value::as_array))
		.map(|items| items.iter().filter_map(|c| c.get("code").and_then(Value::as_str)).map(str::to_owned).collect())
		.unwrap_or_default();
	if !codes.is_empty() && !codes.iter().any(|c| c == code) {
		return Err(ApiError::validation(format!("Unknown tax category \"{code}\".")));
	}
	Ok(())
}

async fn propose_move_money(state: &BackendState, context: ToolContext, args: &Value) -> Result<Value, ApiError> {
	let entity_id: Id<Entity> = require_uuid(args, "entityId")?;
	let from: Id<Envelope> = require_uuid(args, "fromEnvelopeId")?;
	let to: Id<Envelope> = require_uuid(args, "toEnvelopeId")?;
	let amount = require_int(args, "amountMinor")?;
	let month = month_arg(args.get("month").ok_or_else(|| ApiError::validation("Argument \"month\" is required."))?, "month")?;
	let reason = require_string(args, "reason")?;
	if amount <= 0 {
		return Err(ApiError::validation("amountMinor must be greater than zero."));
	}
	if from == to {
		return Err(ApiError::validation("fromEnvelopeId and toEnvelopeId must be different."));
	}
	let (entity, _) = state.require_entity(context.user_id, entity_id, RoleLevel::Viewer).await?;
	let not_here = |_| ApiError::not_found("Envelope not found in this entity");
	let from_row = envelope_in(&state.db, entity_id, from).await.map_err(not_here)?;
	let to_row = envelope_in(&state.db, entity_id, to).await.map_err(not_here)?;
	let payload = json!({
		"entityId": entity_id.to_string(),
		"fromEnvelopeId": from.to_string(),
		"toEnvelopeId": to.to_string(),
		"amountMinor": amount,
		"month": month,
		"reason": reason,
	});
	let summary = format!(
		"Move {} from {} to {} in {month}.",
		views::format_amount(amount, &entity.base_currency_code),
		from_row.name,
		to_row.name
	);
	insert_proposal(state, context, entity_id, "moveMoney", &payload, &summary, None).await
}

async fn propose_transaction_tax(state: &BackendState, context: ToolContext, args: &Value) -> Result<Value, ApiError> {
	let line_id: Id<TransactionLine> = require_uuid(args, "transactionLineId")?;
	let code = require_string(args, "code")?;
	let business_use = optional_int(args, "businessUsePercent")?;
	let reason = require_string(args, "reason")?;
	if business_use.is_some_and(|p| !(0..=100).contains(&p)) {
		return Err(ApiError::validation("businessUsePercent must be between 0 and 100."));
	}
	let (_, header) = transaction_line_with_header(&state.db, line_id)
		.await
		.map_err(|_| ApiError::not_found("Transaction line not found"))?;
	// A line in a budget the caller cannot read answers as a missing budget.
	let (entity, _) = state
		.require_entity(context.user_id, header.entity_id, RoleLevel::Viewer)
		.await
		.map_err(|_| ApiError::not_found("Entity not found"))?;
	require_tax_category(state, context.user_id, header.entity_id, &code).await?;
	let percent = business_use.map_or_else(String::new, |p| format!(" at {p}% business use"));
	let payload = json!({
		"entityId": header.entity_id.to_string(),
		"transactionLineId": line_id.to_string(),
		"code": code,
		"businessUsePercent": business_use,
		"reason": reason,
	});
	let summary = format!("Set tax category \"{code}\"{percent} on \"{}\".", header.description);
	let version = tax_rules_version(&entity)?;
	insert_proposal(state, context, header.entity_id, "setTransactionTaxCategory", &payload, &summary, Some(version)).await
}

async fn propose_envelope_tax(state: &BackendState, context: ToolContext, args: &Value) -> Result<Value, ApiError> {
	let envelope_id: Id<Envelope> = require_uuid(args, "envelopeId")?;
	let code = require_string(args, "code")?;
	let reason = require_string(args, "reason")?;
	let envelope = Envelope::query()
		.filter(|e| e.id.eq(envelope_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Envelope not found"))?;
	let (entity, _) = state
		.require_entity(context.user_id, envelope.entity_id, RoleLevel::Viewer)
		.await
		.map_err(|_| ApiError::not_found("Entity not found"))?;
	require_tax_category(state, context.user_id, envelope.entity_id, &code).await?;
	let payload = json!({
		"entityId": envelope.entity_id.to_string(),
		"envelopeId": envelope_id.to_string(),
		"code": code,
		"reason": reason,
	});
	let summary = format!("Set the default tax category \"{code}\" on \"{}\".", envelope.name);
	let version = tax_rules_version(&entity)?;
	insert_proposal(state, context, envelope.entity_id, "setEnvelopeTaxCategory", &payload, &summary, Some(version)).await
}
