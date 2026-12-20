//! The billing exceptions the old protocol named, as native API errors.
//!
//! Codes keep the old exception class names so clients can tell them apart.

use axum::http::StatusCode;

use crate::api::codec::ApiError;

/// A feature needs a paid plan and the person has none that grants access.
#[must_use]
pub fn entitlement_required() -> ApiError {
	ApiError {
		status: StatusCode::FORBIDDEN,
		code: "EntitlementRequiredException",
		message: "OpenBudget Plus is required".into(),
		reason: None,
		details: None,
	}
}

/// A payment rail is not configured on this server, or its configuration is
/// unusable. Nothing was sent to the provider.
#[must_use]
pub fn rail_unavailable(message: impl Into<String>) -> ApiError {
	ApiError {
		status: StatusCode::SERVICE_UNAVAILABLE,
		code: "BillingRailUnavailableException",
		message: message.into(),
		reason: None,
		details: None,
	}
}

/// A billing provider accepted a request but did not complete it. `details`
/// never carries a response body or a credential.
#[must_use]
pub fn provider_failed(provider: &str, details: &str) -> ApiError {
	ApiError {
		status: StatusCode::BAD_GATEWAY,
		code: "BillingProviderException",
		message: format!("The {provider} billing provider failed: {details}"),
		reason: None,
		details: None,
	}
}

/// Another request is already working on this subscription's charge.
/// Nothing was sent by this request.
#[must_use]
pub fn payment_in_progress() -> ApiError {
	ApiError {
		status: StatusCode::CONFLICT,
		code: "BillingPaymentInProgressException",
		message: "A payment for this subscription is already in progress. Try again in a few minutes.".into(),
		reason: None,
		details: None,
	}
}

/// A charge was submitted but its outcome is not known yet. It is looked up
/// again before anything else is sent, so it is never charged twice.
#[must_use]
pub fn payment_pending() -> ApiError {
	ApiError {
		status: StatusCode::CONFLICT,
		code: "BillingPaymentPendingException",
		message: "The payment was sent and is waiting for confirmation. Check again in a few minutes.".into(),
		reason: None,
		details: None,
	}
}
