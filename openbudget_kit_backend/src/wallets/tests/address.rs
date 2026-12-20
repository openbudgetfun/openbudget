//! Ported from `openbudget_core/test/wallets/address/`:
//! `wallet_address_refusals_test.dart`, `wallet_address_solana_test.dart` and
//! `wallet_address_vectors_test.dart`, run against the server's own parser,
//! which checks every address again before it is stored or read.

use base64::Engine;
use sha2::Digest;

use crate::wallets::address::BITCOIN;
use crate::wallets::address::Candidate;
use crate::wallets::address::HdScriptType;
use crate::wallets::address::Kind;
use crate::wallets::address::Parsed;
use crate::wallets::address::Refusal;
use crate::wallets::address::base58_check_encode;
use crate::wallets::address::base58_decode;
use crate::wallets::address::base58_encode;
use crate::wallets::address::crc16_xmodem;
use crate::wallets::address::parse;
use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;

const XPUB: &str = "xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet8";

fn refused(input: &str) -> Refusal {
	match parse(input) {
		Parsed::Refused(refusal) => refusal,
		other => panic!("expected a refusal, got {other:?}"),
	}
}

fn matched(input: &str) -> Candidate {
	match parse(input) {
		Parsed::Match(candidates) => candidates[0].clone(),
		other => panic!("expected a match, got {other:?}"),
	}
}

fn expect_no_match(input: &str) {
	assert!(
		!matches!(parse(input), Parsed::Match(_)),
		"expected no match for {input:?}"
	);
}

fn is_invalid(input: &str) -> bool {
	matches!(parse(input), Parsed::Invalid(_))
}

/// A candidate names mainnet networks of its own family.
fn expect_consistent_networks(candidate: &Candidate) {
	assert!(!candidate.networks.is_empty());
	for network in &candidate.networks {
		assert_eq!(network.family(), candidate.family, "{network:?}");
		assert!(!network.is_testnet(), "{network:?} is a test network");
	}
}

fn base58_check(payload: &[u8]) -> String {
	base58_check_encode(payload, BITCOIN)
}

/// Swaps an extended key's four version bytes, as SLIP-132 does.
fn re_version_extended_key(key: &str, version: u32) -> String {
	let decoded = base58_decode(key, BITCOIN).unwrap();
	let mut payload = decoded[..78].to_vec();
	payload[..4].copy_from_slice(&version.to_be_bytes());
	base58_check(&payload)
}

/// A TON user-friendly address: tag, workchain, hash and CRC16, base64url.
fn ton_friendly_address(tag: u8, workchain: u8, account_hash: [u8; 32]) -> String {
	let mut bytes = vec![tag, workchain];
	bytes.extend_from_slice(&account_hash);
	let crc = crc16_xmodem(&bytes);
	bytes.extend_from_slice(&crc.to_be_bytes());
	base64::engine::general_purpose::URL_SAFE.encode(bytes)
}

/// Dart's `List.toString`, which the old test fed the parser.
fn dart_list(values: &[u32]) -> String {
	format!(
		"[{}]",
		values
			.iter()
			.map(u32::to_string)
			.collect::<Vec<_>>()
			.join(", ")
	)
}

// ---- Refusals: private keys and recovery phrases ----

#[test]
fn refuses_recovery_phrases_of_12_15_18_21_and_24_words() {
	let twelve = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
	assert_eq!(refused(twelve), Refusal::RecoveryPhrase);
	for count in [15, 18, 21, 24] {
		let phrase = vec!["abandon"; count].join(" ");
		assert_eq!(refused(&phrase), Refusal::RecoveryPhrase);
	}
}

#[test]
fn does_not_refuse_a_word_count_outside_the_bip_39_set() {
	assert!(is_invalid(&vec!["abandon"; 13].join(" ")));
}

#[test]
fn refuses_wif_private_keys() {
	for key in [
		"5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ",
		"KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617",
		"L1aW4aubDFB7yfras2S1mN3bqg9nwySY8nkoLmJebSLD5BWv3ENZ",
	] {
		assert_eq!(refused(key), Refusal::PrivateKey);
	}
}

#[test]
fn refuses_a_testnet_wif_private_key() {
	let mut payload = vec![0xef];
	payload.extend([7u8; 32]);
	payload.push(0x01);
	assert_eq!(refused(&base58_check(&payload)), Refusal::PrivateKey);
}

#[test]
fn refuses_xprv_yprv_and_zprv() {
	let xprv = "xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi";
	assert_eq!(refused(xprv), Refusal::PrivateKey);
	assert_eq!(
		refused(&re_version_extended_key(xprv, 0x049d7878)),
		Refusal::PrivateKey
	);
	assert_eq!(
		refused(&re_version_extended_key(xprv, 0x04b2430c)),
		Refusal::PrivateKey
	);
}

#[test]
fn refuses_64_hex_digits_without_0x() {
	assert_eq!(
		refused("0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d"),
		Refusal::PrivateKey
	);
}

#[test]
fn refuses_a_base58_string_that_decodes_to_64_bytes() {
	let bytes: Vec<u8> = (0..64).collect();
	assert_eq!(
		refused(&base58_encode(&bytes, BITCOIN)),
		Refusal::PrivateKey
	);
}

#[test]
fn refuses_a_json_array_of_64_byte_values() {
	let mut values: Vec<u32> = (0..64).collect();
	assert_eq!(refused(&dart_list(&values)), Refusal::PrivateKey);
	values[63] = 256;
	assert!(is_invalid(&dart_list(&values)));
}

// ---- Refusals: EVM private-key shape ----

#[test]
fn refuses_0x_followed_by_64_hex_digits() {
	assert_eq!(
		refused(&format!("0x{}", "a".repeat(64))),
		Refusal::EvmPrivateKey
	);
}

// ---- Refusals: multisig keys ----

#[test]
fn refuses_ypub_and_zpub_multisig() {
	assert_eq!(
		refused(&re_version_extended_key(XPUB, 0x0295b43f)),
		Refusal::MultisigKey
	);
	assert_eq!(
		refused(&re_version_extended_key(XPUB, 0x02aa7ed3)),
		Refusal::MultisigKey
	);
}

// ---- Refusals: testnet forms ----

#[test]
fn refuses_tpub_vpub_and_upub() {
	for version in [0x043587cf, 0x045f1cf6, 0x044a5262] {
		assert_eq!(
			refused(&re_version_extended_key(XPUB, version)),
			Refusal::Testnet
		);
	}
}

#[test]
fn refuses_tb1_m_n_and_2_addresses() {
	assert_eq!(
		refused("tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q0sl5k7"),
		Refusal::Testnet
	);
	let mut p2pkh = vec![0x6f];
	p2pkh.extend([1u8; 20]);
	let mut p2sh = vec![0xc4];
	p2sh.extend([2u8; 20]);
	let (p2pkh, p2sh) = (base58_check(&p2pkh), base58_check(&p2sh));
	assert!(p2pkh.starts_with('m'));
	assert!(p2sh.starts_with('2'));
	assert_eq!(refused(&p2pkh), Refusal::Testnet);
	assert_eq!(refused(&p2sh), Refusal::Testnet);
}

#[test]
fn refuses_a_testnet_x_address() {
	assert_eq!(
		refused("TVK3SYvMLZR6rEtLDZh3saYHaqFSeMpn3Dz7EsmQC63VUwh"),
		Refusal::Testnet
	);
}

#[test]
fn refuses_a_ton_user_friendly_address_with_the_testnet_flag() {
	let address = ton_friendly_address(0x91, 0, [7; 32]);
	assert_eq!(address.len(), 48);
	assert_eq!(refused(&address), Refusal::Testnet);
}

#[test]
fn does_not_treat_a_mainnet_ton_address_as_a_wallet() {
	expect_no_match(&ton_friendly_address(0x51, 0, [7; 32]));
}

// ---- Refusals: X-address tags ----

#[test]
fn refuses_a_mainnet_x_address_carrying_a_tag() {
	assert_eq!(
		refused("XVPcpSm47b1CZkf5AkKM9a84dQHe3mTAxgxfLw2qYoe7Boa"),
		Refusal::XAddressWithTag
	);
}

// ---- Solana parity ----

/// The earlier server's own Solana check, kept here so the parser accepts
/// exactly what that server accepted.
fn server_is_solana_address(value: &str) -> bool {
	if value.chars().count() < 32 || value.chars().count() > 44 {
		return false;
	}
	let alphabet = std::str::from_utf8(BITCOIN).unwrap();
	let mut number = num_bigint::BigUint::default();
	for c in value.chars() {
		let Some(digit) = alphabet.find(c) else {
			return false;
		};
		number = number * 58u32 + digit as u32;
	}
	let leading_zeros = value.chars().take_while(|c| *c == '1').count();
	let byte_length = if number == num_bigint::BigUint::default() {
		0
	} else {
		number.to_bytes_be().len()
	};
	leading_zeros + byte_length == 32
}

fn parser_accepts_solana(input: &str) -> bool {
	match parse(input) {
		Parsed::Match(candidates) => candidates.iter().any(|c| c.family == ChainFamily::Solana),
		_ => false,
	}
}

/// A small fixed-seed generator, so the run is the same every time.
struct Random(u64);

impl Random {
	fn next_int(&mut self, max: usize) -> usize {
		self.0 ^= self.0 << 13;
		self.0 ^= self.0 >> 7;
		self.0 ^= self.0 << 17;
		(self.0 % max as u64) as usize
	}
}

#[test]
fn matches_the_server_predicate_on_1000_generated_inputs() {
	let mut random = Random(20261113);
	let alphabet: Vec<char> = std::str::from_utf8(BITCOIN).unwrap().chars().collect();
	let invalid = ['0', 'O', 'I', 'l', ' ', '-'];
	let mut checked = 0;
	let mut check = |input: String| {
		let value = input.trim();
		assert_eq!(
			parser_accepts_solana(value),
			server_is_solana_address(value),
			"input {} of length {} disagreed with the server predicate",
			checked + 1,
			value.len()
		);
		checked += 1;
	};
	// 400 valid 32-byte keys, each followed by one mutation.
	for _ in 0..400 {
		let bytes: Vec<u8> = (0..32).map(|_| random.next_int(256) as u8).collect();
		let address = base58_encode(&bytes, BITCOIN);
		check(address.clone());
		let mut chars: Vec<char> = address.chars().collect();
		match random.next_int(4) {
			0 => {
				let at = random.next_int(chars.len());
				chars[at] = alphabet[random.next_int(alphabet.len())];
			}
			1 => {
				let at = random.next_int(chars.len());
				chars.remove(at);
			}
			2 => {
				let at = random.next_int(chars.len() + 1);
				chars.insert(at, invalid[random.next_int(invalid.len())]);
			}
			_ => {
				let at = random.next_int(chars.len());
				chars[at] = invalid[random.next_int(invalid.len())];
			}
		}
		check(chars.into_iter().collect());
	}
	// 100 strings at the edges of the accepted length range.
	for _ in 0..100 {
		let length = 28 + random.next_int(20);
		check(
			(0..length)
				.map(|_| alphabet[random.next_int(alphabet.len())])
				.collect(),
		);
	}
	// 100 strings from the alphabet that may decode to another length.
	for _ in 0..100 {
		let length = 20 + random.next_int(30);
		check(
			(0..length)
				.map(|_| alphabet[random.next_int(alphabet.len())])
				.collect(),
		);
	}
	assert_eq!(checked, 1000);
}

#[test]
fn accepts_the_all_ones_system_address() {
	let address = "11111111111111111111111111111111";
	assert!(server_is_solana_address(address));
	assert!(parser_accepts_solana(address));
}

#[test]
fn refuses_a_64_byte_solana_secret_key() {
	let bytes: Vec<u8> = (0..64).collect();
	let secret = base58_encode(&bytes, BITCOIN);
	assert!(!server_is_solana_address(&secret));
	assert!(matches!(parse(&secret), Parsed::Refused(_)));
}

// ---- Fuzzing ----

#[test]
fn parse_never_throws_on_random_strings() {
	let mut random = Random(424242);
	for _ in 0..5000 {
		let length = random.next_int(320);
		let input: String = (0..length)
			.map(|_| char::from_u32(random.next_int(0x3000) as u32).unwrap_or('?'))
			.collect();
		// Every input ends as a match, a refusal or an invalid answer.
		let _ = parse(&input);
	}
}

#[test]
fn parse_never_throws_on_pathological_long_input() {
	assert!(is_invalid(&"a".repeat(10000)));
	assert!(is_invalid(&format!("\u{0}{}", "0".repeat(600))));
}

// ---- BIP 173 test vectors ----

const BIP173_VALID_SEGWIT: [&str; 6] = [
	"BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
	"tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q0sl5k7",
	"bc1pw508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7k7grplx",
	"BC1SW50QA3JX3S",
	"bc1zw508d6qejxtdg4y5r3zarvaryvg6kdaj",
	"tb1qqqqqp399et2xygdj5xreqhjjvcmzhxw4aywxecjdzew6hylgvsesrxh6hy",
];

#[test]
fn accepts_the_version_0_addresses_and_refuses_the_testnet_ones() {
	let first = matched(BIP173_VALID_SEGWIT[0]);
	assert_eq!(first.family, ChainFamily::Bitcoin);
	assert_eq!(
		first.canonical,
		"bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4"
	);
	assert_eq!(first.networks, vec![Network::BitcoinMainnet]);
	expect_consistent_networks(&first);
	assert!(matches!(parse(BIP173_VALID_SEGWIT[1]), Parsed::Refused(_)));
	// Version 1 with a Bech32 checksum, and version 16 with Bech32, are
	// invalid since BIP 350.
	expect_no_match(BIP173_VALID_SEGWIT[2]);
	expect_no_match(BIP173_VALID_SEGWIT[3]);
	expect_no_match(BIP173_VALID_SEGWIT[4]);
	assert!(matches!(parse(BIP173_VALID_SEGWIT[5]), Parsed::Refused(_)));
}

#[test]
fn rejects_every_invalid_segwit_address() {
	for input in [
		"tc1qw508d6qejxtdg4y5r3zarvary0c5xw7kg3g4ty",
		"bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5",
		"BC13W508D6QEJXTDG4Y5R3ZARVARY0C5XW7KN40WF2",
		"bc1rw5uspcuh",
		"bc10w508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7kw5rljs90",
		"BC1QR508D6QEJXTDG4Y5R3ZARVARYV98GJ9P",
		"tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q0sL5k7",
		"bc1zw508d6qejxtdg4y5r3zarvaryvqyzf3du",
		"tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3pjxtptv",
		"bc1gmk9yu",
	] {
		expect_no_match(input);
	}
}

#[test]
fn does_not_treat_generic_bech32_strings_as_wallet_addresses() {
	for input in [
		"A12UEL5L",
		"a12uel5l",
		"an83characterlonghumanreadablepartthatcontainsthenumber1andtheexcludedcharactersbio1tt5tgs",
		"abcdef1qpzry9x8gf2tvdw0s3jn54khce6mua7lmqqqxw",
		"11qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqc8247j",
		"split1checkupstagehandshakeupstreamerranterredcaperred2y9e3w",
		"?1ezyfcl",
	] {
		expect_no_match(input);
	}
}

#[test]
fn rejects_every_invalid_bech32_string_without_throwing() {
	for input in [
		" 1nwldj5",
		"\u{7f}1axkwrx",
		"an84characterslonghumanreadablepartthatcontainsthenumber1andtheexcludedcharactersbio1569pvx",
		"pzry9x0s0muk",
		"1pzry9x0s0muk",
		"x1b4n0q5v",
		"li1dgmt3",
		"de1lg7wt\u{ff}",
		"A1G7SGD8",
		"10a06t8",
		"1qzzfhee",
	] {
		expect_no_match(input);
	}
}

// ---- BIP 350 test vectors ----

const BIP350_VALID_SEGWIT: [&str; 8] = [
	"BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
	"tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q0sl5k7",
	"bc1pw508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7kt5nd6y",
	"BC1SW50QGDZ25J",
	"bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs",
	"tb1qqqqqp399et2xygdj5xreqhjjvcmzhxw4aywxecjdzew6hylgvsesrxh6hy",
	"tb1pqqqqp399et2xygdj5xreqhjjvcmzhxw4aywxecjdzew6hylgvsesf3hn0c",
	"bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
];

#[test]
fn accepts_bech32m_addresses_for_v1_and_later_versions() {
	for index in [2, 3, 4, 7] {
		assert_eq!(
			matched(BIP350_VALID_SEGWIT[index]).family,
			ChainFamily::Bitcoin
		);
	}
	assert_eq!(
		matched(BIP350_VALID_SEGWIT[7]).canonical,
		"bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0"
	);
	for index in [1, 5, 6] {
		assert!(matches!(
			parse(BIP350_VALID_SEGWIT[index]),
			Parsed::Refused(_)
		));
	}
	assert_eq!(matched(BIP350_VALID_SEGWIT[0]).family, ChainFamily::Bitcoin);
}

#[test]
fn rejects_every_invalid_v0_v16_address() {
	for input in [
		"tc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq5zuyut",
		"bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqh2y7hd",
		"tb1z0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqglt7rf",
		"BC1S0XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ54WELL",
		"bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh",
		"tb1q0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq24jc47",
		"bc1p38j9r5y49hruaue7wxjce0updqjuyyx0kh56v8s25huc6995vvpql3jow4",
		"BC130XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ7ZWS8R",
		"bc1pw5dgrnzv",
		"bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v8n0nx0muaewav253zgeav",
		"BC1QR508D6QEJXTDG4Y5R3ZARVARYV98GJ9P",
		"tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq47Zagq",
		"bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v07qwwzcrf",
		"tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vpggkg4j",
		"bc1gmk9yu",
	] {
		expect_no_match(input);
	}
}

#[test]
fn does_not_treat_generic_bech32m_strings_as_wallet_addresses() {
	for input in [
		"A1LQFN3A",
		"a1lqfn3a",
		"an83characterlonghumanreadablepartthatcontainsthetheexcludedcharactersbioandnumber11sg7hg6",
		"abcdef1l7aum6echk45nj3s0wdvt2fg8x9yrzpqzd3ryx",
		"11llllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllllludsr8",
		"split1checkupstagehandshakeupstreamerranterredcaperredlc445v",
		"?1v759aa",
	] {
		expect_no_match(input);
	}
}

#[test]
fn rejects_every_invalid_bech32m_string_without_throwing() {
	for input in [
		" 1xj0phk",
		"\u{7f}1g6xzxy",
		"\u{80}1vctc34",
		"an84characterslonghumanreadablepartthatcontainsthetheexcludedcharactersbioandnumber11d6pts4",
		"qyrz8wqd2c9m",
		"1qyrz8wqd2c9m",
		"y1b0jsk6g",
		"lt1igcx5c0",
		"in1muywd",
		"mm1crxm3i",
		"au1s5cgom",
		"M1VUXWEZ",
		"16plkw9",
		"1p2gdwpf",
	] {
		expect_no_match(input);
	}
}

// ---- Bitcoin legacy addresses ----

#[test]
fn accepts_p2pkh_and_p2sh() {
	let p2pkh = "1BoatSLRHtKNngkdXEeobR76b53LETtpyT";
	let p2sh = "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy";
	assert_eq!(matched(p2pkh).family, ChainFamily::Bitcoin);
	assert_eq!(matched(p2sh).family, ChainFamily::Bitcoin);
	assert_eq!(matched(p2pkh).canonical, p2pkh);
	assert_eq!(matched(p2sh).canonical, p2sh);
	assert_eq!(matched(p2pkh).display, "1Boa...tpyT");
	expect_consistent_networks(&matched(p2pkh));
	expect_consistent_networks(&matched(p2sh));
}

#[test]
fn rejects_one_changed_character_in_a_p2pkh_address() {
	assert!(is_invalid("1BoatSLRHtKNngkdXEeobR76b53LETtpyU"));
}

// ---- EIP-55 test vectors ----

#[test]
fn accepts_every_checksummed_example_and_shows_eip_55() {
	for input in [
		"0x52908400098527886E0F7030069857D2E4169EE7",
		"0x8617E340B3D01FA5F11F306F4090FD50E238070D",
		"0xde709f2102306220921060314715629080e2fb77",
		"0x27b1fdb04752bbc536007a920d24acb045561c26",
		"0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
		"0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
		"0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
		"0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
	] {
		let candidate = matched(input);
		assert_eq!(candidate.family, ChainFamily::Evm);
		assert!(candidate.networks.contains(&Network::EthereumMainnet));
		assert_eq!(candidate.networks.len(), 7);
		assert_eq!(candidate.canonical, input.to_lowercase());
		assert_eq!(candidate.display, input);
		assert_eq!(candidate.kind, Kind::Address);
		expect_consistent_networks(&candidate);
	}
}

#[test]
fn accepts_all_lower_and_all_upper_input_without_a_checksum() {
	let mixed = "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed";
	let lower = matched(&mixed.to_lowercase());
	let upper = matched(&format!("0x{}", mixed[2..].to_uppercase()));
	assert_eq!(lower.canonical, mixed.to_lowercase());
	assert_eq!(lower.display, mixed);
	assert_eq!(upper.canonical, mixed.to_lowercase());
	assert_eq!(upper.display, mixed);
}

#[test]
fn rejects_a_mixed_case_address_with_one_wrong_character() {
	assert!(is_invalid("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD"));
}

#[test]
fn rejects_a_wrong_length_or_a_non_hex_character() {
	expect_no_match("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAe");
	expect_no_match("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed0");
	expect_no_match("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeZ");
}

// ---- Tron ----

/// The Tether TRC-20 contract, a well-known public address.
const USDT: &str = "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t";

#[test]
fn accepts_a_base58check_t_address() {
	let candidate = matched(USDT);
	assert_eq!(candidate.family, ChainFamily::Tron);
	assert_eq!(candidate.networks, vec![Network::TronMainnet]);
	assert_eq!(candidate.canonical, USDT);
	assert_eq!(candidate.display, USDT);
	expect_consistent_networks(&candidate);
}

#[test]
fn accepts_the_42_digit_hex_form_and_canonicalises_it() {
	let candidate = matched("41a614f803b6fd780986a42c78ec9c7f77e6ded13c");
	assert_eq!(candidate.canonical, USDT);
	assert_eq!(candidate.display, USDT);
}

#[test]
fn rejects_one_changed_tron_character() {
	assert!(is_invalid("TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6u"));
}

// ---- XRP Ledger ----

/// The genesis account, published in the XRP Ledger documentation.
const GENESIS: &str = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";

#[test]
fn accepts_a_classic_r_address() {
	let candidate = matched(GENESIS);
	assert_eq!(candidate.family, ChainFamily::Xrpl);
	assert_eq!(candidate.networks, vec![Network::XrplMainnet]);
	assert_eq!(candidate.canonical, GENESIS);
	assert_eq!(candidate.display, GENESIS);
	expect_consistent_networks(&candidate);
}

#[test]
fn accepts_a_mainnet_x_address_with_no_tag_and_decodes_it() {
	let candidate = matched("XVPcpSm47b1CZkf5AkKM9a84dQHe3m4sBhsrA4XtnBECTAc");
	assert_eq!(candidate.canonical, GENESIS);
	assert_eq!(candidate.display, GENESIS);
}

#[test]
fn rejects_one_changed_xrpl_character() {
	assert!(is_invalid("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTi"));
}

// ---- Bitcoin HD keys ----

fn hd_identity(basis: &str) -> String {
	let digest = sha2::Sha256::digest(basis.as_bytes());
	let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
	format!("hd:{}", &hex[..40])
}

#[test]
fn recognises_xpub_as_an_ambiguous_hd_key() {
	let candidate = matched(XPUB);
	assert_eq!(candidate.family, ChainFamily::Bitcoin);
	assert_eq!(candidate.networks, vec![Network::BitcoinMainnet]);
	assert_eq!(candidate.kind, Kind::HdKey);
	assert_eq!(
		candidate.hd_script_type, None,
		"the script type is ambiguous"
	);
	assert_eq!(candidate.canonical, hd_identity(XPUB));
	assert_eq!(candidate.canonical.len(), 43);
	assert!(candidate.display.starts_with("xpub"));
	expect_consistent_networks(&candidate);
}

#[test]
fn recognises_zpub_as_native_segwit_and_ypub_as_wrapped_segwit() {
	let zpub = re_version_extended_key(XPUB, 0x04b24746);
	let ypub = re_version_extended_key(XPUB, 0x049d7cb2);
	let z = matched(&zpub);
	assert_eq!(z.hd_script_type, Some(HdScriptType::Wpkh));
	assert_eq!(z.canonical, hd_identity(&format!("wpkh({XPUB}/<0;1>/*)")));
	let y = matched(&ypub);
	assert_eq!(y.hd_script_type, Some(HdScriptType::ShWpkh));
	assert_eq!(
		y.canonical,
		hd_identity(&format!("sh(wpkh({XPUB}/<0;1>/*))"))
	);
}

#[test]
fn rejects_a_changed_key_character() {
	let changed = format!("{}9", &XPUB[..XPUB.len() - 1]);
	assert!(is_invalid(&changed));
}
