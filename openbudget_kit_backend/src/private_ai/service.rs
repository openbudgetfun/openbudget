//! Privacy mode: the switch, and what a device needs to run the guide.
//!
//! In privacy mode the guide's loop runs on the device. The device asks the
//! enclave through the relay, and runs the tools the model asks for here,
//! one call at a time. The server never receives the conversation, so it
//! stores none, but it does see, in the clear:
//!
//! - the budget brief it builds for the device;
//! - each tool call's arguments and result, since the tools run here;
//! - a suggestion the guide makes, which is stored until the person accepts
//!   or dismisses it, as outside privacy mode.
//!
//! The tool that stores the person's own words as a preference is left out
//! of privacy mode, so what they say about themselves stays sealed.

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::NewUserSettings;
use openbudget_db::Statement;
use openbudget_db::TransactionLine;
use openbudget_db::UserSettings;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::config;
use crate::api::codec::ApiError;
use crate::api::guide::prompt;
use crate::api::guide::tools;
use crate::api::guide::tools::ToolContext;
use crate::api::guide::turn;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::envelope_in;
use crate::api::state::parse_id;
use crate::api::state::transaction_line_with_header;

/// The largest tool argument object a device may send.
pub const MAX_ARGUMENTS_BYTES: usize = 64 * 1024;

pub const UNAVAILABLE_MESSAGE: &str = "Privacy mode is not available on this server.";
pub const PLAN_MESSAGE: &str = "Privacy mode needs the Private plan.";
pub const OFF_MESSAGE: &str = "Turn on privacy mode first.";

/// Guide tools privacy mode does not offer: each would store the person's
/// own words from the sealed conversation on the server, or send them to a
/// provider outside the enclave.
pub const WITHHELD_TOOLS: [&str; 2] = ["propose_remember_preference", crate::api::guide::widgets::MAKE];

/// Told to the model, so it does not offer what it cannot do here.
const PRIVACY_NOTE: &str = "Privacy mode: remembering preferences and make_widget are not available. Do not offer to \
	remember anything or to write or change a widget; list_preferences still reads what was saved before, and show_widget still shows \
	the ready-made ones.";

/// Answers one authenticated `privateAi/*` method.
///
/// # Errors
///
/// Each method's own refusals, with the earlier server's class names.
pub async fn dispatch(state: &BackendState, user_id: Id<AuthAccount>, method: &str, args: &Value) -> Result<Value, ApiError> {
	match method {
		"status" => status(state, user_id).await,
		"setEnabled" => {
			let enabled = args
				.get("enabled")
				.and_then(Value::as_bool)
				.ok_or_else(|| ApiError::validation("enabled must be true or false."))?;
			set_enabled(state, user_id, enabled).await
		}
		"guide" => guide(state, user_id, entity_arg(args)?).await,
		"runTool" => {
			let name = args.get("name").and_then(Value::as_str).unwrap_or_default();
			let arguments = args.get("argumentsJson").and_then(Value::as_str).unwrap_or_default();
			let entity_id = entity_arg(args)?;
			Ok(Value::String(run_tool(state, user_id, entity_id, name, arguments).await?))
		}
		other => Err(ApiError::not_found(format!("Unknown privateAi method: {other}"))),
	}
}

fn entity_arg(args: &Value) -> Result<Id<Entity>, ApiError> {
	parse_id(args.get("entityId").and_then(Value::as_str).unwrap_or_default(), "entityId")
}

async fn enabled(conn: &impl openbudget_db::Read, user_id: Id<AuthAccount>) -> Result<bool, ApiError> {
	Ok(UserSettings::query()
		.filter(|s| s.user_id.eq(user_id))
		.first(conn)
		.await?
		.is_some_and(|s| s.private_guide))
}

/// Whether privacy mode is configured, paid for and on.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn status(state: &BackendState, user_id: Id<AuthAccount>) -> Result<Value, ApiError> {
	Ok(json!({
		"available": config::api_key(state).is_some(),
		"entitled": crate::billing::includes_privacy(&state.db, user_id, Utc::now()).await?,
		"enabled": enabled(&state.db, user_id).await?,
		"defaultModel": config::DEFAULT_MODEL,
		"models": config::chat_model_names(),
		"transcriptionModel": config::TRANSCRIPTION_MODEL,
		"maxOutputTokens": config::MAX_OUTPUT_TOKENS,
		"relayPath": config::RELAY_PATH,
		"enclaveHost": config::ENCLAVE_HOST,
	}))
}

/// Whether the person may turn privacy mode on: the server has a provider
/// and their plan includes it. Every way of turning it on checks this.
///
/// # Errors
///
/// `ValidationException` without a provider, `ForbiddenException` without
/// the plan.
pub async fn may_enable(state: &BackendState, user_id: Id<AuthAccount>) -> Result<(), ApiError> {
	if config::api_key(state).is_none() {
		return Err(ApiError::validation(UNAVAILABLE_MESSAGE));
	}
	if !crate::billing::includes_privacy(&state.db, user_id, Utc::now()).await? {
		return Err(ApiError::forbidden(PLAN_MESSAGE));
	}
	Ok(())
}

/// Turns privacy mode on or off for the signed-in person.
///
/// Turning it on needs the Private plan and a configured provider. Turning
/// it off always works, even after the plan lapses.
///
/// # Errors
///
/// As [`may_enable`] when turning it on.
pub async fn set_enabled(state: &BackendState, user_id: Id<AuthAccount>, enabled: bool) -> Result<Value, ApiError> {
	if enabled {
		may_enable(state, user_id).await?;
	}
	state
		.db
		.transaction(async |tx| {
			let mut settings = ensure_settings(tx, user_id).await?;
			settings.private_guide = enabled;
			settings.save(tx).await?;
			Ok::<_, ApiError>(())
		})
		.await?;
	status(state, user_id).await
}

/// The caller's settings row, created on first use as the household
/// settings module creates it, under the same lock key, so a first switch
/// and a first settings read cannot both insert.
async fn ensure_settings(conn: &impl Connection, user_id: Id<AuthAccount>) -> Result<UserSettings, ApiError> {
	if conn.dialect() == Dialect::Postgres {
		conn.fetch(Statement {
			sql: "SELECT true FROM pg_advisory_xact_lock(hashtextextended($1, 0))".to_owned(),
			args: vec![openbudget_db::Value::Text(format!("user-settings:{user_id}"))],
		})
		.await?;
	}
	if let Some(existing) = UserSettings::query().filter(|s| s.user_id.eq(user_id)).first(conn).await? {
		return Ok(existing);
	}
	let first = Entity::query()
		.filter(|e| e.owner_id.eq(user_id))
		.order_by(|e| e.created_at.asc())
		.first(conn)
		.await?;
	Ok(NewUserSettings {
		user_id,
		reporting_currency_code: first.map_or_else(|| "USD".to_owned(), |e| e.base_currency_code),
		private_guide: false,
	}
	.insert(conn)
	.await?)
}

/// The caller, once privacy mode is paid for and switched on.
async fn require_private(state: &BackendState, user_id: Id<AuthAccount>) -> Result<(), ApiError> {
	if !crate::billing::includes_privacy(&state.db, user_id, Utc::now()).await? {
		return Err(ApiError::forbidden(PLAN_MESSAGE));
	}
	if !enabled(&state.db, user_id).await? {
		return Err(ApiError::validation(OFF_MESSAGE));
	}
	Ok(())
}

/// The budget, and whether the caller's role there lets the guide propose
/// changes: the same rule as moving money.
async fn scoped_entity(state: &BackendState, user_id: Id<AuthAccount>, entity_id: Id<Entity>) -> Result<(Entity, bool), ApiError> {
	let (entity, role) = state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;
	Ok((entity, RoleLevel::Editor.granted_by(&role)))
}

/// The guide's rules, budget brief and tools for one budget.
///
/// # Errors
///
/// `ForbiddenException` without the plan, `ValidationException` while the
/// mode is off, and the budget's access errors.
pub async fn guide(state: &BackendState, user_id: Id<AuthAccount>, entity_id: Id<Entity>) -> Result<Value, ApiError> {
	require_private(state, user_id).await?;
	let (entity, can_propose) = scoped_entity(state, user_id, entity_id).await?;
	let mut system = prompt::system_messages(&turn::entity_brief(state, &entity).await?);
	system.push(json!({"role": "system", "content": PRIVACY_NOTE}));
	let offered: Vec<Value> = tools::definitions(can_propose)
		.into_iter()
		.filter(|tool| !tool["function"]["name"].as_str().is_some_and(|name| WITHHELD_TOOLS.contains(&name)))
		.collect();
	Ok(json!({
		"systemMessagesJson": Value::Array(system).to_string(),
		"toolsJson": Value::Array(offered).to_string(),
		"canPropose": can_propose,
		"model": config::DEFAULT_MODEL,
	}))
}

fn error_json(message: &str) -> String {
	json!({"error": message}).to_string()
}

/// Runs one tool the enclave's model asked for and returns its JSON result
/// for the device to send back.
///
/// Only the guide's own tools run, each bound to the guide's budget: the
/// budget the device names replaces any the model wrote, and a row from
/// another budget answers as missing. Proposals belong to no conversation;
/// the person applies or dismisses them from the proposals list as usual.
///
/// # Errors
///
/// As [`guide`], and `ValidationException` for arguments over 64 KiB.
pub async fn run_tool(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	name: &str,
	arguments_json: &str,
) -> Result<String, ApiError> {
	require_private(state, user_id).await?;
	let (_, can_propose) = scoped_entity(state, user_id, entity_id).await?;
	if WITHHELD_TOOLS.contains(&name) {
		return Ok(error_json("This tool is not available in privacy mode."));
	}
	if arguments_json.len() > MAX_ARGUMENTS_BYTES {
		return Err(ApiError::validation("The tool arguments are too long."));
	}
	let decoded = if arguments_json.trim().is_empty() {
		Value::Object(Map::new())
	} else {
		match serde_json::from_str::<Value>(arguments_json) {
			Ok(value) => value,
			Err(_) => return Ok(error_json("The arguments were not valid JSON.")),
		}
	};
	let Value::Object(mut arguments) = decoded else {
		return Ok(error_json("The arguments must be a JSON object."));
	};
	arguments.insert("entityId".to_owned(), json!(entity_id.to_string()));
	if let Some(refusal) = foreign_row(state, entity_id, &arguments).await? {
		return Ok(refusal);
	}
	Ok(tools::call(
		state,
		ToolContext {
			user_id,
			entity_id: Some(entity_id),
			conversation_id: None,
			can_propose,
		},
		name,
		Value::Object(arguments),
	)
	.await)
}

/// The tools that name a row rather than a budget read the row's own budget;
/// a row outside the guide's budget answers as the tools answer a missing
/// one, so the guide never reaches past its budget.
async fn foreign_row(state: &BackendState, entity_id: Id<Entity>, arguments: &Map<String, Value>) -> Result<Option<String>, ApiError> {
	let text = |key: &str| arguments.get(key).and_then(Value::as_str).map(str::trim);
	if let Some(raw) = text("transactionLineId")
		&& let Ok(line) = Id::<TransactionLine>::parse(raw)
	{
		let inside = transaction_line_with_header(&state.db, line)
			.await
			.is_ok_and(|(_, header)| header.entity_id == entity_id);
		if !inside {
			return Ok(Some(error_json("Transaction line not found")));
		}
	}
	for key in ["envelopeId", "fromEnvelopeId", "toEnvelopeId"] {
		if let Some(raw) = text(key)
			&& let Ok(envelope) = Id::<Envelope>::parse(raw)
			&& envelope_in(&state.db, entity_id, envelope).await.is_err()
		{
			return Ok(Some(error_json("Envelope not found in this entity")));
		}
	}
	Ok(None)
}
