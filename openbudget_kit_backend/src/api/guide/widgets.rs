//! `make_widget`: the Money guide hands a request to the widget builder and
//! shows what came back under its reply.
//!
//! The guide never sees the widget filled in. It gets the document it could
//! have written itself and what the buttons can ask for; the app reads the
//! figures on its own, and a button only asks the person.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_widgets::Choices;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::capabilities;
use serde_json::Value;
use serde_json::json;

use super::views;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::widgets::compose::Answer;
use crate::api::widgets::compose::REQUEST;
use crate::api::widgets::compose::compose;

/// The tool's name.
pub const TOOL: &str = "make_widget";
/// The `dataset` of the view it returns.
const DATASET: &str = "widget";

const NOTE: &str = "The app shows the widget under your reply, filled with the person's own figures, with a way to keep it on a \
	dashboard. You cannot see those figures here. Say in a sentence or two what it shows and what its buttons do. Do not repeat its document.";

/// What the guide is told about the tool.
pub(super) const DESCRIPTION: &str = "Make a small interactive widget the person can use now and keep on a dashboard: charts, \
	lists, sliders, forms, and buttons that change this budget once they confirm. Call it when they ask for a widget, a dashboard, a \
	calculator or something to track, or want a button that does something. Say in `request` what it shows and does, in plain words. \
	Never put figures, names of envelopes or ids in it: it reads the budget itself and lets the person choose. To change the last \
	widget you made here, set `change` to true and say only what to change.";

/// The last widget made in this conversation.
async fn last_made(
	state: &BackendState,
	conversation: Id<AgentConversation>,
) -> Result<Option<WidgetSpec>, ApiError> {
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
		.and_then(|view| serde_json::from_value(view["spec"].clone()).ok()))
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
	let current = match conversation {
		Some(id) if args["change"] == true => last_made(state, id).await?,
		_ => None,
	};
	let answer = Box::pin(compose(
		state,
		user,
		entity,
		request,
		current.as_ref(),
		&[],
		&Choices::new(),
		&capabilities(),
	))
	.await?;
	let made = match answer {
		Answer::Widget(made) => made,
		Answer::Cannot(why) => return Ok(json!({ "cannot": why })),
	};
	let settings: Vec<&str> = made
		.spec
		.settings
		.iter()
		.map(|setting| setting.label.as_str())
		.collect();
	Ok(json!({
		"made": {
			"title": made.spec.title,
			"shows": made.permissions.reads,
			"buttonsAskTo": made.permissions.edits,
			"personChooses": settings,
		},
		"note": NOTE,
		"view": {
			"version": 1,
			"dataset": DATASET,
			"source": {"type": "budget_widget", "entityId": entity.to_string()},
			"spec": made.spec,
			"permissions": made.permissions,
			"textFallback": made.spec.summary,
			"documentTrust": "model",
		},
	}))
}
