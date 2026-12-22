//! The widget tools: an AI app lists the widgets it may read, and writes or
//! changes one for the person to use in OpenBudget.
//!
//! Nothing from the gallery passes through here. Its words are a
//! stranger's, and an app that reads them may also be one that can change a
//! budget.

use openbudget_db::Dashboard;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Widget;
use openbudget_widgets::Choices;
use openbudget_widgets::Placed;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::Width;
use openbudget_widgets::server;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::Call;
use super::entity_arg;
use super::s_opt;
use crate::api::codec::ApiError;
use crate::api::guide::tools::require_uuid;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;
use crate::api::widgets::figures::Reader;
use crate::api::widgets::store;

pub(super) const TOOLS: [&str; 3] = ["list_widgets", "create_widget", "update_widget"];

const NOTE: &str = "The person finds it on this dashboard in OpenBudget, filled with their own figures. Its buttons change \
	nothing until they confirm there. Give them the title and say what it does.";

pub(super) async fn run(call: &Call<'_>, name: &str, args: &Value) -> Result<Value, ApiError> {
	match name {
		"list_widgets" => list(call, args).await,
		"create_widget" => {
			call.require_propose()?;
			create(call, args).await
		}
		_ => {
			call.require_propose()?;
			update(call, args).await
		}
	}
}

/// The person's own widgets in a budget, or one of them in full.
async fn list(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let entity = entity_arg(args)?;
	if s_opt(args, "widgetId").is_some() {
		let row = mine(call, args).await?;
		if row.entity_id != entity {
			return Err(ApiError::not_found("Widget not found."));
		}
		return Ok(json!({
			"widgetId": row.id.to_string(),
			"revision": row.revision,
			"widget": store::spec_of(&row)?,
		}));
	}
	let every = store::list(call.state, call.user, entity).await?;
	let shared = every.iter().filter(|entry| entry.from_gallery).count();
	let widgets: Vec<Value> = every
		.iter()
		.filter(|entry| !entry.from_gallery)
		.map(|entry| {
			json!({
				"widgetId": entry.id,
				"title": entry.title,
				"summary": entry.summary,
				"updatedAt": entry.updated_at,
			})
		})
		.collect();
	Ok(json!({"widgets": widgets, "fromGalleryNotShown": shared}))
}

/// The widget a call names: the person's, in a budget the connection
/// reaches, and not one from the gallery.
async fn mine(call: &Call<'_>, args: &Value) -> Result<Widget, ApiError> {
	let id = require_uuid::<Widget>(args, "widgetId")?;
	let row = store::owned(call.state, call.user, id).await?;
	call.state
		.require_entity(call.user, row.entity_id, RoleLevel::Viewer)
		.await?;
	if !super::budget_granted(row.entity_id) {
		return Err(super::outside_reach());
	}
	// Stays true when the listing itself is gone.
	if row.from_gallery {
		return Err(ApiError::validation(
			"This widget came from the gallery. The person can change it in OpenBudget.",
		));
	}
	Ok(row)
}

fn spec_arg(args: &Value) -> Result<WidgetSpec, ApiError> {
	let spec = args
		.get("widget")
		.filter(|spec| spec.is_object())
		.ok_or_else(|| {
			ApiError::validation("widget must be an object. Read get_widget_guide first.")
		})?;
	serde_json::from_value(spec.clone())
		.map_err(|error| ApiError::validation(format!("widget: {error}. Read get_widget_guide.")))
}

/// How many parts of it fail with the person's own figures. A count, so no
/// figure leaves by way of a problem that quotes it.
async fn failing(
	call: &Call<'_>,
	entity: Id<Entity>,
	spec: &WidgetSpec,
) -> Result<usize, ApiError> {
	let mut reader = Reader::open(call.state, call.user, entity).await?;
	let figures = Box::pin(reader.figures(spec, &Choices::new())).await?;
	if figures.missing.is_some() {
		return Ok(0);
	}
	Ok(server::check_against(
		spec,
		&figures.data,
		&figures.currency_code,
	))
}

async fn create(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let entity = entity_arg(args)?;
	let spec = spec_arg(args)?;
	let dashboard = s_opt(args, "dashboardId")
		.map(|raw| parse_id::<Dashboard>(raw, "dashboardId"))
		.transpose()?;
	// Before the widget is made, so that a wrong id leaves none behind.
	if let Some(id) = dashboard {
		store::has_dashboard(call.state, call.user, entity, id).await?;
	}
	let row = Box::pin(store::create(
		call.state,
		call.user,
		entity,
		&spec,
		Choices::new(),
		None,
		None,
	))
	.await?;
	let place = Placed {
		widget_id: row.id.to_string(),
		width: Width::Half,
	};
	let page = store::place(call.state, call.user, entity, dashboard, place).await?;
	let mut out = json!({
		"widgetId": row.id.to_string(),
		"revision": row.revision,
		"title": spec.title,
		"dashboard": {"id": page.id, "title": page.title},
		"note": NOTE,
	});
	warn(&mut out, failing(call, entity, &spec).await?);
	Ok(out)
}

async fn update(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let before = mine(call, args).await?;
	let spec = spec_arg(args)?;
	let seen = args
		.get("revision")
		.and_then(Value::as_i64)
		.and_then(|revision| i32::try_from(revision).ok())
		.ok_or_else(|| {
			ApiError::validation("revision is required: list_widgets with the widgetId gives it.")
		})?;
	let row = Box::pin(store::change(
		call.state,
		call.user,
		before.id,
		&spec,
		None,
		None,
		Some(seen),
		None,
	))
	.await?;
	let mut out = json!({
		"widgetId": row.id.to_string(),
		"revision": row.revision,
		"title": spec.title,
		"note": "Changed. The person can go back to the earlier version in OpenBudget.",
	});
	warn(&mut out, failing(call, row.entity_id, &spec).await?);
	Ok(out)
}

fn warn(out: &mut Value, failing: usize) {
	if failing > 0
		&& let Some(out) = out.as_object_mut()
	{
		Map::insert(
			out,
			"warning".to_owned(),
			json!(format!(
				"With the person's own figures {failing} parts of it fail, though samples work. Check for rows that may be \
				 missing, fields that may be null, and dividing by something that may be zero, then call update_widget."
			)),
		);
	}
}
