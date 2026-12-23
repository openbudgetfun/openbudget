//! The Money guide exceptions the earlier protocol named, as native API
//! errors. Codes keep the old exception class names so clients can tell them
//! apart; messages default to the old ones.

use axum::http::StatusCode;

use crate::api::codec::ApiError;

/// The code of [`provider_failed`].
pub const PROVIDER_FAILED: &str = "AgentProviderException";

/// A provider call failed or answered with something unusable.
#[must_use]
pub fn provider_failed(message: impl Into<String>) -> ApiError {
	ApiError {
		status: StatusCode::BAD_GATEWAY,
		code: PROVIDER_FAILED,
		message: message.into(),
		reason: None,
		..ApiError::validation(String::new())
	}
}

/// The guide has no usable provider, such as a missing server-side key. No
/// request was sent and nothing was stored.
#[must_use]
pub fn provider_unavailable(message: impl Into<String>) -> ApiError {
	ApiError {
		status: StatusCode::SERVICE_UNAVAILABLE,
		code: "AgentProviderUnavailableException",
		message: message.into(),
		reason: None,
		..ApiError::validation(String::new())
	}
}

/// The built-in allowance for the current period is spent.
#[must_use]
pub fn allowance_exhausted() -> ApiError {
	ApiError {
		status: StatusCode::PAYMENT_REQUIRED,
		code: "AgentAllowanceExhaustedException",
		message: "The included OpenBudget Plus agent usage is used up".into(),
		reason: None,
		..ApiError::validation(String::new())
	}
}

/// The error class of an [`ApiError`] the earlier server raised as a state
/// error: a turn that ended without a reply.
#[must_use]
pub fn turn_incomplete() -> ApiError {
	ApiError {
		status: StatusCode::INTERNAL_SERVER_ERROR,
		code: "StateError",
		message: "Assistant turn ended before completion.".into(),
		reason: None,
		..ApiError::validation(String::new())
	}
}
