//! Prepares what a wallet approves, issues and verifies wallet ownership
//! challenges, records the subscription once it exists on chain and its first
//! period is paid, and records its cancellation.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::Duration;
use chrono::SecondsFormat;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Db;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_db::NewSolanaBillingChallenge;
use openbudget_db::SolanaBillingChallenge;
use openbudget_db::Timestamp;
use serde::Serialize;
use solana_kit_core::Signature;
use uuid::Uuid;

use super::address;
use super::address::Address;
use super::approval;
use super::approval::Step;
use super::chain::ChainError;
use super::chain::SolanaBillingChain;
use super::chain::SubscriptionSnapshot;
use super::chain::TransferStatus;
use super::payments;
use super::payments::FirstCharge;
use super::payments::Rail;
use super::payments::Settlement;
use crate::api::codec::ApiError;
use crate::billing::entitlements;
use crate::billing::entitlements::EntitlementSource;
use crate::billing::entitlements::EntitlementStatus;
use crate::billing::errors;
use crate::billing::plan::solana as terms;

/// How long a challenge may be signed and confirmed: ten minutes.
pub const CHALLENGE_LIFETIME_MINUTES: i64 = 10;

/// The plan's terms and addresses, and the network its wallets use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SolanaPlanView {
	/// The network as wallets name it, such as `solana:mainnet`.
	pub chain: &'static str,
	pub plan_address: String,
	pub program_address: String,
	pub usdc_mint: String,
	pub amount_base_units: u64,
	pub period_seconds: i64,
}

/// What a wallet has to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalStatus {
	/// Sign `transactionBase64`.
	Approve,
	/// Nothing: the chain is already as wanted.
	Ready,
	/// Hold enough USDC for one period.
	NeedsUsdc,
	/// Hold enough SOL for the one-time deposits and the network fee.
	NeedsSol,
	/// Use another wallet: this one reset an earlier subscription, which has
	/// to be cancelled and end first.
	Reset,
}

/// The next step for the wallet at `subscriber_address`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SolanaApprovalView {
	pub status: ApprovalStatus,
	pub subscriber_address: String,
	/// The unsigned transaction, only when `status` is `approve`.
	pub transaction_base64: Option<String>,
}

/// USDC on Solana's public test network.
const DEVNET_USDC: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";

/// The network a mint is used on, as wallets name it.
fn chain_of(mint: &Address) -> &'static str {
	if mint.to_string() == DEVNET_USDC {
		"solana:devnet"
	} else {
		"solana:mainnet"
	}
}

/// Parses a configured or supplied address. A bad one means the rail cannot
/// be used, as the old server reported it.
pub(crate) fn parse_address(value: &str, label: &str) -> Result<Address, ApiError> {
	address::parse(value)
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
		chain: chain_of(&mint),
		plan_address: plan.to_string(),
		program_address: solana_kit_subscriptions::PROGRAM.to_string(),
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
	mint: Address,
	plan_address: String,
	usdc_mint: String,
	origin: String,
	holder: String,
}

/// The longest base64 transaction accepted from a client. A transaction is at
/// most 1,232 bytes on the wire.
const MAX_TRANSACTION_BASE64: usize = 1_644;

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
			mint,
			plan_address: plan.to_string(),
			usdc_mint: mint.to_string(),
			origin: origin.trim_end_matches('/').to_owned(),
			holder: format!("confirm-{}", Uuid::new_v4()),
		})
	}

	/// What the wallet has to do to hold a subscription this server can
	/// charge.
	///
	/// # Errors
	///
	/// `ValidationException` for an unusable wallet address,
	/// `ForbiddenException` for a wallet that pays for another account, and
	/// `BillingProviderException` when the chain cannot be read or the plan
	/// account does not sell the plan OpenBudget offers.
	pub async fn prepare_subscription(
		&self,
		db: &Db,
		user_id: Id<AuthAccount>,
		subscriber_address: &str,
		now: Timestamp,
	) -> Result<SolanaApprovalView, ApiError> {
		let subscriber = parse_wallet(subscriber_address)?;
		let subscription = address::subscription(&self.plan, &subscriber)
			.ok_or_else(|| ApiError::validation("Invalid Solana wallet address"))?;
		payments::require_unclaimed(db, user_id, &subscription.to_string()).await?;
		let accounts = self.chain.wallet_accounts(&subscriber).await.map_err(unreadable)?;
		let step = approval::subscribe(&self.plan, &self.mint, &subscriber, &accounts, now.timestamp())
			.map_err(unreadable)?;
		self.approval(subscriber, step).await
	}

	/// What the wallet has to do to stop the account's subscription from
	/// renewing.
	///
	/// # Errors
	///
	/// `NotFoundException` when the account has no renewing Solana
	/// subscription, and `BillingProviderException` when the chain cannot be
	/// read.
	pub async fn prepare_cancellation(
		&self,
		db: &Db,
		user_id: Id<AuthAccount>,
	) -> Result<SolanaApprovalView, ApiError> {
		let held = renewing(db, user_id).await?;
		let snapshot = self.chain.fetch_subscription(&held.external_id).await.map_err(unreadable)?;
		let Some(subscriber) = snapshot.and_then(|held| address::parse(&held.subscriber_address)) else {
			// Closed on chain, so nothing is left to cancel there.
			return Ok(SolanaApprovalView {
				status: ApprovalStatus::Ready,
				subscriber_address: String::new(),
				transaction_base64: None,
			});
		};
		let accounts = self.chain.wallet_accounts(&subscriber).await.map_err(unreadable)?;
		let step = approval::cancel(&self.plan, &subscriber, &accounts).map_err(unreadable)?;
		self.approval(subscriber, step).await
	}

	async fn approval(
		&self,
		subscriber: Address,
		step: Step,
	) -> Result<SolanaApprovalView, ApiError> {
		let (status, transaction_base64) = match step {
			Step::Done => (ApprovalStatus::Ready, None),
			Step::NeedsUsdc => (ApprovalStatus::NeedsUsdc, None),
			Step::NeedsSol => (ApprovalStatus::NeedsSol, None),
			Step::Reset => (ApprovalStatus::Reset, None),
			Step::Approve(instructions) => {
				let blockhash = self.chain.latest_blockhash().await.map_err(unreadable)?;
				let wire = approval::transaction(subscriber, &instructions, blockhash)
					.map_err(unreadable)?
					.encode(false)
					.map_err(|_| errors::provider_failed("solana", "transaction build"))?;
				(ApprovalStatus::Approve, Some(STANDARD.encode(wire)))
			}
		};
		Ok(SolanaApprovalView {
			status,
			subscriber_address: subscriber.to_string(),
			transaction_base64,
		})
	}

	/// Submits a transaction a wallet signed and waits until it is confirmed.
	/// Only complete, correctly signed transactions for the subscriptions
	/// program are sent.
	///
	/// # Errors
	///
	/// `ValidationException` for any other transaction, and
	/// `BillingProviderException` when it failed or its outcome is unknown.
	/// Either way the next prepared step starts from what the chain says.
	pub async fn submit(&self, transaction_base64: &str) -> Result<(), ApiError> {
		let transaction = (transaction_base64.len() <= MAX_TRANSACTION_BASE64)
			.then(|| STANDARD.decode(transaction_base64).ok())
			.flatten()
			.and_then(|bytes| approval::signed_transaction(&bytes))
			.ok_or_else(|| ApiError::validation("Invalid signed Solana transaction"))?;
		match self.chain.send_signed(&transaction).await {
			Ok(TransferStatus::Confirmed) => Ok(()),
			Ok(TransferStatus::Failed | TransferStatus::Pending) | Err(_) => {
				Err(errors::provider_failed("solana", "wallet approval"))
			}
		}
	}

	/// Records that the account's subscription no longer renews, once the
	/// chain says so. The plan stays until its paid period ends.
	///
	/// # Errors
	///
	/// `NotFoundException` when the account has no renewing Solana
	/// subscription, `ValidationException` while the subscription still
	/// renews on chain, and `BillingProviderException` when the chain cannot
	/// be read.
	pub async fn confirm_cancellation(
		&self,
		db: &Db,
		user_id: Id<AuthAccount>,
	) -> Result<Entitlement, ApiError> {
		let mut held = renewing(db, user_id).await?;
		let snapshot = self.chain.fetch_subscription(&held.external_id).await.map_err(unreadable)?;
		if snapshot.is_some_and(|snapshot| snapshot.subscription_active) {
			return Err(ApiError::validation("The subscription still renews on chain"));
		}
		entitlements::set_status_for_period(
			db,
			EntitlementSource::Solana,
			&held.external_id,
			held.current_period_end,
			EntitlementStatus::Canceled,
		)
		.await?;
		held.status = EntitlementStatus::Canceled.as_str().to_owned();
		Ok(held)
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

		let subscription = address::subscription(&self.plan, &subscriber)
			.ok_or_else(|| ApiError::validation("Subscription account not found on chain"))?
			.to_string();
		let snapshot = self
			.chain
			.fetch_subscription(&subscription)
			.await
			.map_err(unreadable)?;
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

/// The chain could not be read, or did not hold what the rail needs. The
/// reason stays in the server's log.
fn unreadable(error: ChainError) -> ApiError {
	eprintln!("billing: {error}");
	errors::provider_failed("solana", "subscription read")
}

/// The account's Solana subscription that will charge again.
async fn renewing(db: &Db, user_id: Id<AuthAccount>) -> Result<Entitlement, ApiError> {
	entitlements::renewing_from(db, user_id, EntitlementSource::Solana)
		.await?
		.ok_or_else(|| ApiError::not_found("No Solana subscription to cancel"))
}

/// Parses a wallet address a client sent, bounded before decoding.
fn parse_wallet(value: &str) -> Result<Address, ApiError> {
	address::parse(value).ok_or_else(|| ApiError::validation("Invalid Solana wallet address"))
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
	signature_base58
		.trim()
		.parse::<Signature>()
		.is_ok_and(|signature| {
			solana_kit_core::crypto::verify(subscriber, message.as_bytes(), &signature).is_ok()
		})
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
