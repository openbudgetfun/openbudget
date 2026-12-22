//! Reads the Solana subscriptions program over JSON-RPC, submits the
//! collector's transfers signed with the configured keypair, and submits
//! the transactions wallets have signed.

use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::Utc;
use serde_json::Value;
use serde_json::json;
use solana_kit_associated_token_account::AssociatedTokenInstruction;
use solana_kit_associated_token_account::CreateAccounts;
use solana_kit_associated_token_account::SYSTEM_PROGRAM;
use solana_kit_associated_token_account::TOKEN_PROGRAM;
use solana_kit_core::Hash;
use solana_kit_core::Signature;
use solana_kit_core::crypto::Keypair;
use solana_kit_core::transaction::Transaction;
use solana_kit_subscriptions::CreatePlan;
use solana_kit_subscriptions::CreatePlanAccounts;
use solana_kit_subscriptions::PROGRAM;
use solana_kit_subscriptions::Plan;
use solana_kit_subscriptions::PlanData;
use solana_kit_subscriptions::PlanTerms;
use solana_kit_subscriptions::SubscriptionDelegation;
use solana_kit_subscriptions::TransferData;
use solana_kit_subscriptions::TransferSubscription;
use solana_kit_subscriptions::TransferSubscriptionAccounts;

use super::accounts;
use super::accounts::LIMITS;
use super::accounts::WalletAccounts;
use super::address;
use super::address::Address;
use super::approval;
use super::chain::Blockhash;
use super::chain::ChainError;
use super::chain::PreparedTransfer;
use super::chain::SolanaBillingChain;
use super::chain::SubscriptionSnapshot;
use super::chain::TransferRequest;
use super::chain::TransferStatus;
use crate::billing::plan::solana as terms;

/// How the program writes an unused address slot.
const NOBODY: Address = Address::from_bytes([0; 32]);

/// Builds the snapshot the billing service compares, from decoded accounts.
pub(crate) fn snapshot(
	subscription: Address,
	delegation: &SubscriptionDelegation,
	plan_address: Address,
	plan: Option<&Plan>,
	usdc_mint: Address,
	now_seconds: i64,
) -> SubscriptionSnapshot {
	let plan_active = plan.is_some_and(|plan| {
		approval::sells_plus(plan, &usdc_mint, now_seconds) && plan.data.terms == delegation.terms
	});
	SubscriptionSnapshot {
		subscription_address: subscription.to_string(),
		plan_address: plan_address.to_string(),
		subscriber_address: delegation.header.delegator.to_string(),
		plan_active,
		subscription_active: delegation.expires_at_ts == 0,
		period_open: approval::period_open(delegation, now_seconds),
		amount_base_units: delegation.terms.amount,
		period_seconds: solana_kit_subscriptions::period_seconds(delegation.terms.period_hours)
			.unwrap_or(i64::MAX),
	}
}

/// The signed transaction that creates the collector's token account when
/// needed and pulls one period.
pub(crate) fn transfer_transaction(
	collector: &Keypair,
	request: &TransferRequest,
	blockhash: Blockhash,
) -> Result<Transaction, ChainError> {
	let invalid = || ChainError("invalid address".into());
	let subscription = address::parse(&request.subscription_address).ok_or_else(invalid)?;
	let plan = address::parse(&request.plan_address).ok_or_else(invalid)?;
	let subscriber = address::parse(&request.subscriber_address).ok_or_else(invalid)?;
	let mint = address::parse(&request.mint_address).ok_or_else(invalid)?;
	let payer = collector.address();
	let derive = || ChainError("no derived address".into());
	let receiver = address::token_account(&payer, &mint).ok_or_else(derive)?;

	let create_receiver = AssociatedTokenInstruction::CreateIdempotent(CreateAccounts {
		payer,
		associated_token: receiver,
		owner: payer,
		mint,
		system_program: SYSTEM_PROGRAM,
		token_program: TOKEN_PROGRAM,
	})
	.instruction(LIMITS)
	.map_err(|error| ChainError(format!("instruction not built: {error:?}")))?;
	let transfer = TransferSubscriptionAccounts {
		subscription_pda: subscription,
		plan_pda: plan,
		subscription_authority: address::authority(&subscriber, &mint).ok_or_else(derive)?,
		delegator_ata: address::token_account(&subscriber, &mint).ok_or_else(derive)?,
		receiver_ata: receiver,
		caller: payer,
		token_mint: mint,
		token_program: TOKEN_PROGRAM,
		event_authority: None,
		self_program: None,
	}
	.instruction(
		&TransferSubscription {
			transfer_data: TransferData {
				amount: request.amount_base_units,
				delegator: subscriber,
				mint,
			},
		},
		LIMITS,
	)
	.map_err(|error| ChainError(format!("instruction not built: {error:?}")))?;
	approval::transaction(payer, &[create_receiver, transfer], blockhash)?
		.sign(collector)
		.map_err(|error| ChainError(error.to_string()))
}

/// Parses the collector's base58 64-byte keypair.
pub(crate) fn collector_key(secret: &str) -> Option<Keypair> {
	// A keypair is 64 bytes, written like a signature.
	let bytes: Signature = secret.trim().parse().ok()?;
	Keypair::from_bytes(bytes.as_bytes()).ok()
}

/// The JSON-RPC chain used in production.
pub struct RpcBillingChain {
	http: reqwest::Client,
	rpc_url: String,
	plan: Address,
	usdc_mint: Address,
	collector: Keypair,
	next_id: AtomicU64,
	/// How often and how long a submission is polled for confirmation.
	poll_interval: Duration,
	poll_attempts: u32,
}

/// One validated JSON-RPC reply.
fn rpc_result(method: &str, id: u64, body: Value) -> Result<Value, ChainError> {
	let malformed = || ChainError(format!("{method} malformed reply"));
	let Value::Object(mut body) = body else {
		return Err(malformed());
	};
	if body.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
		return Err(malformed());
	}
	if body.get("id").and_then(Value::as_u64) != Some(id) {
		return Err(malformed());
	}
	if body.get("error").is_some_and(|error| !error.is_null()) {
		return Err(ChainError(format!("{method} refused")));
	}
	body.remove("result").ok_or_else(malformed)
}

/// One account as the node returned it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RawAccount {
	owner: Address,
	lamports: u64,
	data: Vec<u8>,
}

/// One account value from `method`: `None` when it does not exist.
fn account_from(method: &str, value: &Value) -> Result<Option<RawAccount>, ChainError> {
	let malformed = || ChainError(format!("{method} malformed reply"));
	if value.is_null() {
		return Ok(None);
	}
	let value = value.as_object().ok_or_else(malformed)?;
	let owner = value
		.get("owner")
		.and_then(Value::as_str)
		.and_then(address::parse)
		.ok_or_else(malformed)?;
	let lamports = value.get("lamports").and_then(Value::as_u64).ok_or_else(malformed)?;
	let data = value.get("data").and_then(Value::as_array).ok_or_else(malformed)?;
	if data.len() != 2 || data[1].as_str() != Some("base64") {
		return Err(malformed());
	}
	let data = data[0]
		.as_str()
		.and_then(|encoded| STANDARD.decode(encoded).ok())
		.ok_or_else(malformed)?;
	Ok(Some(RawAccount {
		owner,
		lamports,
		data,
	}))
}

/// The decoded account when it exists and `owner` is its program.
fn owned<T>(
	account: Option<&RawAccount>,
	owner: Address,
	decode: impl FnOnce(&[u8]) -> Option<T>,
) -> Option<T> {
	account
		.filter(|account| account.owner == owner)
		.and_then(|account| decode(&account.data))
}

/// What `getSignatureStatuses` says about one signature: `None` when the
/// chain has not seen it.
fn signature_status_from(result: &Value) -> Result<Option<TransferStatus>, ChainError> {
	let malformed = || ChainError("getSignatureStatuses malformed reply".into());
	let values = result
		.as_object()
		.and_then(|result| result.get("value"))
		.and_then(Value::as_array)
		.ok_or_else(malformed)?;
	let [status] = values.as_slice() else {
		return Err(malformed());
	};
	if status.is_null() {
		return Ok(None);
	}
	let status = status.as_object().ok_or_else(malformed)?;
	// Success is an explicit `"err": null`; a missing field is not success.
	let err = status.get("err").ok_or_else(malformed)?;
	if !err.is_null() {
		return Ok(Some(TransferStatus::Failed));
	}
	match status.get("confirmationStatus").and_then(Value::as_str) {
		Some("confirmed" | "finalized") => Ok(Some(TransferStatus::Confirmed)),
		Some("processed") | None => Ok(Some(TransferStatus::Pending)),
		Some(_) => Err(malformed()),
	}
}

/// The blockhash and its last valid block height from `getLatestBlockhash`.
fn blockhash_from(result: &Value) -> Result<Blockhash, ChainError> {
	let malformed = || ChainError("getLatestBlockhash malformed reply".into());
	let value = result
		.as_object()
		.and_then(|result| result.get("value"))
		.and_then(Value::as_object)
		.ok_or_else(malformed)?;
	let hash: Hash = value
		.get("blockhash")
		.and_then(Value::as_str)
		.and_then(|text| text.parse().ok())
		.ok_or_else(malformed)?;
	let last_valid_block_height = value
		.get("lastValidBlockHeight")
		.and_then(Value::as_u64)
		.ok_or_else(malformed)?;
	Ok(Blockhash {
		hash,
		last_valid_block_height,
	})
}

/// The number this collector gives its plan on the program.
const PLAN_ID: u64 = 1;

impl RpcBillingChain {
	/// Puts OpenBudget Plus on chain as a plan the collector owns, unless it
	/// is there already, and returns the plan's address for
	/// `SOLANA_SUBSCRIPTION_PLAN_ADDRESS`. The collector pays the deposit.
	///
	/// # Errors
	///
	/// When a setting is unusable, the chain cannot be reached, or the plan
	/// at that address sells something else.
	pub async fn create_plan(
		rpc_url: &str,
		collector_secret: &str,
		usdc_mint: &str,
	) -> Result<Address, ChainError> {
		let unusable = || ChainError("unusable RPC URL, collector key or mint".into());
		let collector = collector_key(collector_secret).ok_or_else(unusable)?.address();
		let plan = solana_kit_subscriptions::find_plan(collector, PLAN_ID)
			.map_err(|_| ChainError("no derived address".into()))?
			.address();
		let chain = Self::new(rpc_url, collector_secret, &plan.to_string(), usdc_mint)
			.ok_or_else(unusable)?;
		let mint = chain.usdc_mint;
		if chain.accounts([plan]).await?[0].is_none() {
			let create = CreatePlanAccounts {
				merchant: collector,
				plan_pda: plan,
				token_mint: mint,
				system_program: None,
				token_program: None,
				payer: None,
			}
			.instruction(
				&CreatePlan {
					plan_data: PlanData {
						plan_id: PLAN_ID,
						mint,
						terms: PlanTerms {
							amount: terms::AMOUNT_BASE_UNITS,
							period_hours: terms::PERIOD_HOURS,
							// The program writes its own clock here.
							created_at: 0,
						},
						end_ts: 0,
						// No listed destination or puller: only the owner may
						// pull, and only to accounts it names each time.
						destinations: vec![NOBODY; 4],
						pullers: vec![NOBODY; 4],
						metadata_uri: String::new(),
					},
				},
				LIMITS,
			)
			.map_err(|error| ChainError(format!("instruction not built: {error:?}")))?;
			let transaction =
				approval::transaction(collector, &[create], chain.latest_blockhash().await?)?
					.sign(&chain.collector)
					.map_err(|error| ChainError(error.to_string()))?;
			if chain.send_signed(&transaction).await? != TransferStatus::Confirmed {
				return Err(ChainError("the network refused the new plan".into()));
			}
		}
		let [account] = chain.accounts([plan]).await?;
		owned(account.as_ref(), PROGRAM, accounts::plan)
			.filter(|plan| approval::sells_plus(plan, &mint, Utc::now().timestamp()))
			.map(|_| plan)
			.ok_or_else(|| ChainError("the plan at this address sells something else".into()))
	}

	/// A chain reading `rpc_url`. Returns `None` when the URL is not HTTPS
	/// (plain HTTP is accepted only for a loopback host), or an address or
	/// the collector keypair is unusable.
	#[must_use]
	pub fn new(rpc_url: &str, collector_secret: &str, plan: &str, usdc_mint: &str) -> Option<Self> {
		if !crate::billing::urls::is_secure_endpoint(rpc_url) {
			return None;
		}
		Some(Self {
			http: reqwest::Client::builder()
				.timeout(Duration::from_secs(30))
				.build()
				.ok()?,
			rpc_url: rpc_url.to_owned(),
			plan: address::parse(plan)?,
			usdc_mint: address::parse(usdc_mint)?,
			collector: collector_key(collector_secret)?,
			next_id: AtomicU64::new(1),
			poll_interval: Duration::from_secs(1),
			poll_attempts: 90,
		})
	}

	#[cfg(test)]
	fn with_polling(mut self, interval: Duration, attempts: u32) -> Self {
		self.poll_interval = interval;
		self.poll_attempts = attempts;
		self
	}

	async fn call(&self, method: &str, params: Value) -> Result<Value, ChainError> {
		let id = self.next_id.fetch_add(1, Ordering::Relaxed);
		let response = self
			.http
			.post(&self.rpc_url)
			.json(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
			.send()
			.await
			.map_err(|_| ChainError(format!("{method} unreachable")))?;
		if !response.status().is_success() {
			return Err(ChainError(format!(
				"{method} status {}",
				response.status().as_u16()
			)));
		}
		let bytes = crate::provider_body::read(response)
			.await
			.map_err(|()| ChainError(format!("{method} invalid response")))?;
		let body: Value =
			serde_json::from_slice(&bytes).map_err(|_| ChainError(format!("{method} invalid response")))?;
		rpc_result(method, id, body)
	}

	/// The accounts at `addresses`, in order, all read at the same slot.
	async fn accounts<const N: usize>(
		&self,
		addresses: [Address; N],
	) -> Result<[Option<RawAccount>; N], ChainError> {
		const METHOD: &str = "getMultipleAccounts";
		let keys = addresses.map(|address| address.to_string());
		let result = self
			.call(
				METHOD,
				json!([keys.as_slice(), {"encoding": "base64", "commitment": "confirmed"}]),
			)
			.await?;
		let malformed = || ChainError(format!("{METHOD} malformed reply"));
		result
			.get("value")
			.and_then(Value::as_array)
			.ok_or_else(malformed)?
			.iter()
			.map(|value| account_from(METHOD, value))
			.collect::<Result<Vec<_>, _>>()?
			.try_into()
			.map_err(|_| malformed())
	}

	async fn signature_status(&self, signature: &str) -> Result<Option<TransferStatus>, ChainError> {
		let result = self
			.call(
				"getSignatureStatuses",
				json!([[signature], {"searchTransactionHistory": true}]),
			)
			.await?;
		signature_status_from(&result)
	}

	async fn block_height(&self) -> Result<u64, ChainError> {
		self.call("getBlockHeight", json!([{"commitment": "confirmed"}]))
			.await?
			.as_u64()
			.ok_or_else(|| ChainError("getBlockHeight malformed reply".into()))
	}

	/// The status, treating a signature the chain has not seen whose
	/// blockhash has expired as a definite failure: it can never land.
	async fn settled_status(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
		match self.signature_status(&prepared.signature).await? {
			Some(status) => Ok(status),
			None if self.block_height().await? > prepared.last_valid_block_height => {
				// Look once more: it may have landed just before expiry.
				Ok(self
					.signature_status(&prepared.signature)
					.await?
					.unwrap_or(TransferStatus::Failed))
			}
			None => Ok(TransferStatus::Pending),
		}
	}

	/// Submits the signed bytes and answers whether the node took them.
	/// `false` also covers a lost reply.
	async fn submit(&self, prepared: &PreparedTransfer) -> Result<bool, ChainError> {
		let sent = self
			.call(
				"sendTransaction",
				json!([prepared.transaction_base64, {"encoding": "base64", "preflightCommitment": "confirmed"}]),
			)
			.await;
		match sent {
			Ok(echoed) if echoed.as_str() == Some(prepared.signature.as_str()) => Ok(true),
			Ok(_) => Err(ChainError("sendTransaction answered another signature".into())),
			Err(_) => Ok(false),
		}
	}

	/// Polls until the transaction is confirmed or can no longer land.
	async fn wait_for(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
		for _ in 0..self.poll_attempts {
			tokio::time::sleep(self.poll_interval).await;
			match self.settled_status(prepared).await? {
				TransferStatus::Pending => {}
				settled => return Ok(settled),
			}
		}
		Err(ChainError("transaction not confirmed".into()))
	}
}

/// A signed transaction in the form it is stored and submitted.
fn prepared(
	transaction: &Transaction,
	last_valid_block_height: u64,
) -> Result<PreparedTransfer, ChainError> {
	let wire = transaction
		.encode(true)
		.map_err(|error| ChainError(error.to_string()))?;
	// The payer signs first, and that signature names the transaction.
	let signature = transaction
		.signatures()
		.first()
		.copied()
		.flatten()
		.ok_or_else(|| ChainError("unsigned transaction".into()))?;
	Ok(PreparedTransfer {
		signature: signature.to_string(),
		transaction_base64: STANDARD.encode(wire),
		last_valid_block_height,
	})
}

#[async_trait]
impl SolanaBillingChain for RpcBillingChain {
	async fn fetch_subscription(
		&self,
		subscription_address: &str,
	) -> Result<Option<SubscriptionSnapshot>, ChainError> {
		let Some(subscription) = address::parse(subscription_address) else {
			return Ok(None);
		};
		let [held, plan] = self.accounts([subscription, self.plan]).await?;
		let Some(delegation) = owned(held.as_ref(), PROGRAM, accounts::subscription) else {
			return Ok(None);
		};
		if address::subscription(&self.plan, &delegation.header.delegator) != Some(subscription) {
			return Ok(None);
		}
		let plan = owned(plan.as_ref(), PROGRAM, accounts::plan);
		Ok(Some(snapshot(
			subscription,
			&delegation,
			self.plan,
			plan.as_ref(),
			self.usdc_mint,
			Utc::now().timestamp(),
		)))
	}

	async fn wallet_accounts(&self, wallet: &Address) -> Result<WalletAccounts, ChainError> {
		let derive = || ChainError("no derived address".into());
		let [sol, usdc, authority, subscription, plan] = self
			.accounts([
				*wallet,
				address::token_account(wallet, &self.usdc_mint).ok_or_else(derive)?,
				address::authority(wallet, &self.usdc_mint).ok_or_else(derive)?,
				address::subscription(&self.plan, wallet).ok_or_else(derive)?,
				self.plan,
			])
			.await?;
		Ok(WalletAccounts {
			lamports: sol.map_or(0, |account| account.lamports),
			usdc: owned(usdc.as_ref(), TOKEN_PROGRAM, accounts::token),
			authority: owned(authority.as_ref(), PROGRAM, accounts::authority),
			subscription: owned(subscription.as_ref(), PROGRAM, accounts::subscription),
			plan: owned(plan.as_ref(), PROGRAM, accounts::plan),
		})
	}

	fn collector_address(&self) -> String {
		self.collector.address().to_string()
	}

	async fn latest_blockhash(&self) -> Result<Blockhash, ChainError> {
		let latest = self
			.call("getLatestBlockhash", json!([{"commitment": "confirmed"}]))
			.await?;
		blockhash_from(&latest)
	}

	async fn prepare_transfer(&self, request: &TransferRequest) -> Result<PreparedTransfer, ChainError> {
		let blockhash = self.latest_blockhash().await?;
		prepared(
			&transfer_transaction(&self.collector, request, blockhash)?,
			blockhash.last_valid_block_height,
		)
	}

	async fn send_signed(&self, transaction: &Transaction) -> Result<TransferStatus, ChainError> {
		// A wallet may have signed over a newer blockhash than it was given.
		// No blockhash known now outlives the latest one.
		let latest = self.latest_blockhash().await?;
		let prepared = prepared(transaction, latest.last_valid_block_height)?;
		if !self.submit(&prepared).await?
			&& self.signature_status(&prepared.signature).await?.is_none()
		{
			// A node runs a transaction before passing it on, so one it refused
			// went nowhere. The wallet can be asked again without risk: the
			// program refuses to subscribe the same wallet twice.
			return Ok(TransferStatus::Failed);
		}
		self.wait_for(&prepared).await
	}

	async fn send_transfer(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
		// A refusal or a lost reply says nothing certain about whether these
		// bytes reached a leader, so the signature is looked up either way.
		self.submit(prepared).await?;
		self.wait_for(prepared).await
	}

	async fn transfer_status(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
		self.settled_status(prepared).await
	}
}

#[cfg(test)]
mod tests {
	use solana_kit_core::codecs::Encoder;
	use solana_kit_subscriptions::Header;
	use solana_kit_subscriptions::PlanCodec;
	use solana_kit_subscriptions::SubscriptionDelegationCodec;

	use super::*;

	const USDC: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
	const DAY: i64 = 24 * 60 * 60;

	fn at(byte: u8) -> Address {
		Address::from_bytes([byte; 32])
	}

	fn terms() -> PlanTerms {
		PlanTerms {
			amount: 20_000_000,
			period_hours: 720,
			created_at: 1_700_000_000,
		}
	}

	fn delegation(started: i64, pulled: u64, expires: i64) -> SubscriptionDelegation {
		SubscriptionDelegation {
			header: Header {
				discriminator: 4,
				version: 1,
				bump: 254,
				delegator: at(4),
				delegatee: at(2),
				payer: at(4),
				init_id: 7,
			},
			terms: terms(),
			amount_pulled_in_period: pulled,
			current_period_start_ts: started,
			expires_at_ts: expires,
		}
	}

	fn plan(status: u8, mint: Address, end_ts: i64) -> Plan {
		Plan {
			discriminator: 1,
			owner: at(5),
			bump: 255,
			status,
			data: PlanData {
				plan_id: 42,
				mint,
				terms: terms(),
				end_ts,
				destinations: vec![NOBODY; 4],
				pullers: vec![NOBODY; 4],
				metadata_uri: String::new(),
			},
		}
	}

	#[test]
	fn a_snapshot_needs_an_active_plan_with_the_same_mint_and_terms() {
		let mint = at(6);
		let now = 1_800_000_000;
		let look = |held: &SubscriptionDelegation, plan: Option<&Plan>| {
			snapshot(at(1), held, at(2), plan, mint, now)
		};
		let held = delegation(now - DAY, 0, 0);
		let active = plan(1, mint, 0);
		let good = look(&held, Some(&active));
		assert!(good.plan_active && good.subscription_active && good.period_open);
		assert_eq!(good.subscriber_address, at(4).to_string());
		assert_eq!(good.amount_base_units, 20_000_000);
		assert_eq!(good.period_seconds, 30 * DAY);

		for wrong in [plan(0, mint, 0), plan(1, at(7), 0), plan(1, mint, now - 1)] {
			assert!(!look(&held, Some(&wrong)).plan_active);
		}
		assert!(!look(&held, None).plan_active);
		let mut recreated = active.clone();
		recreated.data.terms.created_at += 1;
		assert!(!look(&held, Some(&recreated)).plan_active);
	}

	#[test]
	fn a_cancelled_subscription_does_not_renew_even_before_it_ends() {
		let now = 1_800_000_000;
		let active = plan(1, at(6), 0);
		for expires in [now - 1, now + DAY] {
			let held = delegation(now - DAY, 0, expires);
			assert!(!snapshot(at(1), &held, at(2), Some(&active), at(6), now).subscription_active);
		}
	}

	#[test]
	fn a_period_opens_again_only_when_the_last_paid_one_is_over() {
		let started = 1_800_000_000;
		let paid = delegation(started, 20_000_000, 0);
		assert!(!approval::period_open(&paid, started + 30 * DAY - 1));
		assert!(approval::period_open(&paid, started + 30 * DAY));
		assert!(approval::period_open(&delegation(started, 0, 0), started + 1));
	}

	#[test]
	fn another_account_kind_is_not_decoded_as_a_subscription_or_plan() {
		let held = SubscriptionDelegationCodec.encode(&delegation(0, 0, 0), 4096).unwrap();
		assert_eq!(held.len(), 155);
		assert_eq!(accounts::subscription(&held), Some(delegation(0, 0, 0)));
		assert!(accounts::plan(&held).is_none());
		let sold = PlanCodec.encode(&plan(1, at(6), 0), 4096).unwrap();
		assert_eq!(sold.len(), 491);
		// The program stores the metadata address in a fixed 128 bytes.
		let mut read = accounts::plan(&sold).unwrap();
		assert_eq!(read.data.metadata_uri.trim_end_matches('\0'), "");
		read.data.metadata_uri.clear();
		assert_eq!(read, plan(1, at(6), 0));
		assert!(accounts::subscription(&sold).is_none());
		// Short data is refused; a field a later version appends is not.
		assert!(accounts::subscription(&held[..154]).is_none());
		assert!(accounts::subscription(&[held, vec![9; 8]].concat()).is_some());
		assert!(accounts::subscription(&[]).is_none());
	}

	#[test]
	fn the_transfer_is_signed_by_the_collector_and_names_every_account() {
		let collector = Keypair::from_seed(&[11; 32]);
		let subscriber = Keypair::from_seed(&[12; 32]).address();
		let mint = address::parse(USDC).unwrap();
		let request = TransferRequest {
			subscription_address: at(1).to_string(),
			plan_address: at(2).to_string(),
			subscriber_address: subscriber.to_string(),
			mint_address: USDC.into(),
			amount_base_units: 20_000_000,
		};
		let blockhash = Blockhash {
			hash: Hash::from_bytes([3; 32]),
			last_valid_block_height: 9,
		};
		let transaction = transfer_transaction(&collector, &request, blockhash).unwrap();
		transaction.verify().unwrap();
		let message = transaction.message();
		assert_eq!(message.signers(), [collector.address()]);
		assert_eq!(message.lifetime().token(), blockhash.hash);
		let [_, transfer] = message.instructions() else {
			panic!("the receiver's account, then the transfer");
		};
		let keys = message.static_accounts();
		assert_eq!(keys[usize::from(transfer.program_index())], PROGRAM);
		let named: Vec<Address> = transfer.accounts().iter().map(|&index| keys[usize::from(index)]).collect();
		assert_eq!(
			named,
			[
				at(1),
				at(2),
				address::authority(&subscriber, &mint).unwrap(),
				address::token_account(&subscriber, &mint).unwrap(),
				address::token_account(&collector.address(), &mint).unwrap(),
				collector.address(),
				mint,
				TOKEN_PROGRAM,
				solana_kit_subscriptions::find_event_authority().unwrap().address(),
				PROGRAM,
			]
		);
		let mut data = vec![10];
		data.extend_from_slice(&20_000_000u64.to_le_bytes());
		data.extend_from_slice(subscriber.as_bytes());
		data.extend_from_slice(mint.as_bytes());
		assert_eq!(transfer.data(), data);
	}

	/// A base58 keypair, with one byte of its public half changed by `flip`.
	fn secret(seed: u8, flip: u8) -> String {
		let seed = [seed; 32];
		let mut bytes = [0; 64];
		bytes[..32].copy_from_slice(&seed);
		bytes[32..].copy_from_slice(Keypair::from_seed(&seed).address().as_bytes());
		bytes[40] ^= flip;
		Signature::from_bytes(bytes).to_string()
	}

	#[test]
	fn the_collector_key_must_be_a_valid_keypair() {
		assert!(collector_key(&secret(11, 0)).is_some());
		assert!(collector_key(&secret(11, 1)).is_none());
		assert!(collector_key("short").is_none());
	}

	// ── Malformed replies ────────────────────────────────────────────────

	#[test]
	fn a_reply_must_be_a_json_rpc_object_for_this_request() {
		assert_eq!(
			rpc_result("m", 7, json!({"jsonrpc": "2.0", "id": 7, "result": 1})).unwrap(),
			json!(1)
		);
		for body in [
			json!([1, 2]),
			json!("result"),
			json!(null),
			json!({"id": 7, "result": 1}),
			json!({"jsonrpc": "1.0", "id": 7, "result": 1}),
			json!({"jsonrpc": "2.0", "id": 8, "result": 1}),
			json!({"jsonrpc": "2.0", "id": "7", "result": 1}),
			json!({"jsonrpc": "2.0", "id": 7}),
			json!({"jsonrpc": "2.0", "id": 7, "error": {"code": -32000}}),
		] {
			assert!(rpc_result("m", 7, body.clone()).is_err(), "{body}");
		}
	}

	#[test]
	fn account_replies_are_validated_before_decoding() {
		let data = STANDARD.encode([1u8, 2, 3]);
		let owner = PROGRAM.to_string();
		let read = |value: Value| account_from("getMultipleAccounts", &value);
		assert_eq!(
			read(json!({"owner": owner, "lamports": 5, "data": [data, "base64"]})).unwrap(),
			Some(RawAccount {
				owner: PROGRAM,
				lamports: 5,
				data: vec![1, 2, 3],
			})
		);
		assert!(read(json!(null)).unwrap().is_none());
		for bad in [
			json!([]),
			json!({}),
			json!("x"),
			json!({"owner": owner, "lamports": 5}),
			json!({"owner": owner, "data": [data, "base64"]}),
			json!({"owner": "short", "lamports": 5, "data": [data, "base64"]}),
			json!({"owner": owner, "lamports": 5, "data": [data, "base58"]}),
			json!({"owner": owner, "lamports": 5, "data": [data]}),
			json!({"owner": owner, "lamports": 5, "data": ["!!", "base64"]}),
			json!({"owner": owner, "lamports": 5, "data": {"0": data}}),
		] {
			assert!(read(bad.clone()).is_err(), "{bad}");
		}
	}

	#[test]
	fn a_signature_status_needs_an_explicit_null_error_to_be_success() {
		let status = |value: Value| signature_status_from(&json!({"value": [value]}));
		assert_eq!(status(json!(null)).unwrap(), None);
		assert_eq!(
			status(json!({"err": null, "confirmationStatus": "confirmed"})).unwrap(),
			Some(TransferStatus::Confirmed)
		);
		assert_eq!(
			status(json!({"err": null, "confirmationStatus": "finalized"})).unwrap(),
			Some(TransferStatus::Confirmed)
		);
		assert_eq!(
			status(json!({"err": null, "confirmationStatus": "processed"})).unwrap(),
			Some(TransferStatus::Pending)
		);
		assert_eq!(
			status(json!({"err": {"InstructionError": [1, "Custom"]}, "confirmationStatus": "confirmed"})).unwrap(),
			Some(TransferStatus::Failed)
		);
		// No `err` field at all is not a success.
		assert!(status(json!({"confirmationStatus": "confirmed"})).is_err());
		assert!(status(json!({"err": null, "confirmationStatus": "rooted?"})).is_err());
		assert!(status(json!("confirmed")).is_err());
		assert!(signature_status_from(&json!({"value": []})).is_err());
		assert!(signature_status_from(&json!({"value": [null, null]})).is_err());
		assert!(signature_status_from(&json!([null])).is_err());
	}

	#[test]
	fn a_blockhash_reply_is_validated() {
		let hash = Hash::from_bytes([7; 32]).to_string();
		let read = blockhash_from(&json!({"value": {"blockhash": hash, "lastValidBlockHeight": 99}})).unwrap();
		assert_eq!(read.hash.to_string(), hash);
		assert_eq!(read.last_valid_block_height, 99);
		for bad in [
			json!({"value": {"blockhash": hash}}),
			json!({"value": {"blockhash": "short", "lastValidBlockHeight": 1}}),
			json!({"value": {"blockhash": "2".repeat(10_000), "lastValidBlockHeight": 1}}),
			json!({"value": {"blockhash": hash, "lastValidBlockHeight": -1}}),
			json!({"value": []}),
			json!(42),
		] {
			assert!(blockhash_from(&bad).is_err(), "{bad}");
		}
	}

	/// A JSON-RPC stand-in: answers each method from `replies`, echoing the
	/// request id unless the reply sets its own.
	async fn mock_rpc(replies: std::collections::HashMap<&'static str, Value>) -> String {
		use axum::Json;
		use axum::routing::post;
		let replies = std::sync::Arc::new(replies);
		let app = axum::Router::new().route(
			"/",
			post(move |Json(request): Json<Value>| {
				let replies = replies.clone();
				async move {
					let method = request["method"].as_str().unwrap_or_default().to_owned();
					let mut reply = replies.get(method.as_str()).cloned().unwrap_or(json!({"error": {"code": -1}}));
					if reply.get("id").is_none() {
						reply["id"] = request["id"].clone();
					}
					if reply.get("jsonrpc").is_none() {
						reply["jsonrpc"] = json!("2.0");
					}
					Json(reply)
				}
			}),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		url
	}

	fn chain_at(url: &str) -> RpcBillingChain {
		RpcBillingChain::new(url, &secret(11, 0), &at(2).to_string(), USDC)
			.unwrap()
			.with_polling(Duration::from_millis(1), 3)
	}

	fn prepared() -> PreparedTransfer {
		PreparedTransfer {
			signature: Signature::from_bytes([9; 64]).to_string(),
			transaction_base64: STANDARD.encode([1, 2, 3]),
			last_valid_block_height: 100,
		}
	}

	#[tokio::test]
	async fn a_node_reply_larger_than_the_provider_cap_is_uncertain() {
		// A well-formed "no such account" reply, just under and just over 8 MiB.
		for (padding, accepted) in [(8 * 1024 * 1024 - 100, true), (8 * 1024 * 1024, false)] {
			let reply = json!({"result": {"value": [null, null]}, "pad": "x".repeat(padding)});
			let url = mock_rpc([("getMultipleAccounts", reply)].into_iter().collect()).await;
			let result = chain_at(&url).fetch_subscription(&at(3).to_string()).await;
			assert_eq!(result.is_ok(), accepted, "padding {padding}");
		}
	}

	#[tokio::test]
	async fn a_submission_answered_with_another_signature_is_uncertain() {
		let url = mock_rpc(
			[("sendTransaction", json!({"result": Signature::from_bytes([8; 64]).to_string()}))]
				.into_iter()
				.collect(),
		)
		.await;
		assert!(chain_at(&url).send_transfer(&prepared()).await.is_err());
	}

	#[tokio::test]
	async fn a_refused_submission_is_still_looked_up_by_signature() {
		let url = mock_rpc(
			[
				("sendTransaction", json!({"error": {"code": -32002, "message": "blockhash not found"}})),
				(
					"getSignatureStatuses",
					json!({"result": {"value": [{"err": null, "confirmationStatus": "confirmed"}]}}),
				),
			]
			.into_iter()
			.collect(),
		)
		.await;
		assert_eq!(
			chain_at(&url).send_transfer(&prepared()).await.unwrap(),
			TransferStatus::Confirmed
		);
	}

	#[tokio::test]
	async fn an_unseen_signature_past_its_blockhash_is_a_definite_failure() {
		let url = mock_rpc(
			[
				("getSignatureStatuses", json!({"result": {"value": [null]}})),
				("getBlockHeight", json!({"result": 101})),
			]
			.into_iter()
			.collect(),
		)
		.await;
		assert_eq!(
			chain_at(&url).transfer_status(&prepared()).await.unwrap(),
			TransferStatus::Failed
		);
		let url = mock_rpc(
			[
				("getSignatureStatuses", json!({"result": {"value": [null]}})),
				("getBlockHeight", json!({"result": 100})),
			]
			.into_iter()
			.collect(),
		)
		.await;
		assert_eq!(
			chain_at(&url).transfer_status(&prepared()).await.unwrap(),
			TransferStatus::Pending
		);
	}

	#[tokio::test]
	async fn a_malformed_status_reply_is_uncertain_not_a_failure() {
		for reply in [
			json!({"result": {"value": [{"confirmationStatus": "confirmed"}]}}),
			json!({"result": [1]}),
			json!({"id": 999_999, "result": {"value": [null]}}),
			json!({"jsonrpc": "1.0", "result": {"value": [null]}}),
		] {
			let url = mock_rpc([("getSignatureStatuses", reply.clone())].into_iter().collect()).await;
			assert!(chain_at(&url).transfer_status(&prepared()).await.is_err(), "{reply}");
		}
	}

	#[test]
	fn a_plain_http_rpc_url_is_refused_unless_loopback() {
		let key = secret(11, 0);
		let plan = at(2).to_string();
		assert!(RpcBillingChain::new("http://rpc.example.test", &key, &plan, USDC).is_none());
		assert!(RpcBillingChain::new("https://rpc.example.test", &key, &plan, USDC).is_some());
		assert!(RpcBillingChain::new("http://127.0.0.1:8899", &key, &plan, USDC).is_some());
	}

	/// A wallet's transaction the node refuses was never sent on, so the
	/// wallet can be asked again straight away. One that is already on chain
	/// is looked up instead.
	#[tokio::test]
	async fn a_refused_wallet_transaction_fails_unless_it_already_landed() {
		let wallet = Keypair::from_seed(&[12; 32]);
		let blockhash = Blockhash {
			hash: Hash::from_bytes([3; 32]),
			last_valid_block_height: 9,
		};
		let signed = approval::transaction(wallet.address(), &[], blockhash).unwrap().sign(&wallet).unwrap();
		for (status, expected) in [
			(json!(null), TransferStatus::Failed),
			(json!({"err": null, "confirmationStatus": "confirmed"}), TransferStatus::Confirmed),
		] {
			let url = mock_rpc(
				[
					("getLatestBlockhash", json!({"result": {"value": {
						"blockhash": blockhash.hash.to_string(), "lastValidBlockHeight": 9,
					}}})),
					("sendTransaction", json!({"error": {"code": -32002, "message": "refused"}})),
					("getSignatureStatuses", json!({"result": {"value": [status]}})),
				]
				.into_iter()
				.collect(),
			)
			.await;
			assert_eq!(chain_at(&url).send_signed(&signed).await.unwrap(), expected);
		}
	}
}
