//! Each person's switches, one for each kind of notification.
//!
//! They belong to the person rather than to a budget: two people who share a
//! budget each have their own, and one person's go for all their budgets.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use openbudget_api::NotificationChoice as Choice;
use openbudget_api::NotificationKind as Kind;
use openbudget_db::Connection;
use openbudget_db::NotificationChoice;
use openbudget_db::Read;
use openbudget_db::Value;
use serde::Deserialize;
use uuid::Uuid;

use super::Result;
use super::User;
use super::numbered;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;

#[derive(Deserialize)]
struct Change {
	kind: Kind,
	on: bool,
}

/// Answers one method of `notification`.
///
/// # Errors
///
/// `AuthRequired` without a session, and `ValidationException` for a kind
/// that has no switch.
pub(crate) async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response> {
	let user = state.authenticate(headers).await?;
	match method {
		"getChoices" => {}
		"setChoice" => {
			let args: serde_json::Value = decode_body(headers, body)?;
			let change: Change = serde_json::from_value(args)
				.map_err(|_| ApiError::validation("kind and on are required."))?;
			set(&state.db, user, change.kind, change.on).await?;
		}
		_ => {
			return Err(ApiError::not_found(format!(
				"Unknown endpoint: /notification/{method}"
			)));
		}
	}
	let choices = all(&state.db, user).await?;
	Ok(encode_response(WireFormat::negotiate(headers), &choices))
}

/// Every switch of `user`'s, in the order they are listed.
pub(super) async fn all(db: &impl Read, user: User) -> Result<Vec<Choice>> {
	let chosen: HashMap<String, bool> = NotificationChoice::query()
		.filter(|c| c.user_id.eq(user))
		.all(db)
		.await?
		.into_iter()
		.map(|row| (row.kind, row.is_on))
		.collect();
	Ok(Kind::ALL
		.into_iter()
		.map(|kind| {
			let set = chosen.get(kind.as_str()).copied();
			Choice {
				kind,
				on: set.unwrap_or(kind.starts_on()),
				chosen: set.is_some(),
			}
		})
		.collect())
}

/// Turns `kind` on or off for `user`. Two devices may do so at once, and the
/// later one stands.
pub(super) async fn set(db: &impl Connection, user: User, kind: Kind, on: bool) -> Result<()> {
	if !Kind::ALL.contains(&kind) {
		return Err(ApiError::validation("Unknown kind of notification."));
	}
	let now = leptoskit_db::now();
	let sql = "INSERT INTO notification_choice (id, user_id, kind, is_on, created_at, updated_at) \
		VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (user_id, kind) \
		DO UPDATE SET is_on = excluded.is_on, updated_at = excluded.updated_at";
	db.execute(numbered(
		db,
		sql,
		vec![
			Value::Uuid(Uuid::now_v7()),
			Value::Uuid(user.uuid()),
			Value::Text(kind.as_str().to_owned()),
			Value::Bool(on),
			Value::Timestamp(now),
			Value::Timestamp(now),
		],
	))
	.await?;
	Ok(())
}

/// Those of `people` for whom `kind` is on, in the same order.
pub(super) async fn wanting(
	db: &impl Read,
	kind: Kind,
	mut people: Vec<User>,
) -> Result<Vec<User>> {
	if people.is_empty() {
		return Ok(people);
	}
	let chosen: HashMap<User, bool> = NotificationChoice::query()
		.filter(|c| c.kind.eq(kind.as_str().to_owned()) & c.user_id.in_list(people.clone()))
		.all(db)
		.await?
		.into_iter()
		.map(|row| (row.user_id, row.is_on))
		.collect();
	people.retain(|person| chosen.get(person).copied().unwrap_or(kind.starts_on()));
	Ok(people)
}
