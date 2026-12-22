//! Paid plans and entitlements across the billing rails.
//!
//! OpenBudget sells two monthly plans, Plus and Private (Plus with privacy
//! mode), through three rails: Stripe card checkout, App Store and Google Play
//! subscriptions reported by RevenueCat, and a USDC subscription on Solana.
//! Each rail writes its own `entitlement` row keyed by the rail's
//! subscription id; the period ending last wins.
//!
//! # Public API for other modules
//!
//! Features that depend on a plan call these, all re-exported here:
//!
//! - [`active_for`]`(db: &impl Read, user_id: Id<AuthAccount>, now: Timestamp)
//!   -> Result<Option<Entitlement>, ApiError>`: the entitlement granting
//!   access at `now` (active, past due or cancelled, with a period still
//!   running), or `None`.
//! - [`require_active`]`(db, user_id, now) -> Result<Entitlement, ApiError>`:
//!   the same, or `EntitlementRequiredException` (HTTP 403).
//! - [`includes_privacy`]`(db, user_id, now) -> Result<bool, ApiError>`:
//!   whether a granting entitlement is on the Private plan.
//! - [`has_renewing_subscription`]`(db, user_id) -> Result<bool, ApiError>`:
//!   whether a subscription will charge again, which blocks account deletion.
//! - [`record`]`(db: &Db, update: &SubscriptionUpdate)
//!   -> Result<Entitlement, ApiError>`: idempotent create-or-update of one
//!   rail subscription.
//! - [`entitlement_required`]`() -> ApiError`: the error to return when a
//!   gated feature has no plan.
//! - Plan constants: [`PLUS_PLAN_ID`], [`PRIVATE_PLAN_ID`],
//!   [`PLUS_MONTHLY_PRICE_USD_CENTS`], [`PRIVATE_MONTHLY_PRICE_USD_CENTS`],
//!   [`INCLUDED_AGENT_USAGE_MICRO_USD`].
//!
//! `db` is `&state.db` or an open transaction; `now` is normally
//! `chrono::Utc::now()`.
//!
//! # Where a plan matters
//!
//! - Money guide: the built-in provider needs [`require_active`]
//!   and meters [`INCLUDED_AGENT_USAGE_MICRO_USD`] per period from the
//!   entitlement's `current_period_start`/`current_period_end`; the usage
//!   view shows the allowance and period end from [`active_for`]. A saved
//!   own provider never needs a plan.
//! - Privacy mode: `privateAi/status` reports `entitled` from [`includes_privacy`];
//!   `setEnabled(true)` refuses without it (`ForbiddenException`, "Privacy
//!   mode needs the Private plan."); the relay refuses sealed requests
//!   without it. Turning privacy mode off always works.
//! - Wallets: the hourly refresh
//!   reads wallets of an owner with [`active_for`] at the Plus interval and
//!   others at the free interval. Nothing is refused without a plan.
//! - Reader: `EntitlementRequired` maps
//!   to `403 entitlement_required`; it comes from the Money guide's metering.
//! - Account deletion: refuses with
//!   "Cancel your OpenBudget Plus subscription before deleting your
//!   account." while [`has_renewing_subscription`] is true.

mod entitlements;
mod errors;
mod json;
pub mod offer;
pub mod plan;
pub mod revenuecat;
pub mod solana;
pub mod stripe;
#[cfg(test)]
mod tests;
pub mod urls;

use axum::Router;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::post;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Id;
use openbudget_db::NewStripeCheckout;
use openbudget_db::NewStripeCustomer;
use openbudget_db::StripeCustomer;
use serde::Deserialize;

pub use entitlements::EntitlementSource;
pub use entitlements::EntitlementStatus;
pub use entitlements::EntitlementView;
pub use entitlements::EventOutcome;
pub use entitlements::ProviderEvent;
pub use entitlements::SubscriptionUpdate;
pub use entitlements::active_for;
pub use entitlements::has_renewing_subscription;
pub use entitlements::includes_privacy;
pub use entitlements::record;
pub use entitlements::record_event;
pub use entitlements::require_active;
pub use errors::entitlement_required;
pub use plan::INCLUDED_AGENT_USAGE_MICRO_USD;
pub use plan::PLAN_IDS;
pub use plan::PLUS_MONTHLY_PRICE_USD_CENTS;
pub use plan::PLUS_PLAN_ID;
pub use plan::PRIVATE_MONTHLY_PRICE_USD_CENTS;
pub use plan::PRIVATE_PLAN_ID;
pub use plan::is_known_plan;
pub use plan::plan_includes_privacy;

use crate::BackendState;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;

/// Names of the server settings that configure the billing rails.
pub mod settings {
	/// Stripe secret API key; enables card checkout and the billing portal.
	pub const STRIPE_SECRET_KEY: &str = "STRIPE_SECRET_KEY";
	/// Stripe webhook signing secret; enables `/webhooks/stripe`.
	pub const STRIPE_WEBHOOK_SECRET: &str = "STRIPE_WEBHOOK_SECRET";
	/// Stripe price for OpenBudget Plus.
	pub const STRIPE_PRICE_ID: &str = "STRIPE_PRICE_ID";
	/// Stripe price for OpenBudget Private.
	pub const STRIPE_PRIVATE_PRICE_ID: &str = "STRIPE_PRIVATE_PRICE_ID";
	/// Optional Stripe API origin, for a local mock. Defaults to Stripe.
	/// Must be HTTPS unless the host is loopback.
	pub const STRIPE_API_URL: &str = "STRIPE_API_URL";
	/// The exact `Authorization` header RevenueCat sends; enables
	/// `/webhooks/revenuecat`.
	pub const REVENUECAT_WEBHOOK_AUTHORIZATION: &str = "REVENUECAT_WEBHOOK_AUTHORIZATION";
	/// Store products that grant a plan, as `product=plan` pairs separated by
	/// commas. A product not listed grants nothing; without the setting the
	/// RevenueCat webhook is unavailable.
	pub const REVENUECAT_PRODUCT_PLANS: &str = "REVENUECAT_PRODUCT_PLANS";
	/// `true` lets sandbox store purchases grant a plan. Testing deployments
	/// only; unset, sandbox purchases grant nothing.
	pub const REVENUECAT_ALLOW_SANDBOX: &str = "REVENUECAT_ALLOW_SANDBOX";
	/// Base58 64-byte keypair that pulls Solana subscription payments.
	pub const SOLANA_COLLECTOR_SECRET_KEY: &str = "SOLANA_COLLECTOR_SECRET_KEY";
	/// Solana JSON-RPC endpoint for the billing rail. Must be HTTPS unless
	/// the host is loopback.
	pub const SOLANA_BILLING_RPC_URL: &str = "SOLANA_BILLING_RPC_URL";
	/// The subscriptions program plan account OpenBudget sells.
	pub const SOLANA_SUBSCRIPTION_PLAN_ADDRESS: &str = "SOLANA_SUBSCRIPTION_PLAN_ADDRESS";
	/// The USDC mint the plan charges in.
	pub const SOLANA_USDC_MINT: &str = "SOLANA_USDC_MINT";

	/// Every setting the Solana rail needs before anything runs.
	pub const SOLANA_ALL: [&str; 4] = [
		SOLANA_COLLECTOR_SECRET_KEY,
		SOLANA_BILLING_RPC_URL,
		SOLANA_SUBSCRIPTION_PLAN_ADDRESS,
		SOLANA_USDC_MINT,
	];
}

/// Where Stripe delivers webhooks, as the old server mounted it.
pub const STRIPE_WEBHOOK_PATH: &str = "/webhooks/stripe";
/// Where RevenueCat delivers webhooks, as the old server mounted it.
pub const REVENUECAT_WEBHOOK_PATH: &str = "/webhooks/revenuecat";

/// Webhook bodies are small JSON documents.
const MAX_WEBHOOK_BYTES: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckoutArgs {
	success_url: String,
	cancel_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckoutForPlanArgs {
	plan_id: String,
	success_url: String,
	cancel_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PortalArgs {
	return_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubscriberArgs {
	subscriber_address: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignedTransactionArgs {
	transaction_base64: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfirmSolanaArgs {
	subscriber_address: String,
	message: String,
	signature_base58: String,
}

/// Dispatches `POST /billing/{method}`. Every method needs a signed-in
/// person and acts only on their own rows.
///
/// # Errors
///
/// `AuthenticationRequiredException` without a session, the rail's errors,
/// or `NotFoundException` for an unknown method.
pub async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	match method {
		"getOffer" => {
			state.authenticate(headers).await?;
			Ok(encode_response(fmt, &offer::offer(state)))
		}
		"getEntitlement" => {
			let user_id = state.authenticate(headers).await?;
			let entitlement = active_for(&state.db, user_id, Utc::now()).await?;
			Ok(encode_response(
				fmt,
				&entitlement.as_ref().map(EntitlementView::from),
			))
		}
		"createStripeCheckout" => {
			let user_id = state.authenticate(headers).await?;
			let args: CheckoutArgs = decode_body(headers, body)?;
			let url = checkout(state, user_id, PLUS_PLAN_ID, None, &args.success_url, &args.cancel_url)
				.await?;
			Ok(encode_response(fmt, &url))
		}
		"createStripeCheckoutForPlan" => {
			let user_id = state.authenticate(headers).await?;
			let args: CheckoutForPlanArgs = decode_body(headers, body)?;
			if !is_known_plan(&args.plan_id) {
				return Err(ApiError::validation(format!(
					"Unknown plan: {}",
					args.plan_id
				)));
			}
			let url = checkout(
				state,
				user_id,
				&args.plan_id,
				Some(&args.plan_id),
				&args.success_url,
				&args.cancel_url,
			)
			.await?;
			Ok(encode_response(fmt, &url))
		}
		"createStripePortal" => {
			let user_id = state.authenticate(headers).await?;
			let args: PortalArgs = decode_body(headers, body)?;
			require_return_url(state, &args.return_url)?;
			let secret_key = require_setting(state, settings::STRIPE_SECRET_KEY)?;
			require_setting(state, settings::STRIPE_WEBHOOK_SECRET)?;
			let customer = StripeCustomer::query()
				.filter(|t| t.user_id.eq(user_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("No Stripe customer for this user"))?;
			let url = stripe_client(state)?
				.create_portal_session(&secret_key, &customer.customer_id, &args.return_url)
				.await?;
			Ok(encode_response(fmt, &url))
		}
		"getSolanaPlan" => {
			state.authenticate(headers).await?;
			Ok(encode_response(fmt, &solana::plan_view(state)?))
		}
		"prepareSolanaSubscription" => {
			let user_id = state.authenticate(headers).await?;
			let args: SubscriberArgs = decode_body(headers, body)?;
			let view = solana::service(state)?
				.prepare_subscription(&state.db, user_id, &args.subscriber_address, Utc::now())
				.await?;
			Ok(encode_response(fmt, &view))
		}
		"prepareSolanaCancellation" => {
			let user_id = state.authenticate(headers).await?;
			let view = solana::service(state)?
				.prepare_cancellation(&state.db, user_id)
				.await?;
			Ok(encode_response(fmt, &view))
		}
		"submitSolanaTransaction" => {
			state.authenticate(headers).await?;
			let args: SignedTransactionArgs = decode_body(headers, body)?;
			solana::service(state)?.submit(&args.transaction_base64).await?;
			Ok(encode_response(fmt, &()))
		}
		"confirmSolanaCancellation" => {
			let user_id = state.authenticate(headers).await?;
			let entitlement = solana::service(state)?
				.confirm_cancellation(&state.db, user_id)
				.await?;
			Ok(encode_response(fmt, &EntitlementView::from(&entitlement)))
		}
		"solanaSubscriptionChallenge" => {
			let user_id = state.authenticate(headers).await?;
			let args: SubscriberArgs = decode_body(headers, body)?;
			let message = solana::service(state)?
				.create_challenge(&state.db, user_id, &args.subscriber_address, Utc::now())
				.await?;
			Ok(encode_response(fmt, &message))
		}
		"confirmSolanaSubscription" => {
			let user_id = state.authenticate(headers).await?;
			let args: ConfirmSolanaArgs = decode_body(headers, body)?;
			let entitlement = solana::service(state)?
				.confirm_subscription(
					&state.db,
					user_id,
					&args.subscriber_address,
					&args.message,
					&args.signature_base58,
					Utc::now(),
				)
				.await?;
			Ok(encode_response(fmt, &EntitlementView::from(&entitlement)))
		}
		_ => Err(ApiError::not_found(format!(
			"Unknown endpoint: /billing/{method}"
		))),
	}
}

/// Reads a required setting, failing closed when it is missing.
fn require_setting(state: &BackendState, name: &str) -> Result<String, ApiError> {
	state
		.secret(name)
		.ok_or_else(|| errors::rail_unavailable(format!("{name} is not configured")))
}

/// The Stripe API URL, or `None` when it is not HTTPS (plain HTTP is
/// accepted only for a loopback mock).
fn stripe_client_url(state: &BackendState) -> Option<String> {
	let base = state
		.secret(settings::STRIPE_API_URL)
		.unwrap_or_else(|| stripe::STRIPE_API_URL.to_owned());
	urls::is_secure_endpoint(&base).then_some(base)
}

/// The Stripe client, refusing an API URL that is not HTTPS (plain HTTP is
/// accepted only for a loopback mock).
fn stripe_client(state: &BackendState) -> Result<stripe::StripeClient, ApiError> {
	let base = state
		.secret(settings::STRIPE_API_URL)
		.unwrap_or_else(|| stripe::STRIPE_API_URL.to_owned());
	if !urls::is_secure_endpoint(&base) {
		return Err(errors::rail_unavailable(format!(
			"{} must be an https URL",
			settings::STRIPE_API_URL
		)));
	}
	Ok(stripe::StripeClient::new(&base))
}

/// Refuses a return URL that is not on this app's own origin, so a checkout
/// or the billing portal can only send people back into OpenBudget.
fn require_return_url(state: &BackendState, url: &str) -> Result<(), ApiError> {
	if urls::is_on_origin(url, &state.public_origin) {
		Ok(())
	} else {
		Err(ApiError::validation(
			"The return URL must be on this app's own address",
		))
	}
}

/// The webhook's view of the Stripe settings.
fn stripe_webhook_config(state: &BackendState) -> stripe::WebhookConfig {
	stripe::WebhookConfig {
		secret: state.secret(settings::STRIPE_WEBHOOK_SECRET),
		prices: stripe::Prices {
			plus: state.secret(settings::STRIPE_PRICE_ID),
			private: state.secret(settings::STRIPE_PRIVATE_PRICE_ID),
		},
		secret_key: state.secret(settings::STRIPE_SECRET_KEY),
		api_url: stripe_client_url(state),
	}
}

/// The account's Stripe customer, created and bound to the account before
/// its first checkout so every later event can be checked against it.
async fn bound_customer(
	state: &BackendState,
	client: &stripe::StripeClient,
	secret_key: &str,
	user_id: Id<AuthAccount>,
) -> Result<String, ApiError> {
	if let Some(customer) = StripeCustomer::query()
		.filter(|t| t.user_id.eq(user_id))
		.first(&state.db)
		.await?
	{
		return Ok(customer.customer_id);
	}
	let customer_id = client.create_customer(secret_key, &user_id.to_string()).await?;
	let inserted = NewStripeCustomer {
		user_id,
		customer_id: customer_id.clone(),
	}
	.insert(&state.db)
	.await;
	match inserted {
		Ok(_) => Ok(customer_id),
		// A concurrent checkout bound the same idempotent customer first.
		Err(openbudget_db::DbError::Conflict { .. }) => StripeCustomer::query()
			.filter(|t| t.user_id.eq(user_id))
			.first(&state.db)
			.await?
			.filter(|customer| customer.customer_id == customer_id)
			.map(|customer| customer.customer_id)
			.ok_or_else(|| errors::provider_failed("stripe", "customer binding")),
		Err(error) => Err(error.into()),
	}
}

/// Creates a Checkout session for `price_plan`'s price. `metadata_plan` is
/// sent as subscription metadata; the old plan-less method sent none.
///
/// Refuses before contacting Stripe unless every setting needed to record
/// the payment is present, and only returns people to this app's origin.
async fn checkout(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	price_plan: &str,
	metadata_plan: Option<&str>,
	success_url: &str,
	cancel_url: &str,
) -> Result<String, ApiError> {
	require_return_url(state, success_url)?;
	require_return_url(state, cancel_url)?;
	let secret_key = require_setting(state, settings::STRIPE_SECRET_KEY)?;
	// Without the webhook secret a payment could be taken and never recorded.
	require_setting(state, settings::STRIPE_WEBHOOK_SECRET)?;
	let price_id = require_setting(
		state,
		if price_plan == PRIVATE_PLAN_ID {
			settings::STRIPE_PRIVATE_PRICE_ID
		} else {
			settings::STRIPE_PRICE_ID
		},
	)?;
	let client = stripe_client(state)?;
	let customer_id = bound_customer(state, &client, &secret_key, user_id).await?;
	let user = user_id.to_string();
	let session = client
		.create_checkout_session(
			&secret_key,
			&stripe::CheckoutRequest {
				price_id: &price_id,
				user_id: &user,
				success_url,
				cancel_url,
				customer_id: Some(&customer_id),
				plan_id: metadata_plan,
			},
		)
		.await?;
	NewStripeCheckout {
		session_id: session.id,
		user_id,
		customer_id,
		plan_id: price_plan.to_owned(),
	}
	.insert(&state.db)
	.await?;
	Ok(session.url)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
	headers.get(name).and_then(|value| value.to_str().ok())
}

fn webhook_response(result: Result<stripe::WebhookResult, ApiError>) -> Response {
	match result {
		Ok((status, body)) => (
			StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
			body,
		)
			.into_response(),
		Err(error) => error.into_response(),
	}
}

async fn stripe_webhook(state: &BackendState, headers: &HeaderMap, body: &Bytes) -> Response {
	let Ok(raw) = std::str::from_utf8(body) else {
		return (StatusCode::BAD_REQUEST, "invalid payload").into_response();
	};
	let config = stripe_webhook_config(state);
	webhook_response(
		stripe::handle_webhook(
			&state.db,
			&config,
			raw,
			header(headers, "stripe-signature"),
			Utc::now(),
		)
		.await,
	)
}

async fn revenuecat_webhook(state: &BackendState, headers: &HeaderMap, body: &Bytes) -> Response {
	let Ok(raw) = std::str::from_utf8(body) else {
		return (StatusCode::BAD_REQUEST, "invalid payload").into_response();
	};
	let expected = state.secret(settings::REVENUECAT_WEBHOOK_AUTHORIZATION);
	let config = revenuecat::RevenueCatConfig::from_settings(
		state.secret(settings::REVENUECAT_PRODUCT_PLANS).as_deref(),
		state.secret(settings::REVENUECAT_ALLOW_SANDBOX).as_deref(),
	);
	webhook_response(
		revenuecat::handle_webhook(
			&state.db,
			expected.as_deref(),
			config.as_ref(),
			raw,
			header(headers, "authorization"),
		)
		.await,
	)
}

/// Mounts the provider webhooks at the paths the old server used.
pub fn router<S: Clone + Send + Sync + 'static>(state: BackendState) -> Router<S> {
	let stripe_state = state.clone();
	let revenuecat_state = state;
	Router::new()
		.route(
			STRIPE_WEBHOOK_PATH,
			post(move |headers: HeaderMap, body: Bytes| {
				let state = stripe_state.clone();
				async move { stripe_webhook(&state, &headers, &body).await }
			}),
		)
		.route(
			REVENUECAT_WEBHOOK_PATH,
			post(move |headers: HeaderMap, body: Bytes| {
				let state = revenuecat_state.clone();
				async move { revenuecat_webhook(&state, &headers, &body).await }
			}),
		)
		.layer(DefaultBodyLimit::max(MAX_WEBHOOK_BYTES))
}

/// How often due Solana subscriptions are charged.
const COLLECTOR_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Starts the hourly Solana collector when every Solana setting is present
/// and usable, and returns whether it started. A deployment without the
/// Solana rail starts nothing. See [`crate::background::spawn`].
pub fn spawn_background(state: &BackendState) -> bool {
	if settings::SOLANA_ALL
		.iter()
		.any(|name| state.secret(name).is_none())
	{
		crate::background::off("solana-billing-collector", "the Solana settings are missing");
		return false;
	}
	let Ok(chain) = solana::rpc_chain(state) else {
		crate::background::off("solana-billing-collector", "the Solana settings are invalid");
		return false;
	};
	let (Some(plan), Some(mint)) = (
		state.secret(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS),
		state.secret(settings::SOLANA_USDC_MINT),
	) else {
		return false;
	};
	let chain = std::sync::Arc::new(chain);
	// Names this instance in the leases it takes on charges.
	let holder = format!("collector-{}", uuid::Uuid::new_v4());
	crate::background::start(
		state,
		crate::background::Job::new(
			"solana-billing-collector",
			COLLECTOR_INTERVAL,
			std::time::Duration::from_secs(30 * 60),
			move |state, now| {
				let (chain, plan, mint, holder) =
					(chain.clone(), plan.clone(), mint.clone(), holder.clone());
				async move {
					let report =
						solana::collector::run(&state.db, chain.as_ref(), &plan, &mint, &holder, now)
							.await
							.map_err(|_| "collection stopped")?;
					Ok(crate::background::Report {
						done: report.collected,
						skipped: report.processed.saturating_sub(report.collected + report.failed),
						failed: report.failed,
					})
				}
			},
		),
	);
	true
}
