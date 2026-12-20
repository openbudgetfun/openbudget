//! Port of `openbudget_core/test/wallets/chain_catalog_test.dart`: network
//! names never change, every network maps to its family, native coin and
//! chain id, and the catalogue holds one entry per network with its tokens
//! in their family's canonical form.

use crate::wallets::network::CATALOG;
use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;
use crate::wallets::network::catalog_asset;

/// The value list of the multichain plan, verbatim. Existing names never
/// change; new values only ever append.
const SECTION_71_VALUES: [&str; 19] = [
	"solanaMainnet",
	"solanaDevnet",
	"bitcoinMainnet",
	"ethereumMainnet",
	"baseMainnet",
	"arbitrumOne",
	"opMainnet",
	"polygonPos",
	"bnbSmartChain",
	"avalancheCChain",
	"tronMainnet",
	"xrplMainnet",
	"hyperliquid",
	"dogecoinMainnet",
	"litecoinMainnet",
	"cardanoMainnet",
	"tonMainnet",
	"suiMainnet",
	"aptosMainnet",
];

fn expected_family(network: Network) -> ChainFamily {
	match network {
		Network::SolanaMainnet | Network::SolanaDevnet => ChainFamily::Solana,
		Network::BitcoinMainnet => ChainFamily::Bitcoin,
		Network::EthereumMainnet
		| Network::BaseMainnet
		| Network::ArbitrumOne
		| Network::OpMainnet
		| Network::PolygonPos
		| Network::BnbSmartChain
		| Network::AvalancheCChain => ChainFamily::Evm,
		Network::TronMainnet => ChainFamily::Tron,
		Network::XrplMainnet => ChainFamily::Xrpl,
		Network::Hyperliquid => ChainFamily::Hyperliquid,
		Network::DogecoinMainnet => ChainFamily::Dogecoin,
		Network::LitecoinMainnet => ChainFamily::Litecoin,
		Network::CardanoMainnet => ChainFamily::Cardano,
		Network::TonMainnet => ChainFamily::Ton,
		Network::SuiMainnet => ChainFamily::Sui,
		Network::AptosMainnet => ChainFamily::Aptos,
	}
}

fn expected_native(network: Network) -> (&'static str, u32) {
	match network {
		Network::SolanaMainnet | Network::SolanaDevnet => ("SOL", 9),
		Network::BitcoinMainnet => ("BTC", 8),
		Network::EthereumMainnet
		| Network::BaseMainnet
		| Network::ArbitrumOne
		| Network::OpMainnet => ("ETH", 18),
		Network::PolygonPos => ("POL", 18),
		Network::BnbSmartChain => ("BNB", 18),
		Network::AvalancheCChain => ("AVAX", 18),
		Network::TronMainnet => ("TRX", 6),
		Network::XrplMainnet => ("XRP", 6),
		Network::Hyperliquid => ("HYPE", 8),
		Network::DogecoinMainnet => ("DOGE", 8),
		Network::LitecoinMainnet => ("LTC", 8),
		Network::CardanoMainnet => ("ADA", 6),
		Network::TonMainnet => ("TON", 9),
		Network::SuiMainnet => ("SUI", 9),
		Network::AptosMainnet => ("APT", 8),
	}
}

const EXPECTED_EVM_CHAIN_IDS: [(Network, u64); 7] = [
	(Network::EthereumMainnet, 1),
	(Network::OpMainnet, 10),
	(Network::PolygonPos, 137),
	(Network::BnbSmartChain, 56),
	(Network::ArbitrumOne, 42161),
	(Network::AvalancheCChain, 43114),
	(Network::BaseMainnet, 8453),
];

const BASE58: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

fn is_lower_hex(value: &str, len: usize) -> bool {
	value.len() == len
		&& value
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_base58(value: &str, min: usize, max: usize) -> bool {
	(min..=max).contains(&value.len()) && value.chars().all(|c| BASE58.contains(c))
}

/// EVM contracts are stored lowercase with a 0x prefix.
fn evm_contract(id: &str) -> bool {
	id.strip_prefix("0x")
		.is_some_and(|hex| is_lower_hex(hex, 40))
}

/// Solana mints are Base58, 32 to 44 characters.
fn solana_mint(id: &str) -> bool {
	is_base58(id, 32, 44)
}

/// Tron TRC-20 contracts are T followed by 33 Base58 characters.
fn tron_contract(id: &str) -> bool {
	id.strip_prefix('T')
		.is_some_and(|rest| is_base58(rest, 33, 33))
}

/// XRP Ledger tokens are a 40-hex currency code and an issuer r-address.
fn xrpl_token(id: &str) -> bool {
	let Some((code, issuer)) = id.split_once('.') else {
		return false;
	};
	code.len() == 40
		&& code.bytes().all(|b| b.is_ascii_hexdigit())
		&& issuer
			.strip_prefix('r')
			.is_some_and(|rest| is_base58(rest, 32, 34))
}

/// TON jetton masters are raw `0:` and 64 hex digits.
fn ton_jetton(id: &str) -> bool {
	id.strip_prefix("0:")
		.is_some_and(|hex| is_lower_hex(hex, 64))
}

/// Sui coin types are an address, module and name.
fn sui_coin_type(id: &str) -> bool {
	let parts: Vec<&str> = id.split("::").collect();
	let [address, module, name] = parts.as_slice() else {
		return false;
	};
	let module_ok = module
		.chars()
		.next()
		.is_some_and(|c| c.is_ascii_lowercase())
		&& module
			.chars()
			.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
	let name_ok = name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
		&& name.chars().all(|c| c.is_ascii_alphanumeric());
	address
		.strip_prefix("0x")
		.is_some_and(|hex| is_lower_hex(hex, 64))
		&& module_ok
		&& name_ok
}

/// Aptos fungible assets are 0x and 64 hex digits.
fn aptos_asset(id: &str) -> bool {
	id.strip_prefix("0x")
		.is_some_and(|hex| is_lower_hex(hex, 64))
}

// ---- Network serialization ----

#[test]
fn holds_exactly_the_values_of_the_multichain_plan() {
	let names: Vec<&str> = Network::ALL.iter().map(|n| n.name()).collect();
	assert_eq!(names, SECTION_71_VALUES);
}

#[test]
fn serializes_every_value_by_its_name_both_ways() {
	for network in Network::ALL {
		assert_eq!(
			Network::from_name(network.name()),
			Some(network),
			"{}",
			network.name()
		);
	}
}

#[test]
fn keeps_the_pre_existing_solana_names_serialising_exactly_as_before() {
	assert_eq!(
		Network::from_name("solanaMainnet"),
		Some(Network::SolanaMainnet)
	);
	assert_eq!(
		Network::from_name("solanaDevnet"),
		Some(Network::SolanaDevnet)
	);
	assert_eq!(Network::SolanaMainnet.name(), "solanaMainnet");
	assert_eq!(Network::SolanaDevnet.name(), "solanaDevnet");
}

#[test]
fn rejects_names_that_were_never_values() {
	assert_eq!(Network::from_name("ethereumSepolia"), None);
	assert_eq!(Network::from_name("SOL"), None);
}

// ---- Network rules ----

#[test]
fn derives_the_expected_family_for_every_network() {
	for network in Network::ALL {
		assert_eq!(
			network.family(),
			expected_family(network),
			"{}",
			network.name()
		);
	}
}

#[test]
fn marks_only_solana_devnet_as_a_testnet() {
	for network in Network::ALL {
		assert_eq!(network.is_testnet(), network == Network::SolanaDevnet);
	}
}

#[test]
fn gives_every_network_its_native_symbol_and_decimals() {
	for network in Network::ALL {
		let (symbol, decimals) = expected_native(network);
		assert_eq!(network.native_symbol(), symbol, "{}", network.name());
		assert_eq!(network.native_decimals(), decimals, "{}", network.name());
	}
}

#[test]
fn sets_an_evm_chain_id_on_exactly_the_seven_evm_networks() {
	for (network, id) in EXPECTED_EVM_CHAIN_IDS {
		assert_eq!(network.evm_chain_id(), Some(id), "{}", network.name());
	}
	for network in Network::ALL {
		if !EXPECTED_EVM_CHAIN_IDS.iter().any(|(n, _)| *n == network) {
			assert_eq!(network.evm_chain_id(), None, "{}", network.name());
		}
	}
}

#[test]
fn shows_every_network_under_the_plans_name() {
	for (network, name) in [
		(Network::SolanaMainnet, "Solana"),
		(Network::SolanaDevnet, "Solana Devnet"),
		(Network::EthereumMainnet, "Ethereum"),
		(Network::ArbitrumOne, "Arbitrum One"),
		(Network::OpMainnet, "OP Mainnet"),
		(Network::PolygonPos, "Polygon PoS"),
		(Network::BnbSmartChain, "BNB Smart Chain"),
		(Network::AvalancheCChain, "Avalanche C-Chain"),
		(Network::TronMainnet, "Tron"),
		(Network::XrplMainnet, "XRP Ledger"),
		(Network::Hyperliquid, "Hyperliquid"),
		(Network::TonMainnet, "TON"),
		(Network::SuiMainnet, "Sui"),
		(Network::AptosMainnet, "Aptos"),
	] {
		assert_eq!(network.display_name(), name);
	}
}

// ---- Chain catalogue ----

#[test]
fn has_exactly_one_entry_for_every_wallet_network_value() {
	let networks: Vec<Network> = CATALOG.iter().map(|e| e.network).collect();
	assert_eq!(networks, Network::ALL.to_vec());
}

#[test]
fn derives_each_entrys_family_through_the_network_rules() {
	for entry in &CATALOG {
		assert_eq!(entry.network.family(), expected_family(entry.network));
	}
}

#[test]
fn every_entry_starts_with_its_native_coin() {
	for entry in &CATALOG {
		assert_eq!(entry.native.asset_id, "native");
		assert!(entry.native.is_native());
		assert_eq!(entry.network.entry().network, entry.network);
		assert!(entry.tokens.iter().all(|asset| !asset.is_native()));
	}
}

#[test]
fn resolves_assets_by_id_and_misses_unknown_ones_quietly() {
	assert_eq!(
		catalog_asset(
			Network::EthereumMainnet,
			"0xdac17f958d2ee523a2206206994597c13d831ec7"
		)
		.map(|a| a.symbol),
		Some("USDT")
	);
	assert_eq!(
		catalog_asset(Network::EthereumMainnet, "native").map(|a| a.symbol),
		Some("ETH")
	);
	assert!(
		catalog_asset(
			Network::SolanaDevnet,
			"Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB"
		)
		.is_none(),
		"a mainnet asset must not resolve on another network"
	);
}

#[test]
fn stores_every_token_id_in_its_familys_canonical_form() {
	for entry in &CATALOG {
		for asset in entry.tokens {
			let shape: fn(&str) -> bool = match entry.network.family() {
				ChainFamily::Evm => evm_contract,
				ChainFamily::Solana => solana_mint,
				ChainFamily::Tron => tron_contract,
				ChainFamily::Xrpl => xrpl_token,
				ChainFamily::Ton => ton_jetton,
				ChainFamily::Sui => sui_coin_type,
				ChainFamily::Aptos => aptos_asset,
				_ => {
					panic!(
						"{} holds no canonical tokens, so {} should not be listed",
						entry.network.name(),
						asset.symbol
					)
				}
			};
			assert!(
				shape(asset.asset_id),
				"{} on {} is not in the family's canonical form: {}",
				asset.symbol,
				entry.network.name(),
				asset.asset_id
			);
			assert!(asset.decimals <= 36);
		}
	}
}

#[test]
fn lists_no_tokens_on_chains_that_carry_only_their_own_coin() {
	for network in [
		Network::BitcoinMainnet,
		Network::DogecoinMainnet,
		Network::LitecoinMainnet,
		Network::CardanoMainnet,
		Network::Hyperliquid,
		Network::SolanaDevnet,
	] {
		assert!(
			network.entry().tokens.is_empty(),
			"{} has no citable canonical tokens yet",
			network.name()
		);
	}
}

#[test]
fn carries_the_catalogues_stablecoins_on_every_launch_value_chain() {
	let carrying = |symbol: &str| -> Vec<Network> {
		CATALOG
			.iter()
			.filter(|e| e.tokens.iter().any(|a| a.symbol == symbol))
			.map(|e| e.network)
			.collect()
	};
	let usdt = carrying("USDT");
	for network in [
		Network::EthereumMainnet,
		Network::TronMainnet,
		Network::SolanaMainnet,
		Network::TonMainnet,
		Network::AvalancheCChain,
		Network::AptosMainnet,
	] {
		assert!(usdt.contains(&network), "USDT on {}", network.name());
	}
	let usdc = carrying("USDC");
	for network in [
		Network::EthereumMainnet,
		Network::BaseMainnet,
		Network::ArbitrumOne,
		Network::OpMainnet,
		Network::PolygonPos,
		Network::SolanaMainnet,
		Network::XrplMainnet,
		Network::SuiMainnet,
		Network::AptosMainnet,
	] {
		assert!(usdc.contains(&network), "USDC on {}", network.name());
	}
}
