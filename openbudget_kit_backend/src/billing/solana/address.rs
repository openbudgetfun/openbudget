//! The Solana addresses the subscription rail uses, derived with
//! `solana_kit`.

pub use solana_kit_core::Address;
use solana_kit_associated_token_account::AssociatedTokenSeeds;
use solana_kit_associated_token_account::TOKEN_PROGRAM;

/// Parses base58 text that decodes to exactly 32 bytes. Longer text than an
/// address can have is refused before it is decoded.
#[must_use]
pub fn parse(text: &str) -> Option<Address> {
	text.trim().parse().ok()
}

/// The subscription a wallet holds under a plan.
#[must_use]
pub fn subscription(plan: &Address, subscriber: &Address) -> Option<Address> {
	solana_kit_subscriptions::find_subscription_delegation(*plan, *subscriber)
		.ok()
		.map(|derived| derived.address())
}

/// The program's authority over a wallet's balance of one mint.
#[must_use]
pub fn authority(subscriber: &Address, mint: &Address) -> Option<Address> {
	solana_kit_subscriptions::find_subscription_authority(*subscriber, *mint)
		.ok()
		.map(|derived| derived.address())
}

/// The associated token account of `owner` for `mint`.
#[must_use]
pub fn token_account(owner: &Address, mint: &Address) -> Option<Address> {
	AssociatedTokenSeeds {
		owner: *owner,
		token_program: TOKEN_PROGRAM,
		mint: *mint,
	}
	.find()
	.ok()
	.map(|derived| derived.address())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn addresses_parse_only_32_bytes() {
		assert_eq!(
			parse("11111111111111111111111111111111"),
			Some(Address::from_bytes([0; 32]))
		);
		assert_eq!(
			parse(" EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v ").unwrap().to_string(),
			"EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"
		);
		for bad in ["", "abc", "0OIl", &"2".repeat(100_000)] {
			assert!(parse(bad).is_none());
		}
	}

	#[test]
	fn the_program_is_the_deployed_one() {
		assert_eq!(
			solana_kit_subscriptions::PROGRAM.to_string(),
			"De1egAFMkMWZSN5rYXRj9CAdheBamobVNubTsi9avR44"
		);
	}
}
