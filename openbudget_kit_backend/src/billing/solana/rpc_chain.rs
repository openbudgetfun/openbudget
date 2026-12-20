//! Reads the Solana subscriptions program over JSON-RPC and submits the
//! collector's transfers, signed with the configured keypair.
//!
//! Account layouts follow the program's generated client
//! (`solana_kit_subscriptions`): little-endian integers, 32-byte addresses.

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
use super::chain::SolanaBillingChain;
use super::chain::SubscriptionSnapshot;
use super::chain::TransferRequest;

/// `PlanStatus::Active` in the program.
const PLAN_STATUS_ACTIVE: u8 = 1;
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

fn u64_at(data: &[u8], at: usize) -> u64 {
	u64::from_le_bytes(data[at..at + 8].try_into().expect("eight bytes"))
}

fn i64_at(data: &[u8], at: usize) -> i64 {
	i64::from_le_bytes(data[at..at + 8].try_into().expect("eight bytes"))
}

fn address_at(data: &[u8], at: usize) -> Address {
	Address(data[at..at + 32].try_into().expect("thirty-two bytes"))
}

fn terms_at(data: &[u8], at: usize) -> PlanTerms {
	PlanTerms {
		amount: u64_at(data, at),
		period_hours: u64_at(data, at + 8),
		created_at: i64_at(data, at + 16),
	}
}

/// Header (discriminator, version, bump, delegator, delegatee, payer,
/// init id), terms, amount pulled, period start, expiry.
pub(crate) fn decode_delegation(data: &[u8]) -> Option<Delegation> {
	if data.len() < SUBSCRIPTION_LEN {
		return None;
	}
	Some(Delegation {
		delegator: address_at(data, 3),
		terms: terms_at(data, 107),
		expires_at_ts: i64_at(data, 147),
	})
}

/// Discriminator, owner, bump, status, then the plan data: id, mint, terms,
/// end, four destinations, four pullers and a 128-byte metadata URI.
pub(crate) fn decode_plan(data: &[u8]) -> Option<Plan> {
	if data.len() < PLAN_LEN {
		return None;
	}
	Some(Plan {
		status: data[34],
		mint: address_at(data, 43),
		terms: terms_at(data, 75),
		end_ts: i64_at(data, 99),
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
	let index = |address: &Address| -> u8 {
		keys.iter()
			.position(|(a, _, _)| a == address)
			.expect("compiled account") as u8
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
	let bytes = address::base58_decode(secret.trim())?;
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
}

impl RpcBillingChain {
	/// A chain reading `rpc_url`. Returns `None` when an address or the
	/// collector keypair is unusable.
	#[must_use]
	pub fn new(rpc_url: &str, collector_secret: &str, plan: &str, usdc_mint: &str) -> Option<Self> {
		Some(Self {
			http: reqwest::Client::builder()
				.timeout(Duration::from_secs(30))
				.build()
				.ok()?,
			rpc_url: rpc_url.to_owned(),
			plan: Address::parse(plan)?,
			usdc_mint: Address::parse(usdc_mint)?,
			collector: collector_key(collector_secret)?,
		})
	}

	async fn call(&self, method: &str, params: Value) -> Result<Value, ChainError> {
		let response = self
			.http
			.post(&self.rpc_url)
			.json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
			.send()
			.await
			.map_err(|_| ChainError(format!("{method} unreachable")))?;
		if !response.status().is_success() {
			return Err(ChainError(format!(
				"{method} status {}",
				response.status().as_u16()
			)));
		}
		let mut body: Value = response
			.json()
			.await
			.map_err(|_| ChainError(format!("{method} invalid response")))?;
		if body.get("error").is_some_and(|e| !e.is_null()) {
			return Err(ChainError(format!("{method} refused")));
		}
		Ok(body["result"].take())
	}

	/// The account's owner and data, or `None` when it does not exist.
	async fn account(&self, address: &Address) -> Result<Option<(Address, Vec<u8>)>, ChainError> {
		let result = self
			.call(
				"getAccountInfo",
				json!([address.to_string(), {"encoding": "base64", "commitment": "confirmed"}]),
			)
			.await?;
		let value = &result["value"];
		if value.is_null() {
			return Ok(None);
		}
		let owner = value["owner"]
			.as_str()
			.and_then(Address::parse)
			.ok_or_else(|| ChainError("account owner".into()))?;
		let data = value["data"][0]
			.as_str()
			.and_then(|encoded| STANDARD.decode(encoded).ok())
			.ok_or_else(|| ChainError("account data".into()))?;
		Ok(Some((owner, data)))
	}

	async fn wait_for(&self, signature: &str, last_valid_block_height: u64) -> Result<(), ChainError> {
		for _ in 0..90 {
			tokio::time::sleep(Duration::from_secs(1)).await;
			let statuses = self
				.call(
					"getSignatureStatuses",
					json!([[signature], {"searchTransactionHistory": false}]),
				)
				.await?;
			let status = &statuses["value"][0];
			if !status.is_null() {
				if !status["err"].is_null() {
					return Err(ChainError("transfer failed on chain".into()));
				}
				if matches!(
					status["confirmationStatus"].as_str(),
					Some("confirmed" | "finalized")
				) {
					return Ok(());
				}
			}
			let height = self
				.call("getBlockHeight", json!([{"commitment": "confirmed"}]))
				.await?;
			if height.as_u64().is_some_and(|h| h > last_valid_block_height) {
				return Err(ChainError("transfer expired".into()));
			}
		}
		Err(ChainError("transfer not confirmed".into()))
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

	async fn transfer_subscription(&self, request: &TransferRequest) -> Result<(), ChainError> {
		let latest = self
			.call("getLatestBlockhash", json!([{"commitment": "confirmed"}]))
			.await?;
		let blockhash: [u8; 32] = latest["value"]["blockhash"]
			.as_str()
			.and_then(address::base58_decode)
			.and_then(|bytes| bytes.try_into().ok())
			.ok_or_else(|| ChainError("blockhash".into()))?;
		let last_valid = latest["value"]["lastValidBlockHeight"]
			.as_u64()
			.ok_or_else(|| ChainError("blockhash".into()))?;
		let (wire, signature) = transfer_transaction(&self.collector, request, blockhash)?;
		self.call(
			"sendTransaction",
			json!([STANDARD.encode(wire), {"encoding": "base64", "preflightCommitment": "confirmed"}]),
		)
		.await?;
		self.wait_for(&address::base58_encode(&signature), last_valid)
			.await
	}
}

#[cfg(test)]
mod tests {
	use ed25519_dalek::Signature;
	use ed25519_dalek::Verifier;

	use super::*;

	fn delegation_bytes(delegator: Address, terms: PlanTerms, expires: i64) -> Vec<u8> {
		let mut data = vec![3, 1, 254];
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
}
