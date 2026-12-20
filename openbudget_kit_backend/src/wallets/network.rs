//! Wallet networks, the chain family each belongs to, and the chain
//! catalogue of canonical assets per network.
//!
//! Ported from `openbudget_core`'s `WalletNetworkRules` and `ChainCatalog`.
//! Networks are stored by name, so a name is never renamed, only appended.

/// Which chain and network a wallet, holding, transaction or price is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Network {
	SolanaMainnet,
	SolanaDevnet,
	BitcoinMainnet,
	EthereumMainnet,
	BaseMainnet,
	ArbitrumOne,
	OpMainnet,
	PolygonPos,
	BnbSmartChain,
	AvalancheCChain,
	TronMainnet,
	XrplMainnet,
	Hyperliquid,
	DogecoinMainnet,
	LitecoinMainnet,
	CardanoMainnet,
	TonMainnet,
	SuiMainnet,
	AptosMainnet,
}

/// The chain family a network belongs to: one integration per family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChainFamily {
	Solana,
	Bitcoin,
	Evm,
	Tron,
	Xrpl,
	Hyperliquid,
	Dogecoin,
	Litecoin,
	Cardano,
	Ton,
	Sui,
	Aptos,
}

impl ChainFamily {
	/// Every family, in declaration order.
	pub const ALL: [Self; 12] = [
		Self::Solana,
		Self::Bitcoin,
		Self::Evm,
		Self::Tron,
		Self::Xrpl,
		Self::Hyperliquid,
		Self::Dogecoin,
		Self::Litecoin,
		Self::Cardano,
		Self::Ton,
		Self::Sui,
		Self::Aptos,
	];

	/// The family's name as the old server spelled it in messages.
	pub fn name(self) -> &'static str {
		match self {
			Self::Solana => "solana",
			Self::Bitcoin => "bitcoin",
			Self::Evm => "evm",
			Self::Tron => "tron",
			Self::Xrpl => "xrpl",
			Self::Hyperliquid => "hyperliquid",
			Self::Dogecoin => "dogecoin",
			Self::Litecoin => "litecoin",
			Self::Cardano => "cardano",
			Self::Ton => "ton",
			Self::Sui => "sui",
			Self::Aptos => "aptos",
		}
	}
}

impl Network {
	/// Every network, in the stored enum order.
	pub const ALL: [Self; 19] = [
		Self::SolanaMainnet,
		Self::SolanaDevnet,
		Self::BitcoinMainnet,
		Self::EthereumMainnet,
		Self::BaseMainnet,
		Self::ArbitrumOne,
		Self::OpMainnet,
		Self::PolygonPos,
		Self::BnbSmartChain,
		Self::AvalancheCChain,
		Self::TronMainnet,
		Self::XrplMainnet,
		Self::Hyperliquid,
		Self::DogecoinMainnet,
		Self::LitecoinMainnet,
		Self::CardanoMainnet,
		Self::TonMainnet,
		Self::SuiMainnet,
		Self::AptosMainnet,
	];

	/// The stored and wire name.
	pub fn name(self) -> &'static str {
		match self {
			Self::SolanaMainnet => "solanaMainnet",
			Self::SolanaDevnet => "solanaDevnet",
			Self::BitcoinMainnet => "bitcoinMainnet",
			Self::EthereumMainnet => "ethereumMainnet",
			Self::BaseMainnet => "baseMainnet",
			Self::ArbitrumOne => "arbitrumOne",
			Self::OpMainnet => "opMainnet",
			Self::PolygonPos => "polygonPos",
			Self::BnbSmartChain => "bnbSmartChain",
			Self::AvalancheCChain => "avalancheCChain",
			Self::TronMainnet => "tronMainnet",
			Self::XrplMainnet => "xrplMainnet",
			Self::Hyperliquid => "hyperliquid",
			Self::DogecoinMainnet => "dogecoinMainnet",
			Self::LitecoinMainnet => "litecoinMainnet",
			Self::CardanoMainnet => "cardanoMainnet",
			Self::TonMainnet => "tonMainnet",
			Self::SuiMainnet => "suiMainnet",
			Self::AptosMainnet => "aptosMainnet",
		}
	}

	/// The network with the stored name `name`.
	pub fn from_name(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|network| network.name() == name)
	}

	/// Position in the stored enum, for ordering like the old server did.
	pub fn index(self) -> usize {
		self as usize
	}

	/// The family whose provider reads this network.
	pub fn family(self) -> ChainFamily {
		match self {
			Self::SolanaMainnet | Self::SolanaDevnet => ChainFamily::Solana,
			Self::BitcoinMainnet => ChainFamily::Bitcoin,
			Self::EthereumMainnet
			| Self::BaseMainnet
			| Self::ArbitrumOne
			| Self::OpMainnet
			| Self::PolygonPos
			| Self::BnbSmartChain
			| Self::AvalancheCChain => ChainFamily::Evm,
			Self::TronMainnet => ChainFamily::Tron,
			Self::XrplMainnet => ChainFamily::Xrpl,
			Self::Hyperliquid => ChainFamily::Hyperliquid,
			Self::DogecoinMainnet => ChainFamily::Dogecoin,
			Self::LitecoinMainnet => ChainFamily::Litecoin,
			Self::CardanoMainnet => ChainFamily::Cardano,
			Self::TonMainnet => ChainFamily::Ton,
			Self::SuiMainnet => ChainFamily::Sui,
			Self::AptosMainnet => ChainFamily::Aptos,
		}
	}

	/// Whether holdings on this network never carry value.
	pub fn is_testnet(self) -> bool {
		self == Self::SolanaDevnet
	}

	/// The network's catalogue entry.
	pub fn entry(self) -> &'static CatalogEntry {
		CATALOG
			.iter()
			.find(|entry| entry.network == self)
			.expect("every network has a catalogue entry")
	}

	/// The network's name as the app shows it.
	pub fn display_name(self) -> &'static str {
		self.entry().native.name
	}

	/// The ticker of the network's own coin.
	pub fn native_symbol(self) -> &'static str {
		self.entry().native.symbol
	}

	/// Base units per whole native coin.
	pub fn native_decimals(self) -> u32 {
		self.entry().native.decimals
	}

	/// The network's EIP-155 chain id; `None` off EVM. Kept from the earlier
	/// network rules so the catalogue stays one source for every reader.
	pub fn evm_chain_id(self) -> Option<u64> {
		match self {
			Self::EthereumMainnet => Some(1),
			Self::OpMainnet => Some(10),
			Self::PolygonPos => Some(137),
			Self::BnbSmartChain => Some(56),
			Self::ArbitrumOne => Some(42161),
			Self::AvalancheCChain => Some(43114),
			Self::BaseMainnet => Some(8453),
			_ => None,
		}
	}

	/// CoinGecko coin id of the native coin.
	pub fn coingecko_id(self) -> Option<&'static str> {
		self.entry().coingecko_id
	}

	/// CoinGecko platform id for token prices.
	pub fn coingecko_platform(self) -> Option<&'static str> {
		self.entry().coingecko_platform
	}

	/// DefiLlama chain key.
	pub fn defillama_chain(self) -> Option<&'static str> {
		self.entry().defillama_chain
	}

	/// Every mainnet network of `family`, in enum order.
	pub fn mainnets_of(family: ChainFamily) -> Vec<Self> {
		Self::ALL
			.into_iter()
			.filter(|network| network.family() == family && !network.is_testnet())
			.collect()
	}
}

/// One canonical asset of one network.
#[derive(Debug)]
pub struct CanonicalAsset {
	/// `native`, or the asset's own id on its network.
	pub asset_id: &'static str,
	pub symbol: &'static str,
	pub name: &'static str,
	pub decimals: u32,
}

impl CanonicalAsset {
	/// Whether this is the network's own coin.
	pub fn is_native(&self) -> bool {
		self.asset_id == "native"
	}
}

/// The canonical assets and price ids of one network.
#[derive(Debug)]
pub struct CatalogEntry {
	pub network: Network,
	pub native: CanonicalAsset,
	pub tokens: &'static [CanonicalAsset],
	pub coingecko_id: Option<&'static str>,
	pub coingecko_platform: Option<&'static str>,
	pub defillama_chain: Option<&'static str>,
}

/// The canonical token with `asset_id` on `network`, native coin included.
pub fn catalog_asset(network: Network, asset_id: &str) -> Option<&'static CanonicalAsset> {
	let entry = network.entry();
	std::iter::once(&entry.native)
		.chain(entry.tokens.iter())
		.find(|asset| asset.asset_id == asset_id)
}

const fn native(symbol: &'static str, name: &'static str, decimals: u32) -> CanonicalAsset {
	CanonicalAsset {
		asset_id: "native",
		symbol,
		name,
		decimals,
	}
}

const fn token(
	asset_id: &'static str,
	symbol: &'static str,
	name: &'static str,
	decimals: u32,
) -> CanonicalAsset {
	CanonicalAsset {
		asset_id,
		symbol,
		name,
		decimals,
	}
}

const fn entry(
	network: Network,
	ids: (
		Option<&'static str>,
		Option<&'static str>,
		Option<&'static str>,
	),
	native: CanonicalAsset,
	tokens: &'static [CanonicalAsset],
) -> CatalogEntry {
	CatalogEntry {
		network,
		native,
		tokens,
		coingecko_id: ids.0,
		coingecko_platform: ids.1,
		defillama_chain: ids.2,
	}
}

/// One entry per network, in enum order. Each token's citation lives in the
/// old `chain_catalog.dart`; the addresses are copied unchanged.
pub static CATALOG: [CatalogEntry; 19] = [
	entry(
		Network::SolanaMainnet,
		(Some("solana"), Some("solana"), Some("solana")),
		native("SOL", "Solana", 9),
		&[
			token(
				"Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
				"USDT",
				"Tether USD",
				6,
			),
			token(
				"EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
				"USDC",
				"USD Coin",
				6,
			),
			token(
				"5XZw2LKTyrfvfiskJ78AMpackRjPcyCif1WhUsPDuVqQ",
				"WBTC",
				"Wrapped Bitcoin",
				8,
			),
		],
	),
	entry(
		Network::SolanaDevnet,
		(Some("solana"), Some("solana"), Some("solana")),
		native("SOL", "Solana Devnet", 9),
		&[],
	),
	entry(
		Network::BitcoinMainnet,
		(Some("bitcoin"), None, Some("bitcoin")),
		native("BTC", "Bitcoin", 8),
		&[],
	),
	entry(
		Network::EthereumMainnet,
		(Some("ethereum"), Some("ethereum"), Some("ethereum")),
		native("ETH", "Ethereum", 18),
		&[
			token(
				"0xdac17f958d2ee523a2206206994597c13d831ec7",
				"USDT",
				"Tether USD",
				6,
			),
			token(
				"0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48",
				"USDC",
				"USD Coin",
				6,
			),
			token(
				"0x6b175474e89094c44da98b954eedeac495271d0f",
				"DAI",
				"Dai Stablecoin",
				18,
			),
			token(
				"0xc02aaa39b223fe8d0a0e5c4f27ead9083c756cc2",
				"WETH",
				"Wrapped Ether",
				18,
			),
			token(
				"0x2260fac5e5542a773aa44fbcfedf7c193bc2c599",
				"WBTC",
				"Wrapped Bitcoin",
				8,
			),
		],
	),
	entry(
		Network::BaseMainnet,
		(Some("ethereum"), Some("base"), Some("base")),
		native("ETH", "Base", 18),
		&[
			token(
				"0x833589fcd6edb6e08f4c7c32d4f71b54bda02913",
				"USDC",
				"USD Coin",
				6,
			),
			token(
				"0x4200000000000000000000000000000000000006",
				"WETH",
				"Wrapped Ether",
				18,
			),
			token(
				"0x1cea84203673764244e05693e42e6ace62be9ba5",
				"WBTC",
				"Wrapped Bitcoin",
				8,
			),
		],
	),
	entry(
		Network::ArbitrumOne,
		(Some("ethereum"), Some("arbitrum-one"), Some("arbitrum")),
		native("ETH", "Arbitrum One", 18),
		&[
			token(
				"0xaf88d065e77c8cc2239327c5edb3a432268e5831",
				"USDC",
				"USD Coin",
				6,
			),
			token(
				"0x82af49447d8a07e3bd95bd0d56f35241523fbab1",
				"WETH",
				"Wrapped Ether",
				18,
			),
		],
	),
	entry(
		Network::OpMainnet,
		(
			Some("ethereum"),
			Some("optimistic-ethereum"),
			Some("optimism"),
		),
		native("ETH", "OP Mainnet", 18),
		&[
			token(
				"0x0b2c639c533813f4aa9d7837caf62653d097ff85",
				"USDC",
				"USD Coin",
				6,
			),
			token(
				"0x4200000000000000000000000000000000000006",
				"WETH",
				"Wrapped Ether",
				18,
			),
		],
	),
	entry(
		Network::PolygonPos,
		(
			Some("polygon-ecosystem-token"),
			Some("polygon-pos"),
			Some("polygon"),
		),
		native("POL", "Polygon PoS", 18),
		&[
			token(
				"0x3c499c542cef5e3811e1192ce70d8cc03d5c3359",
				"USDC",
				"USD Coin",
				6,
			),
			token(
				"0x1bfd67037b42cf73acf2047067bd4f2c47d9bfd6",
				"WBTC",
				"Wrapped Bitcoin",
				8,
			),
		],
	),
	entry(
		Network::BnbSmartChain,
		(
			Some("binancecoin"),
			Some("binance-smart-chain"),
			Some("bsc"),
		),
		native("BNB", "BNB Smart Chain", 18),
		&[
			token(
				"0x55d398326f99059ff775485246999027b3197955",
				"USDT",
				"Tether USD (Binance-Peg)",
				18,
			),
			token(
				"0x39665e85a68a4d7328b8799135e2ff301a0ca86f",
				"WBTC",
				"Wrapped Bitcoin",
				8,
			),
		],
	),
	entry(
		Network::AvalancheCChain,
		(Some("avalanche-2"), Some("avalanche"), Some("avalanche")),
		native("AVAX", "Avalanche C-Chain", 18),
		&[
			token(
				"0xb97ef9ef8734c71904d8002f8b6bc66dd9c48a6e",
				"USDC",
				"USD Coin",
				6,
			),
			token(
				"0x9702230a8ea53601f5cd2dc00fdbc13d4df4a8c7",
				"USDT",
				"Tether USD",
				6,
			),
		],
	),
	entry(
		Network::TronMainnet,
		(Some("tron"), Some("tron"), Some("tron")),
		native("TRX", "Tron", 6),
		&[
			token(
				"TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t",
				"USDT",
				"Tether USD",
				6,
			),
			token(
				"TYhWwKpw43ENFWBTGpzLHn3882f2au7SMi",
				"WBTC",
				"Wrapped Bitcoin",
				8,
			),
		],
	),
	entry(
		Network::XrplMainnet,
		(Some("ripple"), Some("ripple"), Some("ripple")),
		native("XRP", "XRP Ledger", 6),
		&[token(
			"5553444300000000000000000000000000000000.rGm7WCVp9gb4jZHWTEtGUr4dd74z2XuWhE",
			"USDC",
			"USD Coin",
			15,
		)],
	),
	entry(
		Network::Hyperliquid,
		(Some("hyperliquid"), None, Some("hyperliquid")),
		native("HYPE", "Hyperliquid", 8),
		&[],
	),
	entry(
		Network::DogecoinMainnet,
		(Some("dogecoin"), None, Some("dogecoin")),
		native("DOGE", "Dogecoin", 8),
		&[],
	),
	entry(
		Network::LitecoinMainnet,
		(Some("litecoin"), None, Some("litecoin")),
		native("LTC", "Litecoin", 8),
		&[],
	),
	entry(
		Network::CardanoMainnet,
		(Some("cardano"), None, Some("cardano")),
		native("ADA", "Cardano", 6),
		&[],
	),
	entry(
		Network::TonMainnet,
		(Some("the-open-network"), Some("ton"), Some("ton")),
		native("TON", "TON", 9),
		&[token(
			"0:b113a994b5024a16719f69139328eb759596c38a25f59028b146fecdc3621dfe",
			"USDT",
			"Tether USD",
			6,
		)],
	),
	entry(
		Network::SuiMainnet,
		(Some("sui"), Some("sui"), Some("sui")),
		native("SUI", "Sui", 9),
		&[token(
			"0xdba34672e30cb065b1f93e3ab55318768fd6fef66c15942c9f7cb846e2f900e7::usdc::USDC",
			"USDC",
			"USD Coin",
			6,
		)],
	),
	entry(
		Network::AptosMainnet,
		(Some("aptos"), Some("aptos"), Some("aptos")),
		native("APT", "Aptos", 8),
		&[
			token(
				"0x357b0b74bc833e95a115ad22604854d6b0fca151cecd94111770e5d6ffc9dc2b",
				"USDT",
				"Tether USD",
				6,
			),
			token(
				"0xbae207659db88bea0cbead6da0ed00aac12edcdda169e591cd41c94180b46f3b",
				"USDC",
				"USD Coin",
				6,
			),
		],
	),
];
