//! Read-only blockchain wallets: what an address holds, watching it as an
//! off-budget crypto account, reading it again, and letting it go.
//!
//! The server validates every address again before it reads or stores one,
//! and values holdings in its valuation currency (USD today), which each
//! figure names.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

/// Which chain and network a wallet, holding or read is on. The API stores
/// these by name and appends new ones, so a name this client does not know
/// yet reads as [`WalletNetwork::Unknown`] rather than failing the payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WalletNetwork {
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
	/// A network added on the server after this client was built. It is
	/// never sent.
	#[serde(other, skip_serializing)]
	Unknown,
}

/// Where a wallet's last read stands. Staleness comes from
/// [`Wallet::last_synced_at`], never from this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncStatus {
	Pending,
	Synced,
	Failed,
}

/// How far a holding's price can be trusted right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PriceQuality {
	/// Fresh from a provider.
	Live,
	/// Computed from a related asset rather than quoted.
	Derived,
	/// An earlier price, used because the provider failed.
	Cached,
	/// No price: the holding is left out of the value.
	Unpriced,
}

/// Whether a holding is spendable now, staked, or rewards not yet claimed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HoldingPosition {
	Available,
	Staked,
	UnclaimedRewards,
}

/// Whether a holding counts toward the wallet's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpamVerdict {
	Clean,
	Suspected,
	HiddenByUser,
	AllowedByUser,
}

/// A watched address in one chain family, and the off-budget crypto
/// account its value is carried in.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wallet {
	pub id: Option<String>,
	pub entity_id: String,
	pub account_id: String,
	/// The home network, which fixes the chain family.
	pub network: WalletNetwork,
	/// The address in its family's canonical form.
	pub address: String,
	#[serde(default)]
	pub label: Option<String>,
	pub sync_status: SyncStatus,
	/// When the wallet was last read successfully, in UTC.
	#[serde(default)]
	pub last_synced_at: Option<String>,
	/// The networks an EVM wallet reads; `None` reads every supported EVM
	/// network. Other families read their home network only.
	#[serde(default)]
	pub scan_networks: Option<Vec<WalletNetwork>>,
	/// Why the last read failed, in plain words; `None` after a good read.
	#[serde(default)]
	pub last_sync_error: Option<String>,
}

/// What one network showed about an address during a preview.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletPreviewNetwork {
	pub network: WalletNetwork,
	/// Every holding the network reported, priced or not.
	pub holding_count: i64,
	/// The holdings that carry a price.
	pub priced_holding_count: i64,
	/// The priced holdings' sum in `value_currency_code` minor units; `None`
	/// when nothing was priced.
	#[serde(default)]
	pub value_minor: Option<i64>,
	#[serde(default)]
	pub value_currency_code: Option<String>,
	/// Why this network could not be read; `None` when it was read. The
	/// server writes it in plain words, but it is provider text, so the app
	/// says its own sentence and only uses this to know the read failed.
	#[serde(default)]
	pub read_error: Option<String>,
}

/// What an address holds before it is watched. Nothing is written by a
/// preview.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletPreview {
	/// The first network of the address's family that can be read.
	pub network: WalletNetwork,
	/// The address in its family's canonical form.
	pub address: String,
	/// One row per network the preview read, in display order. Empty when no
	/// network of the family can be read on this server.
	pub networks: Vec<WalletPreviewNetwork>,
	#[serde(default)]
	pub warnings: Vec<String>,
}

/// The current quantity and value of one asset in a wallet.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletHolding {
	pub id: Option<String>,
	pub wallet_id: String,
	pub network: WalletNetwork,
	/// `native`, or the asset's contract, mint or currency on its network.
	pub asset_id: String,
	pub position: HoldingPosition,
	#[serde(default)]
	pub symbol: Option<String>,
	#[serde(default)]
	pub name: Option<String>,
	pub decimals: u32,
	/// The quantity in the asset's base units, as decimal digits: it can be
	/// larger than any integer type holds.
	pub quantity_raw: String,
	pub is_nft: bool,
	pub spam_verdict: SpamVerdict,
	/// The currency of `value_minor`.
	#[serde(default)]
	pub price_currency_code: Option<String>,
	/// Quantity times price, in `price_currency_code` minor units.
	#[serde(default)]
	pub value_minor: Option<i64>,
	pub price_quality: PriceQuality,
	/// When the price was quoted, in UTC.
	#[serde(default)]
	pub price_as_of: Option<String>,
	/// The price of one whole unit, as decimal text.
	#[serde(default)]
	pub unit_price: Option<String>,
	/// Which service quoted the price.
	#[serde(default)]
	pub price_source: Option<String>,
	/// What the remaining quantity cost, first in first out, in
	/// `price_currency_code` minor units.
	#[serde(default)]
	pub cost_basis_minor: Option<i64>,
	/// Gains or losses already realised on this asset, in minor units.
	#[serde(default)]
	pub realized_pnl_minor: Option<i64>,
	/// Collection and image details for an NFT, as the server stored them.
	#[serde(default)]
	pub metadata_json: Option<String>,
}

/// A person's own call on whether a holding counts toward the value.
/// [`HoldingVerdict::Clean`] hands the call back to the automatic check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HoldingVerdict {
	Clean,
	HiddenByUser,
	AllowedByUser,
}

/// When each network of a wallet was last read, and why it last failed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletNetworkState {
	pub id: String,
	pub wallet_id: String,
	pub network: WalletNetwork,
	#[serde(default)]
	pub last_read_at: Option<String>,
	#[serde(default)]
	pub last_error: Option<String>,
}

/// One on-chain transaction of a wallet, with the person's own notes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletTransaction {
	pub id: String,
	pub wallet_id: String,
	pub network: WalletNetwork,
	pub signature: String,
	/// When the chain recorded it, in UTC; `None` when the reader could not
	/// tell.
	#[serde(default)]
	pub occurred_at: Option<String>,
	#[serde(default)]
	pub description: Option<String>,
	#[serde(default)]
	pub tx_type: Option<String>,
	#[serde(default)]
	pub category: Option<String>,
	#[serde(default)]
	pub tags: Option<Vec<String>>,
	#[serde(default)]
	pub memo: Option<String>,
	/// The currency of the three figures below.
	#[serde(default)]
	pub pnl_currency_code: Option<String>,
	#[serde(default)]
	pub cost_basis_minor: Option<i64>,
	#[serde(default)]
	pub proceeds_minor: Option<i64>,
	#[serde(default)]
	pub realized_pnl_minor: Option<i64>,
}

/// One tax year's realised figures for one currency, from the wallet's
/// own transactions. A summary to check against records, not a filing.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletTaxYearSummary {
	pub wallet_id: String,
	/// The calendar year the entity's tax year starts in.
	pub tax_year: i32,
	pub transaction_count: i64,
	pub pnl_currency_code: String,
	pub realized_pnl_minor: i64,
	pub proceeds_minor: i64,
	pub cost_basis_minor: i64,
}

/// The notes to change on a wallet transaction. A field left `None` keeps
/// its value; an empty text clears it.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletTransactionMetadata<'a> {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub category: Option<&'a str>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tags: Option<&'a [String]>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub memo: Option<&'a str>,
}

/// What one read of a wallet did.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletSyncResult {
	pub wallet_id: String,
	/// Transactions new to this wallet.
	#[serde(default)]
	pub inserted_transactions: i64,
	/// Stored transactions this read changed.
	#[serde(default)]
	pub updated_transactions: i64,
	pub holding_count: i64,
	pub priced_holding_count: i64,
	pub unpriced_holding_count: i64,
	/// The networks this read reached.
	pub read_networks: Vec<WalletNetwork>,
	/// The networks this read could not reach; their holdings keep the
	/// quantities from before.
	pub failed_networks: Vec<WalletNetwork>,
	/// The priced holdings' sum, in `valuation_currency_code` minor units.
	#[serde(default)]
	pub total_value_minor: Option<i64>,
	#[serde(default)]
	pub valuation_currency_code: Option<String>,
	pub synced_at: String,
	#[serde(default)]
	pub warnings: Vec<String>,
}

/// The arguments to watch an address.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectWallet<'a> {
	pub entity_id: &'a str,
	pub network: WalletNetwork,
	pub address: &'a str,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub label: Option<&'a str>,
	/// The name of the crypto account; the server names it after the
	/// network and the shortened address when this is `None`.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub account_name: Option<&'a str>,
}

impl Client {
	/// The networks this server can read now: each has a registered reader
	/// and whatever key that reader needs. Test networks are never listed.
	pub async fn wallet_supported_networks(
		&self,
		token: &str,
	) -> Result<Vec<WalletNetwork>, Error> {
		self.call(
			"wallet",
			"supportedNetworks",
			&serde_json::json!({}),
			Some(token),
		)
		.await
	}

	/// Reads what `address` holds, without watching it. The server counts
	/// previews against an hourly limit and answers
	/// [`crate::ServerException::WalletPreviewRateLimited`] past it.
	pub async fn preview_wallet(
		&self,
		token: &str,
		entity_id: &str,
		address: &str,
	) -> Result<WalletPreview, Error> {
		self.call(
			"wallet",
			"preview",
			&serde_json::json!({"entityId": entity_id, "address": address}),
			Some(token),
		)
		.await
	}

	/// Watches an address: creates the wallet and its off-budget crypto
	/// account, then reads it once. A failed first read still leaves the
	/// wallet watched, marked [`SyncStatus::Failed`]. Watching an address the
	/// budget already watches returns that wallet.
	pub async fn connect_wallet(
		&self,
		token: &str,
		input: &ConnectWallet<'_>,
	) -> Result<Wallet, Error> {
		self.call("wallet", "connect", input, Some(token)).await
	}

	/// The budget's watched wallets, newest first.
	pub async fn list_wallets(&self, token: &str, entity_id: &str) -> Result<Vec<Wallet>, Error> {
		self.call(
			"wallet",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// The wallet whose value an account carries, if it has one.
	pub async fn wallet_for_account(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<Option<Wallet>, Error> {
		self.call(
			"wallet",
			"getForAccount",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Reads the wallet again and revalues its account. Within five minutes
	/// of the last read the server reads nothing and returns the last result.
	pub async fn sync_wallet(
		&self,
		token: &str,
		wallet_id: &str,
	) -> Result<WalletSyncResult, Error> {
		self.call(
			"wallet",
			"sync",
			&serde_json::json!({"walletId": wallet_id}),
			Some(token),
		)
		.await
	}

	/// The wallet's holdings, largest value first and unpriced ones last.
	pub async fn list_wallet_holdings(
		&self,
		token: &str,
		wallet_id: &str,
	) -> Result<Vec<WalletHolding>, Error> {
		self.call(
			"wallet",
			"listHoldings",
			&serde_json::json!({"walletId": wallet_id}),
			Some(token),
		)
		.await
	}

	/// Stops watching the wallet. With `delete_account` the crypto account
	/// and its valuations go too; without it the account stays, unwatched.
	pub async fn disconnect_wallet(
		&self,
		token: &str,
		wallet_id: &str,
		delete_account: bool,
	) -> Result<(), Error> {
		self.call(
			"wallet",
			"disconnect",
			&serde_json::json!({"walletId": wallet_id, "deleteAccount": delete_account}),
			Some(token),
		)
		.await
	}

	/// Watches an EVM address on only `scan_networks`, as
	/// [`Client::connect_wallet`] does for every supported EVM network.
	pub async fn connect_wallet_on(
		&self,
		token: &str,
		input: &ConnectWallet<'_>,
		scan_networks: &[WalletNetwork],
	) -> Result<Wallet, Error> {
		let mut args = serde_json::to_value(input).map_err(|_| Error::InvalidPayload)?;
		args["scanNetworks"] =
			serde_json::to_value(scan_networks).map_err(|_| Error::InvalidPayload)?;
		self.call("wallet", "connect", &args, Some(token)).await
	}

	/// Replaces the EVM networks a wallet reads, then reads it again when the
	/// set changed. `None` reads every supported EVM network.
	pub async fn set_wallet_scan_networks(
		&self,
		token: &str,
		wallet_id: &str,
		networks: Option<&[WalletNetwork]>,
	) -> Result<Wallet, Error> {
		self.call(
			"wallet",
			"setScanNetworks",
			&serde_json::json!({"walletId": wallet_id, "networks": networks}),
			Some(token),
		)
		.await
	}

	/// When each network of the wallet was last read, in catalogue order.
	pub async fn list_wallet_network_states(
		&self,
		token: &str,
		wallet_id: &str,
	) -> Result<Vec<WalletNetworkState>, Error> {
		self.call(
			"wallet",
			"listNetworkStates",
			&serde_json::json!({"walletId": wallet_id}),
			Some(token),
		)
		.await
	}

	/// Records the person's call on a holding and revalues the wallet.
	pub async fn set_wallet_holding_verdict(
		&self,
		token: &str,
		holding_id: &str,
		verdict: HoldingVerdict,
	) -> Result<WalletHolding, Error> {
		self.call(
			"wallet",
			"setHoldingVerdict",
			&serde_json::json!({"walletHoldingId": holding_id, "verdict": verdict}),
			Some(token),
		)
		.await
	}

	/// The wallet's transactions, newest first. `before` pages back from a
	/// transaction's `occurred_at`; `limit` is 1 to 200.
	pub async fn list_wallet_transactions(
		&self,
		token: &str,
		wallet_id: &str,
		before: Option<&str>,
		limit: Option<u32>,
	) -> Result<Vec<WalletTransaction>, Error> {
		self.wallet_transaction_page(token, wallet_id, before, None, limit)
			.await
	}

	/// Continue after the last row of a page, including ties and undated rows.
	pub async fn list_wallet_transactions_after(
		&self,
		token: &str,
		last: &WalletTransaction,
		limit: Option<u32>,
	) -> Result<Vec<WalletTransaction>, Error> {
		self.wallet_transaction_page(
			token,
			&last.wallet_id,
			last.occurred_at.as_deref(),
			Some(&last.id),
			limit,
		)
		.await
	}

	async fn wallet_transaction_page(
		&self,
		token: &str,
		wallet_id: &str,
		before: Option<&str>,
		before_id: Option<&str>,
		limit: Option<u32>,
	) -> Result<Vec<WalletTransaction>, Error> {
		let mut args = serde_json::json!({"walletId": wallet_id});
		if let Some(before) = before {
			args["before"] = before.into();
		}
		if let Some(id) = before_id {
			args["beforeId"] = id.into();
		}
		if let Some(limit) = limit {
			args["limit"] = limit.into();
		}
		self.call("wallet", "listTransactions", &args, Some(token))
			.await
	}

	/// The wallet's realised figures per tax year and currency.
	pub async fn list_wallet_tax_year_summaries(
		&self,
		token: &str,
		wallet_id: &str,
	) -> Result<Vec<WalletTaxYearSummary>, Error> {
		self.call(
			"wallet",
			"listTaxYearSummaries",
			&serde_json::json!({"walletId": wallet_id}),
			Some(token),
		)
		.await
	}

	/// Changes the person's notes on a wallet transaction.
	pub async fn update_wallet_transaction_metadata(
		&self,
		token: &str,
		transaction_id: &str,
		metadata: &WalletTransactionMetadata<'_>,
	) -> Result<WalletTransaction, Error> {
		let mut args = serde_json::to_value(metadata).map_err(|_| Error::InvalidPayload)?;
		args["walletTransactionId"] = transaction_id.into();
		self.call("wallet", "updateTransactionMetadata", &args, Some(token))
			.await
	}
}
