//! Bitcoin reads through public Esplora hosts (mempool.space, then
//! Blockstream). A port of `bitcoin/esplora_client.dart` and
//! `bitcoin/bitcoin_wallet_provider.dart`.
//!
//! The hosts are paced to five requests a second each, a `429` with a short
//! `Retry-After` is retried once on the same host, and anything else fails
//! over to the next host. Failures are plain words with no URL or address.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Utc;
use num_bigint::BigInt;
use num_bigint::Sign;
use serde_json::Value;

use super::Clock;
use super::address;
use super::http::HttpError;
use super::http::HttpRequest;
use super::http::HttpTransport;
use super::http::encode_component;
use super::provider::ProviderEnv;
use super::provider::ProviderError;
use super::provider::ProviderHolding;
use super::provider::ReadRequest;
use super::provider::Snapshot;
use super::provider::WalletProvider;
use super::vendor;

pub const DEFAULT_BASE_URLS: [&str; 2] =
	["https://mempool.space/api", "https://blockstream.info/api"];
pub const DEFAULT_MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(200);
pub const DEFAULT_MAX_RETRY_AFTER: Duration = Duration::from_secs(30);

const MALFORMED: &str = "The Bitcoin service sent data OpenBudget could not read. Try again later.";
const RATE_LIMITED: &str =
	"The Bitcoin service is rate limiting requests right now. Try again in a minute.";
const UNREACHABLE: &str = "The Bitcoin service could not be reached. Try again later.";
const HD_UNSUPPORTED: &str = "Extended Bitcoin keys such as xpub or zpub are not supported yet. Add single addresses for now.";

/// Waits for a duration; injected so tests never sleep.
pub type Delay = Arc<
	dyn Fn(Duration) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
		+ Send
		+ Sync,
>;

/// Funded and spent output sums of one stat group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TxoStats {
	pub funded_sats: BigInt,
	pub spent_sats: BigInt,
}

impl TxoStats {
	pub fn balance_sats(&self) -> BigInt {
		&self.funded_sats - &self.spent_sats
	}
}

/// What Esplora says about one address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressSummary {
	pub chain_stats: TxoStats,
	pub mempool_stats: TxoStats,
}

impl AddressSummary {
	pub fn confirmed_sats(&self) -> BigInt {
		self.chain_stats.balance_sats()
	}

	pub fn mempool_sats(&self) -> BigInt {
		self.mempool_stats.balance_sats()
	}

	pub fn total_sats(&self) -> BigInt {
		self.confirmed_sats() + self.mempool_sats()
	}
}

enum Failure {
	RateLimited,
	Transport,
	Http(u16),
}

/// A paced Esplora client over one or more hosts.
pub struct EsploraClient {
	base_urls: Vec<String>,
	http: Arc<dyn HttpTransport>,
	pub min_request_interval: Duration,
	pub max_retry_after: Duration,
	clock: Clock,
	delay: Delay,
	last_request_at: Mutex<HashMap<String, DateTime<Utc>>>,
}

impl EsploraClient {
	/// # Panics
	///
	/// When `base_urls` is empty.
	pub fn new(
		base_urls: Vec<String>,
		http: Arc<dyn HttpTransport>,
		clock: Clock,
		delay: Delay,
	) -> Self {
		assert!(!base_urls.is_empty(), "baseUrls must not be empty");
		Self {
			base_urls,
			http,
			min_request_interval: DEFAULT_MIN_REQUEST_INTERVAL,
			max_retry_after: DEFAULT_MAX_RETRY_AFTER,
			clock,
			delay,
			last_request_at: Mutex::default(),
		}
	}

	pub fn with_defaults(http: Arc<dyn HttpTransport>, clock: Clock) -> Self {
		Self::new(
			DEFAULT_BASE_URLS
				.iter()
				.map(|url| (*url).to_owned())
				.collect(),
			http,
			clock,
			Arc::new(|duration| Box::pin(tokio::time::sleep(duration))),
		)
	}

	pub fn base_urls(&self) -> &[String] {
		&self.base_urls
	}

	/// The balance summary of `address`, from the first host that answers.
	pub async fn fetch_address(&self, address: &str) -> Result<AddressSummary, ProviderError> {
		let mut failures = Vec::new();
		for base in &self.base_urls {
			match self.fetch_from(base, address).await {
				Ok(summary) => return Ok(summary),
				Err(Ok(failure)) => failures.push(failure),
				Err(Err(error)) => return Err(error),
			}
		}
		Err(describe(&failures))
	}

	async fn fetch_from(
		&self,
		base: &str,
		address: &str,
	) -> Result<AddressSummary, Result<Failure, ProviderError>> {
		let mut retried = false;
		loop {
			self.pace(base).await;
			vendor::record("esplora");
			let url = format!(
				"{}/address/{}",
				base.trim_end_matches('/'),
				encode_component(address)
			);
			let request = HttpRequest::get(url, Duration::from_secs(20))
				.header("accept", "application/json")
				.header("user-agent", "OpenBudgetServer");
			let response = match self.http.send(request).await {
				Ok(response) => response,
				Err(HttpError::Timeout | HttpError::Network) => return Err(Ok(Failure::Transport)),
			};
			if (200..300).contains(&response.status) {
				return parse_address_body(&response.body).map_err(Err);
			}
			if response.status == 429 {
				let wait = response
					.header_value("retry-after")
					.map(str::trim)
					.and_then(|raw| raw.parse::<u64>().ok())
					.map(Duration::from_secs)
					.filter(|wait| *wait <= self.max_retry_after);
				if let (false, Some(wait)) = (retried, wait) {
					retried = true;
					(self.delay)(wait).await;
					continue;
				}
				return Err(Ok(Failure::RateLimited));
			}
			return Err(Ok(Failure::Http(response.status)));
		}
	}

	async fn pace(&self, base: &str) {
		let moment = (self.clock)();
		let last = self
			.last_request_at
			.lock()
			.expect("esplora pacing lock")
			.get(base)
			.copied();
		let mut requested_at = moment;
		if let Some(last) = last {
			let interval =
				chrono::Duration::from_std(self.min_request_interval).unwrap_or_default();
			let earliest = last + interval;
			if moment < earliest {
				let wait = (earliest - moment).to_std().unwrap_or_default();
				(self.delay)(wait).await;
				requested_at = earliest;
			}
		}
		self.last_request_at
			.lock()
			.expect("esplora pacing lock")
			.insert(base.to_owned(), requested_at);
	}
}

fn describe(failures: &[Failure]) -> ProviderError {
	if failures
		.iter()
		.any(|failure| matches!(failure, Failure::RateLimited))
	{
		return ProviderError::new(RATE_LIMITED);
	}
	if let Some(status) = failures.iter().find_map(|failure| {
		match failure {
			Failure::Http(status) => Some(*status),
			_ => None,
		}
	}) {
		return ProviderError::new(format!(
			"The Bitcoin service could not be read (HTTP {status}). Try again later."
		));
	}
	ProviderError::new(UNREACHABLE)
}

fn sats(value: Option<&Value>) -> Result<BigInt, ProviderError> {
	let malformed = || ProviderError::new(MALFORMED);
	match value {
		Some(Value::Number(number)) => {
			let value = number.as_u64().ok_or_else(malformed)?;
			Ok(BigInt::from(value))
		}
		Some(Value::String(text)) => {
			if text.len() > 256 {
				return Err(malformed());
			}
			let parsed: BigInt = text.trim().parse().map_err(|_| malformed())?;
			if parsed.sign() == Sign::Minus {
				return Err(malformed());
			}
			Ok(parsed)
		}
		_ => Err(malformed()),
	}
}

fn txo_stats(value: Option<&Value>) -> Result<TxoStats, ProviderError> {
	let Some(Value::Object(map)) = value else {
		return Err(ProviderError::new(MALFORMED));
	};
	Ok(TxoStats {
		funded_sats: sats(map.get("funded_txo_sum"))?,
		spent_sats: sats(map.get("spent_txo_sum"))?,
	})
}

/// Parses an Esplora `/address/{address}` body.
pub fn parse_address_body(body: &str) -> Result<AddressSummary, ProviderError> {
	let Some(Value::Object(map)) = super::chain_json::parse(body) else {
		return Err(ProviderError::new(MALFORMED));
	};
	let summary = AddressSummary {
		chain_stats: txo_stats(map.get("chain_stats"))?,
		mempool_stats: txo_stats(map.get("mempool_stats"))?,
	};
	if summary.confirmed_sats().sign() == Sign::Minus
		|| summary.mempool_sats().sign() == Sign::Minus
	{
		return Err(ProviderError::new(MALFORMED));
	}
	Ok(summary)
}

/// Reads one single Bitcoin address. Extended keys are refused.
pub struct BitcoinProvider {
	client: Arc<EsploraClient>,
}

impl BitcoinProvider {
	pub fn new(client: Arc<EsploraClient>) -> Self {
		Self { client }
	}

	pub fn from_env(env: &ProviderEnv) -> Self {
		Self::new(Arc::new(EsploraClient::with_defaults(
			env.http.clone(),
			env.clock.clone(),
		)))
	}
}

#[async_trait]
impl WalletProvider for BitcoinProvider {
	async fn fetch_snapshot(&self, request: &ReadRequest) -> Result<Snapshot, ProviderError> {
		let network = match request.networks.as_slice() {
			[network] => *network,
			_ => return Err(ProviderError::new("A Bitcoin wallet reads one network.")),
		};
		if request.address.starts_with("hd:") {
			return Err(ProviderError::new(HD_UNSUPPORTED));
		}
		if let address::Parsed::Match(candidates) = address::parse(&request.address)
			&& candidates
				.iter()
				.any(|candidate| candidate.kind == address::Kind::HdKey)
		{
			return Err(ProviderError::new(HD_UNSUPPORTED));
		}
		let summary = self.client.fetch_address(&request.address).await?;
		let mut holding = ProviderHolding::new(network, "native", 8, summary.total_sats());
		holding.symbol = Some("BTC".into());
		holding.name = Some("Bitcoin".into());
		Ok(Snapshot {
			read_networks: vec![network],
			holdings: vec![holding],
			..Snapshot::default()
		})
	}
}
