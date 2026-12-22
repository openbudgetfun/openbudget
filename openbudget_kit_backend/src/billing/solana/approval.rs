//! What a wallet has to approve to start, resume or cancel its subscription.
//!
//! The server reads the wallet's accounts, picks the one step that gets it
//! subscribed, and builds that transaction with `solana_kit_subscriptions`.
//! The wallet signs it; the server never holds a wallet's key.
//!
//! Subscribing takes two instructions in one transaction. The first opens
//! the program's authority over the wallet's USDC and approves it on the
//! token account. The second subscribes to the plan, which is what limits
//! the program to 20 USDC every 30 days. Nothing is paid until the
//! collector's transfer.

use solana_kit_associated_token_account::TOKEN_PROGRAM;
use solana_kit_core::AccountMeta;
use solana_kit_core::AccountRole;
use solana_kit_core::Address;
use solana_kit_core::Instruction;
use solana_kit_core::transaction::Lifetime;
use solana_kit_core::transaction::Message;
use solana_kit_core::transaction::Transaction;
use solana_kit_core::transaction::Version;
use solana_kit_subscriptions::CancelSubscription;
use solana_kit_subscriptions::CancelSubscriptionAccounts;
use solana_kit_subscriptions::DefaultError;
use solana_kit_subscriptions::InitSubscriptionAuthority;
use solana_kit_subscriptions::InitSubscriptionAuthorityAccounts;
use solana_kit_subscriptions::Plan;
use solana_kit_subscriptions::ResumeData;
use solana_kit_subscriptions::ResumeSubscription;
use solana_kit_subscriptions::ResumeSubscriptionAccounts;
use solana_kit_subscriptions::RevokeDelegation;
use solana_kit_subscriptions::RevokeDelegationAccounts;
use solana_kit_subscriptions::Subscribe;
use solana_kit_subscriptions::SubscribeAccounts;
use solana_kit_subscriptions::SubscribeData;
use solana_kit_subscriptions::SubscriptionDelegation;

use super::accounts::LIMITS;
use super::accounts::WalletAccounts;
use super::address;
use super::chain::Blockhash;
use super::chain::ChainError;
use crate::billing::plan::solana as terms;

/// `PlanStatus::Active` in the program.
const PLAN_ACTIVE: u8 = 1;

/// The program's stand-in for the id of an authority opened earlier in the
/// same transaction.
const AUTHORITY_OPENED_HERE: i64 = i64::MIN;

/// The network's fee for one signature, in lamports.
const SIGNATURE_FEE: u64 = 5_000;
/// Account sizes in bytes, which set their one-time deposits.
const AUTHORITY_BYTES: u64 = 106;
const SUBSCRIPTION_BYTES: u64 = 155;

/// The deposit that keeps an account of `bytes` open, in lamports.
const fn deposit(bytes: u64) -> u64 {
	(128 + bytes) * 6_960
}

/// What to ask of a wallet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
	/// The chain is already as wanted.
	Done,
	/// The wallet approves these instructions in one transaction.
	Approve(Vec<Instruction>),
	/// The wallet holds less USDC than one period costs.
	NeedsUsdc,
	/// The wallet holds too little SOL for the deposits and the fee.
	NeedsSol,
	/// The wallet reset its authority after subscribing. The program takes no
	/// payment from the old subscription and allows no new one until the old
	/// one has been cancelled and has ended.
	Reset,
}

/// Whether the plan account sells exactly the plan OpenBudget offers.
pub(crate) fn sells_plus(plan: &Plan, mint: &Address, now_seconds: i64) -> bool {
	plan.status == PLAN_ACTIVE
		&& plan.data.mint == *mint
		&& plan.data.terms.amount == terms::AMOUNT_BASE_UNITS
		&& plan.data.terms.period_hours == terms::PERIOD_HOURS
		&& (plan.data.end_ts == 0 || plan.data.end_ts > now_seconds)
}

/// The step that leaves `subscriber` with a subscription the collector can
/// charge.
///
/// # Errors
///
/// When the plan account does not sell the plan OpenBudget offers, or an
/// address cannot be derived.
pub(crate) fn subscribe(
	plan_address: &Address,
	mint: &Address,
	subscriber: &Address,
	accounts: &WalletAccounts,
	now_seconds: i64,
) -> Result<Step, ChainError> {
	let plan = accounts
		.plan
		.as_ref()
		.filter(|plan| sells_plus(plan, mint, now_seconds))
		.ok_or_else(|| ChainError("the plan account does not sell this plan".into()))?;
	let authority = address::authority(subscriber, mint).ok_or_else(underivable)?;
	let wallet = Wallet {
		plan_address,
		plan,
		mint,
		subscriber,
		authority,
	};

	// An approval on the token account lets the authority move its USDC.
	let approved = accounts.usdc.as_ref().is_some_and(|usdc| {
		usdc.delegate == Some(authority) && usdc.delegated_amount >= terms::AMOUNT_BASE_UNITS
	});
	let mut instructions = Vec::new();
	let mut deposits = 0;
	if accounts.authority.is_none() || !approved {
		instructions.push(wallet.open_authority()?);
	}
	if accounts.authority.is_none() {
		deposits += deposit(AUTHORITY_BYTES);
	}
	let init_id = accounts
		.authority
		.as_ref()
		.map_or(AUTHORITY_OPENED_HERE, |authority| authority.init_id);

	let mut paid = false;
	match &accounts.subscription {
		None => {
			instructions.push(wallet.subscribe(init_id)?);
			deposits += deposit(SUBSCRIPTION_BYTES);
		}
		// Ended: close it, which returns its deposit, and start again.
		Some(old) if old.expires_at_ts != 0 && old.expires_at_ts <= now_seconds => {
			instructions.push(wallet.close(old)?);
			instructions.push(wallet.subscribe(init_id)?);
		}
		Some(held) if held.header.init_id != init_id => return Ok(Step::Reset),
		Some(held) => {
			paid = !period_open(held, now_seconds);
			if held.expires_at_ts != 0 {
				instructions.push(wallet.resume(held.expires_at_ts)?);
			}
		}
	}

	// The first period is charged straight after the approval.
	let usdc = accounts.usdc.as_ref().map_or(0, |usdc| usdc.amount);
	if !paid && usdc < terms::AMOUNT_BASE_UNITS {
		return Ok(Step::NeedsUsdc);
	}
	Ok(affordable(instructions, accounts.lamports, deposits))
}

/// The step that stops `subscriber`'s subscription from renewing.
///
/// # Errors
///
/// When an address cannot be derived.
pub(crate) fn cancel(
	plan_address: &Address,
	subscriber: &Address,
	accounts: &WalletAccounts,
) -> Result<Step, ChainError> {
	let renews = accounts
		.subscription
		.as_ref()
		.is_some_and(|held| held.expires_at_ts == 0);
	if !renews {
		return Ok(Step::Done);
	}
	let instruction = CancelSubscriptionAccounts {
		subscriber: *subscriber,
		plan_pda: *plan_address,
		subscription_pda: None,
		event_authority: None,
		self_program: None,
	}
	.instruction(&CancelSubscription {}, LIMITS)
	.map_err(unbuildable)?;
	Ok(affordable(vec![instruction], accounts.lamports, 0))
}

fn affordable(instructions: Vec<Instruction>, lamports: u64, deposits: u64) -> Step {
	if instructions.is_empty() {
		Step::Done
	} else if lamports < deposits + SIGNATURE_FEE + deposit(0) {
		// A wallet that pays a fee has to keep its own deposit.
		Step::NeedsSol
	} else {
		Step::Approve(instructions)
	}
}

/// Whether the program would let one more payment through now. It allows the
/// plan's amount once per period, counted from when the wallet subscribed.
pub(crate) fn period_open(held: &SubscriptionDelegation, now_seconds: i64) -> bool {
	solana_kit_subscriptions::period_seconds(held.terms.period_hours)
		.ok()
		.and_then(|seconds| u64::try_from(seconds).ok())
		.is_some_and(|period_seconds| {
			solana_kit_subscriptions::RecurringAllowance {
				period_start: held.current_period_start_ts,
				pulled: held.amount_pulled_in_period,
				amount_per_period: held.terms.amount,
				period_seconds,
				expiry: 0,
			}
			.transfer(terms::AMOUNT_BASE_UNITS, now_seconds)
			.is_ok()
		})
}

/// An unsigned transaction whose fee `payer` pays.
///
/// # Errors
///
/// When the instructions do not fit in one transaction.
pub(crate) fn transaction(
	payer: Address,
	instructions: &[Instruction],
	blockhash: Blockhash,
) -> Result<Transaction, ChainError> {
	// Every wallet can sign the original message version.
	Message::compile(
		Version::Legacy,
		payer,
		Lifetime::Blockhash {
			blockhash: blockhash.hash,
			last_valid_block_height: blockhash.last_valid_block_height,
		},
		instructions,
		&[],
	)
	.map(Transaction::new)
	.map_err(|error| ChainError(error.to_string()))
}

/// The transaction a wallet signed, when it is one this server would send:
/// complete, correctly signed, and for the subscriptions program. A wallet
/// may have added its own fee or safety instructions, so it is not compared
/// with the one the wallet was given.
pub(crate) fn signed_transaction(bytes: &[u8]) -> Option<Transaction> {
	let transaction = Transaction::decode(bytes).ok()?;
	transaction.verify().ok()?;
	let message = transaction.message();
	message
		.instructions()
		.iter()
		.any(|instruction| {
			message.static_accounts().get(usize::from(instruction.program_index()))
				== Some(&solana_kit_subscriptions::PROGRAM)
		})
		.then_some(transaction)
}

struct Wallet<'a> {
	plan_address: &'a Address,
	plan: &'a Plan,
	mint: &'a Address,
	subscriber: &'a Address,
	authority: Address,
}

impl Wallet<'_> {
	/// Opens the program's authority over the wallet's USDC when there is
	/// none, and approves it on the token account.
	fn open_authority(&self) -> Result<Instruction, ChainError> {
		InitSubscriptionAuthorityAccounts {
			owner: *self.subscriber,
			subscription_authority: Some(self.authority),
			token_mint: *self.mint,
			user_ata: address::token_account(self.subscriber, self.mint).ok_or_else(underivable)?,
			system_program: None,
			token_program: TOKEN_PROGRAM,
			payer: None,
		}
		.instruction(&InitSubscriptionAuthority {}, LIMITS)
		.map_err(unbuildable)
	}

	/// Subscribes to exactly the terms read from the plan; the program
	/// refuses if they have changed since.
	fn subscribe(&self, init_id: i64) -> Result<Instruction, ChainError> {
		SubscribeAccounts {
			subscriber: *self.subscriber,
			merchant: self.plan.owner,
			plan_pda: *self.plan_address,
			subscription_pda: None,
			subscription_authority_pda: self.authority,
			system_program: None,
			event_authority: None,
			self_program: None,
			payer: None,
		}
		.instruction(
			&Subscribe {
				subscribe_data: SubscribeData {
					plan_id: self.plan.data.plan_id,
					plan_bump: self.plan.bump,
					expected_mint: *self.mint,
					expected_amount: self.plan.data.terms.amount,
					expected_period_hours: self.plan.data.terms.period_hours,
					expected_created_at: self.plan.data.terms.created_at,
					expected_subscription_authority_init_id: init_id,
				},
			},
			LIMITS,
		)
		.map_err(unbuildable)
	}

	fn resume(&self, expires_at_ts: i64) -> Result<Instruction, ChainError> {
		ResumeSubscriptionAccounts {
			subscriber: *self.subscriber,
			plan_pda: *self.plan_address,
			subscription_pda: None,
			subscription_authority: self.authority,
			event_authority: None,
			self_program: None,
		}
		.instruction(
			&ResumeSubscription {
				resume_data: ResumeData {
					expected_expires_at_ts: expires_at_ts,
				},
			},
			LIMITS,
		)
		.map_err(unbuildable)
	}

	/// Closes an ended subscription. For a subscription the program also
	/// takes the plan, and the original payer when that was someone else.
	fn close(&self, old: &SubscriptionDelegation) -> Result<Instruction, ChainError> {
		let mut instruction = RevokeDelegationAccounts {
			authority: *self.subscriber,
			delegation_account: address::subscription(self.plan_address, self.subscriber)
				.ok_or_else(underivable)?,
		}
		.instruction(&RevokeDelegation {}, LIMITS)
		.map_err(unbuildable)?;
		instruction.accounts.push(AccountMeta {
			address: *self.plan_address,
			role: AccountRole::Readonly,
		});
		if old.header.payer != *self.subscriber {
			instruction.accounts.push(AccountMeta {
				address: old.header.payer,
				role: AccountRole::Writable,
			});
		}
		Ok(instruction)
	}
}

fn underivable() -> ChainError {
	ChainError("no derived address".into())
}

fn unbuildable(error: DefaultError) -> ChainError {
	ChainError(format!("instruction not built: {error:?}"))
}
