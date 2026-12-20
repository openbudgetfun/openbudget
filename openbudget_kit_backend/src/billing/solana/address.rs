//! Solana addresses: base58 text, program-derived addresses and the
//! well-known programs the subscription rail touches.
//!
//! Kept local so the billing rail needs no Solana SDK: an address is 32
//! bytes, and a program-derived address is the first SHA-256 of the seeds,
//! a bump, the program and a marker that is not an Ed25519 curve point.

use std::fmt;

use curve25519_dalek::edwards::CompressedEdwardsY;
use sha2::Digest;
use sha2::Sha256;

const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// Encodes bytes as base58 (Bitcoin alphabet).
#[must_use]
pub fn base58_encode(bytes: &[u8]) -> String {
	let zeros = bytes.iter().take_while(|&&b| b == 0).count();
	let mut digits: Vec<u8> = Vec::with_capacity(bytes.len() * 138 / 100 + 1);
	for &byte in &bytes[zeros..] {
		let mut carry = u32::from(byte);
		for digit in &mut digits {
			carry += u32::from(*digit) << 8;
			*digit = (carry % 58) as u8;
			carry /= 58;
		}
		while carry > 0 {
			digits.push((carry % 58) as u8);
			carry /= 58;
		}
	}
	let mut text = String::with_capacity(zeros + digits.len());
	text.extend(std::iter::repeat_n('1', zeros));
	text.extend(digits.iter().rev().map(|&d| ALPHABET[d as usize] as char));
	text
}

/// The longest base58 text of a 32-byte address.
pub const MAX_ADDRESS_BASE58: usize = 44;

/// The longest base58 text of 64 bytes: a signature or a keypair.
pub const MAX_SIGNATURE_BASE58: usize = 88;

/// Decodes base58 text no longer than `max_len` characters, or `None` for
/// longer text or a character outside the alphabet. Decoding is quadratic
/// in the length, so untrusted text is bounded before it is decoded.
#[must_use]
pub fn base58_decode_bounded(text: &str, max_len: usize) -> Option<Vec<u8>> {
	if text.len() > max_len {
		return None;
	}
	base58_decode(text)
}

/// Decodes base58 text, or `None` for a character outside the alphabet.
/// Unbounded: use [`base58_decode_bounded`] for anything a client or a
/// remote service sent.
#[must_use]
pub fn base58_decode(text: &str) -> Option<Vec<u8>> {
	let zeros = text.bytes().take_while(|&b| b == b'1').count();
	let mut bytes: Vec<u8> = Vec::with_capacity(text.len());
	for ch in text.bytes().skip(zeros) {
		let mut carry = ALPHABET.iter().position(|&a| a == ch)? as u32;
		for byte in &mut bytes {
			carry += u32::from(*byte) * 58;
			*byte = (carry & 0xff) as u8;
			carry >>= 8;
		}
		while carry > 0 {
			bytes.push((carry & 0xff) as u8);
			carry >>= 8;
		}
	}
	let mut out = vec![0u8; zeros];
	out.extend(bytes.iter().rev());
	Some(out)
}

/// A 32-byte Solana address.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Address(pub [u8; 32]);

impl Address {
	/// Parses base58 text that decodes to exactly 32 bytes.
	#[must_use]
	pub fn parse(text: &str) -> Option<Self> {
		let bytes = base58_decode_bounded(text.trim(), MAX_ADDRESS_BASE58)?;
		Some(Self(bytes.try_into().ok()?))
	}

	/// Whether the address is an Ed25519 public key; program-derived
	/// addresses never are.
	#[must_use]
	pub fn is_on_curve(&self) -> bool {
		CompressedEdwardsY(self.0).decompress().is_some()
	}
}

impl fmt::Display for Address {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&base58_encode(&self.0))
	}
}

impl fmt::Debug for Address {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "Address({self})")
	}
}

fn known(text: &str) -> Address {
	Address::parse(text).expect("well-known address")
}

/// The Solana subscriptions program.
#[must_use]
pub fn subscriptions_program() -> Address {
	known("De1egAFMkMWZSN5rYXRj9CAdheBamobVNubTsi9avR44")
}

/// The SPL Token program.
#[must_use]
pub fn token_program() -> Address {
	known("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")
}

/// The associated token account program.
#[must_use]
pub fn associated_token_program() -> Address {
	known("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
}

/// The system program.
#[must_use]
pub fn system_program() -> Address {
	Address([0; 32])
}

/// Finds the program-derived address for `seeds`, trying bumps from 255
/// down, as `findProgramAddress` does.
#[must_use]
pub fn find_program_address(seeds: &[&[u8]], program: &Address) -> Option<(Address, u8)> {
	for bump in (0..=255u8).rev() {
		let mut hasher = Sha256::new();
		for seed in seeds {
			hasher.update(seed);
		}
		hasher.update([bump]);
		hasher.update(program.0);
		hasher.update(b"ProgramDerivedAddress");
		let candidate = Address(hasher.finalize().into());
		if !candidate.is_on_curve() {
			return Some((candidate, bump));
		}
	}
	None
}

/// The subscription delegation a subscriber holds under a plan.
#[must_use]
pub fn subscription_delegation(plan: &Address, subscriber: &Address) -> Option<Address> {
	find_program_address(
		&[b"subscription", &plan.0, &subscriber.0],
		&subscriptions_program(),
	)
	.map(|(address, _)| address)
}

/// The authority a subscriber granted over one mint.
#[must_use]
pub fn subscription_authority(user: &Address, mint: &Address) -> Option<Address> {
	find_program_address(
		&[b"SubscriptionAuthority", &user.0, &mint.0],
		&subscriptions_program(),
	)
	.map(|(address, _)| address)
}

/// The subscriptions program's event authority.
#[must_use]
pub fn event_authority() -> Option<Address> {
	find_program_address(&[b"event_authority"], &subscriptions_program()).map(|(address, _)| address)
}

/// The associated token account of `owner` for `mint`.
#[must_use]
pub fn associated_token_account(owner: &Address, mint: &Address) -> Option<Address> {
	find_program_address(
		&[&owner.0, &token_program().0, &mint.0],
		&associated_token_program(),
	)
	.map(|(address, _)| address)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn base58_round_trips_and_keeps_leading_zeros() {
		for bytes in [vec![], vec![0], vec![0, 0, 1], vec![255; 32], (0..64).collect()] {
			let text = base58_encode(&bytes);
			assert_eq!(base58_decode(&text).unwrap(), bytes, "{text}");
		}
		assert_eq!(base58_encode(&[0; 32]), "11111111111111111111111111111111");
		assert!(base58_decode("0OIl").is_none());
	}

	#[test]
	fn oversized_base58_is_refused_before_decoding() {
		let long = "2".repeat(100_000);
		assert!(Address::parse(&long).is_none());
		assert!(base58_decode_bounded(&long, MAX_SIGNATURE_BASE58).is_none());
		let at_limit = base58_encode(&[255; 64]);
		assert!(at_limit.len() <= MAX_SIGNATURE_BASE58);
		assert_eq!(
			base58_decode_bounded(&at_limit, MAX_SIGNATURE_BASE58).unwrap(),
			vec![255; 64]
		);
		assert!(base58_encode(&[255; 32]).len() <= MAX_ADDRESS_BASE58);
	}

	#[test]
	fn addresses_parse_only_32_bytes() {
		assert_eq!(
			Address::parse("11111111111111111111111111111111"),
			Some(system_program())
		);
		assert!(Address::parse("abc").is_none());
		let usdc = Address::parse("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v").unwrap();
		assert_eq!(usdc.to_string(), "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
	}

	#[test]
	fn the_usdc_associated_token_account_matches_the_spl_derivation() {
		// The vector solana_kit_associated_token_account's own tests pin.
		let owner = Address::parse("2ojv9BAiHUrvsm9gxDe7fJSzbNZSJcxZvf8dqmWGHG8S").unwrap();
		let mint = Address::parse("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v").unwrap();
		let ata = associated_token_account(&owner, &mint).unwrap();
		assert_eq!(ata.to_string(), "9KaA7vEBUdRCcBWxfuMjxYwKfvu8Us3Cg5gkhVFt2LNk");
		assert!(!ata.is_on_curve());
	}

	#[test]
	fn derived_addresses_are_off_curve_and_differ_by_subscriber() {
		let plan = system_program();
		let a = Address([7; 32]);
		let b = Address([8; 32]);
		let pda_a = subscription_delegation(&plan, &a).unwrap();
		let pda_b = subscription_delegation(&plan, &b).unwrap();
		assert!(!pda_a.is_on_curve());
		assert_ne!(pda_a, pda_b);
	}
}
