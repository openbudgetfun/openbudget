//! Widgets a person describes and an AI writes: their figures, their edits,
//! where they are kept and how they are shared.
//!
//! `openbudget_widgets` is the grammar both ends share. This module is the
//! server's side of it:
//!
//! - [`figures`] reads what a widget shows from the person's own budget;
//! - [`edits`] says what a button would change and, on a yes, changes it;
//! - [`compose`] has an AI write one;
//! - [`store`] keeps them, and the dashboards they are on;
//! - [`gallery`] shares them with everyone.

pub mod compose;
pub mod edits;
pub mod figures;
pub mod gallery;
pub mod store;
#[cfg(test)]
pub(crate) mod tests;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Dashboard;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Widget;
use openbudget_widgets::Choices;
use openbudget_widgets::Placed;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::server;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use self::compose::Answer;
use self::figures::Reader;
use self::gallery::Subject;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::parse_id;

type Result<T> = std::result::Result<T, ApiError>;

/// Everything any of these methods takes. Each reads what it needs.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Args {
	entity_id: Option<String>,
	widget_id: Option<String>,
	dashboard_id: Option<String>,
	dashboard_ids: Vec<String>,
	listing_id: Option<String>,
	edit_id: Option<String>,
	block_id: Option<String>,
	spec: Option<WidgetSpec>,
	settings: Option<Choices>,
	capabilities: String,
	request: Option<String>,
	earlier: Vec<String>,
	revision: Option<i32>,
	action: String,
	value: Value,
	title: String,
	items: Vec<Placed>,
	publisher: String,
	summary: Option<String>,
	hash: String,
	reason: String,
	note: Option<String>,
	search: String,
	page: u32,
}

fn needed<'a>(value: &'a Option<String>, key: &str) -> Result<&'a str> {
	value
		.as_deref()
		.ok_or_else(|| ApiError::validation(format!("{key} is required")))
}

fn wanted<T>(value: &Option<String>, key: &str) -> Result<Option<Id<T>>> {
	value.as_deref().map(|raw| parse_id(raw, key)).transpose()
}

impl Args {
	fn entity(&self) -> Result<Id<Entity>> {
		parse_id(needed(&self.entity_id, "entityId")?, "entityId")
	}

	fn widget(&self) -> Result<Id<Widget>> {
		parse_id(needed(&self.widget_id, "widgetId")?, "widgetId")
	}

	fn dashboard(&self) -> Result<Id<Dashboard>> {
		parse_id(needed(&self.dashboard_id, "dashboardId")?, "dashboardId")
	}

	fn listing(&self) -> Result<&str> {
		needed(&self.listing_id, "listingId")
	}

	fn spec(&self) -> Result<&WidgetSpec> {
		self.spec
			.as_ref()
			.ok_or_else(|| ApiError::validation("spec is required"))
	}

	fn choices(&self) -> Choices {
		self.settings.clone().unwrap_or_default()
	}

	fn subject(&self) -> Result<Subject> {
		if self.dashboard_id.is_some() {
			Ok(Subject::Dashboard(self.dashboard()?))
		} else {
			Ok(Subject::Widget(self.widget()?))
		}
	}
}

fn value<T: Serialize>(out: &T) -> Result<Value> {
	serde_json::to_value(out).map_err(|error| ApiError::internal(error.to_string()))
}

/// Answers one method of `widget`, `dashboard` or `gallery`.
///
/// # Errors
///
/// `AuthRequired` without a session, and the method's own errors.
pub async fn dispatch(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response> {
	let format = WireFormat::negotiate(headers);
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	let args: Args = serde_json::from_value(args)
		.map_err(|error| ApiError::validation(format!("Invalid request: {error}")))?;
	let answer = match endpoint {
		"widget" => Box::pin(widget(state, user, method, &args)).await?,
		"dashboard" => Box::pin(dashboard(state, user, method, &args)).await?,
		_ => Box::pin(shared(state, user, method, &args)).await?,
	};
	let answer = answer
		.ok_or_else(|| ApiError::not_found(format!("Unknown endpoint: /{endpoint}/{method}")))?;
	Ok(encode_response(format, &answer))
}

async fn widget(
	state: &BackendState,
	user: Id<AuthAccount>,
	method: &str,
	args: &Args,
) -> Result<Option<Value>> {
	Ok(Some(match method {
		"list" => value(&store::list(state, user, args.entity()?).await?)?,
		"get" => {
			value(&Box::pin(store::open(state, user, args.widget()?, &args.capabilities)).await?)?
		}
		// Figures for a widget that is not kept: one being written, or one
		// from the gallery someone is looking at.
		"getFigures" => {
			let spec = args.spec()?;
			let problems = server::shape(spec);
			if !problems.is_empty() {
				return Err(ApiError::validation(problems.join(" ")));
			}
			let mut reader = Reader::open(state, user, args.entity()?).await?;
			value(&Box::pin(reader.figures(spec, &args.choices())).await?)?
		}
		"compose" => {
			let made = Box::pin(compose::compose(
				state,
				user,
				args.entity()?,
				args.request.as_deref().unwrap_or_default(),
				args.spec.as_ref(),
				&args.earlier,
				&args.choices(),
				&args.capabilities,
			))
			.await?;
			match made {
				Answer::Widget(made) => json!({"made": value(&made)?, "cannot": null}),
				Answer::Cannot(why) => json!({"made": null, "cannot": why}),
			}
		}
		"save" => {
			let request = args
				.request
				.as_deref()
				.map(|text| text.trim().chars().take(compose::REQUEST).collect());
			let row = if args.widget_id.is_some() {
				Box::pin(store::change(
					state,
					user,
					args.widget()?,
					args.spec()?,
					args.settings.clone(),
					request,
					args.revision,
					None,
				))
				.await?
			} else {
				Box::pin(store::create(
					state,
					user,
					args.entity()?,
					args.spec()?,
					args.choices(),
					request,
					None,
				))
				.await?
			};
			value(&store::view(state, user, &row).await?)?
		}
		"choose" => {
			store::choose(state, user, args.widget()?, args.choices()).await?;
			Value::Null
		}
		"delete" => {
			store::delete(state, user, args.widget()?).await?;
			Value::Null
		}
		"listVersions" => value(&store::versions(state, user, args.widget()?).await?)?,
		"restore" => {
			let revision = args
				.revision
				.ok_or_else(|| ApiError::validation("revision is required"))?;
			let row = Box::pin(store::restore(state, user, args.widget()?, revision)).await?;
			value(&store::view(state, user, &row).await?)?
		}
		"previewEdit" => {
			let kept = wanted::<Widget>(&args.widget_id, "widgetId")?;
			// A kept widget is read from here, never from what the app sends.
			let (entity, spec) = match kept {
				Some(id) => {
					let row = store::owned(state, user, id).await?;
					(row.entity_id, store::spec_of(&row)?)
				}
				None => {
					let spec = args.spec()?;
					store::checked(spec)?;
					(args.entity()?, spec.clone())
				}
			};
			value(
				&Box::pin(edits::preview(
					state,
					user,
					entity,
					kept,
					&spec,
					&args.action,
					&args.value,
				))
				.await?,
			)?
		}
		"confirmEdit" => {
			let id = parse_id(needed(&args.edit_id, "editId")?, "editId")?;
			Value::String(Box::pin(edits::confirm(state, user, id)).await?)
		}
		_ => return Ok(None),
	}))
}

async fn dashboard(
	state: &BackendState,
	user: Id<AuthAccount>,
	method: &str,
	args: &Args,
) -> Result<Option<Value>> {
	Ok(Some(match method {
		"get" => {
			let wanted = wanted(&args.dashboard_id, "dashboardId")?;
			value(
				&Box::pin(store::open_dashboards(
					state,
					user,
					args.entity()?,
					wanted,
					&args.capabilities,
				))
				.await?,
			)?
		}
		"save" => {
			let id = wanted(&args.dashboard_id, "dashboardId")?;
			value(
				&store::save_dashboard(state, user, args.entity()?, id, &args.title, &args.items)
					.await?,
			)?
		}
		"place" => {
			let row = store::owned(state, user, args.widget()?).await?;
			let id = wanted(&args.dashboard_id, "dashboardId")?;
			let item = Placed {
				widget_id: row.id.to_string(),
				width: args
					.items
					.first()
					.map(|item| item.width)
					.unwrap_or_default(),
			};
			value(&store::place(state, user, row.entity_id, id, item).await?)?
		}
		"delete" => {
			store::delete_dashboard(state, user, args.dashboard()?).await?;
			Value::Null
		}
		"reorder" => {
			let ids = args
				.dashboard_ids
				.iter()
				.map(|raw| parse_id::<Dashboard>(raw, "dashboardIds").map(|id| id.uuid()))
				.collect::<Result<Vec<_>>>()?;
			store::order_dashboards(state, user, args.entity()?, &ids).await?;
			Value::Null
		}
		_ => return Ok(None),
	}))
}

async fn shared(
	state: &BackendState,
	user: Id<AuthAccount>,
	method: &str,
	args: &Args,
) -> Result<Option<Value>> {
	let summary = args.summary.as_deref();
	Ok(Some(match method {
		"list" => value(&gallery::list(state, user, &args.search, args.page.min(1000)).await?)?,
		"listMine" => value(&gallery::mine(state, user).await?)?,
		"listBlocked" => value(&gallery::blocked(state, user).await?)?,
		"get" => value(&gallery::get(state, user, args.listing()?).await?)?,
		"check" => value(
			&Box::pin(gallery::check(
				state,
				user,
				args.subject()?,
				&args.publisher,
				summary,
			))
			.await?,
		)?,
		"share" => {
			let replaces = args.listing_id.as_deref();
			value(
				&Box::pin(gallery::share(
					state,
					user,
					args.subject()?,
					&args.publisher,
					summary,
					replaces,
				))
				.await?,
			)?
		}
		"withdraw" => {
			gallery::withdraw(state, user, args.listing()?).await?;
			Value::Null
		}
		"add" => {
			let dashboard = wanted(&args.dashboard_id, "dashboardId")?;
			let added = Box::pin(gallery::add(
				state,
				user,
				args.listing()?,
				&args.hash,
				args.entity()?,
				dashboard,
				args.choices(),
			))
			.await?;
			value(&added)?
		}
		"update" => {
			let row = Box::pin(gallery::update(state, user, args.widget()?, &args.hash)).await?;
			value(&store::view(state, user, &row).await?)?
		}
		"report" => {
			gallery::report(
				state,
				user,
				args.listing()?,
				&args.reason,
				args.note.as_deref(),
			)
			.await?;
			Value::Null
		}
		"block" => {
			gallery::block(state, user, args.listing()?).await?;
			Value::Null
		}
		"unblock" => {
			gallery::unblock(
				state,
				user,
				parse_id(needed(&args.block_id, "blockId")?, "blockId")?,
			)
			.await?;
			Value::Null
		}
		_ => return Ok(None),
	}))
}
