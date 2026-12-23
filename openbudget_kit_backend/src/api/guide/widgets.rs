//! What the Money guide can put under a reply besides words:
//!
//! - `show_widget`, one of the widgets that ship with OpenBudget, at once;
//! - `make_widget`, one the widget builder writes for this request;
//! - `offer_screens`, buttons that open screens of the app.
//!
//! The guide never sees a widget filled in. It gets the document it could
//! have written itself and what the buttons can ask for; the app reads the
//! figures on its own, and a button only asks the person.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_widgets::Choices;
use openbudget_widgets::Permissions;
use openbudget_widgets::SCREENS;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::capabilities;
use openbudget_widgets::screen_named;
use openbudget_widgets::server::STARTERS;
use openbudget_widgets::server::Starter;
use openbudget_widgets::server::check;
use serde_json::Value;
use serde_json::json;

use super::errors;
use super::views;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::widgets::compose::Answer;
use crate::api::widgets::compose::REQUEST;
use crate::api::widgets::compose::compose;
use crate::api::widgets::figures::Reader;

/// Has the builder write a widget.
pub const MAKE: &str = "make_widget";
/// Shows a ready-made widget.
pub const SHOW: &str = "show_widget";
/// Offers to open screens.
pub const OPEN: &str = "offer_screens";
/// The `dataset` of a view that holds a widget.
const DATASET: &str = "widget";
/// The `dataset` of a view that offers screens.
const SCREENS_DATASET: &str = "app_screens";
/// The most screens offered at once.
const MOST_SCREENS: usize = 4;
/// The most names `about` takes, and the longest.
const MOST_NAMES: usize = 6;
const LONGEST_NAME: usize = 120;

const NOTE: &str = "The app shows the widget under your reply, filled in with the person's own figures, and says itself that nothing changes until \
	they confirm and how to keep it. Write the whole reply now, in at most two short sentences: the answer, with a figure you read with your \
	other tools if you have one, then what they can do in the widget. No table, no list, no footnotes, nothing about what you can or cannot see, and \
	do not repeat its document.";

const ABOUT: &str = "Names of the envelopes, groups or accounts it is about, as they are in the budget, so that it opens on them. \
	For one that records, moves or adds money, always name the envelope that fits best, such as the one for food or eating out for a \
	coffee: with none named, the person has to choose. Leave it out when it is about all of them.";

fn definition(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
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

/// What the guide is told about `make_widget`.
pub(super) fn make_definition() -> Value {
	definition(
		MAKE,
		"Have a small interactive widget written that the person can use now and keep on a dashboard: charts, lists, sliders, forms, \
		 buttons that change this budget once they confirm, and buttons that open a screen of the app. Call it when they describe a \
		 widget, dashboard, calculator or tracker of their own, or when nothing in show_widget fits. It takes about ten seconds. Say in `request` what it shows and does, in plain \
		 words. Never put figures, names of envelopes or ids in it: it reads the budget itself. To change the last widget shown in this \
		 conversation, whichever tool showed it, such as to add a chart or a button to it, set `change` to true and say only what to change. You cannot keep it for them: when they \
		 ask, point to the button under the widget. A widget cannot send an email or a message, pay anyone, use another website, or change \
		 the budget before they confirm: when that is what they ask for, answer in a sentence that it cannot, and call neither this nor show_screens in its place.",
		json!({
			"request": {"type": "string", "description": "What it shows and does, in plain words and the person's language."},
			"about": {"type": "array", "items": {"type": "string"}, "maxItems": MOST_NAMES, "description": ABOUT},
			"change": {"type": "boolean", "description": "Whether this changes the last widget shown in this conversation."},
		}),
		&["request"],
	)
}

/// What the guide is told about `show_widget`: every ready-made widget, what
/// it is for and what can be filled in.
pub(super) fn show_definition() -> Value {
	let mut description = "Show one of the app's ready-made widgets under your reply, at once, with the person's own figures. Call it \
		whenever one answers what they asked, also when they did not ask for a widget, and never as a consolation when none does. How \
		the plan is going is plan-so-far, and cover-overspending is only for fixing what is overspent. To record a payment or income \
		they tell you about, show quick-add with what they said filled in, since you cannot record it. A widget reads what you have no \
		tool for, such as the bills to come, so do not say that it cannot be read. When both envelopes and the \
		amount of a move are given, call propose_move_money instead."
		.to_owned();
	for starter in STARTERS {
		description.push_str(&format!("\n- {}: {}", starter.slug, starter.summary()));
		let kinds: Vec<&str> = starter
			.spec()
			.settings
			.iter()
			.filter(|setting| setting.kind.is_row())
			.map(|setting| setting.kind.name())
			.collect();
		if !kinds.is_empty() {
			description.push_str(&format!(" About one {}.", kinds.join(" and one ")));
		}
		if !starter.fills.is_empty() {
			let fills: Vec<String> = starter
				.fills
				.iter()
				.map(|(name, what)| format!("`{name}` ({what})"))
				.collect();
			description.push_str(&format!(" Fill in {}.", fills.join(", ")));
		}
	}
	definition(
		SHOW,
		&description,
		json!({
			"widget": {"type": "string", "enum": STARTERS.iter().map(|starter| starter.slug).collect::<Vec<_>>()},
			"about": {"type": "array", "items": {"type": "string"}, "maxItems": MOST_NAMES, "description": ABOUT},
			"fill": {
				"type": "object",
				"description": "What its inputs start on, by the names listed for it, from what the person said. Amounts are in whole \
					currency units, such as 12.4. Leave out what they did not say.",
			},
		}),
		&["widget"],
	)
}

/// What the guide is told about `offer_screens`: every screen it can offer.
pub(super) fn open_definition() -> Value {
	let screens: Vec<String> = SCREENS
		.iter()
		.map(|screen| format!("{}: {}", screen.name, screen.summary))
		.collect();
	definition(
		OPEN,
		&format!(
			"Put buttons under your reply that open screens of this app. Call it when the person wants to go somewhere, asks where \
			 something is done or where to put it, also when you have a question for them too, or when the next step is on another screen, and answer in one sentence. A button inside a widget is make_widget's. The screens:\n- {}",
			screens.join("\n- ")
		),
		json!({
			"screens": {
				"type": "array",
				"items": {"type": "string", "enum": SCREENS.iter().map(|screen| screen.name).collect::<Vec<_>>()},
				"minItems": 1,
				"maxItems": MOST_SCREENS,
				"uniqueItems": true,
				"description": "Usually one.",
			},
		}),
		&["screens"],
	)
}

/// The last widget shown in this conversation, and what it opened on.
async fn last_shown(
	state: &BackendState,
	conversation: Id<AgentConversation>,
) -> Result<Option<(WidgetSpec, Choices)>, ApiError> {
	let mut rows = AgentMessage::query()
		.filter(|m| m.conversation_id.eq(conversation) & m.role.eq("tool"))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| {
		b.created_at
			.cmp(&a.created_at)
			.then_with(|| b.id.cmp(&a.id))
	});
	Ok(rows
		.iter()
		.filter_map(|row| views::view_from(&row.content))
		.find(|view| view["dataset"] == DATASET)
		.and_then(|view| {
			let settings = serde_json::from_value(view["settings"].clone()).unwrap_or_default();
			Some((serde_json::from_value(view["spec"].clone()).ok()?, settings))
		}))
}

/// The names in `about`, trimmed.
///
/// # Errors
///
/// `ValidationException` when it is not a short list of short names.
fn names(args: &Value) -> Result<Vec<String>, ApiError> {
	let wrong = || ApiError::validation("about is a short list of names.");
	let names = match &args["about"] {
		Value::Null => return Ok(Vec::new()),
		// A model that means one name often leaves the list out.
		Value::String(name) => vec![name.as_str()],
		Value::Array(names) => names
			.iter()
			.map(Value::as_str)
			.collect::<Option<_>>()
			.ok_or_else(wrong)?,
		_ => return Err(wrong()),
	};
	if names.len() > MOST_NAMES || names.iter().any(|name| name.chars().count() > LONGEST_NAME) {
		return Err(wrong());
	}
	Ok(names
		.into_iter()
		.map(|name| name.trim().to_owned())
		.filter(|name| !name.is_empty())
		.collect())
}

/// What the guide hears about a widget, with the view the app draws.
/// `unknown` are the names it gave that the budget does not have.
fn shown(
	entity: Id<Entity>,
	spec: &WidgetSpec,
	permissions: &Permissions,
	settings: &Choices,
	unknown: &[String],
) -> Value {
	let chooses: Vec<&str> = spec
		.settings
		.iter()
		.map(|setting| setting.label.as_str())
		.collect();
	let mut out = json!({
		"made": {
			"title": spec.title,
			"shows": permissions.reads,
			"buttonsAskTo": permissions.edits,
			"personChooses": chooses,
		},
		"note": NOTE,
		"view": {
			"version": 1,
			"dataset": DATASET,
			"source": {"type": "budget_widget", "entityId": entity.to_string()},
			"spec": spec,
			"settings": settings,
			"permissions": permissions,
			"textFallback": spec.summary,
			"documentTrust": "model",
		},
	});
	if !unknown.is_empty() {
		out["notInThisBudget"] = json!(unknown);
	}
	out
}

/// What the answer of `make_widget` holds when the builder did not answer.
const NOT_MADE: &str = "notMade";

/// Whether `output`, an answer of `make_widget`, says that the builder did
/// not answer. It is not asked again in the same turn.
pub(super) fn not_made(output: &str) -> bool {
	serde_json::from_str::<Value>(output).is_ok_and(|output| output.get(NOT_MADE).is_some())
}

/// Shows a ready-made widget on what the person asked about.
///
/// # Errors
///
/// `ValidationException` for a widget there is not, and the budget's access
/// errors.
pub async fn show(
	state: &BackendState,
	user: Id<AuthAccount>,
	entity: Id<Entity>,
	args: &Value,
) -> Result<Value, ApiError> {
	let starter = args["widget"]
		.as_str()
		.and_then(Starter::find)
		.ok_or_else(|| {
			ApiError::validation("There is no such widget. Use one of the list, or make_widget.")
		})?;
	let names = names(args)?;
	let mut reader = Reader::open(state, user, entity).await?;
	let spec = match &args["fill"] {
		Value::Object(values) => starter.filled(values),
		_ => starter.spec(),
	};
	let (settings, unknown) = reader.named(&spec, &names).await?;
	let permissions = check(&spec, None).permissions;
	Ok(shown(entity, &spec, &permissions, &settings, &unknown))
}

/// Offers buttons that open screens of the app.
///
/// # Errors
///
/// `ValidationException` for a screen there is not, and the budget's access
/// errors.
pub async fn open(
	state: &BackendState,
	user: Id<AuthAccount>,
	entity: Id<Entity>,
	args: &Value,
) -> Result<Value, ApiError> {
	let mut screens: Vec<&str> = Vec::new();
	for name in args["screens"].as_array().into_iter().flatten() {
		let screen = name
			.as_str()
			.and_then(screen_named)
			.ok_or_else(|| ApiError::validation("There is no such screen."))?;
		if !screens.contains(&screen.name) {
			screens.push(screen.name);
		}
	}
	if screens.is_empty() || screens.len() > MOST_SCREENS {
		return Err(ApiError::validation(format!(
			"Offer one to {MOST_SCREENS} screens."
		)));
	}
	state
		.require_entity(user, entity, RoleLevel::Viewer)
		.await?;
	Ok(json!({
		"offered": screens,
		"note": "The app shows a button for each under your reply. Nothing opens until the person presses one.",
		"view": {
			"version": 1,
			"dataset": SCREENS_DATASET,
			"source": {"type": "app", "entityId": entity.to_string()},
			"screens": screens,
			"documentTrust": "model",
		},
	}))
}

/// Makes a widget for the conversation's budget, or changes the last one.
///
/// # Errors
///
/// `ValidationException` for a missing or long request, and whatever
/// [`compose`] refuses.
pub async fn make(
	state: &BackendState,
	user: Id<AuthAccount>,
	entity: Id<Entity>,
	conversation: Option<Id<AgentConversation>>,
	args: &Value,
) -> Result<Value, ApiError> {
	let request = args["request"]
		.as_str()
		.map(str::trim)
		.filter(|request| !request.is_empty())
		.ok_or_else(|| ApiError::validation("request is required."))?;
	if request.chars().count() > REQUEST {
		return Err(ApiError::validation("request is too long."));
	}
	let names = names(args)?;
	let (current, before) = match conversation {
		Some(id) if args["change"] == true => last_shown(state, id).await?.unzip(),
		_ => (None, None),
	};
	let before = before.unwrap_or_default();
	let answer = Box::pin(compose(
		state,
		user,
		entity,
		request,
		current.as_ref(),
		&[],
		&before,
		&capabilities(),
	))
	.await;
	let made = match answer {
		Ok(Answer::Widget(made)) => made,
		Ok(Answer::Cannot(why)) => return Ok(json!({ "cannot": why })),
		// The person has waited for it already, and would again.
		Err(error) if error.code == errors::PROVIDER_FAILED => {
			return Ok(json!({ NOT_MADE: "It could not be written just now. Do not call make_widget again in this reply. Say so in one sentence, and that they can ask again." }));
		}
		Err(error) => return Err(error),
	};
	let mut reader = Reader::open(state, user, entity).await?;
	let (named, unknown) = reader.named(&made.spec, &names).await?;
	// A changed widget stays on what it was on.
	let mut settings: Choices = before
		.into_iter()
		.filter(|(name, value)| made.figures.settings.get(name) == Some(value))
		.collect();
	settings.extend(named);
	Ok(shown(
		entity,
		&made.spec,
		&made.permissions,
		&settings,
		&unknown,
	))
}
