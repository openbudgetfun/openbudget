//! The Solana USDC rail: a subscriber delegates a monthly USDC allowance to
//! the subscriptions program, proves they own the wallet by signing a
//! one-time message, and the server pulls each period's charge.

pub mod address;
pub mod chain;
pub mod collector;
pub mod rpc_chain;
pub mod service;

use std::sync::Arc;

pub use chain::ChainError;
pub use chain::SolanaBillingChain;
pub use chain::SubscriptionSnapshot;
pub use chain::TransferRequest;
pub use collector::CollectionReport;
pub use service::SolanaBillingService;
pub use service::SolanaPlanView;

use super::errors;
use super::settings;
use crate::BackendState;
use crate::api::codec::ApiError;

/// Reads a required Solana setting, failing closed when it is missing.
fn require(state: &BackendState, name: &str) -> Result<String, ApiError> {
	state
		.secret(name)
		.ok_or_else(|| errors::rail_unavailable(format!("{name} is not configured")))
}

/// The plan view for the configured plan and mint.
///
/// # Errors
///
/// `BillingRailUnavailableException` when the plan or mint is unset or bad.
pub fn plan_view(state: &BackendState) -> Result<SolanaPlanView, ApiError> {
	service::plan_view(
		&require(state, settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS)?,
		&require(state, settings::SOLANA_USDC_MINT)?,
	)
}

/// The configured JSON-RPC chain. Every Solana setting must be present.
///
/// # Errors
///
/// `BillingRailUnavailableException` when one is unset or unusable.
pub fn rpc_chain(state: &BackendState) -> Result<rpc_chain::RpcBillingChain, ApiError> {
	let rpc_url = require(state, settings::SOLANA_BILLING_RPC_URL)?;
	let collector = require(state, settings::SOLANA_COLLECTOR_SECRET_KEY)?;
	let plan = require(state, settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS)?;
	let mint = require(state, settings::SOLANA_USDC_MINT)?;
	rpc_chain::RpcBillingChain::new(&rpc_url, &collector, &plan, &mint).ok_or_else(|| {
		errors::rail_unavailable(format!(
			"{} or a Solana address is invalid",
			settings::SOLANA_COLLECTOR_SECRET_KEY
		))
	})
}

/// The service for the configured plan, reading the chain over JSON-RPC.
///
/// # Errors
///
/// `BillingRailUnavailableException` when the rail is not fully configured.
pub fn service(state: &BackendState) -> Result<SolanaBillingService, ApiError> {
	let chain = rpc_chain(state)?;
	SolanaBillingService::new(
		Arc::new(chain),
		&require(state, settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS)?,
		&require(state, settings::SOLANA_USDC_MINT)?,
	)
}
