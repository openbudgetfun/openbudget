//! Reads the Solana subscriptions program over JSON-RPC and submits the
//! collector's transfers, signed with the configured keypair.
//!
//! Account layouts follow the program's generated client
//! (`solana_kit_subscriptions`): little-endian integers, 32-byte addresses.

use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::Utc;
use ed25519_dalek::Signer;
use ed25519_dalek::SigningKey;
use serde_json::Value;
use serde_json::json;

use super::address;
use super::address::Address;
use super::chain::ChainError;
use super::chain::PreparedTransfer;
use super::chain::SolanaBillingChain;
use super::chain::SubscriptionSnapshot;
use super::chain::TransferRequest;
use super::chain::TransferStatus;

/// `PlanStatus::Active` in the program.
const PLAN_STATUS_ACTIVE: u8 = 1;
/// `AccountDiscriminator::Plan` in the program's generated client.
const PLAN_DISCRIMINATOR: u8 = 1;
/// `AccountDiscriminator::SubscriptionDelegation` in the program's
/// generated client.
const SUBSCRIPTION_DISCRIMINATOR: u8 = 4;
/// `TransferSubscription`'s instruction discriminator.
const TRANSFER_SUBSCRIPTION: u8 = 10;
/// `CreateIdempotent` in the associated token account program.
const CREATE_ATA_IDEMPOTENT: u8 = 1;

const SUBSCRIPTION_LEN: usize = 155;
const PLAN_LEN: usize = 491;

/// The plan terms both the plan and each delegation store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlanTerms {
	pub amount: u64,
	pub period_hours: u64,
	pub created_at: i64,
}

/// The fields of a subscription delegation the rail reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Delegation {
	pub delegator: Address,
	pub terms: PlanTerms,
	pub expires_at_ts: i64,
}

/// The fields of a plan the rail reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
	pub status: u8,
	pub mint: Address,
	pub terms: PlanTerms,
	pub end_ts: i64,
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
	Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

fn i64_at(data: &[u8], at: usize) -> Option<i64> {
	Some(i64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

fn address_at(data: &[u8], at: usize) -> Option<Address> {
	Some(Address(data.get(at..at + 32)?.try_into().ok()?))
}

fn terms_at(data: &[u8], at: usize) -> Option<PlanTerms> {
	Some(PlanTerms {
		amount: u64_at(data, at)?,
		period_hours: u64_at(data, at + 8)?,
		created_at: i64_at(data, at + 16)?,
	})
}

/// Header (discriminator, version, bump, delegator, delegatee, payer,
/// init id), terms, amount pulled, period start, expiry. `None` for another
/// account kind or a short account.
pub(crate) fn decode_delegation(data: &[u8]) -> Option<Delegation> {
	if data.len() < SUBSCRIPTION_LEN || data.first() != Some(&SUBSCRIPTION_DISCRIMINATOR) {
		return None;
	}
	Some(Delegation {
		delegator: address_at(data, 3)?,
		terms: terms_at(data, 107)?,
		expires_at_ts: i64_at(data, 147)?,
	})
}

/// Discriminator, owner, bump, status, then the plan data: id, mint, terms,
/// end, four destinations, four pullers and a 128-byte metadata URI. `None`
/// for another account kind or a short account.
pub(crate) fn decode_plan(data: &[u8]) -> Option<Plan> {
	if data.len() < PLAN_LEN || data.first() != Some(&PLAN_DISCRIMINATOR) {
		return None;
	}
	Some(Plan {
		status: *data.get(34)?,
		mint: address_at(data, 43)?,
		terms: terms_at(data, 75)?,
		end_ts: i64_at(data, 99)?,
	})
}

/// Builds the snapshot the billing service compares, from decoded accounts.
pub(crate) fn snapshot(
	subscription: Address,
	delegation: &Delegation,
	plan_address: Address,
	plan: Option<&Plan>,
	usdc_mint: Address,
	now_seconds: i64,
) -> SubscriptionSnapshot {
	let plan_active = plan.is_some_and(|plan| {
		plan.status == PLAN_STATUS_ACTIVE
			&& plan.mint == usdc_mint
			&& plan.terms == delegation.terms
			&& (plan.end_ts == 0 || plan.end_ts > now_seconds)
	});
	SubscriptionSnapshot {
		subscription_address: subscription.to_string(),
		plan_address: plan_address.to_string(),
		subscriber_address: delegation.delegator.to_string(),
		plan_active,
		subscription_active: delegation.expires_at_ts == 0 || delegation.expires_at_ts > now_seconds,
		amount_base_units: delegation.terms.amount,
		period_seconds: i64::try_from(delegation.terms.period_hours.saturating_mul(3600))
			.unwrap_or(i64::MAX),
	}
}

fn compact_u16(value: usize, out: &mut Vec<u8>) {
	let mut rest = value;
	loop {
		let mut byte = (rest & 0x7f) as u8;
		rest >>= 7;
		if rest == 0 {
			out.push(byte);
			return;
		}
		byte |= 0x80;
		out.push(byte);
	}
}

/// One instruction's account with its role.
struct Meta {
	address: Address,
	signer: bool,
	writable: bool,
}

struct Instruction {
	program: Address,
	accounts: Vec<Meta>,
	data: Vec<u8>,
}

/// Compiles a legacy transaction message with `payer` as the only signer.
fn compile_message(payer: Address, blockhash: [u8; 32], instructions: &[Instruction]) -> Vec<u8> {
	// Merge roles per address; the payer is always a writable signer.
	let mut keys: Vec<(Address, bool, bool)> = vec![(payer, true, true)];
	let mut add = |address: Address, signer: bool, writable: bool| {
		if let Some(entry) = keys.iter_mut().find(|(a, _, _)| *a == address) {
			entry.1 |= signer;
			entry.2 |= writable;
		} else {
			keys.push((address, signer, writable));
		}
	};
	for instruction in instructions {
		for meta in &instruction.accounts {
			add(meta.address, meta.signer, meta.writable);
		}
		add(instruction.program, false, false);
	}
	// Writable signers, read-only signers, writable, read-only; stable within
	// each group so the payer stays first.
	keys.sort_by_key(|&(_, signer, writable)| match (signer, writable) {
		(true, true) => 0,
		(true, false) => 1,
		(false, true) => 2,
		(false, false) => 3,
	});
	let signers = keys.iter().filter(|k| k.1).count();
	let readonly_signers = keys.iter().filter(|k| k.1 && !k.2).count();
	let readonly_unsigned = keys.iter().filter(|k| !k.1 && !k.2).count();
	// Every instruction address was added to `keys` above, and there are
	// fewer than twenty of them.
	let index = |address: &Address| -> u8 {
		keys.iter()
			.position(|(a, _, _)| a == address)
			.map_or(u8::MAX, |at| at as u8)
	};

	let mut message = vec![signers as u8, readonly_signers as u8, readonly_unsigned as u8];
	compact_u16(keys.len(), &mut message);
	for (address, _, _) in &keys {
		message.extend_from_slice(&address.0);
	}
	message.extend_from_slice(&blockhash);
	compact_u16(instructions.len(), &mut message);
	for instruction in instructions {
		message.push(index(&instruction.program));
		compact_u16(instruction.accounts.len(), &mut message);
		for meta in &instruction.accounts {
			message.push(index(&meta.address));
		}
		compact_u16(instruction.data.len(), &mut message);
		message.extend_from_slice(&instruction.data);
	}
	message
}

fn meta(address: Address, signer: bool, writable: bool) -> Meta {
	Meta {
		address,
		signer,
		writable,
	}
}

/// The signed transaction that creates the collector's token account when
/// needed and pulls one period. Returns the wire bytes and the signature.
pub(crate) fn transfer_transaction(
	collector: &SigningKey,
	request: &TransferRequest,
	blockhash: [u8; 32],
) -> Result<(Vec<u8>, [u8; 64]), ChainError> {
	let invalid = || ChainError("invalid address".into());
	let subscription = Address::parse(&request.subscription_address).ok_or_else(invalid)?;
	let plan = Address::parse(&request.plan_address).ok_or_else(invalid)?;
	let subscriber = Address::parse(&request.subscriber_address).ok_or_else(invalid)?;
	let mint = Address::parse(&request.mint_address).ok_or_else(invalid)?;
	let payer = Address(collector.verifying_key().to_bytes());
	let program = address::subscriptions_program();
	let derive = || ChainError("no derived address".into());
	let authority = address::subscription_authority(&subscriber, &mint).ok_or_else(derive)?;
	let events = address::event_authority().ok_or_else(derive)?;
	let delegator_ata = address::associated_token_account(&subscriber, &mint).ok_or_else(derive)?;
	let receiver_ata = address::associated_token_account(&payer, &mint).ok_or_else(derive)?;

	let create_receiver = Instruction {
		program: address::associated_token_program(),
		accounts: vec![
			meta(payer, true, true),
			meta(receiver_ata, false, true),
			meta(payer, false, false),
			meta(mint, false, false),
			meta(address::system_program(), false, false),
			meta(address::token_program(), false, false),
		],
		data: vec![CREATE_ATA_IDEMPOTENT],
	};
	let mut data = vec![TRANSFER_SUBSCRIPTION];
	data.extend_from_slice(&request.amount_base_units.to_le_bytes());
	data.extend_from_slice(&subscriber.0);
	data.extend_from_slice(&mint.0);
	let transfer = Instruction {
		program,
		accounts: vec![
			meta(subscription, false, true),
			meta(plan, false, false),
			meta(authority, false, false),
			meta(delegator_ata, false, true),
			meta(receiver_ata, false, true),
			meta(payer, true, false),
			meta(mint, false, false),
			meta(address::token_program(), false, false),
			meta(events, false, false),
			meta(program, false, false),
		],
		data,
	};
	let message = compile_message(payer, blockhash, &[create_receiver, transfer]);
	let signature = collector.sign(&message).to_bytes();
	let mut wire = Vec::with_capacity(1 + 64 + message.len());
	compact_u16(1, &mut wire);
	wire.extend_from_slice(&signature);
	wire.extend_from_slice(&message);
	Ok((wire, signature))
}

/// Parses the collector's base58 64-byte keypair.
pub(crate) fn collector_key(secret: &str) -> Option<SigningKey> {
	let bytes = address::base58_decode_bounded(secret.trim(), address::MAX_SIGNATURE_BASE58)?;
	let bytes: [u8; 64] = bytes.try_into().ok()?;
	SigningKey::from_keypair_bytes(&bytes).ok()
}

/// The JSON-RPC chain used in production.
pub struct RpcBillingChain {
	http: reqwest::Client,
	rpc_url: String,
	plan: Address,
	usdc_mint: Address,
	collector: SigningKey,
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

/// The account in a `getAccountInfo` result: `None` when it does not exist.
fn account_from(result: &Value) -> Result<Option<(Address, Vec<u8>)>, ChainError> {
	let malformed = || ChainError("getAccountInfo malformed reply".into());
	let value = result.as_object().and_then(|result| result.get("value")).ok_or_else(malformed)?;
	if value.is_null() {
		return Ok(None);
	}
	let value = value.as_object().ok_or_else(malformed)?;
	let owner = value
		.get("owner")
		.and_then(Value::as_str)
		.and_then(Address::parse)
		.ok_or_else(malformed)?;
	let data = value.get("data").and_then(Value::as_array).ok_or_else(malformed)?;
	if data.len() != 2 || data[1].as_str() != Some("base64") {
		return Err(malformed());
	}
	let bytes = data[0]
		.as_str()
		.and_then(|encoded| STANDARD.decode(encoded).ok())
		.ok_or_else(malformed)?;
	Ok(Some((owner, bytes)))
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

/// `(blockhash, last valid block height)` from `getLatestBlockhash`.
fn blockhash_from(result: &Value) -> Result<([u8; 32], u64), ChainError> {
	let malformed = || ChainError("getLatestBlockhash malformed reply".into());
	let value = result
		.as_object()
		.and_then(|result| result.get("value"))
		.and_then(Value::as_object)
		.ok_or_else(malformed)?;
	let blockhash: [u8; 32] = value
		.get("blockhash")
		.and_then(Value::as_str)
		.and_then(|text| address::base58_decode_bounded(text, address::MAX_ADDRESS_BASE58))
		.and_then(|bytes| bytes.try_into().ok())
		.ok_or_else(malformed)?;
	let last_valid = value
		.get("lastValidBlockHeight")
		.and_then(Value::as_u64)
		.ok_or_else(malformed)?;
	Ok((blockhash, last_valid))
}

impl RpcBillingChain {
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
			plan: Address::parse(plan)?,
			usdc_mint: Address::parse(usdc_mint)?,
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

	/// The account's owner and data, or `None` when it does not exist.
	async fn account(&self, address: &Address) -> Result<Option<(Address, Vec<u8>)>, ChainError> {
		let result = self
			.call(
				"getAccountInfo",
				json!([address.to_string(), {"encoding": "base64", "commitment": "confirmed"}]),
			)
			.await?;
		account_from(&result)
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
}

#[async_trait]
impl SolanaBillingChain for RpcBillingChain {
	async fn fetch_subscription(
		&self,
		subscription_address: &str,
	) -> Result<Option<SubscriptionSnapshot>, ChainError> {
		let Some(subscription) = Address::parse(subscription_address) else {
			return Ok(None);
		};
		let program = address::subscriptions_program();
		let Some((owner, data)) = self.account(&subscription).await? else {
			return Ok(None);
		};
		if owner != program {
			return Ok(None);
		}
		let Some(delegation) = decode_delegation(&data) else {
			return Ok(None);
		};
		if address::subscription_delegation(&self.plan, &delegation.delegator) != Some(subscription) {
			return Ok(None);
		}
		let plan = match self.account(&self.plan).await? {
			Some((owner, data)) if owner == program => decode_plan(&data),
			_ => None,
		};
		Ok(Some(snapshot(
			subscription,
			&delegation,
			self.plan,
			plan.as_ref(),
			self.usdc_mint,
			Utc::now().timestamp(),
		)))
	}

	fn collector_address(&self) -> String {
		Address(self.collector.verifying_key().to_bytes()).to_string()
	}

	async fn prepare_transfer(&self, request: &TransferRequest) -> Result<PreparedTransfer, ChainError> {
		let latest = self
			.call("getLatestBlockhash", json!([{"commitment": "confirmed"}]))
			.await?;
		let (blockhash, last_valid) = blockhash_from(&latest)?;
		let (wire, signature) = transfer_transaction(&self.collector, request, blockhash)?;
		Ok(PreparedTransfer {
			signature: address::base58_encode(&signature),
			transaction_base64: STANDARD.encode(wire),
			last_valid_block_height: last_valid,
		})
	}

	async fn send_transfer(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
		let sent = self
			.call(
				"sendTransaction",
				json!([prepared.transaction_base64, {"encoding": "base64", "preflightCommitment": "confirmed"}]),
			)
			.await;
		match sent {
			Ok(echoed) => {
				if echoed.as_str() != Some(prepared.signature.as_str()) {
					return Err(ChainError("sendTransaction answered another signature".into()));
				}
			}
			// A refusal or a lost reply says nothing certain about whether
			// these bytes reached a leader; the signature is looked up below.
			Err(_) => {}
		}
		for _ in 0..self.poll_attempts {
			tokio::time::sleep(self.poll_interval).await;
			match self.settled_status(prepared).await? {
				TransferStatus::Pending => {}
				settled => return Ok(settled),
			}
		}
		Err(ChainError("transfer not confirmed".into()))
	}

	async fn transfer_status(&self, prepared: &PreparedTransfer) -> Result<TransferStatus, ChainError> {
		self.settled_status(prepared).await
	}
}

#[cfg(test)]
mod tests {
	use ed25519_dalek::Signature;
	use ed25519_dalek::Verifier;

	use super::*;

	fn delegation_bytes(delegator: Address, terms: PlanTerms, expires: i64) -> Vec<u8> {
		let mut data = vec![SUBSCRIPTION_DISCRIMINATOR, 1, 254];
		data.extend_from_slice(&delegator.0);
		data.extend_from_slice(&[9; 32]);
		data.extend_from_slice(&[8; 32]);
		data.extend_from_slice(&7i64.to_le_bytes());
		data.extend_from_slice(&terms.amount.to_le_bytes());
		data.extend_from_slice(&terms.period_hours.to_le_bytes());
		data.extend_from_slice(&terms.created_at.to_le_bytes());
		data.extend_from_slice(&0u64.to_le_bytes());
		data.extend_from_slice(&0i64.to_le_bytes());
		data.extend_from_slice(&expires.to_le_bytes());
		assert_eq!(data.len(), SUBSCRIPTION_LEN);
		data
	}

	fn plan_bytes(status: u8, mint: Address, terms: PlanTerms, end: i64) -> Vec<u8> {
		let mut data = vec![1];
		data.extend_from_slice(&[5; 32]);
		data.push(255);
		data.push(status);
		data.extend_from_slice(&42u64.to_le_bytes());
		data.extend_from_slice(&mint.0);
		data.extend_from_slice(&terms.amount.to_le_bytes());
		data.extend_from_slice(&terms.period_hours.to_le_bytes());
		data.extend_from_slice(&terms.created_at.to_le_bytes());
		data.extend_from_slice(&end.to_le_bytes());
		data.extend_from_slice(&[0; 32 * 8 + 128]);
		assert_eq!(data.len(), PLAN_LEN);
		data
	}

	fn terms() -> PlanTerms {
		PlanTerms {
			amount: 20_000_000,
			period_hours: 720,
			created_at: 1_700_000_000,
		}
	}

	#[test]
	fn accounts_decode_at_the_program_offsets() {
		let delegator = Address([4; 32]);
		let delegation = decode_delegation(&delegation_bytes(delegator, terms(), 0)).unwrap();
		assert_eq!(delegation.delegator, delegator);
		assert_eq!(delegation.terms, terms());
		let mint = Address([6; 32]);
		let plan = decode_plan(&plan_bytes(1, mint, terms(), 0)).unwrap();
		assert_eq!(plan.status, 1);
		assert_eq!(plan.mint, mint);
		assert_eq!(plan.terms, terms());
		assert!(decode_delegation(&[0; 10]).is_none());
		assert!(decode_plan(&[0; 100]).is_none());
	}

	#[test]
	fn a_snapshot_needs_an_active_plan_with_the_same_mint_and_terms() {
		let mint = Address([6; 32]);
		let subscription = Address([1; 32]);
		let plan_address = Address([2; 32]);
		let delegation = decode_delegation(&delegation_bytes(Address([4; 32]), terms(), 0)).unwrap();
		let now = 1_800_000_000;
		let active = decode_plan(&plan_bytes(1, mint, terms(), 0)).unwrap();
		let good = snapshot(subscription, &delegation, plan_address, Some(&active), mint, now);
		assert!(good.plan_active && good.subscription_active);
		assert_eq!(good.amount_base_units, 20_000_000);
		assert_eq!(good.period_seconds, 30 * 24 * 3600);

		let sunset = decode_plan(&plan_bytes(0, mint, terms(), 0)).unwrap();
		assert!(!snapshot(subscription, &delegation, plan_address, Some(&sunset), mint, now).plan_active);
		let other_mint = decode_plan(&plan_bytes(1, Address([7; 32]), terms(), 0)).unwrap();
		assert!(!snapshot(subscription, &delegation, plan_address, Some(&other_mint), mint, now).plan_active);
		let ended = decode_plan(&plan_bytes(1, mint, terms(), now - 1)).unwrap();
		assert!(!snapshot(subscription, &delegation, plan_address, Some(&ended), mint, now).plan_active);
		assert!(!snapshot(subscription, &delegation, plan_address, None, mint, now).plan_active);

		let expired = decode_delegation(&delegation_bytes(Address([4; 32]), terms(), now - 1)).unwrap();
		assert!(!snapshot(subscription, &expired, plan_address, Some(&active), mint, now).subscription_active);
	}

	#[test]
	fn compact_lengths_use_seven_bit_groups() {
		for (value, bytes) in [(0usize, vec![0u8]), (127, vec![0x7f]), (128, vec![0x80, 0x01]), (16_383, vec![0xff, 0x7f])] {
			let mut out = Vec::new();
			compact_u16(value, &mut out);
			assert_eq!(out, bytes, "{value}");
		}
	}

	#[test]
	fn the_transfer_transaction_is_signed_by_the_collector_and_orders_accounts() {
		let collector = SigningKey::from_bytes(&[11; 32]);
		let subscriber = Address(SigningKey::from_bytes(&[12; 32]).verifying_key().to_bytes());
		let request = TransferRequest {
			subscription_address: Address([1; 32]).to_string(),
			plan_address: Address([2; 32]).to_string(),
			subscriber_address: subscriber.to_string(),
			mint_address: "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v".into(),
			amount_base_units: 20_000_000,
		};
		let (wire, signature) = transfer_transaction(&collector, &request, [3; 32]).unwrap();
		assert_eq!(wire[0], 1);
		assert_eq!(&wire[1..65], &signature);
		let message = &wire[65..];
		// One signer, no read-only signer, eight read-only accounts: mint,
		// system, token, ATA program, plan, authority, events, program.
		assert_eq!(&message[..3], &[1, 0, 8]);
		assert_eq!(message[3], 12);
		assert_eq!(&message[4..36], collector.verifying_key().as_bytes());
		collector
			.verifying_key()
			.verify(message, &Signature::from_bytes(&signature))
			.unwrap();
		// The transfer's data: discriminator, amount, delegator, mint.
		let tail = &message[message.len() - 73..];
		assert_eq!(tail[0], TRANSFER_SUBSCRIPTION);
		assert_eq!(&tail[1..9], &20_000_000u64.to_le_bytes());
		assert_eq!(&tail[9..41], &subscriber.0);
	}

	#[test]
	fn the_collector_key_must_be_a_valid_keypair() {
		let key = SigningKey::from_bytes(&[11; 32]);
		let encoded = address::base58_encode(&key.to_keypair_bytes());
		assert!(collector_key(&encoded).is_some());
		let mut wrong = key.to_keypair_bytes();
		wrong[40] ^= 1;
		assert!(collector_key(&address::base58_encode(&wrong)).is_none());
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
		let owner = address::subscriptions_program().to_string();
		let good = json!({"context": {}, "value": {"owner": owner, "data": [data, "base64"]}});
		let (parsed_owner, bytes) = account_from(&good).unwrap().unwrap();
		assert_eq!(parsed_owner, address::subscriptions_program());
		assert_eq!(bytes, vec![1, 2, 3]);
		assert!(account_from(&json!({"value": null})).unwrap().is_none());
		for bad in [
			json!(null),
			json!([]),
			json!({}),
			json!({"value": "x"}),
			json!({"value": {"owner": owner}}),
			json!({"value": {"owner": "short", "data": [data, "base64"]}}),
			json!({"value": {"owner": owner, "data": [data, "base58"]}}),
			json!({"value": {"owner": owner, "data": [data]}}),
			json!({"value": {"owner": owner, "data": ["!!", "base64"]}}),
			json!({"value": {"owner": owner, "data": {"0": data}}}),
		] {
			assert!(account_from(&bad).is_err(), "{bad}");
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
		let hash = address::base58_encode(&[7; 32]);
		let (decoded, last) =
			blockhash_from(&json!({"value": {"blockhash": hash, "lastValidBlockHeight": 99}})).unwrap();
		assert_eq!(decoded, [7; 32]);
		assert_eq!(last, 99);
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

	#[test]
	fn another_account_kind_is_not_decoded_as_a_subscription_or_plan() {
		let mut wrong = delegation_bytes(Address([4; 32]), terms(), 0);
		wrong[0] = PLAN_DISCRIMINATOR;
		assert!(decode_delegation(&wrong).is_none());
		let mut wrong = plan_bytes(1, Address([6; 32]), terms(), 0);
		wrong[0] = SUBSCRIPTION_DISCRIMINATOR;
		assert!(decode_plan(&wrong).is_none());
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
		let key = SigningKey::from_bytes(&[11; 32]);
		RpcBillingChain::new(
			url,
			&address::base58_encode(&key.to_keypair_bytes()),
			&Address([2; 32]).to_string(),
			"EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
		)
		.unwrap()
		.with_polling(Duration::from_millis(1), 3)
	}

	fn prepared() -> PreparedTransfer {
		PreparedTransfer {
			signature: address::base58_encode(&[9; 64]),
			transaction_base64: STANDARD.encode([1, 2, 3]),
			last_valid_block_height: 100,
		}
	}

	#[tokio::test]
	async fn a_node_reply_larger_than_the_provider_cap_is_uncertain() {
		// A well-formed "no such account" reply, just under and just over 8 MiB.
		for (padding, accepted) in [(8 * 1024 * 1024 - 100, true), (8 * 1024 * 1024, false)] {
			let reply = json!({"result": {"value": null}, "pad": "x".repeat(padding)});
			let url = mock_rpc([("getAccountInfo", reply)].into_iter().collect()).await;
			let result = chain_at(&url).fetch_subscription(&Address([3; 32]).to_string()).await;
			assert_eq!(result.is_ok(), accepted, "padding {padding}");
		}
	}

	#[tokio::test]
	async fn a_submission_answered_with_another_signature_is_uncertain() {
		let url = mock_rpc(
			[("sendTransaction", json!({"result": address::base58_encode(&[8; 64])}))]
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
		let key = address::base58_encode(&SigningKey::from_bytes(&[11; 32]).to_keypair_bytes());
		let plan = Address([2; 32]).to_string();
		let mint = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
		assert!(RpcBillingChain::new("http://rpc.example.test", &key, &plan, mint).is_none());
		assert!(RpcBillingChain::new("https://rpc.example.test", &key, &plan, mint).is_some());
		assert!(RpcBillingChain::new("http://127.0.0.1:8899", &key, &plan, mint).is_some());
	}

	// ── Layouts pinned to the program's generated client ─────────────────
	//
	// The field lists below are copied from the Codama-generated client
	// `solana_kit_subscriptions` 0.4.3 (`types/header.dart`,
	// `types/plan_terms.dart`, `types/plan_data.dart`,
	// `accounts/subscription_delegation.dart`, `accounts/plan.dart`,
	// `types/account_discriminator.dart`,
	// `instructions/transfer_subscription.dart`), not from this file's
	// decoder, and the bytes are laid out from them field by field.

	/// `(field, size in bytes)` in encoding order.
	const DELEGATION_FIELDS: [(&str, usize); 12] = [
		("header.discriminator", 1),
		("header.version", 1),
		("header.bump", 1),
		("header.delegator", 32),
		("header.delegatee", 32),
		("header.payer", 32),
		("header.initId", 8),
		("terms.amount", 8),
		("terms.periodHours", 8),
		("terms.createdAt", 8),
		("amountPulledInPeriod", 8),
		("currentPeriodStartTs", 8),
	];
	const DELEGATION_LAST: (&str, usize) = ("expiresAtTs", 8);

	const PLAN_FIELDS: [(&str, usize); 12] = [
		("discriminator", 1),
		("owner", 32),
		("bump", 1),
		("status", 1),
		("data.planId", 8),
		("data.mint", 32),
		("data.terms.amount", 8),
		("data.terms.periodHours", 8),
		("data.terms.createdAt", 8),
		("data.endTs", 8),
		("data.destinations", 4 * 32),
		("data.pullers", 4 * 32),
	];
	const PLAN_LAST: (&str, usize) = ("data.metadataUri", 128);

	/// `AccountDiscriminator` in declaration order: subscriptionAuthority,
	/// plan, fixedDelegation, recurringDelegation, subscriptionDelegation.
	const GENERATED_PLAN: u8 = 1;
	const GENERATED_SUBSCRIPTION_DELEGATION: u8 = 4;

	fn laid_out(fields: &[(&str, usize)], last: (&str, usize), values: &[(&str, Vec<u8>)]) -> Vec<u8> {
		let mut bytes = Vec::new();
		for (name, size) in fields.iter().chain(std::iter::once(&last)) {
			let value = values
				.iter()
				.find(|(field, _)| field == name)
				.map_or_else(|| vec![0xAB; *size], |(_, value)| value.clone());
			assert_eq!(value.len(), *size, "{name}");
			bytes.extend(value);
		}
		bytes
	}

	#[test]
	fn a_delegation_laid_out_from_the_generated_client_decodes() {
		let delegator = Address([4; 32]);
		let bytes = laid_out(
			&DELEGATION_FIELDS,
			DELEGATION_LAST,
			&[
				("header.discriminator", vec![GENERATED_SUBSCRIPTION_DELEGATION]),
				("header.delegator", delegator.0.to_vec()),
				("terms.amount", 20_000_000u64.to_le_bytes().to_vec()),
				("terms.periodHours", 720u64.to_le_bytes().to_vec()),
				("terms.createdAt", 1_700_000_000i64.to_le_bytes().to_vec()),
				("expiresAtTs", 1_900_000_000i64.to_le_bytes().to_vec()),
			],
		);
		assert_eq!(bytes.len(), SUBSCRIPTION_LEN);
		assert_eq!(SUBSCRIPTION_DISCRIMINATOR, GENERATED_SUBSCRIPTION_DELEGATION);
		let decoded = decode_delegation(&bytes).unwrap();
		assert_eq!(decoded.delegator, delegator);
		assert_eq!(decoded.terms, terms());
		assert_eq!(decoded.expires_at_ts, 1_900_000_000);
	}

	#[test]
	fn a_plan_laid_out_from_the_generated_client_decodes() {
		let mint = Address([6; 32]);
		let bytes = laid_out(
			&PLAN_FIELDS,
			PLAN_LAST,
			&[
				("discriminator", vec![GENERATED_PLAN]),
				("status", vec![1]),
				("data.mint", mint.0.to_vec()),
				("data.terms.amount", 20_000_000u64.to_le_bytes().to_vec()),
				("data.terms.periodHours", 720u64.to_le_bytes().to_vec()),
				("data.terms.createdAt", 1_700_000_000i64.to_le_bytes().to_vec()),
				("data.endTs", 0i64.to_le_bytes().to_vec()),
			],
		);
		assert_eq!(bytes.len(), PLAN_LEN);
		assert_eq!(PLAN_DISCRIMINATOR, GENERATED_PLAN);
		let decoded = decode_plan(&bytes).unwrap();
		assert_eq!(decoded.status, PLAN_STATUS_ACTIVE);
		assert_eq!(decoded.mint, mint);
		assert_eq!(decoded.terms, terms());
		assert_eq!(decoded.end_ts, 0);
	}

	#[test]
	fn the_transfer_instruction_matches_the_generated_client() {
		// TransferSubscription: discriminator 10, then TransferData (u64
		// amount, delegator, mint); accounts and roles in this order:
		// subscriptionPda w, planPda r, subscriptionAuthority r,
		// delegatorAta w, receiverAta w, caller readonly signer, tokenMint r,
		// tokenProgram r, eventAuthority r, selfProgram r.
		let collector = SigningKey::from_bytes(&[11; 32]);
		let payer = Address(collector.verifying_key().to_bytes());
		let subscriber = Address(SigningKey::from_bytes(&[12; 32]).verifying_key().to_bytes());
		let mint = Address::parse("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v").unwrap();
		let subscription = Address([1; 32]);
		let plan = Address([2; 32]);
		let request = TransferRequest {
			subscription_address: subscription.to_string(),
			plan_address: plan.to_string(),
			subscriber_address: subscriber.to_string(),
			mint_address: mint.to_string(),
			amount_base_units: 20_000_000,
		};
		let (wire, _) = transfer_transaction(&collector, &request, [3; 32]).unwrap();
		let message = &wire[65..];
		let (signers, readonly_signers, readonly) = (message[0], message[1], message[2]);
		let count = message[3] as usize;
		let keys: Vec<Address> = (0..count)
			.map(|i| Address(message[4 + i * 32..36 + i * 32].try_into().unwrap()))
			.collect();
		let writable = |index: usize| {
			let index = index as u8;
			if index < signers {
				index < signers - readonly_signers
			} else {
				index < count as u8 - readonly
			}
		};
		let signer = |index: usize| (index as u8) < signers;
		// Skip the blockhash and the first (create receiver account) instruction.
		let mut at = 4 + count * 32 + 32;
		assert_eq!(message[at], 2);
		at += 1;
		let skip_accounts = message[at + 1] as usize;
		at += 2 + skip_accounts;
		let skip_data = message[at] as usize;
		at += 1 + skip_data;
		assert_eq!(keys[message[at] as usize], address::subscriptions_program());
		at += 1;
		assert_eq!(message[at], 10);
		at += 1;
		let roles: Vec<(Address, bool, bool)> = message[at..at + 10]
			.iter()
			.map(|&index| (keys[index as usize], signer(index as usize), writable(index as usize)))
			.collect();
		at += 10;
		let authority = address::subscription_authority(&subscriber, &mint).unwrap();
		let delegator_ata = address::associated_token_account(&subscriber, &mint).unwrap();
		let receiver_ata = address::associated_token_account(&payer, &mint).unwrap();
		let events = address::event_authority().unwrap();
		let program = address::subscriptions_program();
		assert_eq!(roles[0], (subscription, false, true));
		assert_eq!(roles[1], (plan, false, false));
		assert_eq!(roles[2], (authority, false, false));
		assert_eq!(roles[3], (delegator_ata, false, true));
		assert_eq!(roles[4], (receiver_ata, false, true));
		// The caller is the fee payer too, so it is a writable signer in
		// the compiled message; the instruction itself only needs a signer.
		assert_eq!(roles[5], (payer, true, true));
		assert_eq!(roles[6], (mint, false, false));
		assert_eq!(roles[7], (address::token_program(), false, false));
		assert_eq!(roles[8], (events, false, false));
		assert_eq!(roles[9], (program, false, false));
		assert_eq!(message[at], 73);
		let data = &message[at + 1..at + 74];
		assert_eq!(data[0], 10);
		assert_eq!(&data[1..9], &20_000_000u64.to_le_bytes());
		assert_eq!(&data[9..41], &subscriber.0);
		assert_eq!(&data[41..73], &mint.0);
		assert_eq!(at + 74, message.len());
	}
}
