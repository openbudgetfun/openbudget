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
		WireFormat::Lkw => {
			let value = leptoskit_wire::to_json_value(body)
				.map_err(|e| ApiError::validation(format!("invalid wire payload: {e}")))?;
			serde_json::from_value(value)
				.map_err(|e| ApiError::validation(format!("invalid wire payload: {e}")))
		}
		WireFormat::Json => serde_json::from_slice(body)
			.map_err(|e| ApiError::validation(format!("invalid json payload: {e}"))),
	}
}

/// Encodes an API response in the negotiated format (LKW v1 with LZ4 or JSON).
pub fn encode_response<T: Serialize>(format: WireFormat, value: &T) -> Response {
	match format {
		WireFormat::Lkw => {
			let options = leptoskit_wire::Options::lz4().human_readable(true);
			let encoded = match serde_json::to_value(value) {
				Ok(json_val) => leptoskit_wire::from_json_value(&json_val, options),
				Err(_) => leptoskit_wire::to_bytes_with(value, options),
			};
			match encoded {
				Ok(bytes) => (
					StatusCode::OK,
					[
						(
							header::CONTENT_TYPE,
							HeaderValue::from_static(LKW_CONTENT_TYPE),
						),
						(header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
					],
					bytes,
				)
					.into_response(),
				Err(err) => ApiError::internal(format!("wire encode failed: {err}")).into_response(),
			}
		}
		WireFormat::Json => match serde_json::to_vec(value) {
			Ok(bytes) => (
				StatusCode::OK,
				[
					(
						header::CONTENT_TYPE,
						HeaderValue::from_static("application/json; charset=utf-8"),
					),
					(header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
				],
				bytes,
			)
				.into_response(),
			Err(err) => ApiError::internal(format!("json encode failed: {err}")).into_response(),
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
}

impl ApiError {
	pub fn auth_required() -> Self {
		Self {
			status: StatusCode::UNAUTHORIZED,
			code: "AuthenticationRequiredException",
			message: "Authentication required.".into(),
			reason: None,
		}
	}

	pub fn forbidden(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::FORBIDDEN,
			code: "ForbiddenException",
			message: msg.into(),
			reason: None,
		}
	}

	pub fn not_found(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::NOT_FOUND,
			code: "NotFoundException",
			message: msg.into(),
			reason: None,
		}
	}

	pub fn validation(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::BAD_REQUEST,
			code: "ValidationException",
			message: msg.into(),
			reason: None,
		}
	}

	pub fn refresh_token_expired() -> Self {
		Self {
			status: StatusCode::UNAUTHORIZED,
			code: "RefreshTokenExpiredException",
			message: "Refresh token expired.".into(),
			reason: None,
		}
	}

	pub fn refresh_token_not_found() -> Self {
		Self {
			status: StatusCode::UNAUTHORIZED,
			code: "RefreshTokenNotFoundException",
			message: "Refresh token not found.".into(),
			reason: None,
		}
	}

	pub fn password_reset(reason: &'static str, msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::BAD_REQUEST,
			code: "PasswordResetException",
			message: msg.into(),
			reason: Some(reason),
		}
	}

	pub fn journal_draft_changed() -> Self {
		Self {
			status: StatusCode::CONFLICT,
			code: "JournalDraftChangedException",
			message: "Journal draft was changed concurrently.".into(),
			reason: None,
		}
	}

	pub fn fx_unavailable(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::BAD_REQUEST,
			code: "FxRateUnavailableException",
			message: msg.into(),
			reason: None,
		}
	}

	pub fn internal(msg: impl Into<String>) -> Self {
		Self {
			status: StatusCode::INTERNAL_SERVER_ERROR,
			code: "InternalError",
			message: msg.into(),
			reason: None,
		}
	}
}

impl From<openbudget_db::DbError> for ApiError {
	fn from(err: openbudget_db::DbError) -> Self {
		match err {
			openbudget_db::DbError::NotFound { .. } => Self::not_found("Record not found."),
			openbudget_db::DbError::Forbidden { .. } => Self::forbidden("Access denied."),
			other => Self::internal(other.to_string()),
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
