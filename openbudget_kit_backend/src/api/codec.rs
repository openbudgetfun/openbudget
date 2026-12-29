//! Dual wire codec (`leptoskit_wire` LKW v1 columnar binary + LZ4 default,
//! transparent `application/json` fallback) and structured native API errors.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Media type for LeptosKit Wire v1 (columnar SoA binary + LZ4).
pub const LKW_CONTENT_TYPE: &str = leptoskit_wire::CONTENT_TYPE;

/// Negotiated wire format for a single API request/response pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireFormat {
	/// LeptosKit Wire v1 binary (columnar SoA + LZ4 compression).
	Lkw,
	/// Standard UTF-8 JSON.
	Json,
}

impl WireFormat {
	/// Negotiates response format from request `Accept` and `Content-Type` headers.
	#[must_use]
	pub fn negotiate(headers: &HeaderMap) -> Self {
		if let Some(accept) = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()) {
			if accept.contains(LKW_CONTENT_TYPE) {
				return Self::Lkw;
			}
			if accept.contains("application/json") && !accept.contains("*/*") {
				return Self::Json;
			}
		}
		if let Some(ct) = headers
			.get(header::CONTENT_TYPE)
			.and_then(|v| v.to_str().ok())
			&& ct.starts_with(LKW_CONTENT_TYPE)
		{
			return Self::Lkw;
		}
		Self::Json
	}

	/// Detects incoming request body format from `Content-Type`.
	#[must_use]
	pub fn from_request(headers: &HeaderMap) -> Self {
		if let Some(ct) = headers
			.get(header::CONTENT_TYPE)
			.and_then(|v| v.to_str().ok())
			&& ct.starts_with(LKW_CONTENT_TYPE)
		{
			return Self::Lkw;
		}
		Self::Json
	}
}

/// Decodes a request body from either LKW v1 binary or JSON.
pub fn decode_body<T: DeserializeOwned>(headers: &HeaderMap, body: &Bytes) -> Result<T, ApiError> {
	if body.is_empty() {
		return serde_json::from_slice(b"{}")
			.map_err(|e| ApiError::validation(format!("invalid empty request: {e}")));
	}
	match WireFormat::from_request(headers) {
		WireFormat::Lkw => leptoskit_wire::from_bytes_with(
			body,
			None,
			&leptoskit_wire::Limits::default(),
			true,
		)
		.map_err(|e| ApiError::validation(format!("invalid wire payload: {e}"))),
		WireFormat::Json => serde_json::from_slice(body)
			.map_err(|e| ApiError::validation(format!("invalid json payload: {e}"))),
	}
}

/// Encodes a payload directly into LKW v1 (columnar SoA + LZ4) bytes.
///
/// Typed Rust structs stream directly via [`leptoskit_wire::to_bytes_with`] with
/// zero `serde_json::Value` DOM allocation. Untyped `serde_json::Value` payloads
/// use [`leptoskit_wire::from_json_value`] so homogeneous JSON object arrays still
/// receive columnar Struct-of-Arrays encoding without cloning through `to_value`.
pub fn encode_lkw_bytes<T: Serialize + 'static>(value: &T) -> Result<Vec<u8>, leptoskit_wire::Error> {
	let options = leptoskit_wire::Options::lz4().human_readable(true);
	let any: &dyn std::any::Any = value;
	if let Some(json_val) = any.downcast_ref::<serde_json::Value>() {
		return leptoskit_wire::from_json_value(json_val, options);
	}
	if let Some(json_vec) = any.downcast_ref::<Vec<serde_json::Value>>() {
		let arr = serde_json::Value::Array(json_vec.clone());
		return leptoskit_wire::from_json_value(&arr, options);
	}
	leptoskit_wire::to_bytes_with(value, options)
}

#[inline(never)]
fn ok_response(content_type: &'static str, bytes: Vec<u8>) -> Response {
	(
		StatusCode::OK,
		[
			(header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
			(header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
		],
		bytes,
	)
		.into_response()
}

#[inline(never)]
fn encode_error_response(kind: &'static str, msg: String) -> Response {
	ApiError::internal(format!("{kind} encode failed: {msg}")).into_response()
}

/// Encodes an API response in the negotiated format (LKW v1 with LZ4 or JSON).
pub fn encode_response<T: Serialize + 'static>(format: WireFormat, value: &T) -> Response {
	match format {
		WireFormat::Lkw => match encode_lkw_bytes(value) {
			Ok(bytes) => ok_response(LKW_CONTENT_TYPE, bytes),
			Err(err) => encode_error_response("wire", err.to_string()),
		},
		WireFormat::Json => match serde_json::to_vec(value) {
			Ok(bytes) => ok_response("application/json; charset=utf-8", bytes),
			Err(err) => encode_error_response("json", err.to_string()),
		},
	}
}

/// Typed native OpenBudget API error.
#[derive(Debug, Clone)]
pub struct ApiError {
	pub status: StatusCode,
	pub code: &'static str,
	pub message: String,
	pub reason: Option<&'static str>,
	/// Extra top-level fields an exception class carries on the wire, such
	/// as the currencies and date of `FxRateUnavailableException`.
	pub details: Option<Box<serde_json::Map<String, serde_json::Value>>>,
}

impl ApiError {
	pub fn auth_required() -> Self {
		Self {
			status: StatusCode::UNAUTHORIZED,
			code: "AuthenticationRequiredException",
			message: "Authentication required.".into(),
			reason: None,
			details: None,
		}
	}

	pub fn forbidden(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::FORBIDDEN,
			code: "ForbiddenException",
			message: msg.into(),
			reason: None,
			details: None,
		}
	}

	pub fn not_found(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::NOT_FOUND,
			code: "NotFoundException",
			message: msg.into(),
			reason: None,
			details: None,
		}
	}

	pub fn validation(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::BAD_REQUEST,
			code: "ValidationException",
			message: msg.into(),
			reason: None,
			details: None,
		}
	}

	pub fn refresh_token_expired() -> Self {
		Self {
			status: StatusCode::UNAUTHORIZED,
			code: "RefreshTokenExpiredException",
			message: "Refresh token expired.".into(),
			reason: None,
			details: None,
		}
	}

	pub fn refresh_token_not_found() -> Self {
		Self {
			status: StatusCode::UNAUTHORIZED,
			code: "RefreshTokenNotFoundException",
			message: "Refresh token not found.".into(),
			reason: None,
			details: None,
		}
	}

	pub fn password_reset(reason: &'static str, msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::BAD_REQUEST,
			code: "PasswordResetException",
			message: msg.into(),
			reason: Some(reason),
			details: None,
		}
	}

	pub fn journal_draft_changed() -> Self {
		Self {
			status: StatusCode::CONFLICT,
			code: "JournalDraftChangedException",
			message: "Journal draft was changed concurrently.".into(),
			reason: None,
			details: None,
		}
	}

	/// The wire shape of the earlier server's exception: its default message
	/// plus the pair and the calendar date the rate was needed for.
	pub fn fx_rate_unavailable(from: &str, to: &str, date: chrono::DateTime<chrono::Utc>) -> Self {
		let mut details = serde_json::Map::new();
		details.insert("fromCurrencyCode".into(), from.into());
		details.insert("toCurrencyCode".into(), to.into());
		details.insert(
			"date".into(),
			date.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string().into(),
		);
		Self {
			details: Some(Box::new(details)),
			..Self::fx_unavailable("Exchange rate not available")
		}
	}

	pub fn fx_unavailable(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::BAD_REQUEST,
			code: "FxRateUnavailableException",
			message: msg.into(),
			reason: None,
			details: None,
		}
	}

	pub fn internal(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::INTERNAL_SERVER_ERROR,
			code: "InternalError",
			message: msg.into(),
			reason: None,
			details: None,
		}
	}
}

impl From<openbudget_db::DbError> for ApiError {
	fn from(err: openbudget_db::DbError) -> Self {
		match err {
			openbudget_db::DbError::NotFound { .. } => Self::not_found("Record not found."),
			openbudget_db::DbError::Forbidden { .. } => Self::forbidden("Access denied."),
			// The database's own description names tables and constraints;
			// it belongs in the server log, never in a reply.
			other => {
				eprintln!(
					"database error: {other}; cause: {:?}",
					std::error::Error::source(&other)
				);
				Self::internal("Something went wrong on the server. Try again.")
			}
		}
	}
}

/// What a sign-in failure says to the app. Only a session that really ended
/// answers "sign in again": the app forgets its saved sign-in on that, so a
/// failing database must not say it.
impl From<leptoskit_auth::AuthError> for ApiError {
	fn from(err: leptoskit_auth::AuthError) -> Self {
		use leptoskit_auth::AuthError;
		match err {
			AuthError::Db(error) => error.into(),
			AuthError::SignedOut => Self::auth_required(),
			AuthError::Disabled => Self::forbidden("This account is disabled."),
			AuthError::Locked { .. } => {
				Self::forbidden("This account is locked. Try again later.")
			}
			AuthError::NotAllowed => Self::forbidden("This account can't sign in here."),
			AuthError::RateLimited { .. } => {
				Self {
					status: StatusCode::TOO_MANY_REQUESTS,
					..Self::validation("Too many attempts. Try again shortly.")
				}
			}
			other => {
				// A mail error can name the address it was for.
				if matches!(other, AuthError::Mail(_)) {
					eprintln!("sign-in error: an email couldn't be sent");
				} else {
					eprintln!("sign-in error: {other}");
				}
				Self::internal("Something went wrong on the server. Try again.")
			}
		}
	}
}

impl IntoResponse for ApiError {
	fn into_response(self) -> Response {
		let mut body = serde_json::json!({
			"className": self.code,
			"code": self.code,
			"message": self.message,
		});
		if let Some(reason) = self.reason {
			body["reason"] = serde_json::Value::String(reason.to_owned());
		}
		for (key, value) in self.details.into_iter().flat_map(|d| *d) {
			body[key] = value;
		}
		(
			self.status,
			[
				(
					header::CONTENT_TYPE,
					HeaderValue::from_static("application/json; charset=utf-8"),
				),
				(header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
			],
			serde_json::to_vec(&body).unwrap_or_default(),
		)
			.into_response()
	}
}

#[cfg(test)]
mod tests {
	mod legacy_v1;

	use super::*;
	use crate::api::budget::{
		BudgetMonthResponse, BudgetMonthSummaryWire, CategoryWire, EnvelopeMonthWire, EnvelopeWire,
		GoalWire,
	};

	fn lkw_headers() -> HeaderMap {
		let mut headers = HeaderMap::new();
		headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(LKW_CONTENT_TYPE));
		headers
	}

	#[test]
	fn typed_budget_month_roundtrips_directly_with_json_parity() {
		let payload = BudgetMonthResponse {
			entity_id: "ent-1".into(),
			month: 202612,
			currency_code: "GBP".into(),
			summary: BudgetMonthSummaryWire {
				plan: openbudget_api::BudgetSummary {
					month: 202612,
					income_minor: 72_000,
					starting_minor: 12_000,
					history_income_minor: 0,
					uncategorized_minor: -2_000,
					fx_difference_minor: 0,
					allocated_minor: 20_000,
					activity_minor: -12_500,
					available_minor: 7_500,
					ready_to_assign_minor: 50_000,
					assigned_in_future_minor: 0,
					overspent_last_month_minor: 0,
				},
				total_allocated_minor: 20_000,
				total_activity_minor: -12_500,
				total_available_minor: 7_500,
				overspent_cash_minor: 0,
				overspent_credit_minor: 0,
			},
			categories: vec![CategoryWire {
				id: "cat-1".into(),
				entity_id: "ent-1".into(),
				name: "Everyday".into(),
				sort_order: 0,
				is_hidden: false,
				created_at: "2026-01-01T00:00:00Z".into(),
				updated_at: "2026-01-01T00:00:00Z".into(),
			}],
			envelopes: vec![EnvelopeMonthWire {
				envelope: EnvelopeWire {
					id: "env-1".into(),
					entity_id: "ent-1".into(),
					category_id: "cat-1".into(),
					name: "Groceries".into(),
					sort_order: 0,
					is_hidden: false,
					note: Some("Weekly shop".into()),
					tax_category_code: None,
					default_ledger_account_id: None,
					created_at: "2026-01-01T00:00:00Z".into(),
					updated_at: "2026-01-01T00:00:00Z".into(),
				},
				goal: Some(GoalWire {
					id: "goal-1".into(),
					entity_id: "ent-1".into(),
					envelope_id: "env-1".into(),
					kind: "monthlyFunding".into(),
					amount_minor: 25_000,
					target_date: None,
					created_at: "2026-01-01T00:00:00Z".into(),
					updated_at: "2026-01-01T00:00:00Z".into(),
				}),
				carryover_minor: 0,
				allocated_minor: 20_000,
				activity_minor: -12_500,
				history_minor: 0,
				available_minor: 7_500,
				goal_underfunded_minor: 5_000,
				underfunded_minor: 5_000,
			}],
		};

		let lkw_bytes = encode_lkw_bytes(&payload).expect("encode BudgetMonthResponse");
		let decoded: openbudget_api::BudgetMonth =
			decode_body(&lkw_headers(), &Bytes::from(lkw_bytes.clone()))
				.expect("decode into openbudget_api::BudgetMonth");
		assert_eq!(decoded.entity_id, "ent-1");
		assert_eq!(decoded.month, 202612);
		assert_eq!(decoded.currency_code, "GBP");
		assert_eq!(decoded.summary.ready_to_assign_minor, 50_000);
		assert_eq!(decoded.summary.allocated_minor, 20_000);
		assert_eq!(decoded.summary.activity_minor, -12_500);
		assert_eq!(decoded.summary.available_minor, 7_500);
		assert_eq!(decoded.summary.income_minor, 72_000);
		assert_eq!(decoded.summary.uncategorized_minor, -2_000);
		assert_eq!(decoded.summary.assigned_in_future_minor, 0);
		assert_eq!(decoded.summary.overspent_last_month_minor, 0);
		assert_eq!(decoded.categories.len(), 1);
		assert_eq!(decoded.envelopes.len(), 1);
		assert_eq!(decoded.envelopes[0].envelope.name, "Groceries");
		assert_eq!(decoded.envelopes[0].carryover_minor, 0);
		assert_eq!(decoded.envelopes[0].allocated_minor, 20_000);
		assert_eq!(decoded.envelopes[0].activity_minor, -12_500);
		assert_eq!(decoded.envelopes[0].available_minor, 7_500);
		assert_eq!(decoded.envelopes[0].goal_underfunded_minor, 5_000);
		assert_eq!(
			decoded.envelopes[0].goal.as_ref().unwrap().kind,
			openbudget_api::EnvelopeGoalKind::MonthlyFunding
		);

		// Also verify JSON value parity via LKW -> Value decode
		let decoded_val: serde_json::Value =
			decode_body(&lkw_headers(), &Bytes::from(lkw_bytes)).expect("decode into Value");
		assert_eq!(decoded_val["summary"]["totalAllocatedMinor"], 20_000);
		assert_eq!(decoded_val["summary"]["totalActivityMinor"], -12_500);
		assert_eq!(decoded_val["summary"]["totalAvailableMinor"], 7_500);
		assert_eq!(decoded_val["summary"]["overspentCashMinor"], 0);
		assert_eq!(decoded_val["summary"]["overspentCreditMinor"], 0);
		assert_eq!(decoded_val["envelopes"][0]["underfundedMinor"], 5_000);
		let expected_val = serde_json::to_value(&payload).expect("to_value");
		assert_eq!(decoded_val, expected_val);
	}

	/// A register page as the register answers it: a JSON value.
	fn transaction_page() -> serde_json::Value {
		serde_json::json!({
			"items": [{
				"transaction": {
					"id": "tx-1",
					"entityId": "ent-1",
					"accountId": "acc-1",
					"date": "2026-12-01T00:00:00Z",
					"amountMinor": -1_250,
					"baseAmountMinor": -1_250,
					"fxRate": "1",
					"fxRateDate": "2026-12-01T00:00:00Z",
					"fxRateSource": "identity",
					"kind": "standard",
					"status": "cleared",
					"flag": "blue",
					"payeeId": "payee-1",
					"description": "Tesco",
					"memo": "Milk",
					"revision": 2,
					"createdAt": "2026-12-01T00:00:00Z",
					"updatedAt": "2026-12-01T00:00:00Z",
				},
				"accountCurrencyCode": "GBP",
				"accountName": "Current",
				"payeeName": "Tesco",
				"transferPeer": null,
				"lines": [{
					"id": "line-1",
					"transactionId": "tx-1",
					"amountMinor": -1_250,
					"baseAmountMinor": -1_250,
					"envelopeId": "env-1",
					"sortOrder": 0,
				}],
			}],
			"nextCursor": null,
		})
	}

	#[test]
	fn a_register_page_decodes_into_the_api_enums() {
		let page = transaction_page();
		let lkw_bytes = encode_lkw_bytes(&page).expect("encode the page");
		let decoded: openbudget_api::TransactionPage =
			decode_body(&lkw_headers(), &Bytes::from(lkw_bytes))
				.expect("decode into openbudget_api::TransactionPage");
		assert_eq!(decoded.items.len(), 1);
		let item = &decoded.items[0];
		assert_eq!(item.transaction.status, Some(openbudget_api::TransactionStatus::Cleared));
		assert_eq!(item.transaction.flag, Some(openbudget_api::TransactionFlag::Blue));
		assert!(item.transfer_peer.is_none());
		assert_eq!(item.lines.len(), 1);
		assert_eq!(item.lines[0].envelope_id.as_deref(), Some("env-1"));
	}

	#[test]
	fn untyped_json_value_preserves_columnar_lkw_roundtrip() {
		let rows: Vec<serde_json::Value> = (0..32)
			.map(|i| {
				serde_json::json!({
					"id": format!("row-{i}"),
					"amountMinor": -100 * (i + 1),
					"currencyCode": "GBP",
				})
			})
			.collect();
		let json_bytes = serde_json::to_vec(&rows).unwrap();
		let lkw_bytes = encode_lkw_bytes(&rows).expect("encode Vec<Value>");
		assert!(lkw_bytes.len() < json_bytes.len(), "expected columnar LKW < JSON");
		let decoded: Vec<serde_json::Value> =
			decode_body(&lkw_headers(), &Bytes::from(lkw_bytes)).expect("decode Vec<Value>");
		assert_eq!(decoded, rows);
	}

	#[test]
	fn a_database_failure_is_answered_without_its_description() {
		let error = ApiError::from(openbudget_db::DbError::Stale {
			table: "entitlement".into(),
		});
		assert_eq!(error.status, StatusCode::INTERNAL_SERVER_ERROR);
		assert_eq!(error.code, "InternalError");
		assert!(!error.message.contains("entitlement"), "{}", error.message);
	}
}
