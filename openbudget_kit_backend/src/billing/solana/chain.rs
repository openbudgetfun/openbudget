//! The on-chain operations the Solana billing rail needs, behind a trait so
//! no test touches a live RPC.

use async_trait::async_trait;

/// The decoded state of one on-chain subscription delegation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionSnapshot {
	pub subscription_address: String,
	pub plan_address: String,
	pub subscriber_address: String,
	/// The plan is active, uses the configured mint, has the delegation's
	/// terms and has not ended.
	pub plan_active: bool,
	/// The delegation has not expired.
	pub subscription_active: bool,
	pub amount_base_units: u64,
	pub period_seconds: i64,
}

/// One period's charge, pulled by the collector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferRequest {
	pub subscription_address: String,
	pub plan_address: String,
	pub subscriber_address: String,
	pub mint_address: String,
	pub amount_base_units: u64,
}

/// Why a chain call did not finish. Never carries an RPC body or a key.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("solana chain call failed: {0}")]
pub struct ChainError(pub String);

/// Reads subscriptions and charges them.
#[async_trait]
pub trait SolanaBillingChain: Send + Sync {
	/// Fetches and decodes the subscription delegation at
	/// `subscription_address`, or `None` when there is none.
	async fn fetch_subscription(
		&self,
		subscription_address: &str,
	) -> Result<Option<SubscriptionSnapshot>, ChainError>;

	/// Charges one subscription period and waits for confirmation.
	async fn transfer_subscription(&self, request: &TransferRequest) -> Result<(), ChainError>;
}

#[cfg(test)]
pub(crate) mod fake {
	use std::collections::HashMap;
	use std::sync::Mutex;

	use super::*;

	/// An in-memory subscriptions chain, as `fake_solana_billing_chain.dart`.
	#[derive(Default)]
	pub(crate) struct FakeChain {
		pub(crate) subscriptions: Mutex<HashMap<String, SubscriptionSnapshot>>,
		pub(crate) transfers: Mutex<Vec<TransferRequest>>,
		pub(crate) transfer_error: Mutex<Option<String>>,
		pub(crate) fetch_count: Mutex<usize>,
	}

	impl FakeChain {
		pub(crate) fn with(snapshot: SubscriptionSnapshot) -> Self {
			let chain = Self::default();
			chain
				.subscriptions
				.lock()
				.unwrap()
				.insert(snapshot.subscription_address.clone(), snapshot);
			chain
		}

		pub(crate) fn failing(self, error: &str) -> Self {
			*self.transfer_error.lock().unwrap() = Some(error.to_owned());
			self
		}

		pub(crate) fn transfers(&self) -> Vec<TransferRequest> {
			self.transfers.lock().unwrap().clone()
		}
	}

	#[async_trait]
	impl SolanaBillingChain for FakeChain {
		async fn fetch_subscription(
			&self,
			subscription_address: &str,
		) -> Result<Option<SubscriptionSnapshot>, ChainError> {
			*self.fetch_count.lock().unwrap() += 1;
			Ok(self
				.subscriptions
				.lock()
				.unwrap()
				.get(subscription_address)
				.cloned())
		}

		async fn transfer_subscription(&self, request: &TransferRequest) -> Result<(), ChainError> {
			self.transfers.lock().unwrap().push(request.clone());
			match self.transfer_error.lock().unwrap().clone() {
				Some(error) => Err(ChainError(error)),
				None => Ok(()),
			}
		}
	}
}
