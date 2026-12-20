//! The test book for the service-level wallet tests: an in-memory database,
//! a movable clock, recorded change events and log lines, scripted chain
//! readers and settings. Nothing here touches the network or starts a
//! timer.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::TimeZone;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use num_bigint::BigInt;
use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::Db;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewAccount;
use openbudget_db::NewEntity;
use openbudget_db::NewWallet;
use openbudget_db::Wallet;

use crate::BackendState;
use crate::api::codec::ApiError;
use crate::wallets::Caller;
use crate::wallets::Wallets;
use crate::wallets::decimal::ExactDecimal;
use crate::wallets::http::FakeHttp;
use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;
use crate::wallets::provider::ProviderError;
use crate::wallets::provider::ProviderHolding;
use crate::wallets::provider::ProviderMovement;
use crate::wallets::provider::ProviderPrice;
use crate::wallets::provider::ProviderTransaction;
use crate::wallets::provider::ReadRequest;
use crate::wallets::provider::Registration;
use crate::wallets::provider::Registry;
use crate::wallets::provider::Snapshot;
use crate::wallets::provider::WalletProvider;
use crate::wallets::provider::confidence;
use crate::wallets::provider::quality;
use crate::wallets::provider::source;

pub const WALLET_A: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
pub const WALLET_B: &str = "7dHbWXmci3dT8UFYWYZweBLXgycuY3iL6trKn1Y7ARj";
pub const MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";

static EMAILS: AtomicUsize = AtomicUsize::new(0);

pub fn utc(year: i32, month: u32, day: u32) -> DateTime<Utc> {
	Utc.with_ymd_and_hms(year, month, day, 0, 0, 0).unwrap()
}

type Handler = Arc<
	dyn Fn(ReadRequest) -> Pin<Box<dyn Future<Output = Result<Snapshot, ProviderError>> + Send>>
		+ Send
		+ Sync,
>;

/// A chain reader that answers from a script and records each request.
pub struct Scripted {
	handler: Handler,
	pub requests: Mutex<Vec<ReadRequest>>,
}

impl Scripted {
	pub fn new<F, Fut>(handler: F) -> Arc<Self>
	where
		F: Fn(ReadRequest) -> Fut + Send + Sync + 'static,
		Fut: Future<Output = Result<Snapshot, ProviderError>> + Send + 'static,
	{
		Arc::new(Self {
			handler: Arc::new(move |request| Box::pin(handler(request))),
			requests: Mutex::new(Vec::new()),
		})
	}

	/// Answers every read with the same snapshot.
	pub fn fixed(snapshot: Snapshot) -> Arc<Self> {
		Self::new(move |_| {
			let snapshot = snapshot.clone();
			async move { Ok(snapshot) }
		})
	}

	/// Fails every read with `message`.
	pub fn failing(message: &'static str) -> Arc<Self> {
		Self::new(move |_| async move { Err(ProviderError::new(message)) })
	}

	pub fn untils(&self) -> Vec<Option<String>> {
		self.requests
			.lock()
			.unwrap()
			.iter()
			.map(|r| r.until_signature.clone())
			.collect()
	}

	pub fn calls(&self) -> usize {
		self.requests.lock().unwrap().len()
	}
}

#[async_trait]
impl WalletProvider for Scripted {
	async fn fetch_snapshot(&self, request: &ReadRequest) -> Result<Snapshot, ProviderError> {
		self.requests.lock().unwrap().push(request.clone());
		(self.handler)(request.clone()).await
	}
}

/// One person, their entity and the wallet rules wired for tests.
pub struct Book {
	pub db: Db,
	pub state: BackendState,
	pub user: Id<AuthAccount>,
	pub token: String,
	pub entity: Entity,
	pub wallets: Wallets,
	pub now: Arc<Mutex<DateTime<Utc>>>,
	pub settings: Arc<Mutex<HashMap<String, String>>>,
	pub events: Arc<Mutex<Vec<(&'static str, Option<Id<Account>>)>>>,
	pub logs: Arc<Mutex<Vec<String>>>,
}

impl Book {
	/// A fresh database with one owner and their Europe/London entity, the
	/// clock at 2026-01-01, no throttle, and a reader that answers the
	/// default snapshot.
	pub async fn new() -> Self {
		Self::with_db(openbudget_db::open_in_memory().await.unwrap()).await
	}

	pub async fn file_pair() -> (tempfile::TempDir, Self, Wallets) {
		let dir = tempfile::tempdir().unwrap();
		let url = format!("sqlite://{}", dir.path().join("book.db").display());
		let first = openbudget_db::connect_and_migrate(&url, 1).await.unwrap();
		let book = Self::with_db(first).await;
		let mut second = book.wallets.clone();
		second.state.db = openbudget_db::connect_and_migrate(&url, 1).await.unwrap();
		(dir, book, second)
	}

	pub async fn expect_balances_consistent(&self) {
		for account in Account::query().all(&self.db).await.unwrap() {
			assert_eq!(account.balance_source, "valuations");
			let latest = AccountValuation::query()
				.filter(|v| v.account_id.eq(account.id))
				.order_by(|v| v.valuation_date.desc())
				.first(&self.db)
				.await
				.unwrap();
			assert_eq!(
				account.balance_minor,
				latest.map_or(0, |v| v.value_minor),
				"account {}",
				account.id
			);
		}
	}

	async fn with_db(db: Db) -> Self {
		let settings: Arc<Mutex<HashMap<String, String>>> = Arc::default();
		let lookup = settings.clone();
		let state = BackendState::new_with_providers(
			db.clone(),
			"https://example.org",
			b"wallet-tests-only",
			None,
			move |name| lookup.lock().unwrap().get(name).cloned(),
		)
		.unwrap();
		Self::on(db, state, settings).await
	}

	/// A second person on the same database.
	pub async fn other(&self) -> Self {
		Self::on(self.db.clone(), self.state.clone(), self.settings.clone()).await
	}

	async fn on(
		db: Db,
		state: BackendState,
		settings: Arc<Mutex<HashMap<String, String>>>,
	) -> Self {
		let n = EMAILS.fetch_add(1, Ordering::SeqCst);
		let registered = crate::api::auth::register_email_password(
			&state,
			&format!("wallet-{n}@example.org"),
			"Example-password-ForTests-47!",
			&leptoskit_auth::RequestInfo::default(),
		)
		.await
		.unwrap();
		let user = Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).unwrap());
		let entity = insert_entity(&db, user, "Household", None).await;
		let now = Arc::new(Mutex::new(utc(2026, 1, 1)));
		let events: Arc<Mutex<Vec<(&'static str, Option<Id<Account>>)>>> = Arc::default();
		let logs: Arc<Mutex<Vec<String>>> = Arc::default();
		let mut wallets = Wallets::new(state.clone());
		let clock = now.clone();
		wallets.clock = Arc::new(move || *clock.lock().unwrap());
		let lookup = settings.clone();
		wallets.settings = Arc::new(move |name| lookup.lock().unwrap().get(name).cloned());
		let recorded = events.clone();
		wallets.publisher =
			Arc::new(move |_, scope, account| recorded.lock().unwrap().push((scope, account)));
		let lines = logs.clone();
		wallets.log = Arc::new(move |line| lines.lock().unwrap().push(line.to_owned()));
		wallets.http = Arc::new(FakeHttp::unreachable());
		wallets.throttle = chrono::Duration::zero();
		let mut book = Self {
			db,
			state,
			user,
			token: registered.token,
			entity,
			wallets,
			now,
			settings,
			events,
			logs,
		};
		book.script(Scripted::fixed(snapshot(None, Vec::new())));
		book
	}

	pub fn caller(&self) -> Caller {
		Caller::User(self.user)
	}

	pub fn set_now(&self, at: DateTime<Utc>) {
		*self.now.lock().unwrap() = at;
	}

	pub fn set_setting(&self, name: &str, value: &str) {
		self.settings
			.lock()
			.unwrap()
			.insert(name.into(), value.into());
	}

	/// Every read from now on goes to `provider`.
	pub fn script(&mut self, provider: Arc<Scripted>) {
		self.wallets.factory = Some(Arc::new(move |_, _| {
			Ok(provider.clone() as Arc<dyn WalletProvider>)
		}));
	}

	/// Registers `provider` as `family`'s only reader, its settings present,
	/// and drops any factory override, so connect and preview go through the
	/// registry as in production.
	pub fn register(&mut self, family: ChainFamily, provider: Arc<Scripted>) {
		let mut registry = Registry::default();
		registry.registrations.insert(
			family,
			Registration {
				factory: Arc::new(move |_, _| Ok(provider.clone() as Arc<dyn WalletProvider>)),
				has_secret: Arc::new(|_| true),
			},
		);
		self.wallets.registry = registry;
		self.wallets.factory = None;
	}

	pub fn events(&self) -> Vec<(&'static str, Option<Id<Account>>)> {
		self.events.lock().unwrap().clone()
	}

	pub fn clear_events(&self) {
		self.events.lock().unwrap().clear();
	}

	pub async fn add_entity(&self, name: &str, archived_at: Option<DateTime<Utc>>) -> Entity {
		insert_entity(&self.db, self.user, name, archived_at).await
	}

	/// Connects `address` on Solana mainnet as "Treasury" in "Crypto
	/// account", reading it with `provider`.
	pub async fn connect_with(&mut self, provider: Arc<Scripted>) -> Wallet {
		self.script(provider);
		self.connect_as(WALLET_A, Some("Treasury")).await.unwrap()
	}

	pub async fn connect_as(&self, address: &str, label: Option<&str>) -> Result<Wallet, ApiError> {
		self.wallets
			.connect(
				self.caller(),
				self.entity.id,
				Network::SolanaMainnet,
				address,
				label,
				Some("Crypto account"),
				None,
			)
			.await
	}

	/// Inserts a pending wallet and its valuation-backed account directly,
	/// as the earlier server's tests did, without reading the chain.
	pub async fn seed_wallet(
		&self,
		network: Network,
		address: &str,
		last_synced_at: Option<DateTime<Utc>>,
	) -> Wallet {
		let account = NewAccount {
			entity_id: self.entity.id,
			name: format!("{} wallet", network.name()),
			kind: "crypto".into(),
			currency_code: "USD".into(),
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
		.insert(&self.db)
		.await
		.unwrap();
		NewWallet {
			entity_id: self.entity.id,
			account_id: account.id,
			network: network.name().into(),
			address: address.into(),
			scan_networks: None,
			descriptor_ciphertext: None,
			descriptor_nonce: None,
			label: Some("Treasury".into()),
			last_signature: None,
			sync_status: "pending".into(),
			last_synced_at,
			last_sync_error: None,
		}
		.insert(&self.db)
		.await
		.unwrap()
	}

	/// Request headers that carry this person's session.
	pub fn headers(&self) -> axum::http::HeaderMap {
		let mut headers = axum::http::HeaderMap::new();
		headers.insert(
			"authorization",
			format!("Bearer {}", self.token).parse().unwrap(),
		);
		headers
	}

	/// The log lines that count vendor requests.
	pub fn request_lines(&self) -> Vec<String> {
		self.logs
			.lock()
			.unwrap()
			.iter()
			.filter(|line| line.starts_with("wallet.vendor.requests"))
			.cloned()
			.collect()
	}

	pub async fn wallet(&self, id: Id<Wallet>) -> Option<Wallet> {
		Wallet::query()
			.filter(|w| w.id.eq(id))
			.first(&self.db)
			.await
			.unwrap()
	}

	pub async fn account(&self, id: Id<Account>) -> Option<Account> {
		Account::query()
			.filter(|a| a.id.eq(id))
			.first(&self.db)
			.await
			.unwrap()
	}

	/// The account's valuation for the entity's today.
	pub async fn today_valuation(&self, account: Id<Account>) -> Option<AccountValuation> {
		let today =
			crate::wallets::service::entity_today(&self.entity, *self.now.lock().unwrap()).unwrap();
		AccountValuation::query()
			.filter(|v| v.account_id.eq(account) & v.valuation_date.eq(today))
			.first(&self.db)
			.await
			.unwrap()
	}

	pub async fn valuations(&self, account: Id<Account>) -> Vec<AccountValuation> {
		AccountValuation::query()
			.filter(|v| v.account_id.eq(account))
			.all(&self.db)
			.await
			.unwrap()
	}
}

async fn insert_entity(
	db: &Db,
	owner: Id<AuthAccount>,
	name: &str,
	archived_at: Option<DateTime<Utc>>,
) -> Entity {
	NewEntity {
		owner_id: owner,
		name: name.into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at,
	}
	.insert(db)
	.await
	.unwrap()
}

pub fn exact(value: &str) -> ExactDecimal {
	ExactDecimal::parse(value).unwrap()
}

/// A live Jupiter quote in `currency`.
pub fn price(
	unit: Option<ExactDecimal>,
	total: Option<ExactDecimal>,
	currency: &str,
) -> ProviderPrice {
	ProviderPrice {
		unit_price: unit,
		total_price: total,
		currency_code: currency.into(),
		source: source::JUPITER,
		quality: quality::LIVE,
		confidence: confidence::HIGH,
		as_of: utc(2026, 1, 1),
		collection_symbol: None,
	}
}

/// A Solana mainnet holding with 9 decimals unless changed.
pub fn holding(
	asset_id: &str,
	decimals: i64,
	quantity: &str,
	unit_price: Option<&str>,
) -> ProviderHolding {
	holding_on(
		Network::SolanaMainnet,
		asset_id,
		decimals,
		quantity,
		unit_price,
	)
}

pub fn holding_on(
	network: Network,
	asset_id: &str,
	decimals: i64,
	quantity: &str,
	unit_price: Option<&str>,
) -> ProviderHolding {
	let mut holding = ProviderHolding::new(
		network,
		asset_id,
		decimals,
		quantity.parse::<BigInt>().unwrap(),
	);
	if let Some(unit) = unit_price {
		holding.prices = vec![price(Some(exact(unit)), None, "USD")];
	}
	holding
}

/// One SOL at $150 unless `holdings` is given.
pub fn snapshot(
	holdings: Option<Vec<ProviderHolding>>,
	transactions: Vec<ProviderTransaction>,
) -> Snapshot {
	snapshot_on(Network::SolanaMainnet, holdings, transactions)
}

pub fn snapshot_on(
	network: Network,
	holdings: Option<Vec<ProviderHolding>>,
	transactions: Vec<ProviderTransaction>,
) -> Snapshot {
	let newest = transactions.first().map(|t| t.signature.clone());
	Snapshot {
		read_networks: vec![network],
		holdings: holdings
			.unwrap_or_else(|| vec![holding_on(network, "native", 9, "1000000000", Some("150"))]),
		transactions,
		newest_signature: newest,
		..Snapshot::default()
	}
}

/// A token transfer of `amount` base units of [`MINT`].
pub fn transaction(
	signature: &str,
	occurred_at: Option<DateTime<Utc>>,
	amount: &str,
	from: &str,
	to: &str,
	description: &str,
) -> ProviderTransaction {
	ProviderTransaction {
		signature: signature.into(),
		// A stable stand-in for the earlier test's string hash.
		slot: signature.bytes().map(i64::from).sum(),
		occurred_at,
		description: description.into(),
		tx_type: "TRANSFER".into(),
		source: "SYSTEM_PROGRAM".into(),
		interpretation_confidence: Some(confidence::MEDIUM),
		programs_json: None,
		native_transfers_json: None,
		token_transfers_json: Some(format!(
			r#"[{{"mint":"{MINT}","fromUserAccount":"{from}","toUserAccount":"{to}","tokenAmount":{amount}}}]"#
		)),
		raw_json: Some(format!(r#"{{"signature":"{signature}"}}"#)),
		movements: vec![ProviderMovement {
			mint: MINT.into(),
			from_account: from.into(),
			to_account: to.into(),
			amount_raw: amount.parse().unwrap(),
		}],
	}
}

/// A transfer into [`WALLET_A`] of one [`MINT`] token.
pub fn incoming(signature: &str, occurred_at: Option<DateTime<Utc>>) -> ProviderTransaction {
	transaction(
		signature,
		occurred_at,
		"1000000",
		WALLET_B,
		WALLET_A,
		"Transfer",
	)
}

pub fn assert_code<T>(result: Result<T, ApiError>, code: &str) -> ApiError {
	match result {
		Ok(_) => panic!("expected {code}, got a success"),
		Err(error) => {
			assert_eq!(error.code, code, "{}", error.message);
			error
		}
	}
}
