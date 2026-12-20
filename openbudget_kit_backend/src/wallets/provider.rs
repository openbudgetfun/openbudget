//! The provider seam: what a chain reader is asked for and what it returns,
//! and the registry of readers per chain family. A port of
//! `wallet_provider.dart` and `wallet_provider_registry.dart`.
//!
//! Debug output of every type here leaves out the address, the descriptor
//! and every URL, so a stray log line never carries them.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Utc;
use num_bigint::BigInt;

use super::Clock;
use super::Settings;
use super::decimal::ExactDecimal;
use super::http::HttpTransport;
use super::network::ChainFamily;
use super::network::Network;

/// A plain-words reason a chain could not be read. The message is shown to
/// the person and stored, so it never carries an address, key or URL.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ProviderError(pub String);

impl ProviderError {
	pub fn new(message: impl Into<String>) -> Self {
		Self(message.into())
	}
}

/// What a sync or preview asks a provider to read.
#[derive(Clone, PartialEq, Eq)]
pub struct ReadRequest {
	pub home_network: Network,
	pub networks: Vec<Network>,
	pub address: String,
	/// The opened HD descriptor, for an extended-key wallet.
	pub descriptor: Option<String>,
	pub until_signature: Option<String>,
	pub history_cursors: BTreeMap<Network, String>,
	pub include_history: bool,
}

impl ReadRequest {
	pub fn new(home_network: Network, networks: Vec<Network>, address: impl Into<String>) -> Self {
		Self {
			home_network,
			networks,
			address: address.into(),
			descriptor: None,
			until_signature: None,
			history_cursors: BTreeMap::new(),
			include_history: true,
		}
	}
}

impl std::fmt::Debug for ReadRequest {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("ReadRequest")
			.field("home_network", &self.home_network)
			.field("networks", &self.networks)
			.field("include_history", &self.include_history)
			.finish_non_exhaustive()
	}
}

/// Stored price source names.
pub mod source {
	pub const HELIUS: &str = "helius";
	pub const JUPITER: &str = "jupiter";
	pub const MAGIC_EDEN: &str = "magicEden";
	pub const DERIVED: &str = "derived";
	pub const COINGECKO: &str = "coingecko";
	pub const DEFILLAMA: &str = "defillama";
}

/// Stored price quality names.
pub mod quality {
	pub const LIVE: &str = "live";
	pub const DERIVED: &str = "derived";
	pub const CACHED: &str = "cached";
	pub const UNPRICED: &str = "unpriced";
}

/// Stored confidence names.
pub mod confidence {
	pub const HIGH: &str = "high";
	pub const MEDIUM: &str = "medium";
	pub const LOW: &str = "low";
}

/// One price a provider quotes for a holding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderPrice {
	pub unit_price: Option<ExactDecimal>,
	pub total_price: Option<ExactDecimal>,
	pub currency_code: String,
	pub source: &'static str,
	pub quality: &'static str,
	pub confidence: &'static str,
	pub as_of: DateTime<Utc>,
	pub collection_symbol: Option<String>,
}

/// One holding a provider read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderHolding {
	pub network: Network,
	pub asset_id: String,
	pub decimals: i64,
	pub quantity_raw: BigInt,
	pub is_nft: bool,
	/// `available`, `staked` or `unclaimedRewards`.
	pub position: String,
	pub prices: Vec<ProviderPrice>,
	pub symbol: Option<String>,
	pub name: Option<String>,
	pub token_program: Option<String>,
	pub metadata_json: Option<String>,
}

impl ProviderHolding {
	pub fn new(
		network: Network,
		asset_id: impl Into<String>,
		decimals: i64,
		quantity_raw: BigInt,
	) -> Self {
		Self {
			network,
			asset_id: asset_id.into(),
			decimals,
			quantity_raw,
			is_nft: false,
			position: "available".into(),
			prices: Vec::new(),
			symbol: None,
			name: None,
			token_program: None,
			metadata_json: None,
		}
	}
}

/// One token movement inside a transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderMovement {
	pub mint: String,
	pub from_account: String,
	pub to_account: String,
	pub amount_raw: BigInt,
}

/// One transaction a provider read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderTransaction {
	pub signature: String,
	pub slot: i64,
	pub occurred_at: Option<DateTime<Utc>>,
	pub description: String,
	pub tx_type: String,
	pub source: String,
	pub interpretation_confidence: Option<&'static str>,
	pub programs_json: Option<String>,
	pub native_transfers_json: Option<String>,
	pub token_transfers_json: Option<String>,
	pub raw_json: Option<String>,
	pub movements: Vec<ProviderMovement>,
}

/// Everything one read returned. Networks the request named that are in
/// neither `read_networks` nor `failed_networks` count as failed with a
/// default reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
	pub read_networks: Vec<Network>,
	pub failed_networks: BTreeMap<Network, String>,
	pub history_cursors: BTreeMap<Network, String>,
	pub holdings: Vec<ProviderHolding>,
	pub transactions: Vec<ProviderTransaction>,
	pub newest_signature: Option<String>,
	pub warnings: Vec<String>,
}

/// A chain reader.
#[async_trait]
pub trait WalletProvider: Send + Sync {
	async fn fetch_snapshot(&self, request: &ReadRequest) -> Result<Snapshot, ProviderError>;
}

/// What a provider factory may use: settings, HTTP and the clock.
#[derive(Clone)]
pub struct ProviderEnv {
	pub settings: Settings,
	pub http: Arc<dyn HttpTransport>,
	pub clock: Clock,
}

/// Builds the reader for one network.
pub type ProviderFactory = Arc<
	dyn Fn(&ProviderEnv, Network) -> Result<Arc<dyn WalletProvider>, ProviderError> + Send + Sync,
>;

/// Whether the settings a family needs are present.
pub type SecretProbe = Arc<dyn Fn(&dyn Fn(&str) -> Option<String>) -> bool + Send + Sync>;

/// One family's reader and the probe for its settings.
#[derive(Clone)]
pub struct Registration {
	pub factory: ProviderFactory,
	pub has_secret: SecretProbe,
}

/// The readers per chain family. A family is supported only when it has a
/// registration and its settings are present.
#[derive(Clone, Default)]
pub struct Registry {
	pub registrations: BTreeMap<ChainFamily, Registration>,
}

impl Registry {
	pub fn registration_for(&self, family: ChainFamily) -> Option<&Registration> {
		self.registrations.get(&family)
	}

	pub fn is_supported(
		&self,
		settings: &dyn Fn(&str) -> Option<String>,
		family: ChainFamily,
	) -> bool {
		self.registrations
			.get(&family)
			.is_some_and(|registration| (registration.has_secret)(settings))
	}

	pub fn supported_families(
		&self,
		settings: &dyn Fn(&str) -> Option<String>,
	) -> Vec<ChainFamily> {
		ChainFamily::ALL
			.into_iter()
			.filter(|family| self.is_supported(settings, *family))
			.collect()
	}

	/// Solana through Helius (needs `HELIUS_API_KEY`), Bitcoin through public
	/// Esplora hosts, and the XRP Ledger through public JSON-RPC servers.
	pub fn default_registry() -> Self {
		let mut registrations = BTreeMap::new();
		registrations.insert(
			ChainFamily::Solana,
			Registration {
				factory: Arc::new(|env: &ProviderEnv, network| {
					super::solana::SolanaProvider::from_env(env, network)
						.map(|provider| Arc::new(provider) as Arc<dyn WalletProvider>)
				}),
				has_secret: Arc::new(super::solana::SolanaProvider::has_secret),
			},
		);
		registrations.insert(
			ChainFamily::Bitcoin,
			Registration {
				factory: Arc::new(|env: &ProviderEnv, _| {
					Ok(Arc::new(super::bitcoin::BitcoinProvider::from_env(env))
						as Arc<dyn WalletProvider>)
				}),
				has_secret: Arc::new(|_| true),
			},
		);
		registrations.insert(
			ChainFamily::Xrpl,
			Registration {
				factory: Arc::new(|env: &ProviderEnv, _| {
					Ok(Arc::new(super::xrpl::XrplProvider::from_env(env))
						as Arc<dyn WalletProvider>)
				}),
				has_secret: Arc::new(|_| true),
			},
		);
		Self { registrations }
	}
}
