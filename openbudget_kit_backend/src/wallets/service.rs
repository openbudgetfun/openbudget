//! The wallet rules: connecting, reading, valuing and letting go. A port of
//! the earlier server's `wallet_service.dart`.
//!
//! Every read of a chain happens before a database transaction opens, and a
//! commit replaces only what the read proved: a network that failed keeps
//! its stored quantities, and a failed or partial read never writes a zero
//! over a good balance.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

use chrono::DateTime;
use chrono::Datelike;
use chrono::NaiveDate;
use chrono::TimeZone;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use num_bigint::BigInt;
use num_bigint::Sign;
use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::AssetPrice;
use openbudget_db::Db;
use openbudget_db::DbError;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Json;
use openbudget_db::NewAccount;
use openbudget_db::NewAccountValuation;
use openbudget_db::NewWallet;
use openbudget_db::NewWalletHolding;
use openbudget_db::NewWalletNetworkState;
use openbudget_db::NewWalletTransaction;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Tx;
use openbudget_db::Value as DbValue;
use openbudget_db::Wallet;
use openbudget_db::WalletHolding;
use openbudget_db::WalletNetworkState;
use openbudget_db::WalletPreviewRateWindow;
use openbudget_db::WalletTransaction;
use openbudget_money::MAX_SAFE_MINOR;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use super::Clock;
use super::LogSink;
use super::Settings;
use super::address;
use super::decimal::ExactDecimal;
use super::http::HttpTransport;
use super::http::ReqwestTransport;
use super::math;
use super::network::ChainFamily;
use super::network::Network;
use super::prices;
use super::prices::ResolvedPrice;
use super::provider;
use super::provider::ProviderEnv;
use super::provider::ProviderError;
use super::provider::ProviderFactory;
use super::provider::ProviderHolding;
use super::provider::ReadRequest;
use super::provider::Registry;
use super::provider::Snapshot;
use super::provider::WalletProvider;
use super::provider_error;
use super::spam;
use super::vendor;
use crate::BackendState;
use crate::api::codec::ApiError;
use crate::api::state::RoleLevel;

/// Wallets value in this currency only.
pub const VALUATION_CURRENCY: &str = "USD";
const DEFAULT_TRANSACTION_LIMIT: i64 = 100;
const MAX_TRANSACTION_LIMIT: i64 = 200;
const MAX_TAGS: usize = 20;
const MAX_TAG_LENGTH: usize = 50;
/// Previews one person may run in an hour.
pub const PREVIEW_LIMIT: i32 = 20;
/// How long a stored price still counts once no source quotes it.
const CACHED_PRICE_LIFETIME: chrono::Duration = chrono::Duration::days(7);
const THROTTLED_WARNING: &str = "Sync throttled; returned the last result.";
const GENERIC_FAILURE: &str = "The wallet could not be synced. Your saved figures are unchanged.";

/// Tells the apps that an entity's accounts or transactions changed, after
/// the change commits. `scope` is `accounts` or `transactions`.
///
/// PARITY-SEAM: the native backend has no realtime channel yet, so the
/// production publisher does nothing; tests record the events.
pub type Publisher = Arc<dyn Fn(Id<Entity>, &'static str, Option<Id<Account>>) + Send + Sync>;

/// Whether an entity owner holds a paid plan, which reads wallets every 6
/// hours rather than every 24.
pub type PlanLookup = Arc<dyn Fn(Id<AuthAccount>) -> bool + Send + Sync>;

/// Who is asking: a signed-in person, or the server's own refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
	User(Id<AuthAccount>),
	System,
}

/// The wallet rules and everything they read from outside: settings, the
/// clock, HTTP, the chain readers and the change publisher. Tests replace
/// any of them; production builds them with [`Wallets::new`].
#[derive(Clone)]
pub struct Wallets {
	pub state: BackendState,
	pub registry: Registry,
	/// Replaces the registry's readers when set, for tests.
	pub factory: Option<ProviderFactory>,
	pub clock: Clock,
	pub settings: Settings,
	pub http: Arc<dyn HttpTransport>,
	pub log: LogSink,
	pub publisher: Publisher,
	pub has_paid_plan: PlanLookup,
	/// A manual sync inside this window returns the last result.
	pub throttle: chrono::Duration,
	/// The most wallets one refresh run reads.
	pub read_cap: usize,
}

impl Wallets {
	/// The production wiring: settings from the server, real HTTP and the
	/// system clock.
	pub fn new(state: BackendState) -> Self {
		let settings_state = state.clone();
		Self {
			state,
			registry: Registry::default_registry(),
			factory: None,
			clock: Arc::new(Utc::now),
			settings: Arc::new(move |name| settings_state.secret(name)),
			http: Arc::new(ReqwestTransport::new()),
			log: Arc::new(|line| eprintln!("{line}")),
			publisher: Arc::new(|_, _, _| {}),
			has_paid_plan: super::refresh::default_plan_lookup(),
			throttle: chrono::Duration::minutes(5),
			read_cap: 500,
		}
	}

	pub(crate) fn now(&self) -> DateTime<Utc> {
		(self.clock)()
	}

	fn db(&self) -> &Db {
		&self.state.db
	}

	fn provider_env(&self) -> ProviderEnv {
		ProviderEnv {
			settings: self.settings.clone(),
			http: self.http.clone(),
			clock: self.clock.clone(),
		}
	}

	fn is_supported(&self, family: ChainFamily) -> bool {
		self.registry.is_supported(&*self.settings, family)
	}

	/// The reader for `network`, or a refusal that changes nothing: no
	/// registered reader, or a reader whose settings are missing.
	fn provider_for(&self, network: Network) -> Result<Arc<dyn WalletProvider>, ApiError> {
		let env = self.provider_env();
		if let Some(factory) = &self.factory {
			return factory(&env, network).map_err(|error| provider_error(error.0));
		}
		let Some(registration) = self.registry.registration_for(network.family()) else {
			return Err(provider_error(format!(
				"No wallet reader is registered for {} yet.",
				network.name()
			)));
		};
		if !(registration.has_secret)(&*self.settings) {
			return Err(provider_error(format!(
				"{} wallets are not set up on this server yet. No wallet data was changed.",
				network.display_name()
			)));
		}
		(registration.factory)(&env, network).map_err(|error| provider_error(error.0))
	}

	fn publish(&self, entity_id: Id<Entity>, scope: &'static str, account_id: Option<Id<Account>>) {
		(self.publisher)(entity_id, scope, account_id);
	}

	async fn access(
		&self,
		caller: Caller,
		entity_id: Id<Entity>,
		level: RoleLevel,
	) -> Result<Entity, ApiError> {
		match caller {
			Caller::User(user) => Ok(self.state.require_entity(user, entity_id, level).await?.0),
			Caller::System => Entity::query()
				.filter(|e| e.id.eq(entity_id))
				.first(self.db())
				.await?
				.ok_or_else(|| ApiError::not_found("Budget not found.")),
		}
	}

	/// The wallet, once the caller may act on its entity at `level`.
	async fn owned_wallet(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		level: RoleLevel,
	) -> Result<Wallet, ApiError> {
		let wallet = Wallet::query()
			.filter(|w| w.id.eq(wallet_id))
			.first(self.db())
			.await?
			.ok_or_else(|| ApiError::not_found("Wallet not found."))?;
		self.access(caller, wallet.entity_id, level).await?;
		Ok(wallet)
	}

	/// Watches an address: creates the off-budget crypto account and the
	/// wallet, then reads it once. A failed first read leaves the wallet
	/// watched and marked failed. Watching an address the entity already
	/// watches returns that wallet, renamed when asked.
	///
	/// # Errors
	///
	/// A refused or invalid address, an archived entity, no reader for the
	/// network (`ValidationException`), or missing reader settings
	/// (`WalletProviderException`, nothing created).
	#[allow(clippy::too_many_arguments)]
	pub async fn connect(
		&self,
		caller: Caller,
		entity_id: Id<Entity>,
		network: Network,
		raw_address: &str,
		label: Option<&str>,
		account_name: Option<&str>,
		scan_networks: Option<Vec<Network>>,
	) -> Result<Wallet, ApiError> {
		let candidate = require_address_for_network(raw_address, network)?;
		let clean_scan = require_scan_networks(network, scan_networks)?;
		if self.factory.is_none() && self.registry.registration_for(network.family()).is_none() {
			return Err(ApiError::validation(
				"That network has no wallet reader yet",
			));
		}
		// Fail closed before anything is written when the reader cannot run.
		self.provider_for(network)?;
		let sealed = match &candidate.hd_basis {
			Some(basis) => Some(self.seal_descriptor(basis)?),
			None => None,
		};
		let clean_label = normalise_optional(label);
		let clean_account_name = normalise_optional(account_name);
		self.access(caller, entity_id, RoleLevel::Editor).await?;
		let address = candidate.canonical.clone();
		let now = self.now();
		let connection = self
			.db()
			.transaction(async |tx| {
				// Serialize the lookup and creation even when no wallet exists yet.
				lock_row(tx, "entity", entity_id.uuid()).await?;
				let entity = fresh_entity(tx, entity_id).await?;
				require_writable(&entity)?;
				let existing = Wallet::query()
					.filter(|w| {
						w.entity_id.eq(entity_id)
							& w.network.eq(network.name().to_owned())
							& w.address.eq(address.clone())
					})
					.first(tx)
					.await?;
				if let Some(existing) = existing {
					let mut account = lock_account(tx, existing.account_id).await?;
					let mut current = lock_wallet(tx, existing.id).await?;
					if current.account_id != account.id {
						return Err(ApiError::internal("Wallet changed its crypto account."));
					}
					if let Some(label) = &clean_label
						&& current.label.as_deref() != Some(label.as_str())
					{
						current.label = Some(label.clone());
						current.updated_at = now;
						current.save(tx).await?;
					}
					if let Some(name) = &clean_account_name
						&& &account.name != name
					{
						account.name = name.clone();
						account.save(tx).await?;
					}
					return Ok(current);
				}
				let name = clean_account_name
					.clone()
					.or_else(|| clean_label.clone())
					.unwrap_or_else(|| {
						format!(
							"{} Wallet ({})",
							network.display_name(),
							short_address(&address)
						)
					});
				let account = NewAccount {
					entity_id,
					name,
					kind: "crypto".into(),
					currency_code: VALUATION_CURRENCY.into(),
					balance_source: "valuations".into(),
					balance_minor: 0,
					on_budget: false,
					institution_id: None,
					plaid_connection_id: None,
					plaid_account_id: None,
					reported_balance_minor: None,
					reported_balance_at: None,
					ledger_account_id: None,
					reconciled_through_date: None,
					note: None,
					sort_order: 0,
					closed_at: None,
				}
				.insert(tx)
				.await?;
				let wallet = NewWallet {
					entity_id,
					account_id: account.id,
					network: network.name().into(),
					address: address.clone(),
					scan_networks: clean_scan.as_ref().map(|networks| {
						Json(networks.iter().map(|n| n.name().to_owned()).collect())
					}),
					descriptor_ciphertext: sealed.as_ref().map(|s| s.ciphertext.clone()),
					descriptor_nonce: sealed.as_ref().map(|s| s.nonce.clone()),
					label: clean_label.clone(),
					last_signature: None,
					sync_status: "pending".into(),
					last_synced_at: None,
					last_sync_error: None,
				}
				.insert(tx)
				.await?;
				Ok::<_, ApiError>(wallet)
			})
			.await?;
		self.publish(
			connection.entity_id,
			"accounts",
			Some(connection.account_id),
		);
		if let Err(error) = Box::pin(self.sync(caller, connection.id, false)).await {
			(self.log)(&format!(
				"wallet.connect initial sync failed wallet={} code={}",
				connection.id, error.code
			));
		}
		Ok(Wallet::query()
			.filter(|w| w.id.eq(connection.id))
			.first(self.db())
			.await?
			.unwrap_or(connection))
	}

	fn seal_descriptor(&self, basis: &str) -> Result<crate::secret_box::Sealed, ApiError> {
		let key = (self.settings)(DESCRIPTOR_KEY_SETTING)
			.map(|value| value.trim().to_owned())
			.filter(|value| !value.is_empty())
			.ok_or_else(|| {
				provider_error(
					"Extended keys can't be watched on this server yet. No wallet data was changed.",
				)
			})?;
		crate::secret_box::seal(basis, &key).map_err(|_| {
			provider_error(
				"Extended keys can't be watched on this server yet. No wallet data was changed.",
			)
		})
	}

	/// The entity's wallets, newest first.
	///
	/// # Errors
	///
	/// When the caller may not read the entity.
	pub async fn list(
		&self,
		caller: Caller,
		entity_id: Id<Entity>,
	) -> Result<Vec<Wallet>, ApiError> {
		self.access(caller, entity_id, RoleLevel::Viewer).await?;
		Ok(Wallet::query()
			.filter(|w| w.entity_id.eq(entity_id))
			.order_by(|w| w.created_at.desc())
			.order_by(|w| w.id.desc())
			.all(self.db())
			.await?)
	}

	/// The wallet whose value `account_id` carries, if any.
	///
	/// # Errors
	///
	/// When the account is missing or the caller may not read it.
	pub async fn get_for_account(
		&self,
		caller: Caller,
		account_id: Id<Account>,
	) -> Result<Option<Wallet>, ApiError> {
		let account = Account::query()
			.filter(|a| a.id.eq(account_id))
			.first(self.db())
			.await?
			.ok_or_else(|| ApiError::not_found("Account not found."))?;
		self.access(caller, account.entity_id, RoleLevel::Viewer)
			.await?;
		Ok(Wallet::query()
			.filter(|w| w.account_id.eq(account_id) & w.entity_id.eq(account.entity_id))
			.first(self.db())
			.await?)
	}

	/// Reads the wallet again and revalues its account. Within the throttle
	/// of the last read, and unless `force`, nothing is read and the last
	/// result comes back.
	///
	/// # Errors
	///
	/// Access, an archived entity, a reader that cannot run or failed
	/// (`WalletProviderException`), or an unsafe commit (rolled back).
	pub async fn sync(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		force: bool,
	) -> Result<SyncResult, ApiError> {
		vendor::track(&self.log, self.sync_inner(caller, wallet_id, force)).await
	}

	async fn sync_inner(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		force: bool,
	) -> Result<SyncResult, ApiError> {
		let mut wallet = self
			.owned_wallet(caller, wallet_id, RoleLevel::Editor)
			.await?;
		require_writable(&fresh_entity(self.db(), wallet.entity_id).await?)?;
		if !force
			&& let Some(last) = wallet.last_synced_at
			&& self.now() - last < self.throttle
		{
			return self.throttled_result(&wallet).await;
		}
		let home = network_of(&wallet.network)?;
		// A reader that cannot run refuses before anything is written.
		let reader = self.provider_for(home)?;
		let mut started_at = self.now();
		let mut attempt = 0;
		loop {
			let networks = read_networks_for(&wallet)?;
			let outcome = self
				.read_and_commit(&*reader, &wallet, &networks, started_at)
				.await;
			match outcome {
				Ok(result) => {
					self.publish(wallet.entity_id, "accounts", Some(wallet.account_id));
					self.publish(wallet.entity_id, "transactions", Some(wallet.account_id));
					return Ok(result);
				}
				Err(SyncFailure::Conflict) => {
					attempt += 1;
					if attempt >= 2 {
						return Err(ApiError::validation(
							"Wallet changed while syncing; retry the sync.",
						));
					}
					wallet = self
						.owned_wallet(caller, wallet_id, RoleLevel::Editor)
						.await?;
					started_at = self.now();
				}
				Err(SyncFailure::AllNetworksFailed { message, reasons }) => {
					(self.log)(&format!(
						"wallet.sync failed wallet={wallet_id} reason=allNetworksFailed"
					));
					self.mark_failed(wallet_id, started_at, &message, &networks, &reasons)
						.await;
					return Err(provider_error(message));
				}
				Err(SyncFailure::Provider(error)) => {
					(self.log)(&format!(
						"wallet.sync failed wallet={wallet_id} reason=provider"
					));
					self.mark_failed(wallet_id, started_at, &error.0, &networks, &BTreeMap::new())
						.await;
					return Err(provider_error(error.0));
				}
				Err(SyncFailure::Api(error)) => {
					(self.log)(&format!(
						"wallet.sync failed wallet={wallet_id} code={}",
						error.code
					));
					self.mark_failed(
						wallet_id,
						started_at,
						GENERIC_FAILURE,
						&networks,
						&BTreeMap::new(),
					)
					.await;
					return Err(error);
				}
			}
		}
	}

	async fn read_and_commit(
		&self,
		reader: &dyn WalletProvider,
		wallet: &Wallet,
		networks: &[Network],
		started_at: DateTime<Utc>,
	) -> Result<SyncResult, SyncFailure> {
		let states = WalletNetworkState::query()
			.filter(|s| s.wallet_id.eq(wallet.id))
			.all(self.db())
			.await?;
		let mut cursors = BTreeMap::new();
		for state in states {
			if let (Some(cursor), Some(network)) =
				(state.history_cursor, Network::from_name(&state.network))
				&& networks.contains(&network)
			{
				cursors.insert(network, cursor);
			}
		}
		let home = network_of(&wallet.network)?;
		let mut request = ReadRequest::new(home, networks.to_vec(), wallet.address.clone());
		request.until_signature = wallet.last_signature.clone();
		request.history_cursors = cursors.clone();
		request.descriptor = self.open_descriptor(wallet)?;
		let snapshot = reader
			.fetch_snapshot(&request)
			.await
			.map_err(SyncFailure::Provider)?;
		if snapshot.read_networks.is_empty() {
			return Err(SyncFailure::AllNetworksFailed {
				message: combined_failure_message(networks, &snapshot.failed_networks),
				reasons: snapshot.failed_networks.clone(),
			});
		}
		self.commit(wallet, snapshot, networks, &cursors, started_at)
			.await
	}

	fn open_descriptor(&self, wallet: &Wallet) -> Result<Option<String>, ApiError> {
		let (Some(ciphertext), Some(nonce)) =
			(&wallet.descriptor_ciphertext, &wallet.descriptor_nonce)
		else {
			return Ok(None);
		};
		let key = (self.settings)(DESCRIPTOR_KEY_SETTING).ok_or_else(|| {
			provider_error("This wallet's extended key can't be read on this server.")
		})?;
		crate::secret_box::open(ciphertext, nonce, key.trim())
			.map(Some)
			.map_err(|_| provider_error("This wallet's extended key can't be read on this server."))
	}

	#[allow(clippy::too_many_lines)]
	async fn commit(
		&self,
		wallet: &Wallet,
		snapshot: Snapshot,
		request_networks: &[Network],
		cursors: &BTreeMap<Network, String>,
		started_at: DateTime<Utc>,
	) -> Result<SyncResult, SyncFailure> {
		let now = self.now();
		self.db()
			.transaction(async |tx| {
				let entity = fresh_entity(tx, wallet.entity_id).await?;
				require_writable(&entity)?;
				// Account first, then wallet: deleting an account cascades
				// into its wallet, so the other order could deadlock with it.
				let discovered = Wallet::query()
					.filter(|w| w.id.eq(wallet.id))
					.first(tx)
					.await?
					.ok_or_else(|| ApiError::not_found("Wallet not found."))?;
				let mut account = lock_account(tx, discovered.account_id).await?;
				let mut current = lock_wallet(tx, wallet.id).await?;
				if current.account_id != account.id {
					return Err(ApiError::internal("Wallet changed its crypto account.").into());
				}
				if current.last_synced_at.is_some_and(|last| last > started_at) {
					return Err(SyncFailure::Conflict);
				}
				let fetched: HashSet<&str> = snapshot
					.transactions
					.iter()
					.map(|t| t.signature.as_str())
					.collect();
				let newest = snapshot.newest_signature.clone();
				if let Some(stored) = &current.last_signature
					&& Some(stored) != wallet.last_signature.as_ref()
					&& !fetched.contains(stored.as_str())
					&& Some(stored) != newest.as_ref()
				{
					return Err(SyncFailure::Conflict);
				}
				let read_networks: Vec<Network> = request_networks
					.iter()
					.copied()
					.filter(|n| snapshot.read_networks.contains(n))
					.collect();
				let mut failed_reasons: BTreeMap<Network, String> = BTreeMap::new();
				let mut failed_networks = Vec::new();
				for network in request_networks {
					if !read_networks.contains(network) {
						failed_networks.push(*network);
						failed_reasons.insert(
							*network,
							cap_message(
								snapshot
									.failed_networks
									.get(network)
									.cloned()
									.unwrap_or_else(|| {
										format!("{} could not be read.", network.display_name())
									}),
							),
						);
					}
				}
				for holding in &snapshot.holdings {
					if !read_networks.contains(&holding.network) {
						return Err(ApiError::validation(
							"Provider returned holdings for a network it did not read.",
						)
						.into());
					}
				}
				let mut warnings = snapshot.warnings.clone();
				let existing_holdings = WalletHolding::query()
					.filter(|h| h.wallet_id.eq(wallet.id))
					.all(tx)
					.await?;
				let key_of =
					|h: &WalletHolding| (h.network.clone(), h.asset_id.clone(), h.position.clone());
				let existing_by_key: HashMap<(String, String, String), &WalletHolding> =
					existing_holdings.iter().map(|h| (key_of(h), h)).collect();
				let mut price_keys: HashSet<(String, String)> = HashSet::new();
				for holding in &snapshot.holdings {
					price_keys.insert((
						holding.network.name().to_owned(),
						holding.asset_id.trim().to_owned(),
					));
				}
				for holding in &existing_holdings {
					if failed_networks.iter().any(|n| n.name() == holding.network) {
						price_keys.insert((holding.network.clone(), holding.asset_id.clone()));
					}
				}
				let cache_by_key: HashMap<(String, String), AssetPrice> = if price_keys.is_empty() {
					HashMap::new()
				} else {
					let networks: Vec<String> = price_keys.iter().map(|k| k.0.clone()).collect();
					let assets: Vec<String> = price_keys.iter().map(|k| k.1.clone()).collect();
					AssetPrice::query()
						.filter(|p| p.network.in_list(networks) & p.asset_id.in_list(assets))
						.all(tx)
						.await?
						.into_iter()
						.map(|row| ((row.network.clone(), row.asset_id.clone()), row))
						.collect()
				};
				let mut resolved: Vec<Resolved> = Vec::new();
				let mut seen: HashSet<(String, String, String)> = HashSet::new();
				for holding in &snapshot.holdings {
					let asset_id = holding.asset_id.trim().to_owned();
					let key = (
						holding.network.name().to_owned(),
						asset_id.clone(),
						holding.position.clone(),
					);
					if asset_id.is_empty() || !seen.insert(key.clone()) {
						return Err(ApiError::validation(
							"Provider returned an invalid or duplicate asset id.",
						)
						.into());
					}
					require_holding_quantity(&asset_id, &holding.quantity_raw, holding.decimals)?;
					resolved.push(self.resolve_holding(
						holding,
						existing_by_key.get(&key).copied(),
						cache_by_key.get(&(key.0.clone(), key.1.clone())),
						&mut warnings,
					)?);
				}
				for network in &failed_networks {
					for existing in existing_holdings
						.iter()
						.filter(|h| h.network == network.name())
					{
						let key = key_of(existing);
						if !seen.insert(key.clone()) {
							continue;
						}
						let source = holding_from_row(existing, *network)?;
						resolved.push(self.resolve_holding(
							&source,
							Some(existing),
							cache_by_key.get(&(key.0.clone(), key.1.clone())),
							&mut warnings,
						)?);
					}
				}
				let priced_total: i128 = resolved
					.iter()
					.filter_map(|h| h.value_minor)
					.map(i128::from)
					.sum();
				let priced_total = i64::try_from(priced_total).unwrap_or(i64::MAX);
				let mut verdicts: HashMap<(String, String, String), String> = HashMap::new();
				for holding in &resolved {
					let key = holding.key();
					let existing_verdict =
						existing_by_key.get(&key).map(|h| h.spam_verdict.as_str());
					let verdict = match existing_verdict {
						Some(v) if v == spam::HIDDEN_BY_USER || v == spam::ALLOWED_BY_USER => {
							v.to_owned()
						}
						_ => spam::classify(&spam::SpamInput {
							network: Some(holding.network),
							asset_id: &holding.asset_id,
							symbol: holding.symbol.as_deref(),
							name: holding.name.as_deref(),
							price_source: holding.source.as_deref(),
							value_minor: holding.value_minor,
							wallet_total_value_minor: Some(priced_total),
							..spam::SpamInput::default()
						})
						.to_owned(),
					};
					verdicts.insert(key, verdict);
				}
				let mut total: i128 = 0;
				for holding in &resolved {
					let verdict = &verdicts[&holding.key()];
					if let Some(value) = holding.value_minor
						&& (verdict == spam::CLEAN || verdict == spam::ALLOWED_BY_USER)
					{
						total += i128::from(value);
					}
				}
				let total_value_minor = safe_minor(total, "wallet total value")?;
				let mut inserted_transactions = 0;
				let mut updated_transactions = 0;
				let wallet_network = current.network.clone();
				for transaction in &snapshot.transactions {
					if transaction.signature.trim().is_empty() {
						return Err(ApiError::validation(
							"Provider returned a transaction without a signature.",
						)
						.into());
					}
					let existing = WalletTransaction::query()
						.filter(|t| {
							t.wallet_id.eq(wallet.id)
								& t.network.eq(wallet_network.clone())
								& t.signature.eq(transaction.signature.clone())
						})
						.first(tx)
						.await?;
					match existing {
						None => {
							NewWalletTransaction {
								wallet_id: wallet.id,
								network: wallet_network.clone(),
								signature: transaction.signature.clone(),
								slot: transaction.slot,
								occurred_at: transaction.occurred_at,
								description: transaction.description.clone(),
								tx_type: transaction.tx_type.clone(),
								source: transaction.source.clone(),
								interpretation_confidence: transaction
									.interpretation_confidence
									.map(str::to_owned),
								programs_json: transaction.programs_json.clone(),
								native_transfers_json: transaction.native_transfers_json.clone(),
								token_transfers_json: transaction.token_transfers_json.clone(),
								pnl_currency_code: None,
								cost_basis_minor: None,
								proceeds_minor: None,
								realized_pnl_minor: None,
								category: None,
								tags: None,
								memo: None,
								raw_json: transaction.raw_json.clone(),
							}
							.insert(tx)
							.await?;
							inserted_transactions += 1;
						}
						Some(mut row) => {
							let changed = row.slot != transaction.slot
								|| row.occurred_at != transaction.occurred_at
								|| row.description != transaction.description
								|| row.tx_type != transaction.tx_type
								|| row.source != transaction.source
								|| row.interpretation_confidence.as_deref()
									!= transaction.interpretation_confidence
								|| row.programs_json != transaction.programs_json
								|| row.native_transfers_json != transaction.native_transfers_json
								|| row.token_transfers_json != transaction.token_transfers_json
								|| row.raw_json != transaction.raw_json;
							row.slot = transaction.slot;
							row.occurred_at = transaction.occurred_at;
							row.description = transaction.description.clone();
							row.tx_type = transaction.tx_type.clone();
							row.source = transaction.source.clone();
							row.interpretation_confidence =
								transaction.interpretation_confidence.map(str::to_owned);
							row.programs_json = transaction.programs_json.clone();
							row.native_transfers_json = transaction.native_transfers_json.clone();
							row.token_transfers_json = transaction.token_transfers_json.clone();
							row.raw_json = transaction.raw_json.clone();
							row.save(tx).await?;
							// The earlier server counted every rewrite; a fetch
							// that changed nothing is not an update.
							if changed {
								updated_transactions += 1;
							}
						}
					}
				}
				let mut persisted: Vec<WalletHolding> = Vec::new();
				for holding in &resolved {
					let key = holding.key();
					let verdict = verdicts[&key].clone();
					match existing_by_key.get(&key) {
						None => {
							let row = NewWalletHolding {
								wallet_id: wallet.id,
								network: holding.network.name().into(),
								asset_id: holding.asset_id.clone(),
								position: holding.position.clone(),
								symbol: holding.symbol.clone(),
								name: holding.name.clone(),
								token_program: holding.token_program.clone(),
								decimals: holding.decimals,
								quantity_raw: holding.quantity_raw.to_string(),
								is_nft: holding.is_nft,
								spam_verdict: verdict,
								price_currency_code: holding.currency_code.clone(),
								unit_price: holding.unit_price.clone(),
								value_minor: holding.value_minor,
								price_source: holding.source.clone(),
								price_quality: holding.quality.to_owned(),
								price_confidence: holding.confidence.clone(),
								price_as_of: holding.as_of,
								cost_basis_minor: None,
								realized_pnl_minor: None,
								pnl_as_of: None,
								metadata_json: holding.metadata_json.clone(),
							}
							.insert(tx)
							.await?;
							persisted.push(row);
						}
						Some(existing) => {
							let mut row = (*existing).clone();
							row.symbol = holding.symbol.clone();
							row.name = holding.name.clone();
							row.token_program = holding.token_program.clone();
							row.decimals = holding.decimals;
							row.quantity_raw = holding.quantity_raw.to_string();
							row.is_nft = holding.is_nft;
							row.spam_verdict = verdict;
							row.price_currency_code = holding.currency_code.clone();
							row.unit_price = holding.unit_price.clone();
							row.value_minor = holding.value_minor;
							row.price_source = holding.source.clone();
							row.price_quality = holding.quality.to_owned();
							row.price_confidence = holding.confidence.clone();
							row.price_as_of = holding.as_of;
							row.metadata_json = holding.metadata_json.clone();
							row.updated_at = now;
							row.save(tx).await?;
							persisted.push(row);
						}
					}
				}
				for existing in &existing_holdings {
					let key = key_of(existing);
					let read = read_networks.iter().any(|n| n.name() == existing.network);
					let failed = failed_networks.iter().any(|n| n.name() == existing.network);
					if (!read && !failed) || (read && !seen.contains(&key)) {
						existing.clone().destroy(tx).await?;
					}
				}
				let all_transactions = WalletTransaction::query()
					.filter(|t| t.wallet_id.eq(wallet.id))
					.all(tx)
					.await?;
				let mut pnl_transactions = Vec::new();
				for row in &all_transactions {
					if let Some(movements) = decode_movements(
						row.token_transfers_json.as_deref(),
						&mut warnings,
						&row.signature,
					) {
						pnl_transactions.push(math::PnlTransaction {
							signature: row.signature.clone(),
							slot: row.slot,
							occurred_at: row.occurred_at,
							movements,
						});
					}
				}
				let mut pnl_holdings = Vec::new();
				let home = network_of(&wallet.network)?;
				for holding in &resolved {
					let (Some(unit), Some(currency)) =
						(&holding.unit_price, &holding.currency_code)
					else {
						continue;
					};
					if holding.network != home {
						continue;
					}
					let Some(unit_price) = ExactDecimal::parse(unit) else {
						continue;
					};
					pnl_holdings.push(math::PnlHolding {
						asset_id: holding.asset_id.clone(),
						quantity_raw: holding.quantity_raw.clone(),
						decimals: u32::try_from(holding.decimals).unwrap_or(0),
						unit_price,
						currency_code: currency.clone(),
					});
				}
				let pnl = math::estimate_pnl(&wallet.address, &pnl_transactions, &pnl_holdings)
					.map_err(|error| ApiError::validation(error.0))?;
				warnings.extend(pnl.warnings.iter().cloned());
				for mut row in all_transactions {
					let estimate = pnl.transactions.get(&row.signature);
					let cost = estimate.map(|e| e.cost_basis_minor);
					let proceeds = estimate.map(|e| e.proceeds_minor);
					let realized = estimate.map(|e| e.realized_pnl_minor);
					let currency = estimate.map(|e| e.currency_code.clone());
					if row.cost_basis_minor == cost
						&& row.proceeds_minor == proceeds
						&& row.realized_pnl_minor == realized
						&& row.pnl_currency_code == currency
					{
						continue;
					}
					row.cost_basis_minor = cost;
					row.proceeds_minor = proceeds;
					row.realized_pnl_minor = realized;
					row.pnl_currency_code = currency;
					row.save(tx).await?;
				}
				for mut row in persisted {
					let estimate = pnl.holdings.get(&row.asset_id);
					let cost = estimate.and_then(|e| e.cost_basis_minor);
					let realized = estimate.and_then(|e| e.realized_pnl_minor);
					if row.cost_basis_minor == cost && row.realized_pnl_minor == realized {
						continue;
					}
					row.cost_basis_minor = cost;
					row.realized_pnl_minor = realized;
					row.pnl_as_of = if cost.is_none() && realized.is_none() {
						None
					} else {
						Some(now)
					};
					row.save(tx).await?;
				}
				upsert_fresh_prices(tx, &resolved, &mut warnings, now).await?;
				let today = entity_today(&entity, now)?;
				set_valuation(tx, &mut account, today, total_value_minor, "Wallet sync").await?;
				let synced_at = self.now();
				for network in &read_networks {
					let cursor = snapshot
						.history_cursors
						.get(network)
						.or_else(|| cursors.get(network))
						.cloned();
					upsert_network_state(
						tx,
						wallet.id,
						*network,
						NetworkStateChange::Read {
							at: synced_at,
							cursor,
						},
					)
					.await?;
				}
				for network in &failed_networks {
					upsert_network_state(
						tx,
						wallet.id,
						*network,
						NetworkStateChange::Failed {
							reason: failed_reasons[network].clone(),
						},
					)
					.await?;
				}
				for state in WalletNetworkState::query()
					.filter(|s| s.wallet_id.eq(wallet.id))
					.all(tx)
					.await?
				{
					if !request_networks.iter().any(|n| n.name() == state.network) {
						state.destroy(tx).await?;
					}
				}
				current.last_signature = newest.or(current.last_signature.clone());
				current.sync_status = "synced".into();
				current.last_synced_at = Some(synced_at);
				current.last_sync_error = None;
				current.updated_at = synced_at;
				current.save(tx).await?;
				let priced = resolved
					.iter()
					.filter(|h| h.value_minor.is_some() && h.quality != provider::quality::CACHED)
					.count();
				let cached = resolved
					.iter()
					.filter(|h| h.quality == provider::quality::CACHED)
					.count();
				let nft = |f: &dyn Fn(&Resolved) -> bool| {
					resolved.iter().filter(|h| h.is_nft && f(h)).count()
				};
				let mut unique_warnings = Vec::new();
				for warning in warnings {
					if !unique_warnings.contains(&warning) {
						unique_warnings.push(warning);
					}
				}
				let count = resolved.len();
				Ok(SyncResult {
					wallet_id: current.id.to_string(),
					inserted_transactions,
					updated_transactions,
					holding_count: count,
					priced_holding_count: priced,
					cached_holding_count: cached,
					unpriced_holding_count: count - priced - cached,
					nft_holding_count: resolved.iter().filter(|h| h.is_nft).count(),
					priced_nft_holding_count: nft(&|h| {
						h.value_minor.is_some() && h.quality != provider::quality::CACHED
					}),
					cached_nft_holding_count: nft(&|h| h.quality == provider::quality::CACHED),
					unpriced_nft_holding_count: nft(&|h| h.value_minor.is_none()),
					valuation_coverage_ratio: if count == 0 {
						None
					} else {
						// A share of holdings, not money.
						#[allow(clippy::cast_precision_loss)]
						Some((priced + cached) as f64 / count as f64)
					},
					total_value_minor: if count == 0 {
						None
					} else {
						Some(total_value_minor)
					},
					valuation_currency_code: if count == 0 {
						None
					} else {
						Some(VALUATION_CURRENCY.into())
					},
					read_networks: read_networks.iter().map(|n| n.name()).collect(),
					failed_networks: failed_networks.iter().map(|n| n.name()).collect(),
					synced_at: synced_at.to_rfc3339(),
					warnings: unique_warnings,
				})
			})
			.await
	}

	fn resolve_holding(
		&self,
		source: &ProviderHolding,
		existing: Option<&WalletHolding>,
		cached: Option<&AssetPrice>,
		warnings: &mut Vec<String>,
	) -> Result<Resolved, ApiError> {
		let asset_id = source.asset_id.trim().to_owned();
		let choice = self.choose_price(source, existing, cached, warnings);
		let mut value_minor = None;
		let mut unit_price = None;
		if let Some(choice) = &choice {
			let (value, unit) =
				value_from_choice(choice, &asset_id, &source.quantity_raw, source.decimals)?;
			value_minor = value;
			unit_price = unit;
			if value_minor.is_none() {
				warnings.push(format!(
					"No supported currency exponent for {asset_id}; left unpriced."
				));
			}
		}
		if value_minor.is_none() {
			warnings.push(format!("Missing price for asset {asset_id}"));
		}
		let priced = value_minor.is_some();
		let fresh_cache = choice
			.as_ref()
			.is_some_and(|c| c.quality != provider::quality::CACHED && c.source.is_some());
		Ok(Resolved {
			network: source.network,
			asset_id,
			position: source.position.clone(),
			symbol: source.symbol.clone(),
			name: source.name.clone(),
			token_program: source.token_program.clone(),
			decimals: i32::try_from(source.decimals).unwrap_or(0),
			quantity_raw: source.quantity_raw.clone(),
			is_nft: source.is_nft,
			metadata_json: source.metadata_json.clone(),
			unit_price: if priced { unit_price } else { None },
			value_minor,
			currency_code: choice
				.as_ref()
				.filter(|_| priced)
				.map(|c| c.currency_code.clone()),
			source: choice
				.as_ref()
				.filter(|_| priced)
				.and_then(|c| c.source.clone()),
			quality: choice
				.as_ref()
				.filter(|_| priced)
				.map_or(provider::quality::UNPRICED, |c| c.quality),
			confidence: choice
				.as_ref()
				.filter(|_| priced)
				.map(|c| c.confidence.to_owned()),
			as_of: choice.as_ref().filter(|_| priced).and_then(|c| c.as_of),
			fresh_cache,
		})
	}

	fn choose_price(
		&self,
		holding: &ProviderHolding,
		existing: Option<&WalletHolding>,
		cached: Option<&AssetPrice>,
		warnings: &mut Vec<String>,
	) -> Option<PriceChoice> {
		for candidate in &holding.prices {
			if !candidate
				.currency_code
				.eq_ignore_ascii_case(VALUATION_CURRENCY)
			{
				warnings.push(format!(
					"Ignoring {} price for {}; wallets value in {VALUATION_CURRENCY} only.",
					candidate.currency_code, holding.asset_id
				));
				continue;
			}
			let unit = &candidate.unit_price;
			let total = &candidate.total_price;
			let non_positive = |d: &ExactDecimal| d.numerator.sign() != Sign::Plus;
			if (unit.is_none() && total.is_none())
				|| unit.as_ref().is_some_and(non_positive)
				|| total.as_ref().is_some_and(non_positive)
			{
				warnings.push(format!(
					"Ignoring invalid provider price for {}.",
					holding.asset_id
				));
				continue;
			}
			return Some(PriceChoice {
				unit_price: unit.as_ref().map(ToString::to_string),
				exact_unit_price: unit.clone(),
				total_price: total.clone(),
				currency_code: VALUATION_CURRENCY.into(),
				source: Some(candidate.source.to_owned()),
				quality: candidate.quality,
				confidence: candidate.confidence,
				as_of: Some(candidate.as_of),
			});
		}
		let cached_price = existing
			.and_then(|h| h.unit_price.as_deref())
			.and_then(ExactDecimal::parse)
			.or_else(|| cached.and_then(|c| ExactDecimal::parse(&c.unit_price)))?;
		let as_of = existing
			.and_then(|h| h.price_as_of)
			.or(cached.map(|c| c.fetched_at))?;
		if self.now() - as_of > CACHED_PRICE_LIFETIME {
			return None;
		}
		warnings.push(format!("Using cached price for asset {}", holding.asset_id));
		Some(PriceChoice {
			unit_price: Some(cached_price.to_string()),
			exact_unit_price: Some(cached_price),
			total_price: None,
			currency_code: VALUATION_CURRENCY.into(),
			source: existing
				.and_then(|h| h.price_source.clone())
				.or_else(|| cached.map(|c| c.source.clone())),
			quality: provider::quality::CACHED,
			confidence: provider::confidence::LOW,
			as_of: Some(as_of),
		})
	}

	async fn throttled_result(&self, wallet: &Wallet) -> Result<SyncResult, ApiError> {
		let holdings = WalletHolding::query()
			.filter(|h| h.wallet_id.eq(wallet.id))
			.all(self.db())
			.await?;
		let valuation = AccountValuation::query()
			.filter(|v| v.account_id.eq(wallet.account_id))
			.order_by(|v| v.valuation_date.desc())
			.first(self.db())
			.await?;
		Ok(SyncResult {
			wallet_id: wallet.id.to_string(),
			inserted_transactions: 0,
			updated_transactions: 0,
			holding_count: holdings.len(),
			priced_holding_count: 0,
			cached_holding_count: 0,
			unpriced_holding_count: 0,
			nft_holding_count: holdings.iter().filter(|h| h.is_nft).count(),
			priced_nft_holding_count: 0,
			cached_nft_holding_count: 0,
			unpriced_nft_holding_count: 0,
			valuation_coverage_ratio: None,
			total_value_minor: valuation.map(|v| v.value_minor),
			valuation_currency_code: Some(VALUATION_CURRENCY.into()),
			read_networks: Vec::new(),
			failed_networks: Vec::new(),
			synced_at: wallet
				.last_synced_at
				.unwrap_or_else(|| self.now())
				.to_rfc3339(),
			warnings: vec![THROTTLED_WARNING.into()],
		})
	}

	/// Records a failed read without touching the facts: the wallet's status
	/// and message, and each attempted network's reason. A newer success
	/// wins, and an archived entity is left alone.
	async fn mark_failed(
		&self,
		wallet_id: Id<Wallet>,
		started_at: DateTime<Utc>,
		message: &str,
		attempted: &[Network],
		reasons: &BTreeMap<Network, String>,
	) {
		let now = self.now();
		let message = cap_message(message.to_owned());
		let outcome = self
			.db()
			.transaction(async |tx| {
				let Some(mut current) = Wallet::query()
					.filter(|w| w.id.eq(wallet_id))
					.first(tx)
					.await?
				else {
					return Ok(());
				};
				lock_row(tx, "wallet", current.id.uuid()).await?;
				let entity = Entity::query()
					.filter(|e| e.id.eq(current.entity_id))
					.first(tx)
					.await?;
				if entity.is_none_or(|e| e.archived_at.is_some()) {
					return Ok(());
				}
				if current.last_synced_at.is_some_and(|last| last > started_at) {
					return Ok(());
				}
				current.sync_status = "failed".into();
				current.last_sync_error = Some(message.clone());
				current.updated_at = now;
				current.save(tx).await?;
				for network in attempted {
					let reason = cap_message(
						reasons
							.get(network)
							.cloned()
							.unwrap_or_else(|| message.clone()),
					);
					upsert_network_state(
						tx,
						wallet_id,
						*network,
						NetworkStateChange::Failed { reason },
					)
					.await?;
				}
				Ok::<_, DbError>(())
			})
			.await;
		if outcome.is_err() {
			(self.log)(&format!(
				"wallet.markFailed could not record wallet={wallet_id}"
			));
		}
	}

	/// Prices the stored holdings again without reading the chain, then
	/// writes today's valuation. `prices` is the refresh's shared sweep; a
	/// standalone call resolves its own before any transaction opens.
	///
	/// # Errors
	///
	/// Access, an archived entity, or an unsafe value.
	pub async fn revalue(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		prices: Option<&HashMap<(Network, String), Option<ResolvedPrice>>>,
	) -> Result<(), ApiError> {
		let wallet = self
			.owned_wallet(caller, wallet_id, RoleLevel::Editor)
			.await?;
		require_writable(&fresh_entity(self.db(), wallet.entity_id).await?)?;
		let owned_prices;
		let prices = match prices {
			Some(prices) => prices,
			None => {
				let holdings = WalletHolding::query()
					.filter(|h| h.wallet_id.eq(wallet_id))
					.all(self.db())
					.await?;
				let keys: Vec<(Network, String)> = holdings
					.iter()
					.filter_map(|h| Network::from_name(&h.network).map(|n| (n, h.asset_id.clone())))
					.collect();
				let keys_setting = prices::CoinGeckoKeys::from_settings(&*self.settings);
				owned_prices =
					prices::resolve(self.db(), &*self.http, &keys_setting, keys, self.now())
						.await?;
				&owned_prices
			}
		};
		let now = self.now();
		self.db()
			.transaction(async |tx| {
				let entity = fresh_entity(tx, wallet.entity_id).await?;
				require_writable(&entity)?;
				let mut account = lock_account(tx, wallet.account_id).await?;
				let mut current = lock_wallet(tx, wallet.id).await?;
				if current.account_id != account.id {
					return Err(ApiError::internal("Wallet changed its crypto account."));
				}
				let holdings = WalletHolding::query()
					.filter(|h| h.wallet_id.eq(wallet.id))
					.all(tx)
					.await?;
				let mut total: i128 = 0;
				for mut holding in holdings {
					let resolved = Network::from_name(&holding.network)
						.and_then(|n| prices.get(&(n, holding.asset_id.clone())))
						.and_then(Option::as_ref);
					if let Some(price) = resolved {
						if let Some(unit) = ExactDecimal::parse(&price.unit_price) {
							let quantity = parse_quantity(&holding.quantity_raw)?;
							holding.value_minor = math::value_minor(
								&quantity,
								i64::from(holding.decimals),
								&unit,
								&price.currency_code,
							)
							.map_err(|error| {
								ApiError::validation(format!(
									"Wallet value for {} is unsafe: {}",
									holding.asset_id, error.0
								))
							})?;
							holding.unit_price = Some(price.unit_price.clone());
							holding.price_source = Some(price.source.clone());
							holding.price_currency_code = Some(price.currency_code.clone());
							holding.price_as_of = Some(price.fetched_at);
							holding.price_quality = if price.is_cached {
								provider::quality::CACHED
							} else {
								provider::quality::LIVE
							}
							.into();
							holding.price_confidence = Some(
								if price.is_cached {
									provider::confidence::LOW
								} else {
									provider::confidence::HIGH
								}
								.into(),
							);
						}
					} else if holding
						.price_as_of
						.is_some_and(|at| now - at > CACHED_PRICE_LIFETIME)
					{
						holding.value_minor = None;
						holding.unit_price = None;
						holding.price_source = None;
						holding.price_currency_code = None;
						holding.price_quality = provider::quality::UNPRICED.into();
						holding.price_confidence = None;
						holding.price_as_of = None;
					}
					holding.updated_at = now;
					holding.save(tx).await?;
					if let Some(value) = holding.value_minor
						&& (holding.spam_verdict == spam::CLEAN
							|| holding.spam_verdict == spam::ALLOWED_BY_USER)
					{
						total += i128::from(value);
					}
				}
				let today = entity_today(&entity, self.now())?;
				let total = safe_minor(total, "wallet total value")?;
				set_valuation(tx, &mut account, today, total, "Wallet revaluation").await?;
				current.updated_at = now;
				current.save(tx).await?;
				Ok(())
			})
			.await
	}

	/// What an address holds, without watching it. Counts against the
	/// person's hourly preview allowance only when a reader can run.
	///
	/// # Errors
	///
	/// Access, a refused or invalid address, the allowance, or a reader
	/// failure.
	pub async fn preview(
		&self,
		user: Id<AuthAccount>,
		entity_id: Id<Entity>,
		raw_address: &str,
	) -> Result<Preview, ApiError> {
		self.access(Caller::User(user), entity_id, RoleLevel::Viewer)
			.await?;
		let (candidate, ambiguous) = require_preview_address(raw_address)?;
		let supported: Vec<Network> = candidate
			.networks
			.iter()
			.copied()
			.filter(|n| self.is_supported(n.family()))
			.collect();
		let first = candidate
			.networks
			.first()
			.copied()
			.unwrap_or(Network::SolanaMainnet);
		if supported.is_empty() {
			return Ok(Preview {
				network: first.name(),
				address: candidate.canonical,
				networks: Vec::new(),
				warnings: vec!["No reader is set up for that chain yet.".into()],
			});
		}
		self.require_preview_allowance(user).await?;
		let home = supported[0];
		let reader = self.provider_for(home)?;
		let mut request = ReadRequest::new(home, supported.clone(), candidate.canonical.clone());
		request.include_history = false;
		request.descriptor = candidate.hd_basis.clone();
		let snapshot = reader
			.fetch_snapshot(&request)
			.await
			.map_err(|error| provider_error(error.0))?;
		let mut warnings = snapshot.warnings.clone();
		if ambiguous {
			warnings.push(
				"That address could belong to more than one chain; showing the first.".into(),
			);
		}
		let mut rows = Vec::new();
		for network in &supported {
			rows.push(preview_network_row(*network, &snapshot, &mut warnings)?);
		}
		Ok(Preview {
			network: home.name(),
			address: candidate.canonical,
			networks: rows,
			warnings,
		})
	}

	/// Counts one preview in the person's hourly window. Refused previews
	/// count too, so retrying never resets the window.
	async fn require_preview_allowance(&self, user: Id<AuthAccount>) -> Result<(), ApiError> {
		let now = self.now();
		let rows = Statement::new(
            "INSERT INTO wallet_preview_rate_window AS w (id, user_id, window_start, request_count)
             VALUES ($1, $2, $3, 1)
             ON CONFLICT (user_id) DO UPDATE SET
               window_start = CASE WHEN w.window_start <= $4 THEN excluded.window_start ELSE w.window_start END,
               request_count = CASE WHEN w.window_start <= $4 THEN 1
                   WHEN w.request_count = 2147483647 THEN w.request_count ELSE w.request_count + 1 END
             RETURNING request_count",
            vec![DbValue::Uuid(uuid::Uuid::new_v4()), DbValue::Uuid(user.uuid()),
                DbValue::Timestamp(now), DbValue::Timestamp(now - chrono::Duration::hours(1))],
        ).reads::<WalletPreviewRateWindow>().fetch(self.db()).await?;
		let Some([DbValue::Int(count)]) = rows.first().map(Vec::as_slice) else {
			return Err(ApiError::internal("Preview count unavailable."));
		};
		if *count > i64::from(PREVIEW_LIMIT) {
			return Err(super::preview_rate_limited());
		}
		Ok(())
	}

	/// The networks this server can read now. Test networks are never
	/// listed.
	pub fn supported_networks(&self) -> Vec<Network> {
		Network::ALL
			.into_iter()
			.filter(|n| !n.is_testnet() && self.is_supported(n.family()))
			.collect()
	}

	/// Replaces the networks an EVM wallet scans, then reads it again when
	/// the set changed. Every other family reads its home network only.
	///
	/// # Errors
	///
	/// Access, an archived entity, or an invalid scan set.
	pub async fn set_scan_networks(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		networks: Option<Vec<Network>>,
	) -> Result<Wallet, ApiError> {
		let wallet = self
			.owned_wallet(caller, wallet_id, RoleLevel::Editor)
			.await?;
		require_writable(&fresh_entity(self.db(), wallet.entity_id).await?)?;
		let home = network_of(&wallet.network)?;
		let clean = require_scan_networks(home, networks)?;
		let now = self.now();
		let changed = self
			.db()
			.transaction(async |tx| {
				let entity = fresh_entity(tx, wallet.entity_id).await?;
				require_writable(&entity)?;
				let mut current = lock_wallet(tx, wallet_id).await?;
				let before = read_networks_for(&current)?;
				current.scan_networks = clean
					.as_ref()
					.map(|list| Json(list.iter().map(|n| n.name().to_owned()).collect()));
				current.updated_at = now;
				current.save(tx).await?;
				let after = read_networks_for(&current)?;
				let same = before.iter().all(|n| after.contains(n))
					&& after.iter().all(|n| before.contains(n));
				Ok::<_, ApiError>(!same)
			})
			.await?;
		self.publish(wallet.entity_id, "accounts", Some(wallet.account_id));
		if changed {
			match Box::pin(self.sync(caller, wallet_id, true)).await {
				Ok(_) => {}
				// Every network failed: sync recorded each reason on its row.
				Err(error) if error.code == "WalletProviderException" => {}
				Err(error) => return Err(error),
			}
		}
		Ok(Wallet::query()
			.filter(|w| w.id.eq(wallet_id))
			.first(self.db())
			.await?
			.unwrap_or(wallet))
	}

	/// One read-state row per network, in catalog order.
	///
	/// # Errors
	///
	/// Access.
	pub async fn list_network_states(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
	) -> Result<Vec<WalletNetworkState>, ApiError> {
		self.owned_wallet(caller, wallet_id, RoleLevel::Viewer)
			.await?;
		let mut states = WalletNetworkState::query()
			.filter(|s| s.wallet_id.eq(wallet_id))
			.all(self.db())
			.await?;
		let order = |s: &WalletNetworkState| {
			Network::from_name(&s.network).map_or(usize::MAX, Network::index)
		};
		states.sort_by(|a, b| {
			order(a)
				.cmp(&order(b))
				.then(a.updated_at.cmp(&b.updated_at))
		});
		Ok(states)
	}

	/// The wallet's holdings: largest value first, unpriced last.
	///
	/// # Errors
	///
	/// Access, or a stored quantity that is not whole base units.
	pub async fn list_holdings(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
	) -> Result<Vec<WalletHolding>, ApiError> {
		let wallet = self
			.owned_wallet(caller, wallet_id, RoleLevel::Viewer)
			.await?;
		// The two foreign keys are separate: check the pair before reading.
		Account::query()
			.filter(|a| a.id.eq(wallet.account_id) & a.entity_id.eq(wallet.entity_id))
			.one(self.db())
			.await?;
		let mut rows = WalletHolding::query()
			.filter(|h| h.wallet_id.eq(wallet_id))
			.all(self.db())
			.await?;
		rows.sort_by(|a, b| {
			b.value_minor
				.cmp(&a.value_minor)
				.then(a.asset_id.cmp(&b.asset_id))
				.then(a.position.cmp(&b.position))
		});
		for row in &rows {
			if !(0..=36).contains(&row.decimals)
				|| row.quantity_raw.is_empty()
				|| !row.quantity_raw.bytes().all(|c| c.is_ascii_digit())
			{
				return Err(ApiError::validation("Invalid stored holding quantity."));
			}
		}
		Ok(rows)
	}

	/// Sets whether a holding counts. `None` or `clean` hands the holding
	/// back to the classifier.
	///
	/// # Errors
	///
	/// Access, an archived entity, or an unknown verdict.
	pub async fn set_holding_verdict(
		&self,
		caller: Caller,
		holding_id: Id<WalletHolding>,
		verdict: Option<&str>,
	) -> Result<WalletHolding, ApiError> {
		let discovered = WalletHolding::query()
			.filter(|h| h.id.eq(holding_id))
			.first(self.db())
			.await?
			.ok_or_else(|| ApiError::not_found("Wallet holding not found."))?;
		let wallet = self
			.owned_wallet(caller, discovered.wallet_id, RoleLevel::Editor)
			.await?;
		require_writable(&fresh_entity(self.db(), wallet.entity_id).await?)?;
		let new_verdict = match verdict {
			None | Some(spam::CLEAN) => {
				let siblings = WalletHolding::query()
					.filter(|h| h.wallet_id.eq(wallet.id))
					.all(self.db())
					.await?;
				let total: i128 = siblings
					.iter()
					.filter_map(|h| h.value_minor)
					.map(i128::from)
					.sum();
				spam::classify(&spam::SpamInput {
					network: Network::from_name(&discovered.network),
					asset_id: &discovered.asset_id,
					symbol: discovered.symbol.as_deref(),
					name: discovered.name.as_deref(),
					price_source: discovered.price_source.as_deref(),
					value_minor: discovered.value_minor,
					wallet_total_value_minor: Some(i64::try_from(total).unwrap_or(i64::MAX)),
					..spam::SpamInput::default()
				})
				.to_owned()
			}
			Some(v @ (spam::SUSPECTED | spam::HIDDEN_BY_USER | spam::ALLOWED_BY_USER)) => {
				v.to_owned()
			}
			Some(_) => return Err(ApiError::validation("verdict is not a known spam verdict.")),
		};
		let now = self.now();
		let updated = self
			.db()
			.transaction(async |tx| {
				let entity = fresh_entity(tx, wallet.entity_id).await?;
				require_writable(&entity)?;
				lock_wallet(tx, wallet.id).await?;
				let mut current = WalletHolding::query()
					.filter(|h| h.id.eq(holding_id))
					.first(tx)
					.await?
					.ok_or_else(|| ApiError::not_found("Wallet holding not found."))?;
				current.spam_verdict = new_verdict.clone();
				current.updated_at = now;
				current.save(tx).await?;
				Ok::<_, ApiError>(current)
			})
			.await?;
		self.publish(wallet.entity_id, "accounts", Some(wallet.account_id));
		Ok(updated)
	}

	/// The wallet's transactions, newest first, those without a time last.
	///
	/// # Errors
	///
	/// Access, or a limit outside 1 to 200.
	pub async fn list_transactions(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		before: Option<DateTime<Utc>>,
		limit: Option<i64>,
	) -> Result<Vec<WalletTransaction>, ApiError> {
		self.transaction_page(caller, wallet_id, before, None, limit)
			.await
	}

	pub(super) async fn transaction_page(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		before: Option<DateTime<Utc>>,
		before_id: Option<Id<WalletTransaction>>,
		limit: Option<i64>,
	) -> Result<Vec<WalletTransaction>, ApiError> {
		let wallet = self
			.owned_wallet(caller, wallet_id, RoleLevel::Viewer)
			.await?;
		Account::query()
			.filter(|a| a.id.eq(wallet.account_id) & a.entity_id.eq(wallet.entity_id))
			.one(self.db())
			.await?;
		let size = limit.unwrap_or(DEFAULT_TRANSACTION_LIMIT);
		if !(1..=MAX_TRANSACTION_LIMIT).contains(&size) {
			return Err(ApiError::validation(format!(
				"limit must be between 1 and {MAX_TRANSACTION_LIMIT}"
			)));
		}
		let size = u64::try_from(size).unwrap_or(1);
		let mut query = WalletTransaction::query().filter(|t| t.wallet_id.eq(wallet_id));
		match (before, before_id) {
			(Some(at), Some(id)) => {
				query = query.filter(|t| {
					t.occurred_at.lt(Some(at)) | (t.occurred_at.eq(Some(at)) & t.id.lt(id))
				})
			}
			(Some(at), None) => query = query.filter(|t| t.occurred_at.lt(Some(at))),
			_ => {}
		}
		// Read undated rows separately so both dialects put them last.
		let mut rows = if before.is_none() && before_id.is_some() {
			Vec::new()
		} else {
			query
				.filter(|t| t.occurred_at.is_not_null())
				.order_by(|t| t.occurred_at.desc())
				.order_by(|t| t.id.desc())
				.limit(size)
				.all(self.db())
				.await?
		};
		if (before.is_none() || before_id.is_some()) && rows.len() < size as usize {
			let mut undated = WalletTransaction::query()
				.filter(|t| t.wallet_id.eq(wallet_id) & t.occurred_at.is_null());
			if let (None, Some(id)) = (before, before_id) {
				undated = undated.filter(|t| t.id.lt(id));
			}
			rows.extend(
				undated
					.order_by(|t| t.id.desc())
					.limit(size - rows.len() as u64)
					.all(self.db())
					.await?,
			);
		}
		Ok(rows)
	}

	/// Realised P&L, proceeds and cost basis per entity tax year and
	/// currency, newest year first.
	///
	/// # Errors
	///
	/// Access, an unknown entity time zone, or a sum past the safe range.
	pub async fn list_tax_year_summaries(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
	) -> Result<Vec<TaxYearSummary>, ApiError> {
		let wallet = self
			.owned_wallet(caller, wallet_id, RoleLevel::Viewer)
			.await?;
		let entity = fresh_entity(self.db(), wallet.entity_id).await?;
		let zone = entity_zone(&entity)?;
		let rows = WalletTransaction::query()
			.filter(|t| t.wallet_id.eq(wallet_id))
			.all(self.db())
			.await?;
		let mut buckets: BTreeMap<(i32, String), [i128; 4]> = BTreeMap::new();
		for row in rows {
			let Some(currency) =
				normalise_optional(row.pnl_currency_code.as_deref()).map(|c| c.to_uppercase())
			else {
				continue;
			};
			let Some(occurred_at) = row.occurred_at else {
				continue;
			};
			if row.cost_basis_minor.is_none()
				&& row.proceeds_minor.is_none()
				&& row.realized_pnl_minor.is_none()
			{
				continue;
			}
			let local = local_date(&zone, occurred_at)?;
			let tax_year = fiscal_year_start(
				local.year(),
				local.month(),
				local.day(),
				u32::try_from(entity.fiscal_year_end_month).unwrap_or(12),
				u32::try_from(entity.fiscal_year_end_day).unwrap_or(31),
			);
			let bucket = buckets.entry((tax_year, currency)).or_default();
			bucket[0] += 1;
			bucket[1] += i128::from(row.realized_pnl_minor.unwrap_or(0));
			bucket[2] += i128::from(row.proceeds_minor.unwrap_or(0));
			bucket[3] += i128::from(row.cost_basis_minor.unwrap_or(0));
		}
		let mut summaries = Vec::new();
		for ((tax_year, currency), [count, realized, proceeds, cost]) in buckets {
			summaries.push(TaxYearSummary {
				wallet_id: wallet_id.to_string(),
				tax_year,
				transaction_count: i64::try_from(count).unwrap_or(i64::MAX),
				pnl_currency_code: currency,
				realized_pnl_minor: safe_minor(realized, "realised P&L")?,
				proceeds_minor: safe_minor(proceeds, "proceeds")?,
				cost_basis_minor: safe_minor(cost, "cost basis")?,
			});
		}
		summaries.sort_by(|a, b| {
			b.tax_year
				.cmp(&a.tax_year)
				.then(a.pnl_currency_code.cmp(&b.pnl_currency_code))
		});
		Ok(summaries)
	}

	/// Sets a transaction's category, tags and memo. An argument left out
	/// keeps its value; an empty one clears it. A later sync never touches
	/// them.
	///
	/// # Errors
	///
	/// Access, an archived entity, or tags past the limits.
	pub async fn update_transaction_metadata(
		&self,
		caller: Caller,
		transaction_id: Id<WalletTransaction>,
		category: Option<String>,
		tags: Option<Vec<String>>,
		memo: Option<String>,
	) -> Result<WalletTransaction, ApiError> {
		let discovered = WalletTransaction::query()
			.filter(|t| t.id.eq(transaction_id))
			.first(self.db())
			.await?
			.ok_or_else(|| ApiError::not_found("Wallet transaction not found."))?;
		let wallet = self
			.owned_wallet(caller, discovered.wallet_id, RoleLevel::Editor)
			.await?;
		require_writable(&fresh_entity(self.db(), wallet.entity_id).await?)?;
		let clean_tags = match &tags {
			Some(tags) => Some(normalise_tags(tags)?),
			None => None,
		};
		let now = self.now();
		let updated = self
			.db()
			.transaction(async |tx| {
				let entity = fresh_entity(tx, wallet.entity_id).await?;
				require_writable(&entity)?;
				lock_wallet(tx, wallet.id).await?;
				let mut current = WalletTransaction::query()
					.filter(|t| t.id.eq(transaction_id))
					.first(tx)
					.await?
					.ok_or_else(|| ApiError::not_found("Wallet transaction not found."))?;
				if let Some(category) = &category {
					current.category = normalise_optional(Some(category));
				}
				if let Some(tags) = &clean_tags {
					current.tags = Some(Json(tags.clone()));
				}
				if let Some(memo) = &memo {
					current.memo = normalise_optional(Some(memo));
				}
				current.updated_at = now;
				current.save(tx).await?;
				Ok::<_, ApiError>(current)
			})
			.await?;
		self.publish(wallet.entity_id, "transactions", Some(wallet.account_id));
		Ok(updated)
	}

	/// Stops watching the wallet. With `delete_account` the crypto account
	/// and its valuations go too; without it the account stays, unwatched.
	///
	/// # Errors
	///
	/// Access or an archived entity.
	pub async fn disconnect(
		&self,
		caller: Caller,
		wallet_id: Id<Wallet>,
		delete_account: bool,
	) -> Result<(), ApiError> {
		let wallet = self
			.owned_wallet(caller, wallet_id, RoleLevel::Editor)
			.await?;
		require_writable(&fresh_entity(self.db(), wallet.entity_id).await?)?;
		self.db()
			.transaction(async |tx| {
				let entity = fresh_entity(tx, wallet.entity_id).await?;
				require_writable(&entity)?;
				let account = lock_account(tx, wallet.account_id).await?;
				let current = lock_wallet(tx, wallet_id).await?;
				current.destroy(tx).await?;
				if delete_account {
					account.destroy(tx).await?;
				}
				Ok::<_, ApiError>(())
			})
			.await?;
		self.publish(wallet.entity_id, "accounts", Some(wallet.account_id));
		Ok(())
	}
}

/// The setting that seals extended-key descriptors: base64 of 32 bytes.
pub const DESCRIPTOR_KEY_SETTING: &str = "WALLET_DESCRIPTOR_ENCRYPTION_KEY";

/// What a read sync returns.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
	pub wallet_id: String,
	pub inserted_transactions: usize,
	pub updated_transactions: usize,
	pub holding_count: usize,
	pub priced_holding_count: usize,
	pub cached_holding_count: usize,
	pub unpriced_holding_count: usize,
	pub nft_holding_count: usize,
	pub priced_nft_holding_count: usize,
	pub cached_nft_holding_count: usize,
	pub unpriced_nft_holding_count: usize,
	pub read_networks: Vec<&'static str>,
	pub failed_networks: Vec<&'static str>,
	pub valuation_coverage_ratio: Option<f64>,
	pub total_value_minor: Option<i64>,
	pub valuation_currency_code: Option<String>,
	pub synced_at: String,
	pub warnings: Vec<String>,
}

/// What one network showed during a preview.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewNetwork {
	pub network: &'static str,
	pub holding_count: usize,
	pub priced_holding_count: usize,
	pub value_minor: Option<i64>,
	pub value_currency_code: Option<String>,
	pub read_error: Option<String>,
}

/// What an address holds before it is watched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
	pub network: &'static str,
	pub address: String,
	pub networks: Vec<PreviewNetwork>,
	pub warnings: Vec<String>,
}

/// One tax year's realised figures for one currency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxYearSummary {
	pub wallet_id: String,
	pub tax_year: i32,
	pub transaction_count: i64,
	pub pnl_currency_code: String,
	pub realized_pnl_minor: i64,
	pub proceeds_minor: i64,
	pub cost_basis_minor: i64,
}

/// The wire shape of a wallet. The descriptor stays on the server.
pub fn wallet_json(w: &Wallet) -> Value {
	json!({
		"id": w.id.to_string(),
		"entityId": w.entity_id.to_string(),
		"accountId": w.account_id.to_string(),
		"network": w.network,
		"address": w.address,
		"scanNetworks": w.scan_networks.as_ref().map(|n| n.0.clone()),
		"label": w.label,
		"lastSignature": w.last_signature,
		"syncStatus": w.sync_status,
		"lastSyncedAt": w.last_synced_at.map(|at| at.to_rfc3339()),
		"lastSyncError": w.last_sync_error,
		"createdAt": w.created_at.to_rfc3339(),
		"updatedAt": w.updated_at.to_rfc3339(),
	})
}

/// The wire shape of a holding.
pub fn holding_json(h: &WalletHolding) -> Value {
	json!({
		"id": h.id.to_string(),
		"walletId": h.wallet_id.to_string(),
		"network": h.network,
		"assetId": h.asset_id,
		"position": h.position,
		"symbol": h.symbol,
		"name": h.name,
		"tokenProgram": h.token_program,
		"decimals": h.decimals,
		"quantityRaw": h.quantity_raw,
		"isNft": h.is_nft,
		"spamVerdict": h.spam_verdict,
		"priceCurrencyCode": h.price_currency_code,
		"unitPrice": h.unit_price,
		"valueMinor": h.value_minor,
		"priceSource": h.price_source,
		"priceQuality": h.price_quality,
		"priceConfidence": h.price_confidence,
		"priceAsOf": h.price_as_of.map(|d| d.to_rfc3339()),
		"costBasisMinor": h.cost_basis_minor,
		"realizedPnlMinor": h.realized_pnl_minor,
		"pnlAsOf": h.pnl_as_of.map(|d| d.to_rfc3339()),
		"metadataJson": h.metadata_json,
	})
}

/// The wire shape of a transaction. The provider's raw payload stays on
/// the server.
pub fn transaction_json(t: &WalletTransaction) -> Value {
	json!({
		"id": t.id.to_string(),
		"walletId": t.wallet_id.to_string(),
		"network": t.network,
		"signature": t.signature,
		"occurredAt": t.occurred_at.map(|at| at.to_rfc3339()),
		"slot": t.slot,
		"description": t.description,
		"txType": t.tx_type,
		"source": t.source,
		"interpretationConfidence": t.interpretation_confidence,
		"category": t.category,
		"tags": t.tags.as_ref().map(|tags| tags.0.clone()),
		"memo": t.memo,
		"costBasisMinor": t.cost_basis_minor,
		"proceedsMinor": t.proceeds_minor,
		"realizedPnlMinor": t.realized_pnl_minor,
		"pnlCurrencyCode": t.pnl_currency_code,
	})
}

/// The wire shape of a network's read state. The history cursor stays on
/// the server.
pub fn network_state_json(s: &WalletNetworkState) -> Value {
	json!({
		"id": s.id.to_string(),
		"walletId": s.wallet_id.to_string(),
		"network": s.network,
		"lastReadAt": s.last_read_at.map(|t| t.to_rfc3339()),
		"lastError": s.last_error,
		"updatedAt": s.updated_at.to_rfc3339(),
	})
}

enum SyncFailure {
	Conflict,
	AllNetworksFailed {
		message: String,
		reasons: BTreeMap<Network, String>,
	},
	Provider(ProviderError),
	Api(ApiError),
}

impl From<ApiError> for SyncFailure {
	fn from(error: ApiError) -> Self {
		Self::Api(error)
	}
}

impl From<DbError> for SyncFailure {
	fn from(error: DbError) -> Self {
		Self::Api(error.into())
	}
}

struct PriceChoice {
	unit_price: Option<String>,
	exact_unit_price: Option<ExactDecimal>,
	total_price: Option<ExactDecimal>,
	currency_code: String,
	source: Option<String>,
	quality: &'static str,
	confidence: &'static str,
	as_of: Option<DateTime<Utc>>,
}

struct Resolved {
	network: Network,
	asset_id: String,
	position: String,
	symbol: Option<String>,
	name: Option<String>,
	token_program: Option<String>,
	decimals: i32,
	quantity_raw: BigInt,
	is_nft: bool,
	metadata_json: Option<String>,
	unit_price: Option<String>,
	value_minor: Option<i64>,
	currency_code: Option<String>,
	source: Option<String>,
	quality: &'static str,
	confidence: Option<String>,
	as_of: Option<DateTime<Utc>>,
	fresh_cache: bool,
}

impl Resolved {
	fn key(&self) -> (String, String, String) {
		(
			self.network.name().to_owned(),
			self.asset_id.clone(),
			self.position.clone(),
		)
	}
}

enum NetworkStateChange {
	Read {
		at: DateTime<Utc>,
		cursor: Option<String>,
	},
	Failed {
		reason: String,
	},
}

/// A read refreshes `last_read_at` and the cursor and clears the error; a
/// failure records only its reason, so the facts stand.
async fn upsert_network_state(
	tx: &Tx,
	wallet_id: Id<Wallet>,
	network: Network,
	change: NetworkStateChange,
) -> Result<(), DbError> {
	let existing = WalletNetworkState::query()
		.filter(|s| s.wallet_id.eq(wallet_id) & s.network.eq(network.name().to_owned()))
		.first(tx)
		.await?;
	match (existing, change) {
		(Some(mut row), NetworkStateChange::Read { at, cursor }) => {
			row.last_read_at = Some(at);
			row.last_error = None;
			row.history_cursor = cursor;
			row.updated_at = at;
			row.save(tx).await
		}
		(Some(mut row), NetworkStateChange::Failed { reason }) => {
			row.last_error = Some(reason);
			row.save(tx).await
		}
		(None, NetworkStateChange::Read { at, cursor }) => NewWalletNetworkState {
			wallet_id,
			network: network.name().into(),
			last_read_at: Some(at),
			last_error: None,
			history_cursor: cursor,
		}
		.insert(tx)
		.await
		.map(|_| ()),
		(None, NetworkStateChange::Failed { reason }) => NewWalletNetworkState {
			wallet_id,
			network: network.name().into(),
			last_read_at: None,
			last_error: Some(reason),
			history_cursor: None,
		}
		.insert(tx)
		.await
		.map(|_| ()),
	}
}

/// Caches the prices a source quoted during this sync for 15 minutes.
async fn upsert_fresh_prices(
	tx: &Tx,
	holdings: &[Resolved],
	warnings: &mut Vec<String>,
	now: DateTime<Utc>,
) -> Result<(), DbError> {
	for holding in holdings {
		let Some(unit) = &holding.unit_price else {
			continue;
		};
		if !holding.fresh_cache {
			continue;
		}
		let Some(unit) = ExactDecimal::parse(unit) else {
			continue;
		};
		let Some(source) = &holding.source else {
			warnings.push(format!(
				"Price for {} has no source; not cached.",
				holding.asset_id
			));
			continue;
		};
		prices::write_cache(
			tx,
			&ResolvedPrice {
				network: holding.network,
				asset_id: holding.asset_id.clone(),
				symbol: holding.symbol.clone(),
				currency_code: VALUATION_CURRENCY.into(),
				unit_price: unit.to_string(),
				source: source.clone(),
				fetched_at: now,
				expires_at: now + prices::CACHE_LIFETIME,
				is_cached: false,
			},
		)
		.await?;
	}
	Ok(())
}

/// Writes the account's valuation for `date` and moves its balance to the
/// latest valuation. A port of the earlier valuation service's in-
/// transaction write.
async fn set_valuation(
	tx: &Tx,
	account: &mut Account,
	date: DateTime<Utc>,
	value_minor: i64,
	note: &str,
) -> Result<(), ApiError> {
	if account.closed_at.is_some() {
		return Err(ApiError::validation("A closed account rejects valuations"));
	}
	if account.balance_source != "valuations"
		|| !(-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&value_minor)
	{
		return Err(ApiError::validation("Invalid account valuation"));
	}
	let existing = AccountValuation::query()
		.filter(|v| v.account_id.eq(account.id) & v.valuation_date.eq(date))
		.first(tx)
		.await?;
	match existing {
		Some(mut row) => {
			row.value_minor = value_minor;
			row.source = "wallet".into();
			row.note = Some(note.into());
			row.save(tx).await?;
		}
		None => {
			NewAccountValuation {
				account_id: account.id,
				valuation_date: date,
				value_minor,
				source: "wallet".into(),
				note: Some(note.into()),
			}
			.insert(tx)
			.await?;
		}
	}
	let latest = AccountValuation::query()
		.filter(|v| v.account_id.eq(account.id))
		.order_by(|v| v.valuation_date.desc())
		.first(tx)
		.await?;
	let balance = latest.map_or(0, |v| v.value_minor);
	if account.balance_minor != balance {
		account.balance_minor = balance;
		account.save(tx).await?;
	}
	Ok(())
}

/// Takes the row lock on Postgres. SQLite runs one writer at a time, so its
/// transactions already serialise.
async fn lock_row(tx: &Tx, table: &str, id: uuid::Uuid) -> Result<(), DbError> {
	if tx.dialect() != Dialect::Postgres {
		return Ok(());
	}
	Statement::new(
		format!("SELECT 1 FROM \"{table}\" WHERE id = $1 FOR UPDATE"),
		vec![DbValue::Uuid(id)],
	)
	.reads::<Wallet>()
	.fetch(tx)
	.await
	.map(|_| ())
}

async fn lock_account(tx: &Tx, account_id: Id<Account>) -> Result<Account, ApiError> {
	lock_row(tx, "account", account_id.uuid()).await?;
	Account::query()
		.filter(|a| a.id.eq(account_id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Account not found."))
}

async fn lock_wallet(tx: &Tx, wallet_id: Id<Wallet>) -> Result<Wallet, ApiError> {
	lock_row(tx, "wallet", wallet_id.uuid()).await?;
	Wallet::query()
		.filter(|w| w.id.eq(wallet_id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Wallet not found."))
}

/// The entity as stored now, not as the access cache last saw it, so an
/// archive is never missed.
async fn fresh_entity(conn: &impl Read, entity_id: Id<Entity>) -> Result<Entity, ApiError> {
	Entity::query()
		.filter(|e| e.id.eq(entity_id))
		.first(conn)
		.await?
		.ok_or_else(|| ApiError::not_found("Budget not found."))
}

fn require_writable(entity: &Entity) -> Result<(), ApiError> {
	if entity.archived_at.is_some() {
		return Err(ApiError::validation(
			"An archived entity rejects wallet changes",
		));
	}
	Ok(())
}

fn entity_zone(entity: &Entity) -> Result<jiff::tz::TimeZone, ApiError> {
	jiff::tz::TimeZone::get(&entity.time_zone)
		.map_err(|_| ApiError::validation("Unknown IANA time zone"))
}

fn local_date(zone: &jiff::tz::TimeZone, at: DateTime<Utc>) -> Result<NaiveDate, ApiError> {
	let timestamp = jiff::Timestamp::new(at.timestamp(), 0)
		.map_err(|_| ApiError::validation("Invalid time"))?;
	let date = timestamp.to_zoned(zone.clone()).date();
	NaiveDate::from_ymd_opt(
		i32::from(date.year()),
		u32::try_from(date.month()).unwrap_or(1),
		u32::try_from(date.day()).unwrap_or(1),
	)
	.ok_or_else(|| ApiError::validation("Invalid time"))
}

/// Midnight UTC of the entity's local calendar day at `now`.
pub(crate) fn entity_today(entity: &Entity, now: DateTime<Utc>) -> Result<DateTime<Utc>, ApiError> {
	let date = local_date(&entity_zone(entity)?, now)?;
	Ok(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).unwrap_or_default()))
}

/// A civil date that rolls over like the earlier server's `DateTime.utc`:
/// 29 February in a common year is 1 March.
fn civil(year: i32, month: u32, day: u32) -> NaiveDate {
	let first = NaiveDate::from_ymd_opt(year, month.clamp(1, 12), 1).unwrap_or_default();
	first + chrono::Days::new(u64::from(day.max(1) - 1))
}

/// The calendar year in which the fiscal year holding `year-month-day`
/// starts, for a fiscal year ending on `end_month`/`end_day`.
pub fn fiscal_year_start(year: i32, month: u32, day: u32, end_month: u32, end_day: u32) -> i32 {
	let end_this_year = civil(year, end_month, end_day);
	let end_year = if civil(year, month, day) <= end_this_year {
		year
	} else {
		year + 1
	};
	(civil(end_year - 1, end_month, end_day) + chrono::Days::new(1)).year()
}

fn network_of(name: &str) -> Result<Network, ApiError> {
	Network::from_name(name)
		.ok_or_else(|| ApiError::validation("The wallet's network is not known."))
}

/// The networks a read covers: an EVM wallet's scan set, otherwise its
/// home network alone.
fn read_networks_for(wallet: &Wallet) -> Result<Vec<Network>, ApiError> {
	let home = network_of(&wallet.network)?;
	if home.family() == ChainFamily::Evm
		&& let Some(scan) = &wallet.scan_networks
		&& !scan.0.is_empty()
	{
		return scan.0.iter().map(|name| network_of(name)).collect();
	}
	Ok(vec![home])
}

fn require_scan_networks(
	network: Network,
	scan: Option<Vec<Network>>,
) -> Result<Option<Vec<Network>>, ApiError> {
	if network.family() != ChainFamily::Evm {
		if scan.is_some() {
			return Err(ApiError::validation(
				"Only an EVM wallet reads more than one network.",
			));
		}
		return Ok(None);
	}
	if network != Network::EthereumMainnet {
		return Err(ApiError::validation(
			"An EVM wallet connects through Ethereum; its other networks are scan networks.",
		));
	}
	let Some(scan) = scan else {
		return Ok(None);
	};
	let mut seen = Vec::new();
	for candidate in &scan {
		if candidate.family() != ChainFamily::Evm {
			return Err(ApiError::validation("A wallet scans EVM networks only."));
		}
		if seen.contains(candidate) {
			return Err(ApiError::validation("A wallet scans each network once."));
		}
		seen.push(*candidate);
	}
	if !seen.contains(&network) {
		return Err(ApiError::validation(
			"A wallet always reads its home network.",
		));
	}
	Ok(Some(scan))
}

fn require_address_for_network(
	raw: &str,
	network: Network,
) -> Result<address::Candidate, ApiError> {
	match address::parse(raw) {
		address::Parsed::Refused(refusal) => Err(ApiError::validation(refusal.message())),
		address::Parsed::Invalid(hint) => Err(ApiError::validation(hint)),
		address::Parsed::Match(candidates) => {
			let mut for_family: Vec<address::Candidate> = candidates
				.into_iter()
				.filter(|c| c.family == network.family())
				.collect();
			match for_family.len() {
				0 => Err(ApiError::validation(format!(
					"That address isn't a {} address.",
					network.display_name()
				))),
				1 => Ok(for_family.remove(0)),
				_ => Err(ApiError::validation(format!(
					"That address form is ambiguous for {}; pick one in the app.",
					network.display_name()
				))),
			}
		}
	}
}

fn require_preview_address(raw: &str) -> Result<(address::Candidate, bool), ApiError> {
	match address::parse(raw) {
		address::Parsed::Refused(refusal) => Err(ApiError::validation(refusal.message())),
		address::Parsed::Invalid(hint) => Err(ApiError::validation(hint)),
		address::Parsed::Match(mut candidates) => {
			let ambiguous = candidates.len() > 1;
			if candidates.is_empty() {
				return Err(ApiError::validation(address::GENERIC_HINT));
			}
			Ok((candidates.remove(0), ambiguous))
		}
	}
}

fn preview_network_row(
	network: Network,
	snapshot: &Snapshot,
	warnings: &mut Vec<String>,
) -> Result<PreviewNetwork, ApiError> {
	let empty = |read_error: String| PreviewNetwork {
		network: network.name(),
		holding_count: 0,
		priced_holding_count: 0,
		value_minor: None,
		value_currency_code: None,
		read_error: Some(read_error),
	};
	if let Some(reason) = snapshot.failed_networks.get(&network) {
		return Ok(empty(cap_message(reason.clone())));
	}
	if !snapshot.read_networks.contains(&network) {
		return Ok(empty(format!(
			"{} could not be read.",
			network.display_name()
		)));
	}
	let mut holding_count = 0;
	let mut priced = 0;
	let mut total: i128 = 0;
	for holding in snapshot.holdings.iter().filter(|h| h.network == network) {
		holding_count += 1;
		if let Some(value) = preview_holding_value(holding, warnings) {
			priced += 1;
			total += i128::from(value);
		}
	}
	Ok(PreviewNetwork {
		network: network.name(),
		holding_count,
		priced_holding_count: priced,
		value_minor: if priced == 0 {
			None
		} else {
			Some(safe_minor(total, "preview value")?)
		},
		value_currency_code: (priced > 0).then(|| VALUATION_CURRENCY.to_owned()),
		read_error: None,
	})
}

fn preview_holding_value(holding: &ProviderHolding, warnings: &mut Vec<String>) -> Option<i64> {
	for candidate in &holding.prices {
		if !candidate
			.currency_code
			.eq_ignore_ascii_case(VALUATION_CURRENCY)
		{
			continue;
		}
		let non_positive = |d: &ExactDecimal| d.numerator.sign() != Sign::Plus;
		let (unit, total) = (&candidate.unit_price, &candidate.total_price);
		if (unit.is_none() && total.is_none())
			|| unit.as_ref().is_some_and(non_positive)
			|| total.as_ref().is_some_and(non_positive)
		{
			continue;
		}
		let value = match (total, unit) {
			(Some(total), _) => math::total_value_minor(total, VALUATION_CURRENCY),
			(None, Some(unit)) => math::value_minor(
				&holding.quantity_raw,
				holding.decimals,
				unit,
				VALUATION_CURRENCY,
			),
			(None, None) => continue,
		};
		return match value {
			Ok(value) => value,
			Err(error) => {
				warnings.push(format!(
					"Wallet value for {} is unsafe: {}",
					holding.asset_id, error.0
				));
				None
			}
		};
	}
	None
}

fn value_from_choice(
	choice: &PriceChoice,
	asset_id: &str,
	quantity_raw: &BigInt,
	decimals: i64,
) -> Result<(Option<i64>, Option<String>), ApiError> {
	let unsafe_value = |error: math::WalletValueError| {
		ApiError::validation(format!(
			"Wallet value for {asset_id} is unsafe: {}",
			error.0
		))
	};
	let mut unit_price = choice.unit_price.clone();
	let value = match (&choice.total_price, &choice.exact_unit_price) {
		(Some(total), _) => {
			let value =
				math::total_value_minor(total, &choice.currency_code).map_err(unsafe_value)?;
			if unit_price.is_none() {
				unit_price = math::unit_price_from_total(total, quantity_raw, decimals)
					.map_err(unsafe_value)?;
			}
			value
		}
		(None, Some(unit)) => {
			math::value_minor(quantity_raw, decimals, unit, &choice.currency_code)
				.map_err(unsafe_value)?
		}
		(None, None) => None,
	};
	Ok((value, unit_price))
}

fn holding_from_row(row: &WalletHolding, network: Network) -> Result<ProviderHolding, ApiError> {
	let mut holding = ProviderHolding::new(
		network,
		row.asset_id.clone(),
		i64::from(row.decimals),
		parse_quantity(&row.quantity_raw)?,
	);
	holding.is_nft = row.is_nft;
	holding.position = row.position.clone();
	holding.symbol = row.symbol.clone();
	holding.name = row.name.clone();
	holding.token_program = row.token_program.clone();
	holding.metadata_json = row.metadata_json.clone();
	Ok(holding)
}

fn parse_quantity(raw: &str) -> Result<BigInt, ApiError> {
	if raw.is_empty() || !raw.bytes().all(|c| c.is_ascii_digit()) {
		return Err(ApiError::validation("Invalid stored holding quantity."));
	}
	raw.parse()
		.map_err(|_| ApiError::validation("Invalid stored holding quantity."))
}

fn require_holding_quantity(
	asset_id: &str,
	quantity: &BigInt,
	decimals: i64,
) -> Result<(), ApiError> {
	if quantity.sign() == Sign::Minus {
		return Err(ApiError::validation(format!(
			"Provider returned a negative quantity for {asset_id}."
		)));
	}
	if !(0..=36).contains(&decimals) {
		return Err(ApiError::validation(format!(
			"Provider returned invalid decimals for {asset_id}."
		)));
	}
	Ok(())
}

/// The token movements stored with a transaction, or `None` (with a
/// warning) when they cannot be read, which leaves it out of P&L.
fn decode_movements(
	token_transfers_json: Option<&str>,
	warnings: &mut Vec<String>,
	signature: &str,
) -> Option<Vec<math::TokenMovement>> {
	let Some(raw) = token_transfers_json.filter(|raw| !raw.trim().is_empty()) else {
		return Some(Vec::new());
	};
	let fail = |warnings: &mut Vec<String>| {
		warnings.push(format!("Could not decode token transfers for {signature}."));
		None
	};
	let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
		return fail(warnings);
	};
	let mut movements = Vec::new();
	for item in items {
		let (Some(mint), Some(from), Some(to)) = (
			item.get("mint").and_then(Value::as_str),
			item.get("fromUserAccount").and_then(Value::as_str),
			item.get("toUserAccount").and_then(Value::as_str),
		) else {
			return fail(warnings);
		};
		let amount = match item.get("tokenAmount") {
			Some(Value::Number(n)) => {
				n.as_i64()
					.map(BigInt::from)
					.or_else(|| n.as_u64().map(BigInt::from))
					// A fractional amount truncates, as the earlier server did.
					.or_else(|| {
						n.as_f64()
							.filter(|f| f.is_finite())
							.map(|f| BigInt::from(f.trunc() as i128))
					})
			}
			Some(Value::String(s)) => s.parse::<BigInt>().ok(),
			_ => None,
		};
		let Some(amount) = amount.filter(|a| a.sign() != Sign::Minus) else {
			return fail(warnings);
		};
		if mint.trim().is_empty() {
			return fail(warnings);
		}
		movements.push(math::TokenMovement {
			mint: mint.to_owned(),
			from_account: from.to_owned(),
			to_account: to.to_owned(),
			amount_raw: amount,
		});
	}
	Some(movements)
}

fn combined_failure_message(networks: &[Network], failed: &BTreeMap<Network, String>) -> String {
	cap_message(
		networks
			.iter()
			.map(|n| {
				failed
					.get(n)
					.cloned()
					.unwrap_or_else(|| format!("{} could not be read.", n.display_name()))
			})
			.collect::<Vec<_>>()
			.join(" "),
	)
}

fn cap_message(message: String) -> String {
	if message.chars().count() <= 1000 {
		return message;
	}
	let head: String = message.chars().take(997).collect();
	format!("{head}...")
}

fn normalise_optional(raw: Option<&str>) -> Option<String> {
	raw.map(str::trim)
		.filter(|v| !v.is_empty())
		.map(str::to_owned)
}

fn normalise_tags(tags: &[String]) -> Result<Vec<String>, ApiError> {
	let mut cleaned: Vec<String> = Vec::new();
	for raw in tags {
		let tag = raw.trim();
		if tag.is_empty() {
			continue;
		}
		if tag.chars().count() > MAX_TAG_LENGTH {
			return Err(ApiError::validation(format!(
				"A wallet tag is longer than {MAX_TAG_LENGTH} characters."
			)));
		}
		if !cleaned.iter().any(|t| t == tag) {
			cleaned.push(tag.to_owned());
		}
	}
	if cleaned.len() > MAX_TAGS {
		return Err(ApiError::validation(format!(
			"A wallet transaction holds at most {MAX_TAGS} tags."
		)));
	}
	Ok(cleaned)
}

fn safe_minor(value: i128, field: &str) -> Result<i64, ApiError> {
	if value > i128::from(MAX_SAFE_MINOR) || value < -i128::from(MAX_SAFE_MINOR) {
		return Err(ApiError::validation(format!(
			"Wallet {field} exceeds the safe minor-unit range."
		)));
	}
	Ok(i64::try_from(value).unwrap_or_default())
}

fn short_address(value: &str) -> String {
	let chars: Vec<char> = value.chars().collect();
	if chars.len() <= 10 {
		return value.to_owned();
	}
	let head: String = chars[..4].iter().collect();
	let tail: String = chars[chars.len() - 4..].iter().collect();
	format!("{head}...{tail}")
}
