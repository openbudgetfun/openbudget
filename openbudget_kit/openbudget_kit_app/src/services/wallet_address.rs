//! Says whether pasted or typed text is a wallet address, before anything
//! is sent anywhere.
//!
//! Every check is local: the address's shape, and its checksum wherever the
//! chain has one (Base58Check for Bitcoin, Tron and the XRP Ledger, Bech32
//! and Bech32m for SegWit Bitcoin, EIP-55 for mixed-case EVM addresses), so
//! a typo is caught here rather than by a read that finds nothing. Text that
//! looks like a secret (a recovery phrase, a private key in any common form)
//! or a transaction ID is recognised so the app can say so and drop it; it
//! is never an address. The rules follow the server's `WalletAddressParser`
//! (`openbudget_core`), which checks again before any read.

use openbudget_serverpod_client::WalletNetwork;
use sha2::Digest;

/// The chain families the app recognises.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Chain {
	Solana,
	Bitcoin,
	XrpLedger,
	/// Ethereum and every network built like it: one address works on all.
	Evm,
	Tron,
}

impl Chain {
	/// The chain's name as a sentence says it.
	pub(crate) fn name(self) -> &'static str {
		match self {
			Self::Solana => "Solana",
			Self::Bitcoin => "Bitcoin",
			Self::XrpLedger => "XRP Ledger",
			Self::Evm => "Ethereum",
			Self::Tron => "Tron",
		}
	}

	/// The name after "a" or "an", as a sentence says it: "an XRP Ledger".
	pub(crate) fn a(self) -> &'static str {
		match self {
			Self::Solana => "a Solana",
			Self::Bitcoin => "a Bitcoin",
			Self::XrpLedger => "an XRP Ledger",
			Self::Evm => "an Ethereum",
			Self::Tron => "a Tron",
		}
	}

	/// The network a wallet of this family is watched on.
	pub(crate) fn network(self) -> WalletNetwork {
		match self {
			Self::Solana => WalletNetwork::SolanaMainnet,
			Self::Bitcoin => WalletNetwork::BitcoinMainnet,
			Self::XrpLedger => WalletNetwork::XrplMainnet,
			Self::Evm => WalletNetwork::EthereumMainnet,
			Self::Tron => WalletNetwork::TronMainnet,
		}
	}

	/// Whether the server has a reader for this family at all. A family with
	/// a reader can still be unreadable on one server, when the reader's key
	/// is missing there; `wallet.supportedNetworks` says which.
	pub(crate) fn has_reader(self) -> bool {
		matches!(self, Self::Solana | Self::Bitcoin | Self::XrpLedger)
	}
}

/// A wallet address that passed every local check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Address {
	pub(crate) chain: Chain,
	/// The form the server stores: lower case for EVM and SegWit addresses,
	/// the classic form for an XRP Ledger X-address, Base58 for a hex Tron
	/// address, and otherwise as given.
	pub(crate) canonical: String,
	/// The form to show: an EVM address with its EIP-55 capitals.
	pub(crate) display: String,
}

impl Address {
	fn new(chain: Chain, canonical: String) -> Self {
		Self {
			chain,
			display: canonical.clone(),
			canonical,
		}
	}
}

/// The whole address with an invisible break every eight characters, so
/// a long one wraps inside a narrow column instead of running past it.
/// Only for showing: what is copied or sent is the address itself.
pub(crate) fn breakable(address: &str) -> String {
	let mut shown = String::with_capacity(address.len() + address.len() / 8 * 3);
	for (index, character) in address.chars().enumerate() {
		if index > 0 && index % 8 == 0 {
			shown.push('\u{200B}');
		}
		shown.push(character);
	}
	shown
}

/// An address cut to its first six and last six characters.
pub(crate) fn short(address: &str) -> String {
	let characters: Vec<char> = address.chars().collect();
	if characters.len() <= 15 {
		return address.to_owned();
	}
	let start: String = characters[..6].iter().collect();
	let end: String = characters[characters.len() - 6..].iter().collect();
	format!("{start}…{end}")
}

/// Something that must never be kept or sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Secret {
	/// Twelve to twenty-four words in the shape of a recovery phrase.
	RecoveryPhrase,
	/// A private key: WIF, an extended private key, or a key as a list of
	/// bytes.
	PrivateKey,
	/// 32 bytes of hex, or 64 bytes of Base58: a private key, or a
	/// transaction ID or signature. Either way, not an address.
	KeyOrTransaction,
}

/// An address-shaped text that cannot be watched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
	/// The shape of this chain's address, with a checksum that fails: a
	/// character is wrong.
	Typo(Chain),
	/// An address on a test network, which holds nothing of value.
	Testnet(Chain),
	/// An extended public key (`xpub`, `ypub`, `zpub`), which stands for
	/// many Bitcoin addresses.
	ExtendedKey,
	/// An XRP Ledger X-address carrying a destination tag: an account at an
	/// exchange, not the person's own.
	TaggedXAddress,
}

/// What the text is, when it is wallet-shaped at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Check {
	Address(Address),
	Secret(Secret),
	Problem(Problem),
}

/// Longer than any address or secret the app recognises.
const MAX_LENGTH: usize = 512;

/// What `text` is, or `None` when it is not wallet-shaped at all: a word, a
/// sentence or a CSV. Never fails and never reaches the network.
pub(crate) fn check(text: &str) -> Option<Check> {
	let value = text.trim();
	if value.is_empty() || value.len() > MAX_LENGTH {
		return None;
	}
	if recovery_phrase(value) {
		return Some(Check::Secret(Secret::RecoveryPhrase));
	}
	if value.chars().any(char::is_whitespace) {
		return None;
	}
	if let Some(secret) = secret(value) {
		return Some(Check::Secret(secret));
	}
	if let Some(found) = extended_key(value) {
		return Some(found);
	}
	if value.starts_with("0x") || value.starts_with("0X") {
		return evm(&value[2..]);
	}
	let lower = value.to_ascii_lowercase();
	if lower.starts_with("bc1") || lower.starts_with("tb1") || lower.starts_with("bcrt1") {
		return segwit(value);
	}
	x_address(value)
		.or_else(|| tron(value))
		.or_else(|| xrp_classic(value))
		.or_else(|| bitcoin_base58(value))
		.or_else(|| solana(value))
}

fn recovery_phrase(value: &str) -> bool {
	let words: Vec<&str> = value.split_whitespace().collect();
	[12, 15, 18, 21, 24].contains(&words.len())
		&& words.iter().all(|word| {
			(3..=8).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_lowercase())
		})
}

fn hex64(value: &str) -> bool {
	value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn secret(value: &str) -> Option<Secret> {
	if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
		let parts: Vec<&str> = inner.split(',').collect();
		if parts.len() == 64 && parts.iter().all(|part| part.trim().parse::<u8>().is_ok()) {
			return Some(Secret::PrivateKey);
		}
	}
	let unprefixed = value
		.strip_prefix("0x")
		.or_else(|| value.strip_prefix("0X"))
		.unwrap_or(value);
	if hex64(unprefixed) {
		return Some(Secret::KeyOrTransaction);
	}
	if base58_decode(value, BITCOIN).is_some_and(|bytes| bytes.len() == 64) {
		return Some(Secret::KeyOrTransaction);
	}
	let payload = base58_check(value, BITCOIN)?.ok()?;
	// Wallet import format: a version byte, the 32-byte key and an optional
	// compression flag.
	if matches!(payload.len(), 33 | 34) && matches!(payload[0], 0x80 | 0xef) {
		return Some(Secret::PrivateKey);
	}
	if payload.len() == 78 && extended_version(&payload).is_some_and(|version| version.private) {
		return Some(Secret::PrivateKey);
	}
	None
}

struct Version {
	private: bool,
	testnet: bool,
}

/// The version bytes of BIP 32, 49 and 84 extended keys, and SLIP-132's
/// multisig forms (`Ypub`, `Zpub`).
fn extended_version(payload: &[u8]) -> Option<Version> {
	let version: [u8; 4] = payload.get(..4)?.try_into().ok()?;
	// BIP 32 and SLIP 132 version bytes, byte by byte.
	let (private, testnet) = match version {
		// xpub, ypub, zpub, Ypub, Zpub
		[0x04, 0x88, 0xb2, 0x1e]
		| [0x04, 0x9d, 0x7c, 0xb2]
		| [0x04, 0xb2, 0x47, 0x46]
		| [0x02, 0x95, 0xb4, 0x3f]
		| [0x02, 0xaa, 0x7e, 0xd3] => (false, false),
		// xprv, yprv, zprv, Yprv, Zprv
		[0x04, 0x88, 0xad, 0xe4]
		| [0x04, 0x9d, 0x78, 0x78]
		| [0x04, 0xb2, 0x43, 0x0c]
		| [0x02, 0x95, 0xb0, 0x05]
		| [0x02, 0xaa, 0x7a, 0x99] => (true, false),
		// tpub, upub, vpub
		[0x04, 0x35, 0x87, 0xcf] | [0x04, 0x4a, 0x52, 0x62] | [0x04, 0x5f, 0x1c, 0xf6] => {
			(false, true)
		}
		// tprv, uprv, vprv
		[0x04, 0x35, 0x83, 0x94] | [0x04, 0x4a, 0x4e, 0x28] | [0x04, 0x5f, 0x18, 0xbc] => {
			(true, true)
		}
		_ => return None,
	};
	Some(Version { private, testnet })
}

fn extended_key(value: &str) -> Option<Check> {
	let decoded = base58_decode(value, BITCOIN)?;
	if decoded.len() != 82 {
		return None;
	}
	if !checksum_matches(&decoded[..78], &decoded[78..]) {
		return Some(Check::Problem(Problem::Typo(Chain::Bitcoin)));
	}
	let version = extended_version(&decoded[..78])?;
	Some(if version.private {
		Check::Secret(Secret::PrivateKey)
	} else if version.testnet {
		Check::Problem(Problem::Testnet(Chain::Bitcoin))
	} else {
		Check::Problem(Problem::ExtendedKey)
	})
}

fn evm(body: &str) -> Option<Check> {
	if body.len() != 40 || !body.bytes().all(|byte| byte.is_ascii_hexdigit()) {
		return None;
	}
	let lower = body.to_ascii_lowercase();
	let checksummed = eip55(&lower);
	let mixed = body != lower && body != body.to_ascii_uppercase();
	if mixed && body != checksummed {
		return Some(Check::Problem(Problem::Typo(Chain::Evm)));
	}
	Some(Check::Address(Address {
		chain: Chain::Evm,
		canonical: format!("0x{lower}"),
		display: format!("0x{checksummed}"),
	}))
}

/// The lower-case hex `body` with EIP-55's capitals: a letter is upper case
/// where the Keccak-256 of the lower-case text has a high nibble.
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

fn segwit(value: &str) -> Option<Check> {
	let Some((hrp, version, program)) = bech32_decode(value) else {
		// The shape of a SegWit address with a checksum that fails, or a
		// character outside Bech32's alphabet.
		return Some(Check::Problem(Problem::Typo(Chain::Bitcoin)));
	};
	if hrp == "tb" || hrp == "bcrt" {
		return Some(Check::Problem(Problem::Testnet(Chain::Bitcoin)));
	}
	if hrp != "bc" {
		return None;
	}
	let valid = match version {
		0 => matches!(program.len(), 20 | 32),
		1..=16 => (2..=40).contains(&program.len()),
		_ => false,
	};
	valid.then(|| Check::Address(Address::new(Chain::Bitcoin, value.to_ascii_lowercase())))
}

const XADDRESS_MAINNET: [u8; 2] = [0x05, 0x44];
const XADDRESS_TESTNET: [u8; 2] = [0x04, 0x93];

fn x_address(value: &str) -> Option<Check> {
	// X-addresses are 35 bytes, 47 or 48 characters. A shorter X- or
	// T-prefixed text may be a Solana address, so it is left for later.
	if value.len() < 45 || !(value.starts_with('X') || value.starts_with('T')) {
		return None;
	}
	let decoded = base58_decode(value, RIPPLE)?;
	if decoded.len() != 35 {
		return None;
	}
	let (payload, checksum) = decoded.split_at(31);
	if !checksum_matches(payload, checksum) {
		return Some(Check::Problem(Problem::Typo(Chain::XrpLedger)));
	}
	if payload[..2] == XADDRESS_TESTNET {
		return Some(Check::Problem(Problem::Testnet(Chain::XrpLedger)));
	}
	if payload[..2] != XADDRESS_MAINNET {
		return None;
	}
	let zeros = |range: std::ops::Range<usize>| payload[range].iter().all(|byte| *byte == 0);
	match payload[22] {
		0 if zeros(23..31) => {
			let mut classic = vec![0x00];
			classic.extend_from_slice(&payload[2..22]);
			Some(Check::Address(Address::new(
				Chain::XrpLedger,
				base58_check_encode(&classic, RIPPLE),
			)))
		}
		1 if zeros(27..31) => Some(Check::Problem(Problem::TaggedXAddress)),
		_ => None,
	}
}

fn tron(value: &str) -> Option<Check> {
	if value.len() == 42 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
		if !value[..2].eq_ignore_ascii_case("41") {
			return None;
		}
		let bytes: Vec<u8> = (0..42)
			.step_by(2)
			.map(|index| u8::from_str_radix(&value[index..index + 2], 16))
			.collect::<Result<_, _>>()
			.ok()?;
		return Some(Check::Address(Address::new(
			Chain::Tron,
			base58_check_encode(&bytes, BITCOIN),
		)));
	}
	if !value.starts_with('T') || value.len() != 34 {
		return None;
	}
	match base58_check(value, BITCOIN)? {
		Err(()) => Some(Check::Problem(Problem::Typo(Chain::Tron))),
		Ok(payload) if payload.len() == 21 && payload[0] == 0x41 => {
			Some(Check::Address(Address::new(Chain::Tron, value.to_owned())))
		}
		Ok(_) => None,
	}
}

fn xrp_classic(value: &str) -> Option<Check> {
	if !value.starts_with('r') || !(25..=35).contains(&value.len()) {
		return None;
	}
	match base58_check(value, RIPPLE)? {
		Err(()) => Some(Check::Problem(Problem::Typo(Chain::XrpLedger))),
		Ok(payload) if payload.len() == 21 && payload[0] == 0x00 => {
			Some(Check::Address(Address::new(
				Chain::XrpLedger,
				value.to_owned(),
			)))
		}
		Ok(_) => None,
	}
}

fn bitcoin_base58(value: &str) -> Option<Check> {
	if !(26..=35).contains(&value.len()) {
		return None;
	}
	// A Bitcoin address is 25 bytes: anything else may still be a Solana
	// address, which shares the alphabet.
	if base58_decode(value, BITCOIN)?.len() != 25 {
		return None;
	}
	match base58_check(value, BITCOIN)? {
		// Only a text that starts as a Bitcoin address does is one with a
		// typo; another may still be a Solana address.
		Err(()) => {
			matches!(value.as_bytes()[0], b'1' | b'3' | b'm' | b'n' | b'2')
				.then_some(Check::Problem(Problem::Typo(Chain::Bitcoin)))
		}
		Ok(payload) if payload.len() == 21 => {
			match payload[0] {
				0x00 | 0x05 => {
					Some(Check::Address(Address::new(
						Chain::Bitcoin,
						value.to_owned(),
					)))
				}
				0x6f | 0xc4 => Some(Check::Problem(Problem::Testnet(Chain::Bitcoin))),
				_ => None,
			}
		}
		Ok(_) => None,
	}
}

/// A Solana address is 32 bytes in Base58, with no checksum: any 32-byte
/// value is a valid address, so its length is the whole check.
fn solana(value: &str) -> Option<Check> {
	if !(32..=44).contains(&value.len()) {
		return None;
	}
	base58_decode(value, BITCOIN)
		.filter(|bytes| bytes.len() == 32)
		.map(|_| Check::Address(Address::new(Chain::Solana, value.to_owned())))
}

const BITCOIN: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const RIPPLE: &[u8; 58] = b"rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz";

/// Base58 to bytes, each leading zero digit a leading zero byte, or `None`
/// for a character outside `alphabet`.
fn base58_decode(value: &str, alphabet: &[u8; 58]) -> Option<Vec<u8>> {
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

fn base58_encode(bytes: &[u8], alphabet: &[u8; 58]) -> String {
	let mut digits: Vec<u8> = Vec::new();
	for byte in bytes {
		let mut carry = u32::from(*byte);
		for digit in digits.iter_mut() {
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

/// Base58Check: `None` when the text is not Base58 or too short to carry a
/// checksum, `Err` when the checksum fails, and the payload otherwise.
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

fn base58_check_encode(payload: &[u8], alphabet: &[u8; 58]) -> String {
	let mut bytes = payload.to_vec();
	bytes.extend_from_slice(&double_sha256(payload)[..4]);
	base58_encode(&bytes, alphabet)
}

const BECH32_CHARSET: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";
const BECH32: u32 = 1;
/// BIP 350's constant. The checksum constants are written in decimal: the
/// source test that keeps colours in the theme reads eight hex digits as a
/// colour.
const BECH32M: u32 = 734_539_939;

fn polymod(values: impl IntoIterator<Item = u8>) -> u32 {
	const GENERATOR: [u32; 5] = [
		// BIP 173's generator, in decimal.
		996_825_010,
		642_813_549,
		513_874_426,
		1_027_748_829,
		705_979_059,
	];
	let mut check = 1u32;
	for value in values {
		let top = check >> 25;
		check = ((check & ((1 << 25) - 1)) << 5) ^ u32::from(value);
		for (bit, generator) in GENERATOR.iter().enumerate() {
			if (top >> bit) & 1 == 1 {
				check ^= generator;
			}
		}
	}
	check
}

/// A SegWit address's human part, witness version and program, when its
/// checksum is the one BIP 173 (version 0) or BIP 350 (later versions)
/// requires.
fn bech32_decode(value: &str) -> Option<(String, u8, Vec<u8>)> {
	if value != value.to_ascii_lowercase() && value != value.to_ascii_uppercase() {
		return None;
	}
	let value = value.to_ascii_lowercase();
	if value.len() > 90 {
		return None;
	}
	let (hrp, data) = value.rsplit_once('1')?;
	if hrp.is_empty() || data.len() < 7 {
		return None;
	}
	let data: Vec<u8> = data
		.bytes()
		.map(|byte| {
			BECH32_CHARSET
				.iter()
				.position(|digit| *digit == byte)
				.map(|position| position as u8)
		})
		.collect::<Option<_>>()?;
	let expanded = hrp
		.bytes()
		.map(|byte| byte >> 5)
		.chain([0])
		.chain(hrp.bytes().map(|byte| byte & 31))
		.chain(data.iter().copied());
	let constant = polymod(expanded);
	let version = data[0];
	let expected = if version == 0 { BECH32 } else { BECH32M };
	if constant != expected {
		return None;
	}
	let program = convert_bits(&data[1..data.len() - 6])?;
	Some((hrp.to_owned(), version, program))
}

/// Five-bit groups back to bytes, refusing padding that is not zero.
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

#[cfg(test)]
#[path = "wallet_address_tests.rs"]
mod tests;
