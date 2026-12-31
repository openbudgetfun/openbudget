//! Native LeptosKit OpenBudget HTTP + LKW v1 API router.
//!
//! Serves every first-party client RPC (`POST /{endpoint}/{method}`),
//! native signed blob storage (`GET/POST /api/storage/v1/blob`),
//! LeptosKit Auth routes, and LeptosKit IDP OAuth 2.1 routes directly in-process
//! with zero external proxy hops.

#[cfg(all(test, feature = "history-rehearsal"))]
mod access_races;
#[cfg(test)]
mod access_tests;
pub mod agent;
pub mod agent_oauth;
pub mod agent_tokens;
pub mod apple_notifications;
pub mod auth;
pub(crate) mod bank_feed;
pub mod books;
pub mod budget;
pub mod codec;
pub mod guide;
mod history;
pub mod institutions;
pub mod lifecycle;
pub mod planning;
pub mod project;
mod providers;
mod reads;
mod sessions;
pub mod spending_cuts;
pub mod sql_agg;
pub mod state;
pub mod tax;
pub mod widgets;

use std::pin::Pin;

use axum::Router;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::Method;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;

use crate::api::codec::ApiError;
use crate::api::state::BackendState;

const MAX_RPC_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_BLOB_BODY_BYTES: usize = 13 * 1024 * 1024;

const RPC_ENDPOINTS: &[&str] = &[
	"emailIdp",
	"googleIdp",
	"appleIdp",
	"jwtRefresh",
	"auth",
	"notification",
	"spendingCut",
	"entity",
	"member",
	"userSettings",
	"settings",
	"account",
	"category",
	"envelope",
	"envelopeGoal",
	"budget",
	"payee",
	"transaction",
	"transactionRule",
	"sorting",
	"recurringTransaction",
	"report",
	"fxRate",
	"goal",
	"purchase",
	"project",
	"imagine",
	"notice",
	"tax",
	"wallet",
	"institution",
	"ledger",
	"invoice",
	"receipt",
	"document",
	"dataImport",
	"agent",
	"agentToken",
	"agentOAuth",
	"agentView",
	"widget",
	"dashboard",
	"gallery",
	"privateAi",
	"billing",
	"plaid",
	"monzo",
	"simplefin",
	"bankFeed",
];

// Account deletion goes through settings/deleteAccount to disconnect banks.
// Only first-party session and password actions evict cached bearers and
// revoke outside access. Keep alternate mutations and automatic enrollment off.
const NOT_SERVED: &[&str] = &[
	"/auth/account/delete",
	"/auth/refresh",
	"/auth/sign-out",
	"/auth/sessions/revoke",
	"/auth/sessions/revoke-others",
	"/auth/sessions/revoke-all",
	"/auth/password",
	"/auth/password/reset",
	"/auth/second-factor",
	"/auth/passkey/second-factor",
	"/auth/step-up",
	"/auth/passkey/step-up",
	"/auth/totp",
	"/auth/totp/confirm",
	"/auth/totp/disable",
	"/auth/recovery-codes",
	"/auth/passkey/register",
	"/auth/passkeys/remove",
	"/auth/passkeys/rename",
	"/auth/passkey/upgrade",
	"/auth/passkey/upgrade/options",
];

async fn not_served(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
	let blocked = match request.uri().path() {
		// Reading an offer is safe. Accepting it ends the absorbed account's sessions.
		"/auth/merge" => !matches!(*request.method(), Method::GET | Method::HEAD),
		path => NOT_SERVED.contains(&path),
	};
	if blocked {
		return axum::response::IntoResponse::into_response(axum::http::StatusCode::NOT_FOUND);
	}
	next.run(request).await
}

/// Builds the native API router with first-party RPCs, signed blob storage,
/// LeptosKit Auth and OAuth 2.1 endpoints.
pub fn router<S: Clone + Send + Sync + 'static>(state: BackendState) -> Router<S> {
	let auth_routes = state
		.auth
		.router()
		.route("/auth/native/return", get(providers::browser_return))
		.layer(axum::middleware::from_fn(not_served));
	let oauth_routes = agent_oauth::router(state.clone());

	let mut api_routes = Router::new().route(
		"/api/storage/v1/blob",
		get(books::handle_blob_download)
			.post(books::handle_blob_upload)
			.put(books::handle_blob_upload)
			.layer(DefaultBodyLimit::max(MAX_BLOB_BODY_BYTES)),
	);
	api_routes = api_routes
		.route("/auth/challenge", post(auth::verification::challenge))
		.route("/auth/verification", post(auth::verification::manage))
		.route("/invoices/{file}", get(books::delivery::pdf))
		.route("/invoices/logo/{token}", get(books::delivery::image));
	api_routes = api_routes.route("/tax/export/{token}", get(tax::download));
	api_routes = api_routes.route("/account/export/{token}", get(lifecycle::download));
	api_routes = api_routes.route(
		"/hooks/apple-notification",
		post(apple_notifications::handle)
			.layer(DefaultBodyLimit::max(apple_notifications::MAX_BODY_BYTES)),
	);
	for &endpoint in RPC_ENDPOINTS {
		api_routes = api_routes.route(
			&format!("/{endpoint}/{{method}}"),
			post(
				move |state: State<BackendState>,
				      Path(method): Path<String>,
				      headers: HeaderMap,
				      body: Bytes| async move {
					let cached = is_cached_read(endpoint, &method);
					let work = Box::pin(dispatch_rpc(state.clone(), endpoint, method.clone(), headers.clone(), body.clone()));
					let work = Box::pin(reads::answer(&state, endpoint, &method, &headers, &body, work));
					if cached { state::as_cached_read(work).await } else { work.await }
				},
			)
			.layer(DefaultBodyLimit::max(MAX_RPC_BODY_BYTES)),
		);
	}
	Router::new()
		.merge(auth_routes)
		.merge(oauth_routes)
		.merge(crate::billing::router(state.clone()))
		.merge(crate::plaid::router(state.clone()))
		.merge(crate::monzo::router(state.clone()))
		.merge(api_routes.with_state(state))
}

/// Whether `method` only reads, so its sign-in and read-level membership
/// checks may use the short-lived cache. A method is a read by its name, or
/// because its answers are kept ([`reads::keeps`]); anything else, downloads
/// included, checks both in the database.
fn is_cached_read(endpoint: &str, method: &str) -> bool {
	const READS: [&str; 6] = ["get", "list", "search", "review", "summary", "report"];
	if matches!(method, "getDownload" | "getInboxDownload") {
		return false;
	}
	reads::keeps(endpoint, method)
		|| READS.iter().any(|prefix| {
			method
				.strip_prefix(prefix)
				.is_some_and(|rest| rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_uppercase()))
		})
}

/// Puts a handler's future on the heap from a stack frame of its own. An
/// unoptimised `match` otherwise makes room for the futures of all its arms
/// at once, and a test or development server runs out of stack.
#[inline(never)]
fn boxed<F: Future>(handler: impl FnOnce() -> F) -> Pin<Box<F>> {
	Box::pin(handler())
}

pub(crate) async fn dispatch_rpc(
	State(state): State<BackendState>,
	endpoint: &'static str,
	method: String,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	match (endpoint, method.as_str()) {
		// Native LeptosKit Auth
		("emailIdp", "login") => boxed(|| auth::handle_login(State(state), headers, body)).await,
		("emailIdp", "startRegistration") => {
			boxed(|| auth::handle_start_registration(State(state), headers, body)).await
		}
		("emailIdp", "verifyRegistrationCode") => {
			boxed(|| auth::handle_verify_registration_code(State(state), headers, body)).await
		}
		("emailIdp", "finishRegistration") => {
			boxed(|| auth::handle_finish_registration(State(state), headers, body)).await
		}
		("emailIdp", "startPasswordReset") => {
			boxed(|| auth::handle_start_password_reset(State(state), headers, body)).await
		}
		("emailIdp", "verifyPasswordResetCode") => {
			boxed(|| auth::handle_verify_password_reset_code(State(state), headers, body)).await
		}
		("emailIdp", "finishPasswordReset") => {
			boxed(|| auth::handle_finish_password_reset(State(state), headers, body)).await
		}
		("jwtRefresh", "refreshAccessToken") => {
			boxed(|| auth::handle_refresh(State(state), headers, body)).await
		}
		("auth", "providerOptions" | "startProvider" | "finishProvider") => {
			boxed(|| providers::dispatch(&state, &method, &headers, &body)).await
		}
		("auth", "requestAccountDeletion") => {
			boxed(|| auth::request_account_deletion(&state, &headers, &body)).await
		}
		("auth", "signOut") => boxed(|| auth::handle_sign_out(State(state), headers)).await,
		("auth", "listSessions" | "revokeSession" | "signOutOthers" | "signOutEverywhere") => {
			boxed(|| sessions::dispatch(&state, &method, &headers, &body)).await
		}
		("emailIdp", "hasAccount") => boxed(|| sessions::has_account(&state, "email", &headers)).await,
		("googleIdp", "hasAccount") => boxed(|| sessions::has_account(&state, "google", &headers)).await,
		("appleIdp", "hasAccount") => boxed(|| sessions::has_account(&state, "apple", &headers)).await,

		("notification", _) => {
			boxed(|| crate::notifications::dispatch(&state, &method, &headers, &body)).await
		}

		// Monthly Spending Cuts ("Saved from spending")
		("spendingCut", "review") => {
			boxed(|| spending_cuts::handle_review(State(state), headers, body)).await
		}
		("spendingCut", "setTarget") => {
			boxed(|| spending_cuts::handle_set_target(State(state), headers, body)).await
		}
		("spendingCut", "clearTarget") => {
			boxed(|| spending_cuts::handle_clear_target(State(state), headers, body)).await
		}

		// Leaving: account deletion and the whole-account export
		("settings", "deleteAccount") => {
			boxed(|| lifecycle::handle_delete_account(&state, &headers)).await
		}
		("settings", "createExportLink") => {
			boxed(|| lifecycle::handle_create_export_link(&state, &headers)).await
		}

		// Core budgeting, accounts, register, transfers, rules, recurring, reports, FX
		(
			"entity" | "member" | "userSettings" | "settings" | "account" | "category" | "envelope"
			| "envelopeGoal" | "budget" | "payee" | "transaction" | "transactionRule" | "sorting"
			| "recurringTransaction" | "report" | "fxRate",
			_,
		) => boxed(|| budget::dispatch(&state, endpoint, &method, &headers, &body))
			.await?
			.ok_or_else(|| ApiError::not_found(format!("Unknown endpoint: /{endpoint}/{method}"))),

		// Widgets, the dashboards they are on, and the gallery they are shared in
		("widget" | "dashboard" | "gallery", _) => {
			boxed(|| widgets::dispatch(&state, endpoint, &method, &headers, &body)).await
		}

		// Read-only blockchain wallets
		("wallet", _) => boxed(|| crate::wallets::dispatch(&state, &method, &headers, &body)).await,

		// Planning, goals, preferences, imagine, fines & fees notices, tax, institutions
		("goal" | "purchase" | "imagine" | "notice" | "tax" | "institution", _) => {
			boxed(|| planning::dispatch(&state, endpoint, &method, &headers, &body))
				.await?
				.ok_or_else(|| ApiError::not_found(format!("Unknown endpoint: /{endpoint}/{method}")))
		}

		// Private dated project forecasts
		("project", "forecast") => {
			boxed(|| project::handle_forecast(&state, &headers, &body)).await
		}

		// Double-entry ledger, invoicing, receipts, documents, and data imports
		("ledger", _) => boxed(|| books::handle_ledger(&state, &method, &headers, &body)).await,
		("invoice", _) => boxed(|| books::handle_invoice(&state, &method, &headers, &body)).await,
		("receipt" | "document", _) => {
			boxed(|| books::handle_receipt_or_document(
				&state, endpoint, &method, &headers, &body,
			))
			.await
		}
		("dataImport", _) => {
			boxed(|| books::handle_data_import(&state, &method, &headers, &body)).await
		}

		// Money Guide conversations, proposals, PATs, OAuth consent, views, Private AI
		("agent" | "agentToken" | "agentOAuth" | "agentView" | "privateAi", _) => {
			boxed(|| agent::handle_agent_domain(&state, endpoint, &method, &headers, &body)).await
		}

		// Paid plans and entitlements
		("billing", _) => boxed(|| crate::billing::dispatch(&state, &method, &headers, &body)).await,

		// Linked bank accounts
		("plaid", _) => boxed(|| crate::plaid::dispatch(&state, &method, &headers, &body)).await,
		("monzo", _) => boxed(|| crate::monzo::dispatch(&state, &method, &headers, &body)).await,
		("simplefin", _) => {
			boxed(|| crate::simplefin::connection::dispatch(&state, &method, &headers, &body)).await
		}
		("bankFeed", _) => boxed(|| bank_feed::dispatch(&state, &method, &headers, &body)).await,

		_ => Err(ApiError::not_found(format!(
			"Unknown endpoint: /{endpoint}/{method}"
		))),
	}
}
