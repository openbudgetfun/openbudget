//! Decodes the on-chain accounts the subscription rail reads.
//!
//! Layouts come from `solana_kit`'s generated clients. Each decoder reads
//! the fields it knows and ignores anything after them, so a program upgrade
//! that appends a field does not stop collection.

use solana_kit_core::codecs::Decoder;
use solana_kit_core::codecs::Limits;
use solana_kit_core::codecs::Reader;
use solana_kit_subscriptions::AccountKind;
use solana_kit_subscriptions::Plan;
use solana_kit_subscriptions::PlanCodec;
use solana_kit_subscriptions::SubscriptionAuthority;
use solana_kit_subscriptions::SubscriptionAuthorityCodec;
use solana_kit_subscriptions::SubscriptionDelegation;
use solana_kit_subscriptions::SubscriptionDelegationCodec;
use solana_kit_subscriptions::identify_account;
use solana_kit_token::Token;
use solana_kit_token::TokenCodec;

/// More than any account or instruction of the rail holds.
pub(crate) const LIMITS: Limits = Limits::new(4096, 4096);

/// The accounts that decide what a wallet has to approve. An account that
/// does not exist, or belongs to another program, is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalletAccounts {
	/// The wallet's SOL, in lamports.
	pub lamports: u64,
	/// The wallet's associated token account for the plan's mint.
	pub usdc: Option<Token>,
	pub authority: Option<SubscriptionAuthority>,
	pub subscription: Option<SubscriptionDelegation>,
	pub plan: Option<Plan>,
}

fn read<T>(codec: impl Decoder<T>, data: &[u8]) -> Option<T> {
	codec.read(&mut Reader::new(data, LIMITS).ok()?).ok()
}

fn read_kind<T>(kind: AccountKind, codec: impl Decoder<T>, data: &[u8]) -> Option<T> {
	(identify_account(data) == Ok(kind)).then(|| read(codec, data))?
}

pub(crate) fn subscription(data: &[u8]) -> Option<SubscriptionDelegation> {
	read_kind(
		AccountKind::SubscriptionDelegation,
		SubscriptionDelegationCodec,
		data,
	)
}

pub(crate) fn authority(data: &[u8]) -> Option<SubscriptionAuthority> {
	read_kind(
		AccountKind::SubscriptionAuthority,
		SubscriptionAuthorityCodec,
		data,
	)
}

pub(crate) fn plan(data: &[u8]) -> Option<Plan> {
	read_kind(AccountKind::Plan, PlanCodec, data)
}

pub(crate) fn token(data: &[u8]) -> Option<Token> {
	read(TokenCodec, data)
}
