//! The on-chain operations the Solana billing rail needs, behind a trait so
//! no test touches a live RPC.
//!
//! A charge happens in two steps so the caller can store the signed
//! transaction before anything is sent: [`SolanaBillingChain::prepare_transfer`]
//! signs one period's transfer, and [`SolanaBillingChain::send_transfer`]
//! submits exactly those bytes. Resubmitting the same signed bytes can never
//! charge twice, because the chain accepts one transaction per signature.
//! When an outcome is uncertain, [`SolanaBillingChain::transfer_status`] looks
//! the stored signature up.

use async_trait::async_trait;
use solana_kit_core::Address;
use solana_kit_core::Hash;
use solana_kit_core::transaction::Transaction;

use super::accounts::WalletAccounts;

/// The decoded state of one on-chain subscription delegation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionSnapshot {
	pub subscription_address: String,
	pub plan_address: String,
	pub subscriber_address: String,
	/// The plan is active, uses the configured mint, has the delegation's
	/// terms and has not ended.
	pub plan_active: bool,
	/// The subscriber has not cancelled it.
	pub subscription_active: bool,
	/// The program would let one more payment through now. It allows one per
	/// period, counted from when the wallet subscribed.
	pub period_open: bool,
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

/// A signed transfer, ready to submit and to store before submission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedTransfer {
	/// The transaction's signature in base58: its identity on chain.
	pub signature: String,
	/// The signed wire transaction in base64.
	pub transaction_base64: String,
	/// The last block height at which the transaction can still land.
	pub last_valid_block_height: u64,
}

/// A recent blockhash and the last block height it is valid at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blockhash {
	pub hash: Hash,
	pub last_valid_block_height: u64,
}

/// What the chain says about a signed transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferStatus {
	/// The transfer landed without error at confirmed commitment or better.
	Confirmed,
	/// The transfer can never succeed: it landed with an error, or its
	/// blockhash expired without it landing.
	Failed,
	/// Not landed yet, and it still could.
	Pending,
}

/// Why a chain call did not finish. The outcome of anything it was doing is
/// unknown. Never carries an RPC body or a key.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("solana chain call failed: {0}")]
pub struct ChainError(pub String);

/// Reads subscriptions, submits what wallets approve, and charges them.
#[async_trait]
pub trait SolanaBillingChain: Send + Sync {
	/// Fetches and decodes the subscription delegation at
	/// `subscription_address`, or `None` when there is none.
	async fn fetch_subscription(
		&self,
		subscription_address: &str,
	) -> Result<Option<SubscriptionSnapshot>, ChainError>;

	/// Reads everything that decides what `wallet` has to approve.
	async fn wallet_accounts(&self, wallet: &Address) -> Result<WalletAccounts, ChainError>;

	/// A blockhash for a transaction a wallet is about to sign.
	async fn latest_blockhash(&self) -> Result<Blockhash, ChainError>;

	/// Submits a transaction a wallet signed and waits for its outcome.
	/// `Err` means the outcome is unknown.
	async fn send_signed(&self, transaction: &Transaction) -> Result<TransferStatus, ChainError>;

	/// The address that receives each period's charge and signs it.
	fn collector_address(&self) -> String;

	/// Signs one period's transfer without sending it.
	async fn prepare_transfer(&self, request: &TransferRequest) -> Result<PreparedTransfer, ChainError>;

	/// Submits the signed bytes and waits until the transfer is confirmed or
	/// can no longer land. `Err` means the outcome is unknown: the transfer
	/// may or may not have landed.
	async fn send_transfer(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError>;

	/// Looks the signed transfer up without submitting anything.
	async fn transfer_status(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError>;
}

#[cfg(test)]
pub(crate) mod fake {
	use std::collections::HashMap;
	use std::sync::Mutex;

	use super::*;

	/// How the fake answers a submission.
	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
	pub(crate) enum SendMode {
		/// Lands and confirms.
		Confirm,
		/// Fails on chain: nothing moves.
		Fail,
		/// Lands, then the confirmation wait times out.
		LandThenTimeout,
		/// Times out before landing; a later lookup reports it still pending.
		TimeoutBeforeLanding,
	}

	/// An in-memory subscriptions chain, as `fake_solana_billing_chain.dart`,
	/// extended to model uncertain submissions.
	pub(crate) struct FakeChain {
		pub(crate) subscriptions: Mutex<HashMap<String, SubscriptionSnapshot>>,
		/// What `wallet_accounts` answers for every wallet.
		pub(crate) accounts: Mutex<WalletAccounts>,
		/// The signature of every wallet transaction submitted.
		pub(crate) approvals: Mutex<Vec<String>>,
		/// Every signed transaction, by signature.
		pub(crate) prepared: Mutex<Vec<(String, TransferRequest)>>,
		/// Transfers that moved money, by signature. A signature lands once.
		pub(crate) landed: Mutex<Vec<(String, TransferRequest)>>,
		pub(crate) send_mode: Mutex<SendMode>,
		pub(crate) prepare_error: Mutex<Option<String>>,
		pub(crate) fetch_error: Mutex<Option<String>>,
		pub(crate) status_error: Mutex<Option<String>>,
		pub(crate) fetch_count: Mutex<usize>,
		pub(crate) send_count: Mutex<usize>,
		pub(crate) status_count: Mutex<usize>,
		/// Pending signatures the next lookup reports as expired.
		pub(crate) expire_pending: Mutex<bool>,
	}

	impl Default for FakeChain {
		fn default() -> Self {
			Self {
				subscriptions: Mutex::default(),
				accounts: Mutex::default(),
				approvals: Mutex::default(),
				prepared: Mutex::default(),
				landed: Mutex::default(),
				send_mode: Mutex::new(SendMode::Confirm),
				prepare_error: Mutex::default(),
				fetch_error: Mutex::default(),
				status_error: Mutex::default(),
				fetch_count: Mutex::default(),
				send_count: Mutex::default(),
				status_count: Mutex::default(),
				expire_pending: Mutex::default(),
			}
		}
	}

	pub(crate) const COLLECTOR: &str = "Co11ector1111111111111111111111111111111111";

	impl FakeChain {
		pub(crate) fn with(snapshot: SubscriptionSnapshot) -> Self {
			let chain = Self::default();
			chain.add(snapshot);
			chain
		}

		pub(crate) fn add(&self, snapshot: SubscriptionSnapshot) {
			self.subscriptions
				.lock()
				.unwrap()
				.insert(snapshot.subscription_address.clone(), snapshot);
		}

		/// Every submission fails on chain.
		pub(crate) fn failing(self, _reason: &str) -> Self {
			self.set_mode(SendMode::Fail);
			self
		}

		pub(crate) fn set_mode(&self, mode: SendMode) {
			*self.send_mode.lock().unwrap() = mode;
		}

		/// Transfers that moved money.
		pub(crate) fn transfers(&self) -> Vec<TransferRequest> {
			self.landed
				.lock()
				.unwrap()
				.iter()
				.map(|(_, request)| request.clone())
				.collect()
		}

		pub(crate) fn prepared_count(&self) -> usize {
			self.prepared.lock().unwrap().len()
		}

		fn landed(&self, signature: &str) -> bool {
			self.landed
				.lock()
				.unwrap()
				.iter()
				.any(|(landed, _)| landed == signature)
		}

		fn land(&self, signature: &str) {
			if self.landed(signature) {
				return;
			}
			let request = self
				.prepared
				.lock()
				.unwrap()
				.iter()
				.find(|(prepared, _)| prepared == signature)
				.map(|(_, request)| request.clone())
				.expect("only prepared transfers are sent");
			self.landed
				.lock()
				.unwrap()
				.push((signature.to_owned(), request));
		}
	}

	#[async_trait]
	impl SolanaBillingChain for FakeChain {
		async fn fetch_subscription(
			&self,
			subscription_address: &str,
		) -> Result<Option<SubscriptionSnapshot>, ChainError> {
			*self.fetch_count.lock().unwrap() += 1;
			tokio::task::yield_now().await;
			if let Some(error) = self.fetch_error.lock().unwrap().clone() {
				return Err(ChainError(error));
			}
			Ok(self
				.subscriptions
				.lock()
				.unwrap()
				.get(subscription_address)
				.cloned())
		}

		async fn wallet_accounts(&self, _wallet: &Address) -> Result<WalletAccounts, ChainError> {
			if let Some(error) = self.fetch_error.lock().unwrap().clone() {
				return Err(ChainError(error));
			}
			Ok(self.accounts.lock().unwrap().clone())
		}

		async fn latest_blockhash(&self) -> Result<Blockhash, ChainError> {
			Ok(Blockhash {
				hash: Hash::from_bytes([7; 32]),
				last_valid_block_height: 1_000,
			})
		}

		async fn send_signed(&self, transaction: &Transaction) -> Result<TransferStatus, ChainError> {
			let signature = transaction.signatures()[0].expect("a signed transaction");
			self.approvals.lock().unwrap().push(signature.to_string());
			match *self.send_mode.lock().unwrap() {
				SendMode::Confirm => Ok(TransferStatus::Confirmed),
				SendMode::Fail => Ok(TransferStatus::Failed),
				SendMode::LandThenTimeout | SendMode::TimeoutBeforeLanding => {
					Err(ChainError("confirmation timed out".into()))
				}
			}
		}

		fn collector_address(&self) -> String {
			COLLECTOR.to_owned()
		}

		async fn prepare_transfer(&self, request: &TransferRequest) -> Result<PreparedTransfer, ChainError> {
			// Let concurrent callers interleave, as a real RPC round trip would.
			tokio::task::yield_now().await;
			if let Some(error) = self.prepare_error.lock().unwrap().clone() {
				return Err(ChainError(error));
			}
			let mut prepared = self.prepared.lock().unwrap();
			let signature = format!("sig{}", prepared.len() + 1);
			prepared.push((signature.clone(), request.clone()));
			Ok(PreparedTransfer {
				transaction_base64: format!("tx-{signature}"),
				signature,
				last_valid_block_height: 1_000,
			})
		}

		async fn send_transfer(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
			*self.send_count.lock().unwrap() += 1;
			tokio::task::yield_now().await;
			match *self.send_mode.lock().unwrap() {
				SendMode::Confirm => {
					self.land(&prepared.signature);
					Ok(TransferStatus::Confirmed)
				}
				SendMode::Fail => Ok(TransferStatus::Failed),
				SendMode::LandThenTimeout => {
					self.land(&prepared.signature);
					Err(ChainError("confirmation timed out".into()))
				}
				SendMode::TimeoutBeforeLanding => Err(ChainError("unreachable".into())),
			}
		}

		async fn transfer_status(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
			*self.status_count.lock().unwrap() += 1;
			if let Some(error) = self.status_error.lock().unwrap().clone() {
				return Err(ChainError(error));
			}
			if self.landed(&prepared.signature) {
				return Ok(TransferStatus::Confirmed);
			}
			if *self.expire_pending.lock().unwrap() {
				return Ok(TransferStatus::Failed);
			}
			Ok(TransferStatus::Pending)
		}
	}
}
