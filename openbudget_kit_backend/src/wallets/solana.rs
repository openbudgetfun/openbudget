//! Solana reads through Helius (balances, DAS assets and enhanced history),
//! with Jupiter and Magic Eden prices. A port of `solana_wallet_provider.dart`.
//!
//! Helius needs `HELIUS_API_KEY`; without it Solana is unsupported and no
//! read is attempted. The key travels only in the Helius request URL and
//! never in an error, log or response.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Utc;
use num_bigint::BigInt;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::Clock;
use super::decimal::ExactDecimal;
use super::http::HttpError;
use super::http::HttpRequest;
use super::http::HttpTransport;
use super::http::encode_component;
use super::interpreter;
use super::interpreter::EnhancedTransaction;
use super::interpreter::NativeTransfer;
use super::interpreter::TokenTransfer;
use super::jupiter;
use super::magic_eden;
use super::magic_eden::NftQuote;
use super::network::Network;
use super::provider::ProviderEnv;
use super::provider::ProviderError;
use super::provider::ProviderHolding;
use super::provider::ProviderMovement;
use super::provider::ProviderPrice;
use super::provider::ProviderTransaction;
use super::provider::ReadRequest;
use super::provider::Snapshot;
use super::provider::WalletProvider;
use super::provider::confidence;
use super::provider::quality;
use super::provider::source;
use super::vendor;

/// The setting that holds the Helius API key.
pub const HELIUS_SETTING: &str = "HELIUS_API_KEY";
const HISTORY_PAGE_SIZE: usize = 100;
const MAX_HISTORY_PAGES: usize = 10;
const WRAPPED_SOL: &str = "So11111111111111111111111111111111111111112";
const CURRENCY: &str = "USD";
const UNREADABLE: &str = "Helius sent data OpenBudget could not read. Try again later.";

/// The Helius hosts of one cluster.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeliusHosts {
	pub api: String,
	pub rpc: String,
}

impl HeliusHosts {
	pub fn for_network(network: Network) -> Self {
		if network == Network::SolanaDevnet {
			Self {
				api: "https://api-devnet.helius.xyz".into(),
				rpc: "https://devnet.helius-rpc.com".into(),
			}
		} else {
			Self {
				api: "https://api.helius.xyz".into(),
				rpc: "https://mainnet.helius-rpc.com".into(),
			}
		}
	}
}

/// Native and token balances from Helius.
#[derive(Clone, Debug, Default)]
pub struct Balances {
	pub native_balance: i64,
	pub tokens: Vec<TokenBalance>,
}

#[derive(Clone, Debug)]
pub struct TokenBalance {
	pub mint: String,
	pub amount: BigInt,
	pub decimals: i64,
}

/// One DAS asset.
#[derive(Clone, Debug, Default)]
pub struct Asset {
	pub id: String,
	pub interface: Option<String>,
	pub name: Option<String>,
	pub symbol: Option<String>,
	pub decimals: Option<i64>,
	pub supply: Option<BigInt>,
	pub token_program: Option<String>,
	pub price_per_token: Option<f64>,
	pub total_price: Option<f64>,
	pub price_currency: Option<String>,
	pub has_price_info: bool,
}

/// A small Helius client over the shared HTTP seam.
pub struct HeliusClient {
	http: Arc<dyn HttpTransport>,
	api_key: String,
	hosts: HeliusHosts,
}

fn http_failure(error: HttpError) -> ProviderError {
	ProviderError::new(match error {
		HttpError::Timeout => "Helius did not answer in time. Try again later.",
		HttpError::Network => "Helius could not be reached. Try again later.",
	})
}

fn text(value: Option<&Value>) -> Option<String> {
	match value? {
		Value::String(text) => Some(text.clone()),
		Value::Null => None,
		other => Some(other.to_string()),
	}
}

fn int(value: Option<&Value>) -> Option<i64> {
	match value? {
		Value::Number(number) => number.as_i64(),
		Value::String(text) => text.trim().parse().ok(),
		_ => None,
	}
}

fn big(value: Option<&Value>) -> Option<BigInt> {
	text(value).filter(|v| v.len() <= 256)?.trim().parse().ok()
}

/// Enhanced history reports UI amounts. Keep the earlier whole-unit truncation
/// for estimates, using the same conversion on live and stored transfers.
pub(super) fn movement_amount(value: Option<&Value>) -> Option<BigInt> {
	let raw = text(value)?;
	if raw.trim_start().starts_with('-') {
		return None;
	}
	super::xrpl::parse_amount(&raw, 0)
}

impl HeliusClient {
	pub fn new(http: Arc<dyn HttpTransport>, api_key: String, hosts: HeliusHosts) -> Self {
		Self {
			http,
			api_key,
			hosts,
		}
	}

	async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, ProviderError> {
		let mut url = format!(
			"{}{path}?api-key={}",
			self.hosts.api,
			encode_component(&self.api_key)
		);
		for (key, value) in query {
			url.push_str(&format!("&{key}={}", encode_component(value)));
		}
		self.send(HttpRequest::get(url, Duration::from_secs(30)))
			.await
	}

	async fn send(&self, request: HttpRequest) -> Result<Value, ProviderError> {
		let request = request.header("accept", "application/json");
		let response = self.http.send(request).await.map_err(http_failure)?;
		if !(200..=299).contains(&response.status) {
			return Err(ProviderError::new(format!(
				"Helius could not read the wallet (HTTP {}). Try again later.",
				response.status
			)));
		}
		super::chain_json::parse(&response.body).ok_or_else(|| ProviderError::new(UNREADABLE))
	}

	pub async fn balances(&self, address: &str) -> Result<Balances, ProviderError> {
		let body = self
			.get(
				&format!("/v0/addresses/{}/balances", encode_component(address)),
				&[],
			)
			.await?;
		let Value::Object(body) = body else {
			return Err(ProviderError::new(UNREADABLE));
		};
		let native_balance =
			int(body.get("nativeBalance")).ok_or_else(|| ProviderError::new(UNREADABLE))?;
		let mut tokens = Vec::new();
		if let Some(value) = body.get("tokens") {
			let items = value
				.as_array()
				.ok_or_else(|| ProviderError::new(UNREADABLE))?;
			for item in items {
				let Value::Object(item) = item else {
					return Err(ProviderError::new(UNREADABLE));
				};
				let (Some(mint), Some(amount), Some(decimals)) = (
					text(item.get("mint")),
					big(item.get("amount")),
					int(item.get("decimals")),
				) else {
					return Err(ProviderError::new(UNREADABLE));
				};
				tokens.push(TokenBalance {
					mint,
					amount,
					decimals,
				});
			}
		}
		Ok(Balances {
			native_balance,
			tokens,
		})
	}

	/// `(items, total)` from DAS `getAssetsByOwner`.
	pub async fn assets_by_owner(
		&self,
		address: &str,
		limit: u32,
	) -> Result<(Vec<Asset>, i64), ProviderError> {
		let url = format!(
			"{}/?api-key={}",
			self.hosts.rpc,
			encode_component(&self.api_key)
		);
		let body = json!({
			"jsonrpc": "2.0",
			"id": "openbudget",
			"method": "getAssetsByOwner",
			"params": { "ownerAddress": address, "limit": limit, "page": 1 },
		});
		let response = self
			.send(HttpRequest::post_json(
				url,
				body.to_string(),
				Duration::from_secs(30),
			))
			.await?;
		let Some(Value::Object(result)) = response.get("result").cloned() else {
			return Err(ProviderError::new(UNREADABLE));
		};
		let mut assets = Vec::new();
		if let Some(Value::Array(items)) = result.get("items") {
			for item in items {
				let Value::Object(item) = item else {
					continue;
				};
				let Some(id) = text(item.get("id")) else {
					continue;
				};
				let metadata = item
					.get("content")
					.and_then(|content| content.get("metadata"))
					.and_then(Value::as_object);
				let token_info = item.get("token_info").and_then(Value::as_object);
				let price_info = token_info
					.and_then(|info| info.get("price_info"))
					.and_then(Value::as_object);
				assets.push(Asset {
					id,
					interface: text(item.get("interface")),
					name: metadata.and_then(|m| text(m.get("name"))),
					symbol: metadata.and_then(|m| text(m.get("symbol"))),
					decimals: token_info.and_then(|info| int(info.get("decimals"))),
					supply: token_info
						.and_then(|info| info.get("supply"))
						.filter(|v| !v.is_null())
						.map(|v| {
							big(Some(v))
								.filter(|n| n.sign() != num_bigint::Sign::Minus)
								.ok_or_else(|| ProviderError::new(UNREADABLE))
						})
						.transpose()?,
					token_program: token_info.and_then(|info| text(info.get("token_program"))),
					price_per_token: price_info
						.and_then(|info| jupiter::coerce_f64(info.get("price_per_token"))),
					total_price: price_info
						.and_then(|info| jupiter::coerce_f64(info.get("total_price"))),
					price_currency: price_info.and_then(|info| text(info.get("currency"))),
					has_price_info: price_info.is_some(),
				});
			}
		}
		let total = int(result.get("total")).unwrap_or(assets.len() as i64);
		Ok((assets, total))
	}

	pub async fn history(
		&self,
		address: &str,
		until: Option<&str>,
		before: Option<&str>,
		limit: usize,
	) -> Result<Vec<EnhancedTransaction>, ProviderError> {
		let mut query = vec![("limit", limit.to_string())];
		if let Some(before) = before {
			query.push(("before", before.to_owned()));
		}
		if let Some(until) = until {
			query.push(("until", until.to_owned()));
		}
		let body = self
			.get(
				&format!("/v0/addresses/{}/transactions", encode_component(address)),
				&query,
			)
			.await?;
		let Value::Array(items) = body else {
			return Err(ProviderError::new(UNREADABLE));
		};
		items.into_iter().map(parse_enhanced).collect()
	}
}

/// Reads one enhanced transaction, refusing a shape OpenBudget cannot trust.
pub fn parse_enhanced(raw: Value) -> Result<EnhancedTransaction, ProviderError> {
	let unreadable = || ProviderError::new(UNREADABLE);
	let Value::Object(map) = &raw else {
		return Err(unreadable());
	};
	let signature = text(map.get("signature")).ok_or_else(unreadable)?;
	let slot = int(map.get("slot")).unwrap_or(0);
	let mut native = Vec::new();
	if let Some(value) = map.get("nativeTransfers") {
		let items = value
			.as_array()
			.ok_or_else(|| ProviderError::new(UNREADABLE))?;
		for item in items {
			native.push(NativeTransfer {
				from_user_account: text(item.get("fromUserAccount")).unwrap_or_default(),
				to_user_account: text(item.get("toUserAccount")).unwrap_or_default(),
				amount: int(item.get("amount"))
					.filter(|v| *v >= 0)
					.ok_or_else(unreadable)?,
			});
		}
	}
	let mut tokens = Vec::new();
	if let Some(value) = map.get("tokenTransfers") {
		let items = value
			.as_array()
			.ok_or_else(|| ProviderError::new(UNREADABLE))?;
		for item in items {
			tokens.push(TokenTransfer {
				from_user_account: text(item.get("fromUserAccount")).unwrap_or_default(),
				to_user_account: text(item.get("toUserAccount")).unwrap_or_default(),
				from_token_account: text(item.get("fromTokenAccount")).unwrap_or_default(),
				to_token_account: text(item.get("toTokenAccount")).unwrap_or_default(),
				token_amount: movement_amount(item.get("tokenAmount")).ok_or_else(unreadable)?,
				mint: text(item.get("mint")),
				token_standard: text(item.get("tokenStandard")),
				raw: item.clone(),
			});
		}
	}
	let instructions = match map.get("instructions") {
		Some(Value::Array(items)) => {
			items
				.iter()
				.map(|item| text(item.get("programId")))
				.collect()
		}
		_ => Vec::new(),
	};
	Ok(EnhancedTransaction {
		description: text(map.get("description")),
		tx_type: text(map.get("type")).unwrap_or_else(|| "UNKNOWN".into()),
		source: text(map.get("source")).unwrap_or_else(|| "UNKNOWN".into()),
		signature,
		slot,
		timestamp: int(map.get("timestamp")),
		native_transfers: native,
		token_transfers: tokens,
		instructions,
		raw: raw.clone(),
	})
}

fn trim_to_none(value: Option<&str>) -> Option<String> {
	value
		.map(str::trim)
		.filter(|value| !value.is_empty())
		.map(str::to_owned)
}

fn is_likely_nft(asset: Option<&Asset>) -> bool {
	let Some(asset) = asset else {
		return false;
	};
	if asset
		.interface
		.as_deref()
		.unwrap_or("")
		.to_lowercase()
		.contains("nft")
	{
		return true;
	}
	asset.decimals == Some(0) && asset.supply == Some(BigInt::from(1))
}

/// Turns one enhanced transaction into the provider's shape.
pub fn parse_transaction(
	tx: &EnhancedTransaction,
	wallet: &str,
) -> Result<ProviderTransaction, ProviderError> {
	let mut programs: Vec<String> = tx.instructions.iter().flatten().cloned().collect();
	programs.sort();
	programs.dedup();
	let interpretation = interpreter::interpret(tx, wallet);
	let mut movements = Vec::new();
	for transfer in &tx.token_transfers {
		let Some(mint) = transfer
			.mint
			.as_deref()
			.map(str::trim)
			.filter(|mint| !mint.is_empty())
		else {
			continue;
		};
		movements.push(ProviderMovement {
			mint: mint.to_owned(),
			from_account: transfer.from_user_account.clone(),
			to_account: transfer.to_user_account.clone(),
			amount_raw: transfer.token_amount.clone(),
		});
	}
	let native_json = (!tx.native_transfers.is_empty()).then(|| {
		Value::Array(
			tx.native_transfers
				.iter()
				.map(|item| {
					json!({
						"fromUserAccount": item.from_user_account,
						"toUserAccount": item.to_user_account,
						"amount": item.amount,
					})
				})
				.collect(),
		)
		.to_string()
	});
	let token_json = (!tx.token_transfers.is_empty()).then(|| {
		Value::Array(
			tx.token_transfers
				.iter()
				.map(|item| item.raw.clone())
				.collect(),
		)
		.to_string()
	});
	Ok(ProviderTransaction {
		signature: tx.signature.clone(),
		slot: tx.slot,
		occurred_at: tx
			.timestamp
			.and_then(|seconds| DateTime::<Utc>::from_timestamp(seconds, 0)),
		description: interpretation.description,
		tx_type: tx.tx_type.clone(),
		source: tx.source.clone(),
		interpretation_confidence: Some(match interpretation.confidence {
			"high" => confidence::HIGH,
			"medium" => confidence::MEDIUM,
			_ => confidence::LOW,
		}),
		programs_json: (!programs.is_empty())
			.then(|| serde_json::to_string(&programs).unwrap_or_default()),
		native_transfers_json: native_json,
		token_transfers_json: token_json,
		raw_json: Some(tx.raw.to_string()),
		movements,
	})
}

/// Reads one Solana address.
pub struct SolanaProvider {
	helius: HeliusClient,
	http: Arc<dyn HttpTransport>,
	clock: Clock,
}

impl SolanaProvider {
	pub fn new(helius: HeliusClient, http: Arc<dyn HttpTransport>, clock: Clock) -> Self {
		Self {
			helius,
			http,
			clock,
		}
	}

	/// Whether the Helius key is configured.
	pub fn has_secret(settings: &dyn Fn(&str) -> Option<String>) -> bool {
		settings(HELIUS_SETTING).is_some_and(|key| !key.trim().is_empty())
	}

	/// # Errors
	///
	/// When `HELIUS_API_KEY` is not configured.
	pub fn from_env(env: &ProviderEnv, network: Network) -> Result<Self, ProviderError> {
		let key = (env.settings)(HELIUS_SETTING)
			.map(|key| key.trim().to_owned())
			.filter(|key| !key.is_empty())
			.ok_or_else(|| ProviderError::new("Missing Helius API key. Set HELIUS_API_KEY."))?;
		Ok(Self::new(
			HeliusClient::new(env.http.clone(), key, HeliusHosts::for_network(network)),
			env.http.clone(),
			env.clock.clone(),
		))
	}

	async fn fetch_history(
		&self,
		address: &str,
		until: Option<&str>,
	) -> Result<Vec<ProviderTransaction>, ProviderError> {
		let mut seen = HashSet::new();
		let mut transactions = Vec::new();
		let mut before: Option<String> = None;
		let mut pages = 0;
		loop {
			vendor::record("helius");
			let page = self
				.helius
				.history(address, until, before.as_deref(), HISTORY_PAGE_SIZE)
				.await?;
			for tx in &page {
				if seen.insert(tx.signature.clone()) {
					transactions.push(parse_transaction(tx, address)?);
				}
			}
			if page.len() < HISTORY_PAGE_SIZE {
				break;
			}
			pages += 1;
			let last = page.last().map(|tx| tx.signature.clone());
			if pages >= MAX_HISTORY_PAGES {
				vendor::record("helius");
				let probe = self
					.helius
					.history(address, until, last.as_deref(), HISTORY_PAGE_SIZE)
					.await?;
				if !probe.is_empty() {
					return Err(ProviderError::new(
						"Wallet history has more transactions than one sync can page safely; no cursor was advanced.",
					));
				}
				break;
			}
			before = last;
		}
		Ok(transactions)
	}
}

fn decimal_from_price(price: Option<f64>, warnings: &mut Vec<String>) -> Option<ExactDecimal> {
	let price = price?;
	let exact = ExactDecimal::from_f64(price);
	if exact.is_none() {
		warnings.push("Ignoring invalid provider price for an asset.".into());
	}
	exact
}

struct PriceInputs<'a> {
	quantity_raw: &'a BigInt,
	asset: Option<&'a Asset>,
	jupiter: Option<f64>,
	nft: Option<&'a NftQuote>,
	now: DateTime<Utc>,
}

fn price_candidates(inputs: &PriceInputs<'_>, warnings: &mut Vec<String>) -> Vec<ProviderPrice> {
	let mut prices = Vec::new();
	let price =
		|unit: Option<ExactDecimal>, total: Option<ExactDecimal>, source, quality, confidence| {
			ProviderPrice {
				unit_price: unit,
				total_price: total,
				currency_code: CURRENCY.into(),
				source,
				quality,
				confidence,
				as_of: inputs.now,
				collection_symbol: None,
			}
		};
	if let Some(asset) = inputs.asset.filter(|asset| asset.has_price_info) {
		let currency = asset
			.price_currency
			.clone()
			.unwrap_or_else(|| CURRENCY.into())
			.trim()
			.to_uppercase();
		if currency != CURRENCY {
			warnings.push(format!(
				"Ignoring {currency} price for an asset; wallets value in {CURRENCY} only."
			));
		} else if let Some(unit) = decimal_from_price(asset.price_per_token, warnings) {
			prices.push(price(
				Some(unit),
				None,
				source::HELIUS,
				quality::LIVE,
				confidence::HIGH,
			));
		} else if let Some(total) = decimal_from_price(asset.total_price, warnings)
			&& inputs.quantity_raw > &BigInt::from(0)
		{
			prices.push(price(
				None,
				Some(total),
				source::HELIUS,
				quality::DERIVED,
				confidence::MEDIUM,
			));
		}
	}
	if let Some(unit) = decimal_from_price(inputs.jupiter, warnings) {
		prices.push(price(
			Some(unit),
			None,
			source::JUPITER,
			quality::LIVE,
			confidence::HIGH,
		));
	}
	if let Some(quote) = inputs.nft
		&& let Some(unit) = decimal_from_price(Some(quote.usd_price), warnings)
	{
		let mut found = price(
			Some(unit),
			None,
			source::MAGIC_EDEN,
			quality::LIVE,
			match quote.confidence {
				"high" => confidence::HIGH,
				"medium" => confidence::MEDIUM,
				_ => confidence::LOW,
			},
		);
		found.collection_symbol = quote.collection_symbol.clone();
		prices.push(found);
	}
	prices
}

fn metadata_json(asset: Option<&Asset>, quote: Option<&NftQuote>) -> Option<String> {
	let mut metadata = Map::new();
	if let Some(asset) = asset {
		for (key, value) in [
			("interface", &asset.interface),
			("symbol", &asset.symbol),
			("name", &asset.name),
		] {
			if let Some(value) = value {
				metadata.insert(key.into(), Value::String(value.clone()));
			}
		}
	}
	if let Some(quote) = quote {
		if let Some(collection) = quote.collection_symbol.as_ref().filter(|c| !c.is_empty()) {
			metadata.insert("collectionSymbol".into(), Value::String(collection.clone()));
		}
		metadata.insert("marketSolPrice".into(), json!(quote.sol_price));
	}
	(!metadata.is_empty()).then(|| Value::Object(metadata).to_string())
}

#[async_trait]
impl WalletProvider for SolanaProvider {
	async fn fetch_snapshot(&self, request: &ReadRequest) -> Result<Snapshot, ProviderError> {
		let network = match request.networks.as_slice() {
			[network] => *network,
			_ => return Err(ProviderError::new("A Solana wallet reads one network.")),
		};
		let address = request.address.as_str();
		let mut warnings = Vec::new();
		vendor::record("helius");
		vendor::record("helius");
		let (history, balances, assets) = tokio::join!(
			self.fetch_history(address, request.until_signature.as_deref()),
			self.helius.balances(address),
			self.helius.assets_by_owner(address, 1000),
		);
		let history = history?;
		let balances = balances?;
		let (assets, total) = assets?;
		if total > assets.len() as i64 {
			warnings.push(format!(
				"Helius returned {} of {total} assets; metadata for the remainder is missing.",
				assets.len()
			));
		}
		let by_id: HashMap<&str, &Asset> = assets
			.iter()
			.map(|asset| (asset.id.as_str(), asset))
			.collect();
		let mut mints: Vec<String> = balances
			.tokens
			.iter()
			.map(|token| token.mint.clone())
			.collect();
		mints.push(WRAPPED_SOL.into());
		let jupiter_prices =
			jupiter::fetch_usd_prices(self.http.as_ref(), mints, &mut warnings).await;
		let nft_mints: Vec<String> = assets
			.iter()
			.filter(|asset| is_likely_nft(Some(asset)))
			.map(|asset| asset.id.clone())
			.collect();
		let nft_quotes = magic_eden::fetch_usd_quotes(
			self.http.as_ref(),
			nft_mints,
			jupiter_prices.get(WRAPPED_SOL).copied(),
			150,
			&mut warnings,
		)
		.await;
		if balances.native_balance < 0 {
			return Err(ProviderError::new(
				"Provider returned a negative native balance.",
			));
		}
		let now = (self.clock)();
		let mut holdings = Vec::new();
		let mut seen: HashSet<String> = HashSet::new();
		let native_quantity = BigInt::from(balances.native_balance);
		let mut native = ProviderHolding::new(network, "native", 9, native_quantity.clone());
		native.symbol = Some("SOL".into());
		native.name = Some("Solana".into());
		native.metadata_json = Some(json!({"interface": "FungibleToken"}).to_string());
		native.prices = price_candidates(
			&PriceInputs {
				quantity_raw: &native_quantity,
				asset: None,
				jupiter: jupiter_prices.get(WRAPPED_SOL).copied(),
				nft: None,
				now,
			},
			&mut warnings,
		);
		holdings.push(native);
		seen.insert("native".into());
		let zero = BigInt::from(0);
		for token in &balances.tokens {
			if token.amount < zero {
				return Err(ProviderError::new(
					"Provider returned a negative balance for a token.",
				));
			}
			if !(0..=36).contains(&token.decimals) {
				return Err(ProviderError::new(
					"Provider returned invalid decimals for a token.",
				));
			}
			if token.amount == zero || !seen.insert(token.mint.clone()) {
				continue;
			}
			let asset = by_id.get(token.mint.as_str()).copied();
			let mut holding = ProviderHolding::new(
				network,
				token.mint.clone(),
				token.decimals,
				token.amount.clone(),
			);
			holding.symbol = trim_to_none(asset.and_then(|a| a.symbol.as_deref()))
				.or_else(|| Some(super::service::short_address(&token.mint)));
			holding.name = trim_to_none(asset.and_then(|a| a.name.as_deref()));
			holding.token_program = trim_to_none(asset.and_then(|a| a.token_program.as_deref()));
			holding.is_nft = is_likely_nft(asset);
			holding.metadata_json = metadata_json(asset, nft_quotes.get(&token.mint));
			holding.prices = price_candidates(
				&PriceInputs {
					quantity_raw: &token.amount,
					asset,
					jupiter: jupiter_prices.get(&token.mint).copied(),
					nft: nft_quotes.get(&token.mint),
					now,
				},
				&mut warnings,
			);
			holdings.push(holding);
		}
		let one = BigInt::from(1);
		for asset in &assets {
			if !is_likely_nft(Some(asset)) || !seen.insert(asset.id.clone()) {
				continue;
			}
			let decimals = asset.decimals.unwrap_or(0);
			if !(0..=36).contains(&decimals) {
				return Err(ProviderError::new(
					"Provider returned invalid decimals for an asset.",
				));
			}
			let mut holding =
				ProviderHolding::new(network, asset.id.clone(), decimals, one.clone());
			holding.symbol = trim_to_none(asset.symbol.as_deref());
			holding.name = trim_to_none(asset.name.as_deref());
			holding.token_program = trim_to_none(asset.token_program.as_deref());
			holding.is_nft = true;
			holding.metadata_json = metadata_json(Some(asset), nft_quotes.get(&asset.id));
			holding.prices = price_candidates(
				&PriceInputs {
					quantity_raw: &one,
					asset: Some(asset),
					jupiter: None,
					nft: nft_quotes.get(&asset.id),
					now,
				},
				&mut warnings,
			);
			holdings.push(holding);
		}
		Ok(Snapshot {
			read_networks: vec![network],
			newest_signature: history.first().map(|tx| tx.signature.clone()),
			holdings,
			transactions: history,
			warnings,
			..Snapshot::default()
		})
	}
}
