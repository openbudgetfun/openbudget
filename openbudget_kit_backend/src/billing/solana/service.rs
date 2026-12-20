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
use super::payments;
use super::payments::FirstCharge;
use super::payments::Rail;
use super::payments::Settlement;
use crate::api::codec::ApiError;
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
	origin: String,
	holder: String,
}

/// The longest challenge message accepted back from a client.
const MAX_MESSAGE_BYTES: usize = 2048;

/// The first line of every challenge message.
pub const CHALLENGE_TITLE: &str = "OpenBudget Plus subscription";

impl SolanaBillingService {
	/// A service for `plan_address` paid in `usdc_mint`, for the app at
	/// `origin`.
	///
	/// # Errors
	///
	/// `BillingRailUnavailableException` for an unusable address.
	pub fn new(
		chain: Arc<dyn SolanaBillingChain>,
		plan_address: &str,
		usdc_mint: &str,
		origin: &str,
	) -> Result<Self, ApiError> {
		let plan = parse_address(plan_address, "plan")?;
		let mint = parse_address(usdc_mint, "mint")?;
		Ok(Self {
			chain,
			plan,
			plan_address: plan.to_string(),
			usdc_mint: mint.to_string(),
			origin: origin.trim_end_matches('/').to_owned(),
			holder: format!("confirm-{}", Uuid::new_v4()),
		})
	}

	/// Creates a one-time message the subscriber signs with
	/// `subscriber_address` to prove they own the wallet. The message names
	/// the account, the wallet, this app's origin and every term of the
	/// charge, so a signature cannot be replayed for anything else.
	///
	/// # Errors
	///
	/// `BillingRailUnavailableException` for an unusable wallet address, or
	/// when the challenge cannot be stored.
	pub async fn create_challenge(
		&self,
		db: &Db,
		user_id: Id<AuthAccount>,
		subscriber_address: &str,
		now: Timestamp,
	) -> Result<String, ApiError> {
		let subscriber = parse_wallet(subscriber_address)?;
		let expires_at = now + Duration::minutes(CHALLENGE_LIFETIME_MINUTES);
		let message = challenge_message(&ChallengeTerms {
			user_id: &user_id.to_string(),
			wallet: &subscriber.to_string(),
			origin: &self.origin,
			plan: &self.plan_address,
			mint: &self.usdc_mint,
			recipient: &self.chain.collector_address(),
			nonce: &random_nonce(),
			issued_at: now,
			expires_at,
		});
		NewSolanaBillingChallenge {
			user_id,
			message: message.clone(),
			expires_at,
			used_at: None,
		}
		.insert(db)
		.await?;
		Ok(message)
	}

	/// Verifies the signed challenge and the on-chain subscription, collects
	/// the first period, then records the entitlement.
	///
	/// The challenge is claimed atomically (and only while unexpired), then
	/// the first period's charge is reserved in a database transaction that
	/// establishes which account owns the subscription, before anything is
	/// signed. A retry reuses that reservation: a charge already submitted is
	/// looked up by its signature, never replaced by a fresh transfer.
	///
	/// # Errors
	///
	/// `NotFoundException` for another person's or an unknown challenge,
	/// `ValidationException` for a used or expired challenge, a challenge
	/// issued for another wallet, a bad signature or a delegation that does
	/// not match the plan, `ForbiddenException` when the subscription belongs
	/// to another account, `BillingPaymentInProgressException` while another
	/// request works on the charge, `BillingPaymentPendingException` when the
	/// charge was sent and its outcome is not known yet, and
	/// `BillingProviderException` when the first payment definitely failed.
	pub async fn confirm_subscription(
		&self,
		db: &Db,
		user_id: Id<AuthAccount>,
		subscriber_address: &str,
		message: &str,
		signature_base58: &str,
		now: Timestamp,
	) -> Result<Entitlement, ApiError> {
		let subscriber = parse_wallet(subscriber_address)?;
		if message.len() > MAX_MESSAGE_BYTES {
			return Err(ApiError::not_found("Subscription challenge not found"));
		}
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
		if challenge_wallet(&challenge.message) != Some(subscriber.to_string().as_str()) {
			return Err(ApiError::validation(
				"Subscription challenge was issued for another wallet",
			));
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
		// Collect the first period now, unless it is already paid.
		let payment =
			match payments::reserve_first(db, user_id, &subscription, &subscriber.to_string(), now).await? {
				FirstCharge::AlreadyPaid(existing) => return Ok(existing),
				FirstCharge::Payment(payment) => payment,
			};
		if !payments::take_lease(db, payment.id, &self.holder, now).await? {
			return Err(errors::payment_in_progress());
		}
		let rail = Rail {
			plan_address: &self.plan_address,
			usdc_mint: &self.usdc_mint,
		};
		match payments::settle(db, self.chain.as_ref(), &rail, payment.id, &self.holder).await? {
			Settlement::Confirmed(entitlement) => Ok(entitlement),
			Settlement::Failed => {
				release(db, challenge.id).await?;
				Err(errors::provider_failed("solana", "first payment"))
			}
			Settlement::Pending => Err(errors::payment_pending()),
			Settlement::Busy => Err(errors::payment_in_progress()),
		}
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

/// Parses a wallet address a client sent, bounded before decoding.
fn parse_wallet(value: &str) -> Result<Address, ApiError> {
	Address::parse(value).ok_or_else(|| ApiError::validation("Invalid Solana wallet address"))
}

/// Everything a challenge message names.
pub(crate) struct ChallengeTerms<'a> {
	pub user_id: &'a str,
	pub wallet: &'a str,
	pub origin: &'a str,
	pub plan: &'a str,
	pub mint: &'a str,
	pub recipient: &'a str,
	pub nonce: &'a str,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
}

const WALLET_LINE: &str = "Wallet: ";

/// The message a subscriber signs, one fact per line.
pub(crate) fn challenge_message(terms_of: &ChallengeTerms<'_>) -> String {
	let usdc = terms::AMOUNT_BASE_UNITS / 1_000_000;
	let days = terms::PERIOD_SECONDS / (24 * 60 * 60);
	format!(
		"{CHALLENGE_TITLE}\n\
		 Account: {}\n\
		 {WALLET_LINE}{}\n\
		 Origin: {}\n\
		 Plan: {}\n\
		 Mint: {}\n\
		 Amount: {} base units ({usdc} USDC) every {days} days\n\
		 Recipient: {}\n\
		 Nonce: {}\n\
		 Issued: {}\n\
		 Expires: {}",
		terms_of.user_id,
		terms_of.wallet,
		terms_of.origin,
		terms_of.plan,
		terms_of.mint,
		terms::AMOUNT_BASE_UNITS,
		terms_of.recipient,
		terms_of.nonce,
		terms_of.issued_at.to_rfc3339_opts(SecondsFormat::Millis, true),
		terms_of.expires_at.to_rfc3339_opts(SecondsFormat::Millis, true),
	)
}

/// The wallet a stored challenge was issued for.
fn challenge_wallet(message: &str) -> Option<&str> {
	message.lines().find_map(|line| line.strip_prefix(WALLET_LINE))
}

/// Marks the challenge used if nobody has yet and it has not expired.
/// Returns whether this call claimed it.
async fn claim(db: &Db, id: Id<SolanaBillingChallenge>, now: Timestamp) -> Result<bool, ApiError> {
	let claimed = SolanaBillingChallenge::update()
		.filter(|t| t.id.eq(id) & t.used_at.is_null() & t.expires_at.gt(now))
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

/// Deletes challenges that can no longer be confirmed. Returns how many.
///
/// # Errors
///
/// When the database cannot be written.
pub async fn delete_expired_challenges(db: &Db, now: Timestamp) -> Result<u64, ApiError> {
	Ok(SolanaBillingChallenge::query()
		.filter(|t| t.expires_at.lte(now))
		.delete(db)
		.await?)
}

/// Whether `signature_base58` is the subscriber's Ed25519 signature over the
/// UTF-8 message.
fn verify_ownership(subscriber: &Address, message: &str, signature_base58: &str) -> bool {
	let Some(bytes) = address::base58_decode_bounded(signature_base58.trim(), address::MAX_SIGNATURE_BASE58) else {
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

#[cfg(test)]
mod tests {
	use super::*;

	#[tokio::test]
	async fn the_claim_itself_refuses_an_expired_challenge() {
		let db = openbudget_db::open_in_memory().await.unwrap();
		let email = leptoskit_db::Email::parse("claim@billing.openbudget.test").unwrap();
		let user_id = leptoskit_auth::ensure_verified_email_account(&db.system("openbudget-auth"), &email)
			.await
			.unwrap();
		let now = chrono::Utc::now();
		let challenge = NewSolanaBillingChallenge {
			user_id,
			message: "claim test".into(),
			expires_at: now,
			used_at: None,
		}
		.insert(&db)
		.await
		.unwrap();
		// Expiry passed between the caller's check and the claim.
		assert!(!claim(&db, challenge.id, now).await.unwrap());
		assert!(!claim(&db, challenge.id, now + Duration::seconds(1)).await.unwrap());
		assert!(claim(&db, challenge.id, now - Duration::seconds(1)).await.unwrap());
		assert!(!claim(&db, challenge.id, now - Duration::seconds(1)).await.unwrap());
	}
}
