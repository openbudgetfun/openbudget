//! Planning, Goals, Purchase Planners, Preferences, Imagine Future, Notices &
//! Fines and Institutions native LeptosKit API endpoints. Tax lives in
//! [`crate::api::tax`].

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use serde_json::Value;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
// The planning modules name these through `super`.
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

mod service;
mod guide;
pub use guide::apply_planning_proposal;
pub use guide::guide_call;
pub use guide::guide_names;
mod notices;
mod goals;
mod purchase;
mod imagine;
mod baseline;
mod prices;
mod preferences;
#[cfg(test)]
mod tests;

pub(crate) use baseline::what_if as what_if_baseline;
pub(crate) use notices::deadline_today as notice_deadline;
pub(crate) use notices::select as notice_reminder;
pub(crate) use service::local;
#[cfg(test)]
pub(crate) use service::call as service_call;

pub async fn dispatch(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Option<Response>, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let v: Value = decode_body(headers, body)?;

	match (endpoint, method) {
		("goal" | "imagine" | "purchase" | "notice", _) => {
			let result = Box::pin(service::call(state, user_id, endpoint, method, &v)).await?;
			Ok(Some(encode_response(fmt, &result)))
		}
		("tax", _) => Box::pin(crate::api::tax::dispatch(state, user_id, fmt, method, &v)).await,
		// ---- INSTITUTIONS ----
		("institution", "search" | "list") => {
			Ok(Some(
				crate::api::institutions::handle(state, fmt, &v).await?,
			))
		}
		_ => Ok(None),
	}
}
