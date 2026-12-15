//! Every vector here is public: BIP 173, 350 and 32 test vectors, the EIP-55
//! examples, the XLS-5d X-address examples, the Bitcoin genesis address,
//! and chains' own well-known accounts (the XRP Ledger's genesis and zero
//! accounts, Tron's zero address, Solana's system and token programs). Each
//! was checked against the server's `WalletAddressParser` too.

use super::*;

fn address(text: &str) -> Address {
	match check(text) {
		Some(Check::Address(address)) => address,
		other => panic!("{text}: {other:?}"),
	}
}

fn problem(text: &str) -> Problem {
	match check(text) {
		Some(Check::Problem(problem)) => problem,
		other => panic!("{text}: {other:?}"),
	}
}

fn secret_of(text: &str) -> Secret {
	match check(text) {
		Some(Check::Secret(secret)) => secret,
		other => panic!("{text}: {other:?}"),
	}
}

#[test]
fn bitcoin_legacy_and_script_addresses_check_their_checksum() {
	let genesis = address("1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa");
	assert_eq!(genesis.chain, Chain::Bitcoin);
	assert_eq!(genesis.canonical, "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa");
	assert_eq!(short(&genesis.display), "1A1zP1…DivfNa");
	assert_eq!(
		address("3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy").chain,
		Chain::Bitcoin
	);
	// One character changed.
	assert_eq!(
		problem("1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNb"),
		Problem::Typo(Chain::Bitcoin)
	);
	assert_eq!(
		problem("3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLz"),
		Problem::Typo(Chain::Bitcoin)
	);
	// A test-network address holds nothing of value.
	assert_eq!(
		problem("mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn"),
		Problem::Testnet(Chain::Bitcoin)
	);
	// A zero is not in Base58: not an address at all.
	assert_eq!(check("1A1zP1eP5QGefi2DMPTfTL5SLmv7Divf0a"), None);
}

#[test]
fn segwit_addresses_check_bech32_and_bech32m() {
	// BIP 173: upper case is valid, and stored in lower case.
	let segwit = address("BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4");
	assert_eq!(segwit.chain, Chain::Bitcoin);
	assert_eq!(
		segwit.canonical,
		"bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4"
	);
	// BIP 350: Taproot uses Bech32m.
	assert_eq!(
		address("bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0").chain,
		Chain::Bitcoin
	);
	for typo in [
		"bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5",
		"bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj1",
		// Version 0 with a Bech32m checksum (BIP 350's invalid list).
		"bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh",
		// Mixed case is never valid Bech32.
		"bc1qW508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4",
	] {
		assert_eq!(problem(typo), Problem::Typo(Chain::Bitcoin), "{typo}");
	}
	assert_eq!(
		problem("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx"),
		Problem::Testnet(Chain::Bitcoin)
	);
}

#[test]
fn xrp_ledger_classic_and_x_addresses_check_their_checksum() {
	let genesis = address("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
	assert_eq!(genesis.chain, Chain::XrpLedger);
	assert_eq!(
		address("rrrrrrrrrrrrrrrrrrrrrhoLvTp").chain,
		Chain::XrpLedger
	);
	assert_eq!(
		problem("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTi"),
		Problem::Typo(Chain::XrpLedger)
	);
	// An X-address without a tag is the classic address it encodes.
	let x = address("X7AcgcsBL6XDcUb289X4mJ8djcdyKaB5hJDWMArnXr61cqZ");
	assert_eq!(x.canonical, "r9cZA1mLK5R5Am25ArfXFmqgNwjZgnfk59");
	assert_eq!(
		problem("X7AcgcsBL6XDcUb289X4mJ8djcdyKaB5hJDWMArnXr61cqY"),
		Problem::Typo(Chain::XrpLedger)
	);
	// With a tag it is someone's account at an exchange.
	assert_eq!(
		problem("X7AcgcsBL6XDcUb289X4mJ8djcdyKaGZMhc9YTE92ehJ2Fu"),
		Problem::TaggedXAddress
	);
	// A word that starts with r is not an address.
	assert_eq!(check("rent"), None);
}

#[test]
fn evm_addresses_check_eip55_capitals_when_they_have_them() {
	for example in [
		"0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
		"0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
		"0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
		"0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
	] {
		let found = address(example);
		assert_eq!(found.chain, Chain::Evm);
		assert_eq!(found.display, example, "keeps its capitals");
		assert_eq!(found.canonical, example.to_ascii_lowercase());
	}
	// All lower or all upper carries no checksum, and is shown with one.
	let lower = address("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed");
	assert_eq!(lower.display, "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed");
	assert_eq!(
		address("0x5AAEB6053F3E94C9B9A09F33669435E7EF1BEAED").chain,
		Chain::Evm
	);
	// One letter in the wrong case is a typo.
	assert_eq!(
		problem("0x5aaeb6053F3E94C9b9A09f33669435E7Ef1BeAed"),
		Problem::Typo(Chain::Evm)
	);
	// Too short, or not hex: not an address.
	assert_eq!(check("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeA"), None);
	assert_eq!(check("0xZZAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"), None);
	assert_eq!(check("0x123"), None);
}

#[test]
fn tron_addresses_check_their_checksum_and_hex_form() {
	let zero = address("T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb");
	assert_eq!(zero.chain, Chain::Tron);
	// The hex form is stored as the Base58 address it is.
	assert_eq!(
		address("410000000000000000000000000000000000000000").canonical,
		"T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb"
	);
	assert_eq!(
		problem("T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwc"),
		Problem::Typo(Chain::Tron)
	);
}

#[test]
fn solana_addresses_are_32_bytes() {
	for example in [
		"11111111111111111111111111111111",
		"So11111111111111111111111111111111111111112",
		"TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
	] {
		assert_eq!(address(example).chain, Chain::Solana, "{example}");
	}
	// 31 bytes is not an address.
	assert_eq!(check(&base58_encode(&[9; 31], BITCOIN)), None);
}

#[test]
fn recovery_phrases_and_private_keys_are_secrets() {
	let twelve = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
	assert_eq!(secret_of(twelve), Secret::RecoveryPhrase);
	assert_eq!(
		secret_of(&format!("  {twelve}\n")),
		Secret::RecoveryPhrase,
		"however it was pasted"
	);
	let twenty_four = ["zoo"; 23].join(" ") + " wrong";
	assert_eq!(secret_of(&twenty_four), Secret::RecoveryPhrase);
	// Thirteen words is not a phrase; nor is a sentence.
	assert_eq!(check(&["zoo"; 13].join(" ")), None);
	assert_eq!(check("Lunch with Sam, about £12"), None);

	// Wallet import format, uncompressed and compressed.
	for wif in [
		"5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ",
		"KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617",
	] {
		assert_eq!(secret_of(wif), Secret::PrivateKey, "{wif}");
	}
	// BIP 32 test vector 1's master private key.
	assert_eq!(
		secret_of(
			"xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi"
		),
		Secret::PrivateKey
	);
	// A Solana keypair as its JSON byte list.
	let bytes = format!(
		"[{}]",
		(0..64).map(|n| n.to_string()).collect::<Vec<_>>().join(",")
	);
	assert_eq!(secret_of(&bytes), Secret::PrivateKey);
}

#[test]
fn keys_and_transaction_ids_of_the_same_shape_are_never_addresses() {
	let hex = "4a5e1e4baab89f3a32518a88c31bc87f618f76673e2cc77ab2127b7afdeda33b";
	// A Bitcoin transaction ID, or a raw private key.
	assert_eq!(secret_of(hex), Secret::KeyOrTransaction);
	// An EVM transaction hash, or an EVM private key.
	assert_eq!(secret_of(&format!("0x{hex}")), Secret::KeyOrTransaction);
	// 64 bytes of Base58: a Solana transaction signature or secret key.
	assert_eq!(
		secret_of(&base58_encode(&[7; 64], BITCOIN)),
		Secret::KeyOrTransaction
	);
}

#[test]
fn an_extended_public_key_is_named_but_not_watched() {
	assert_eq!(
		problem(
			"xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet8"
		),
		Problem::ExtendedKey
	);
	assert_eq!(
		problem(
			"xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet9"
		),
		Problem::Typo(Chain::Bitcoin)
	);
}

#[test]
fn ordinary_text_is_not_wallet_shaped() {
	for text in [
		"",
		"   ",
		"hello",
		"groceries",
		"1234",
		"Date,Description,Amount\n2026-03-03,Tea,-2\n",
		"https://example.com/1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
		"1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa and more",
		&"a".repeat(600),
	] {
		assert_eq!(check(text), None, "{text:?}");
	}
}

#[test]
fn base58_round_trips_leading_zeros_in_both_alphabets() {
	for alphabet in [BITCOIN, RIPPLE] {
		for bytes in [vec![], vec![0, 0, 1, 2, 255], vec![255; 40]] {
			let text = base58_encode(&bytes, alphabet);
			assert_eq!(base58_decode(&text, alphabet), Some(bytes));
		}
	}
	assert_eq!(base58_decode("0OIl", BITCOIN), None);
}

#[test]
fn every_chain_has_its_network_and_a_name() {
	for (chain, network, reader) in [
		(Chain::Solana, WalletNetwork::SolanaMainnet, true),
		(Chain::Bitcoin, WalletNetwork::BitcoinMainnet, true),
		(Chain::XrpLedger, WalletNetwork::XrplMainnet, true),
		(Chain::Evm, WalletNetwork::EthereumMainnet, false),
		(Chain::Tron, WalletNetwork::TronMainnet, false),
	] {
		assert_eq!(chain.network(), network);
		assert_eq!(chain.has_reader(), reader);
		assert!(!chain.name().is_empty());
	}
	assert_eq!(short("rrrrrrrrrrrrrrr"), "rrrrrrrrrrrrrrr");
}

#[test]
fn a_long_address_breaks_only_where_it_is_shown() {
	let taproot = "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0";
	let shown = breakable(taproot);
	assert_eq!(shown.replace('\u{200B}', ""), taproot);
	assert_eq!(shown.matches('\u{200B}').count(), (taproot.len() - 1) / 8);
	assert_eq!(breakable("short"), "short");
}
