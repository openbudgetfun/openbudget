//! Server-side wallet address parser, a port of `openbudget_core`'s
//! `WalletAddressParser`.
//!
//! The app has its own copy of the shape checks
//! (`openbudget_kit_app/src/services/wallet_address.rs`) for instant
//! feedback while typing; the server checks every address again before it
//! stores or reads one, because the app's answer is never trusted. The
//! parser never fails, never reaches the network and never logs its input.

use sha2::Digest;

use super::network::ChainFamily;
use super::network::Network;

/// A refusal: text that is a secret or names an account that cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
	PrivateKey,
	RecoveryPhrase,
	Testnet,
	MultisigKey,
	XAddressWithTag,
	EvmPrivateKey,
}

impl Refusal {
	/// The plain-words reason shown to the person.
	pub fn message(self) -> &'static str {
		match self {
			Self::PrivateKey | Self::RecoveryPhrase => {
				"That's a private key. OpenBudget never needs it. Clear it, and don't share it with anyone."
			}
			Self::Testnet => "OpenBudget only supports mainnet addresses.",
			Self::MultisigKey => "Multisig keys aren't supported yet.",
			Self::XAddressWithTag => {
				"That X-address points at an exchange account. Use the address for your own account."
			}
			Self::EvmPrivateKey => {
				"That looks like a private key, not an address. OpenBudget never needs it."
			}
		}
	}
}

/// Whether a candidate is one address or an extended public key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
	Address,
	HdKey,
}

/// The script type a single-signature extended key fixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HdScriptType {
	Pkh,
	ShWpkh,
	Wpkh,
}

/// One reading of the text: a family, the networks it may live on and its
/// canonical form.
#[derive(Clone, PartialEq, Eq)]
pub struct Candidate {
	pub family: ChainFamily,
	pub networks: Vec<Network>,
	/// The stored form: `hd:<40 hex>` for an extended key.
	pub canonical: String,
	/// A shortened form to show.
	pub display: String,
	pub kind: Kind,
	pub hd_script_type: Option<HdScriptType>,
	/// The descriptor (or normalised `xpub`) an extended key stands for. It
	/// is sealed before it is stored and never logged.
	pub hd_basis: Option<String>,
}

impl std::fmt::Debug for Candidate {
	/// Leaves the address and key out, so a debug print never leaks them.
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Candidate")
			.field("family", &self.family)
			.field("networks", &self.networks)
			.field("kind", &self.kind)
			.finish_non_exhaustive()
	}
}

/// What the text is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
	Match(Vec<Candidate>),
	Refused(Refusal),
	Invalid(&'static str),
}

pub const GENERIC_HINT: &str = "That doesn't look like a wallet address.";
pub const CHECKSUM_HINT: &str = "One character is wrong. Check the address and try again.";
pub const UNKNOWN_KEY_HINT: &str = "That extended key isn't one OpenBudget recognises.";
const MAX_INPUT_LENGTH: usize = 512;

/// Parses `input` into a match, a refusal or an invalid result.
pub fn parse(input: &str) -> Parsed {
	let value = input.trim();
	if value.is_empty() || value.chars().count() > MAX_INPUT_LENGTH {
		return Parsed::Invalid(GENERIC_HINT);
	}
	if let Some(refusal) = secret_form(value) {
		return Parsed::Refused(refusal);
	}
	if let Some(found) = extended_key(value) {
		return found;
	}
	if value.starts_with("0x") || value.starts_with("0X") {
		return evm(value);
	}
	let lower = value.to_ascii_lowercase();
	if lower.starts_with("bc1") || lower.starts_with("tb1") || lower.starts_with("bcrt1") {
		return segwit(value);
	}
	if ton_testnet(value) {
		return Parsed::Refused(Refusal::Testnet);
	}
	x_address(value)
		.or_else(|| tron(value))
		.or_else(|| xrp_classic(value))
		.or_else(|| bitcoin_base58(value))
		.or_else(|| {
			solana_address(value)
				.then(|| one(ChainFamily::Solana, value.to_owned(), shorten(value)))
		})
		.unwrap_or(Parsed::Invalid(GENERIC_HINT))
}

fn one(family: ChainFamily, canonical: String, display: String) -> Parsed {
	Parsed::Match(vec![Candidate {
		family,
		networks: Network::mainnets_of(family),
		canonical,
		display,
		kind: Kind::Address,
		hd_script_type: None,
		hd_basis: None,
	}])
}

fn shorten(value: &str) -> String {
	let chars: Vec<char> = value.chars().collect();
	if chars.len() <= 10 {
		return value.to_owned();
	}
	let start: String = chars[..4].iter().collect();
	let end: String = chars[chars.len() - 4..].iter().collect();
	format!("{start}...{end}")
}

fn hex64(value: &str) -> bool {
	value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn recovery_phrase(value: &str) -> bool {
	let words: Vec<&str> = value.split_whitespace().collect();
	[12, 15, 18, 21, 24].contains(&words.len())
		&& words.iter().all(|word| {
			(3..=8).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_lowercase())
		})
}

fn json_secret_key(value: &str) -> bool {
	let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) else {
		return false;
	};
	let parts: Vec<&str> = inner.split(',').collect();
	parts.len() == 64 && parts.iter().all(|part| part.trim().parse::<u8>().is_ok())
}

fn secret_form(value: &str) -> Option<Refusal> {
	if recovery_phrase(value) {
		return Some(Refusal::RecoveryPhrase);
	}
	if json_secret_key(value) || hex64(value) {
		return Some(Refusal::PrivateKey);
	}
	if value.to_ascii_lowercase().starts_with("0x") && hex64(&value[2..]) {
		return Some(Refusal::EvmPrivateKey);
	}
	if base58_decode(value, BITCOIN).is_some_and(|bytes| bytes.len() == 64) {
		return Some(Refusal::PrivateKey);
	}
	let payload = base58_check(value, BITCOIN)?.ok()?;
	if matches!(payload.len(), 33 | 34) && matches!(payload[0], 0x80 | 0xef) {
		return Some(Refusal::PrivateKey);
	}
	if payload.len() == 78 && extended_version(&payload).is_some_and(|version| version.private) {
		return Some(Refusal::PrivateKey);
	}
	None
}

#[derive(Clone, Copy)]
struct Version {
	private: bool,
	testnet: bool,
	multisig: bool,
	script: Option<HdScriptType>,
	ypub: bool,
	zpub: bool,
}

const XPUB: [u8; 4] = [0x04, 0x88, 0xb2, 0x1e];

/// SLIP-132 extended key version bytes the parser knows.
fn extended_version(payload: &[u8]) -> Option<Version> {
	let version: [u8; 4] = payload.get(..4)?.try_into().ok()?;
	let base = Version {
		private: false,
		testnet: false,
		multisig: false,
		script: None,
		ypub: false,
		zpub: false,
	};
	Some(match version {
		XPUB => base,
		[0x04, 0x9d, 0x7c, 0xb2] => {
			Version {
				script: Some(HdScriptType::ShWpkh),
				ypub: true,
				..base
			}
		}
		[0x04, 0xb2, 0x47, 0x46] => {
			Version {
				script: Some(HdScriptType::Wpkh),
				zpub: true,
				..base
			}
		}
		[0x02, 0x95, 0xb4, 0x3f] | [0x02, 0xaa, 0x7e, 0xd3] => {
			Version {
				multisig: true,
				..base
			}
		}
		[0x04, 0x35, 0x87, 0xcf] | [0x04, 0x5f, 0x1c, 0xf6] | [0x04, 0x4a, 0x52, 0x62] => {
			Version {
				testnet: true,
				..base
			}
		}
		[0x04, 0x88, 0xad, 0xe4] | [0x04, 0x9d, 0x78, 0x78] | [0x04, 0xb2, 0x43, 0x0c] => {
			Version {
				private: true,
				..base
			}
		}
		[0x04, 0x35, 0x83, 0x94] | [0x04, 0x4a, 0x4e, 0x28] | [0x04, 0x5f, 0x18, 0xbc] => {
			Version {
				private: true,
				testnet: true,
				..base
			}
		}
		_ => return None,
	})
}

/// `hd:` plus the first 40 hex digits of SHA-256 of `basis`.
pub fn hd_identity(basis: &str) -> String {
	let digest = sha2::Sha256::digest(basis.as_bytes());
	let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
	format!("hd:{}", &hex[..40])
}

fn extended_key(value: &str) -> Option<Parsed> {
	let decoded = base58_decode(value, BITCOIN)?;
	if decoded.len() != 82 {
		return None;
	}
	let (payload, checksum) = decoded.split_at(78);
	if !checksum_matches(payload, checksum) {
		return Some(Parsed::Invalid(CHECKSUM_HINT));
	}
	let Some(version) = extended_version(payload) else {
		return Some(Parsed::Invalid(UNKNOWN_KEY_HINT));
	};
	if version.private {
		return Some(Parsed::Refused(Refusal::PrivateKey));
	}
	if version.multisig {
		return Some(Parsed::Refused(Refusal::MultisigKey));
	}
	if version.testnet {
		return Some(Parsed::Refused(Refusal::Testnet));
	}
	let mut copy = payload.to_vec();
	copy[..4].copy_from_slice(&XPUB);
	let xpub = base58_check_encode(&copy, BITCOIN);
	let descriptor = if version.ypub {
		Some(format!("sh(wpkh({xpub}/<0;1>/*))"))
	} else if version.zpub {
		Some(format!("wpkh({xpub}/<0;1>/*)"))
	} else {
		None
	};
	let basis = descriptor.unwrap_or_else(|| xpub.clone());
	Some(Parsed::Match(vec![Candidate {
		family: ChainFamily::Bitcoin,
		networks: Network::mainnets_of(ChainFamily::Bitcoin),
		canonical: hd_identity(&basis),
		display: shorten(&xpub),
		kind: Kind::HdKey,
		hd_script_type: version.script,
		hd_basis: Some(basis),
	}]))
}

fn evm(value: &str) -> Parsed {
	let body = &value[2..];
	if body.len() != 40 {
		return if hex64(body) {
			Parsed::Refused(Refusal::EvmPrivateKey)
		} else {
			Parsed::Invalid(GENERIC_HINT)
		};
	}
	if !body.bytes().all(|byte| byte.is_ascii_hexdigit()) {
		return Parsed::Invalid(GENERIC_HINT);
	}
	let lower = body.to_ascii_lowercase();
	let checksummed = eip55(&lower);
	let mixed = body != lower && body != body.to_ascii_uppercase();
	if mixed && body != checksummed {
		return Parsed::Invalid(CHECKSUM_HINT);
	}
	one(
		ChainFamily::Evm,
		format!("0x{lower}"),
		format!("0x{checksummed}"),
	)
}

fn eip55(body: &str) -> String {
	let hash = sha3::Keccak256::digest(body.as_bytes());
	body.chars()
		.enumerate()
		.map(|(index, character)| {
			let nibble = (hash[index / 2] >> if index % 2 == 0 { 4 } else { 0 }) & 0x0f;
			if nibble >= 8 {
				character.to_ascii_uppercase()
			} else {
				character
			}
		})
		.collect()
}

fn segwit(value: &str) -> Parsed {
	let (hrp, _version, _program) = match bech32_decode(value) {
		Ok(decoded) => decoded,
		Err(checksum_failed) => {
			return Parsed::Invalid(if checksum_failed {
				CHECKSUM_HINT
			} else {
				GENERIC_HINT
			});
		}
	};
	if hrp == "tb" || hrp == "bcrt" {
		return Parsed::Refused(Refusal::Testnet);
	}
	if hrp != "bc" {
		return Parsed::Invalid(GENERIC_HINT);
	}
	let canonical = value.to_ascii_lowercase();
	let display = shorten(&canonical);
	one(ChainFamily::Bitcoin, canonical, display)
}

fn ton_testnet(value: &str) -> bool {
	use base64::Engine;
	if value.len() != 48 {
		return false;
	}
	let bytes = base64::engine::general_purpose::STANDARD
		.decode(value)
		.or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(value));
	let Ok(bytes) = bytes else {
		return false;
	};
	if bytes.len() != 36 || bytes[0] & 0x80 == 0 {
		return false;
	}
	let tag = bytes[0] & 0x7f;
	if tag != 0x11 && tag != 0x51 {
		return false;
	}
	let expected = (u16::from(bytes[34]) << 8) | u16::from(bytes[35]);
	crc16_xmodem(&bytes[..34]) == expected
}

pub(crate) fn crc16_xmodem(bytes: &[u8]) -> u16 {
	let mut crc: u16 = 0;
	for byte in bytes {
		crc ^= u16::from(*byte) << 8;
		for _ in 0..8 {
			crc = if crc & 0x8000 != 0 {
				(crc << 1) ^ 0x1021
			} else {
				crc << 1
			};
		}
	}
	crc
}

fn x_address(value: &str) -> Option<Parsed> {
	if value.len() < 45 || !(value.starts_with('X') || value.starts_with('T')) {
		return None;
	}
	let Some(decoded) = base58_decode(value, RIPPLE).filter(|bytes| bytes.len() == 35) else {
		return Some(Parsed::Invalid(GENERIC_HINT));
	};
	let (payload, checksum) = decoded.split_at(31);
	if !checksum_matches(payload, checksum) {
		return Some(Parsed::Invalid(CHECKSUM_HINT));
	}
	let prefix = (u16::from(payload[0]) << 8) | u16::from(payload[1]);
	if prefix == 0x0493 {
		return Some(Parsed::Refused(Refusal::Testnet));
	}
	if prefix != 0x0544 {
		return Some(Parsed::Invalid(GENERIC_HINT));
	}
	let zeros = |range: std::ops::Range<usize>| payload[range].iter().all(|byte| *byte == 0);
	Some(match payload[22] {
		1 if zeros(27..31) => Parsed::Refused(Refusal::XAddressWithTag),
		0 if zeros(23..31) => {
			let mut classic = vec![0x00];
			classic.extend_from_slice(&payload[2..22]);
			let classic = base58_check_encode(&classic, RIPPLE);
			one(ChainFamily::Xrpl, classic.clone(), classic)
		}
		_ => Parsed::Invalid(GENERIC_HINT),
	})
}

fn tron(value: &str) -> Option<Parsed> {
	if value.len() == 42 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
		if !value[..2].eq_ignore_ascii_case("41") {
			return None;
		}
		let bytes: Vec<u8> = (0..42)
			.step_by(2)
			.map(|index| u8::from_str_radix(&value[index..index + 2], 16))
			.collect::<Result<_, _>>()
			.ok()?;
		let canonical = base58_check_encode(&bytes, BITCOIN);
		return Some(one(ChainFamily::Tron, canonical.clone(), canonical));
	}
	if !value.starts_with('T') || value.len() != 34 {
		return None;
	}
	let Some(decoded) = base58_decode(value, BITCOIN).filter(|bytes| bytes.len() == 25) else {
		return Some(Parsed::Invalid(GENERIC_HINT));
	};
	let (payload, checksum) = decoded.split_at(21);
	if !checksum_matches(payload, checksum) {
		return Some(Parsed::Invalid(CHECKSUM_HINT));
	}
	if payload[0] != 0x41 {
		return Some(Parsed::Invalid(GENERIC_HINT));
	}
	Some(one(ChainFamily::Tron, value.to_owned(), value.to_owned()))
}

fn xrp_classic(value: &str) -> Option<Parsed> {
	if !value.starts_with('r') || !(25..=35).contains(&value.len()) {
		return None;
	}
	let Some(decoded) = base58_decode(value, RIPPLE).filter(|bytes| bytes.len() == 25) else {
		return Some(Parsed::Invalid(GENERIC_HINT));
	};
	let (payload, checksum) = decoded.split_at(21);
	if !checksum_matches(payload, checksum) {
		return Some(Parsed::Invalid(CHECKSUM_HINT));
	}
	if payload[0] != 0x00 {
		return Some(Parsed::Invalid(GENERIC_HINT));
	}
	Some(one(ChainFamily::Xrpl, value.to_owned(), value.to_owned()))
}

fn bitcoin_base58(value: &str) -> Option<Parsed> {
	if !(26..=35).contains(&value.len()) {
		return None;
	}
	let decoded = base58_decode(value, BITCOIN).filter(|bytes| bytes.len() == 25)?;
	let (payload, checksum) = decoded.split_at(21);
	if !checksum_matches(payload, checksum) {
		return matches!(value.as_bytes()[0], b'1' | b'3' | b'm' | b'n')
			.then_some(Parsed::Invalid(CHECKSUM_HINT));
	}
	match payload[0] {
		0x00 | 0x05 => Some(one(ChainFamily::Bitcoin, value.to_owned(), shorten(value))),
		0x6f | 0xc4 => Some(Parsed::Refused(Refusal::Testnet)),
		_ => None,
	}
}

/// A Solana address is 32 bytes of Base58 with no checksum.
fn solana_address(value: &str) -> bool {
	(32..=44).contains(&value.len())
		&& base58_decode(value, BITCOIN).is_some_and(|bytes| bytes.len() == 32)
}

pub(crate) const BITCOIN: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
pub(crate) const RIPPLE: &[u8; 58] = b"rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz";

/// Base58 to bytes, or `None` for a character outside `alphabet`.
pub(crate) fn base58_decode(value: &str, alphabet: &[u8; 58]) -> Option<Vec<u8>> {
	let mut bytes: Vec<u8> = Vec::with_capacity(value.len());
	for character in value.bytes() {
		let mut carry = alphabet.iter().position(|digit| *digit == character)? as u32;
		for byte in bytes.iter_mut().rev() {
			carry += u32::from(*byte) * 58;
			*byte = (carry & 0xff) as u8;
			carry >>= 8;
		}
		while carry > 0 {
			bytes.insert(0, (carry & 0xff) as u8);
			carry >>= 8;
		}
	}
	let zeros = value
		.bytes()
		.take_while(|byte| *byte == alphabet[0])
		.count();
	let mut decoded = vec![0; zeros];
	decoded.extend(bytes);
	Some(decoded)
}

pub(crate) fn base58_encode(bytes: &[u8], alphabet: &[u8; 58]) -> String {
	let mut digits: Vec<u8> = Vec::new();
	for byte in bytes {
		let mut carry = u32::from(*byte);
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
	let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
	std::iter::repeat_n(alphabet[0], zeros)
		.chain(digits.iter().rev().map(|digit| alphabet[*digit as usize]))
		.map(char::from)
		.collect()
}

fn double_sha256(bytes: &[u8]) -> [u8; 32] {
	sha2::Sha256::digest(sha2::Sha256::digest(bytes)).into()
}

fn checksum_matches(payload: &[u8], checksum: &[u8]) -> bool {
	checksum.len() == 4 && double_sha256(payload)[..4] == *checksum
}

fn base58_check(value: &str, alphabet: &[u8; 58]) -> Option<Result<Vec<u8>, ()>> {
	let decoded = base58_decode(value, alphabet)?;
	if decoded.len() < 5 {
		return None;
	}
	let (payload, checksum) = decoded.split_at(decoded.len() - 4);
	Some(if checksum_matches(payload, checksum) {
		Ok(payload.to_vec())
	} else {
		Err(())
	})
}

pub(crate) fn base58_check_encode(payload: &[u8], alphabet: &[u8; 58]) -> String {
	let mut bytes = payload.to_vec();
	bytes.extend_from_slice(&double_sha256(payload)[..4]);
	base58_encode(&bytes, alphabet)
}

const BECH32_CHARSET: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";
const BECH32: u32 = 1;
const BECH32M: u32 = 0x2bc8_30a3;

fn polymod(values: impl IntoIterator<Item = u8>) -> u32 {
	const GENERATOR: [u32; 5] = [
		0x3b6a_57b2,
		0x2650_8e6d,
		0x1ea1_19fa,
		0x3d42_33dd,
		0x2a14_62b3,
	];
	let mut check = 1u32;
	for value in values {
		let top = check >> 25;
		check = ((check & 0x01ff_ffff) << 5) ^ u32::from(value);
		for (bit, generator) in GENERATOR.iter().enumerate() {
			if (top >> bit) & 1 == 1 {
				check ^= generator;
			}
		}
	}
	check
}

/// A SegWit address's human part, version and program, or `Err(true)` when
/// only the checksum fails and `Err(false)` for anything else.
fn bech32_decode(value: &str) -> Result<(String, u8, Vec<u8>), bool> {
	let has_lower = value.bytes().any(|byte| byte.is_ascii_lowercase());
	let has_upper = value.bytes().any(|byte| byte.is_ascii_uppercase());
	if has_lower && has_upper {
		return Err(false);
	}
	let lower = value.to_ascii_lowercase();
	let separator = lower.rfind('1').ok_or(false)?;
	if separator == 0 || separator + 7 > lower.len() {
		return Err(false);
	}
	let hrp = &lower[..separator];
	let data: Vec<u8> = lower[separator + 1..]
		.bytes()
		.map(|byte| {
			BECH32_CHARSET
				.iter()
				.position(|digit| *digit == byte)
				.map(|position| position as u8)
		})
		.collect::<Option<_>>()
		.ok_or(false)?;
	let expanded = hrp
		.bytes()
		.map(|byte| byte >> 5)
		.chain([0])
		.chain(hrp.bytes().map(|byte| byte & 31))
		.chain(data.iter().copied());
	let bech32m = match polymod(expanded) {
		BECH32 => false,
		BECH32M => true,
		_ => return Err(true),
	};
	let payload = &data[..data.len() - 6];
	let (&version, rest) = payload.split_first().ok_or(false)?;
	if version > 16 {
		return Err(false);
	}
	let program = convert_bits(rest).ok_or(false)?;
	if version == 0 {
		if bech32m {
			return Err(true);
		}
		if program.len() != 20 && program.len() != 32 {
			return Err(false);
		}
	} else {
		if !bech32m {
			return Err(true);
		}
		if !(2..=40).contains(&program.len()) {
			return Err(false);
		}
	}
	Ok((hrp.to_owned(), version, program))
}

fn convert_bits(data: &[u8]) -> Option<Vec<u8>> {
	let mut accumulator = 0u32;
	let mut bits = 0u32;
	let mut bytes = Vec::new();
	for value in data {
		accumulator = (accumulator << 5) | u32::from(*value);
		bits += 5;
		while bits >= 8 {
			bits -= 8;
			bytes.push(((accumulator >> bits) & 0xff) as u8);
		}
	}
	if bits >= 5 || (accumulator << (8 - bits)) & 0xff != 0 {
		return None;
	}
	Some(bytes)
}
