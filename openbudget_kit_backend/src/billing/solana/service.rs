//! Issues and verifies wallet ownership challenges, then records the
//! subscription once its delegation exists on chain and the first period is
//! paid.

use std::sync::Arc;

use chrono::Duration;
use chrono::SecondsFormat;
use ed25519_dalek::Signature;
use ed25519_dalek::Verifier;
use ed25519_dalek::VerifyingKey;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Db;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_db::NewSolanaBillingChallenge;
use openbudget_db::SolanaBillingChallenge;
use openbudget_db::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use super::address;
use super::address::Address;
use super::chain::SolanaBillingChain;
use super::chain::SubscriptionSnapshot;
use super::chain::TransferRequest;
use crate::api::codec::ApiError;
use crate::billing::entitlements;
use crate::billing::entitlements::EntitlementSource;
use crate::billing::entitlements::EntitlementStatus;
use crate::billing::entitlements::SubscriptionUpdate;
use crate::billing::errors;
use crate::billing::plan::solana as terms;

/// How long a challenge may be signed and confirmed: ten minutes.
pub const CHALLENGE_LIFETIME_MINUTES: i64 = 10;

/// The terms and addresses the app needs to build a subscribe transaction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SolanaPlanView {
	pub plan_address: String,
	pub program_address: String,
	pub usdc_mint: String,
	pub amount_base_units: u64,
	pub period_seconds: i64,
}

/// Parses a configured or supplied address. A bad one means the rail cannot
/// be used, as the old server reported it.
pub(crate) fn parse_address(value: &str, label: &str) -> Result<Address, ApiError> {
	Address::parse(value)
		.ok_or_else(|| errors::rail_unavailable(format!("Invalid Solana {label} address")))
}

/// The plan view for the configured plan and mint.
///
/// # Errors
///
/// `BillingRailUnavailableException` for an unusable address.
pub fn plan_view(plan_address: &str, usdc_mint: &str) -> Result<SolanaPlanView, ApiError> {
	let plan = parse_address(plan_address, "plan")?;
	let mint = parse_address(usdc_mint, "mint")?;
	Ok(SolanaPlanView {
		plan_address: plan.to_string(),
		program_address: address::subscriptions_program().to_string(),
		usdc_mint: mint.to_string(),
		amount_base_units: terms::AMOUNT_BASE_UNITS,
		period_seconds: terms::PERIOD_SECONDS,
	})
}

/// The Solana subscription rail for one configured plan.
#[derive(Clone)]
pub struct SolanaBillingService {
	chain: Arc<dyn SolanaBillingChain>,
	plan: Address,
	plan_address: String,
	usdc_mint: String,
}

impl SolanaBillingService {
	/// A service for `plan_address` paid in `usdc_mint`.
	///
	/// # Errors
	///
	/// `BillingRailUnavailableException` for an unusable address.
	pub fn new(
		chain: Arc<dyn SolanaBillingChain>,
		plan_address: &str,
		usdc_mint: &str,
	) -> Result<Self, ApiError> {
		let plan = parse_address(plan_address, "plan")?;
		let mint = parse_address(usdc_mint, "mint")?;
		Ok(Self {
			chain,
			plan,
			plan_address: plan.to_string(),
			usdc_mint: mint.to_string(),
		})
	}

	/// Creates a one-time message the subscriber signs to prove they own the
	/// wallet.
	///
	/// # Errors
	///
	/// When the challenge cannot be stored.
	pub async fn create_challenge(
		&self,
		db: &Db,
		user_id: Id<AuthAccount>,
		now: Timestamp,
	) -> Result<String, ApiError> {
		let message = format!(
			"OpenBudget Plus subscription {} {}",
			random_nonce(),
			now.to_rfc3339_opts(SecondsFormat::Millis, true)
		);
		NewSolanaBillingChallenge {
			user_id,
			message: message.clone(),
			expires_at: now + Duration::minutes(CHALLENGE_LIFETIME_MINUTES),
			used_at: None,
		}
		.insert(db)
		.await?;
		Ok(message)
	}

	/// Verifies the signed challenge and the on-chain subscription, collects
	/// the first period, then records the entitlement.
	///
	/// A challenge is claimed before anything is charged, so two
	/// confirmations of the same challenge cannot both charge; a failed
	/// payment releases it again.
	///
	/// # Errors
	///
	/// `NotFoundException` for another person's or an unknown challenge,
	/// `ValidationException` for a used or expired challenge, a bad
	/// signature or a delegation that does not match the plan, and
	/// `BillingProviderException` when the first payment fails.
	pub async fn confirm_subscription(
		&self,
		db: &Db,
		user_id: Id<AuthAccount>,
		subscriber_address: &str,
		message: &str,
		signature_base58: &str,
		now: Timestamp,
	) -> Result<Entitlement, ApiError> {
		let subscriber = parse_address(subscriber_address, "subscriber")?;
		let owned_message = message.to_owned();
		let challenge = SolanaBillingChallenge::query()
			.filter(|t| t.user_id.eq(user_id) & t.message.eq(owned_message))
			.first(db)
			.await?
			.ok_or_else(|| ApiError::not_found("Subscription challenge not found"))?;
		if challenge.used_at.is_some() {
			return Err(ApiError::validation(
				"Subscription challenge was already used",
			));
		}
		if challenge.expires_at <= now {
			return Err(ApiError::validation("Subscription challenge expired"));
		}
		if !verify_ownership(&subscriber, message, signature_base58) {
			return Err(ApiError::validation("Invalid wallet signature"));
		}

		let subscription = address::subscription_delegation(&self.plan, &subscriber)
			.ok_or_else(|| ApiError::validation("Subscription account not found on chain"))?
			.to_string();
		let snapshot = self
			.chain
			.fetch_subscription(&subscription)
			.await
			.map_err(|_| errors::provider_failed("solana", "subscription read"))?;
		self.require_matching(snapshot.as_ref(), &subscription, &subscriber.to_string())?;

		if !claim(db, challenge.id, now).await? {
			return Err(ApiError::validation(
				"Subscription challenge was already used",
			));
		}

		// Subscribing only creates the delegation; nothing has been paid yet.
		// Collect the first period now, unless an earlier confirmation of the
		// same delegation already did and its period is still running.
		if let Some(existing) = entitlements::active_for(db, user_id, now).await?
			&& existing.source == EntitlementSource::Solana.as_str()
			&& existing.external_id == subscription
		{
			return Ok(existing);
		}
		let transfer = TransferRequest {
			subscription_address: subscription.clone(),
			plan_address: self.plan_address.clone(),
			subscriber_address: subscriber.to_string(),
			mint_address: self.usdc_mint.clone(),
			amount_base_units: terms::AMOUNT_BASE_UNITS,
		};
		if self.chain.transfer_subscription(&transfer).await.is_err() {
			release(db, challenge.id).await?;
			return Err(errors::provider_failed("solana", "first payment"));
		}
		entitlements::record(
			db,
			&SubscriptionUpdate {
				user_id,
				source: EntitlementSource::Solana,
				external_id: subscription,
				status: EntitlementStatus::Active,
				current_period_start: now,
				current_period_end: now + Duration::seconds(terms::PERIOD_SECONDS),
				plan_id: None,
			},
		)
		.await
	}

	fn require_matching(
		&self,
		snapshot: Option<&SubscriptionSnapshot>,
		subscription_address: &str,
		subscriber_address: &str,
	) -> Result<(), ApiError> {
		let Some(snapshot) = snapshot else {
			return Err(ApiError::validation(
				"Subscription account not found on chain",
			));
		};
		let matches = snapshot.subscription_address == subscription_address
			&& snapshot.plan_address == self.plan_address
			&& snapshot.subscriber_address == subscriber_address
			&& snapshot.plan_active
			&& snapshot.subscription_active
			&& snapshot.amount_base_units == terms::AMOUNT_BASE_UNITS
			&& snapshot.period_seconds == terms::PERIOD_SECONDS;
		if matches {
			Ok(())
		} else {
			Err(ApiError::validation(
				"Subscription does not match the plan terms",
			))
		}
	}
}

/// Marks the challenge used if nobody has yet. Returns whether this call
/// claimed it.
async fn claim(db: &Db, id: Id<SolanaBillingChallenge>, now: Timestamp) -> Result<bool, ApiError> {
	let claimed = SolanaBillingChallenge::update()
		.filter(|t| t.id.eq(id) & t.used_at.is_null())
		.set(|t| t.used_at, Some(now))
		.run(db)
		.await?;
	Ok(claimed == 1)
}

async fn release(db: &Db, id: Id<SolanaBillingChallenge>) -> Result<(), ApiError> {
	SolanaBillingChallenge::update()
		.filter(|t| t.id.eq(id))
		.set(|t| t.used_at, None::<Timestamp>)
		.run(db)
		.await?;
	Ok(())
}

/// Whether `signature_base58` is the subscriber's Ed25519 signature over the
/// UTF-8 message.
fn verify_ownership(subscriber: &Address, message: &str, signature_base58: &str) -> bool {
	let Some(bytes) = address::base58_decode(signature_base58.trim()) else {
		return false;
	};
	let Ok(bytes) = <[u8; 64]>::try_from(bytes) else {
		return false;
	};
	let Ok(key) = VerifyingKey::from_bytes(&subscriber.0) else {
		return false;
	};
	key.verify(message.as_bytes(), &Signature::from_bytes(&bytes))
		.is_ok()
}

/// 24 random bytes as hex.
fn random_nonce() -> String {
	let mut bytes = Vec::with_capacity(32);
	bytes.extend_from_slice(Uuid::new_v4().as_bytes());
	bytes.extend_from_slice(Uuid::new_v4().as_bytes());
	bytes.iter().take(24).map(|b| format!("{b:02x}")).collect()
}
