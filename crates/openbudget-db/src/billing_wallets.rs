//! Billing entitlements (Stripe & Solana), cached crypto asset prices, and
//! watch-only wallet holdings / transaction tables.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Id;
use leptoskit_db::Json;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

use crate::budgeting::Account;
use crate::budgeting::Entity;

/// Subscription / entitlement period for a user across billing rails.
#[table(
	name = "entitlement",
	unique(source, external_id),
	index(user_id)
)]
#[derive(Clone)]
pub struct Entitlement {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub source: String,
	pub external_id: String,
	pub status: String,
	pub plan_id: Option<String>,
	pub current_period_start: Timestamp,
	pub current_period_end: Timestamp,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Stripe customer ID mapping per user.
#[table(name = "stripe_customer", on_account_merge = custom)]
#[derive(Clone)]
pub struct StripeCustomer {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(unique)]
	pub customer_id: String,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Short-lived challenge for Solana Pay / wallet subscription verification.
#[table(name = "solana_billing_challenge", index(user_id))]
#[derive(Clone)]
pub struct SolanaBillingChallenge {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(unique)]
	pub message: String,
	pub expires_at: Timestamp,
	pub used_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Cached on-chain token / coin spot price.
#[table(
	name = "asset_price",
	unique(network, asset_id),
	index(expires_at)
)]
#[derive(Clone)]
pub struct AssetPrice {
	pub id: Id<Self>,
	pub network: String,
	pub asset_id: String,
	pub symbol: Option<String>,
	pub currency_code: String,
	pub unit_price: String,
	pub source: String,
	pub fetched_at: Timestamp,
	pub expires_at: Timestamp,
}

/// Watch-only blockchain wallet linked to a tracking account.
#[table(
	name = "wallet",
	unique(entity_id, network, address),
	index(address)
)]
#[derive(Clone)]
pub struct Wallet {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(unique, on_delete = cascade)]
	pub account_id: Id<Account>,
	pub network: String,
	pub address: String,
	pub scan_networks: Option<Json<Vec<String>>>,
	#[db(secret)]
	pub descriptor_ciphertext: Option<String>,
	pub descriptor_nonce: Option<String>,
	pub label: Option<String>,
	pub last_signature: Option<String>,
	#[db(default = "pending")]
	pub sync_status: String,
	pub last_synced_at: Option<Timestamp>,
	pub last_sync_error: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Token / coin balance held in a watch-only wallet.
#[table(
	name = "wallet_holding",
	unique(wallet_id, network, asset_id, position),
	index(network, asset_id)
)]
#[derive(Clone)]
pub struct WalletHolding {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub wallet_id: Id<Wallet>,
	pub network: String,
	pub asset_id: String,
	#[db(default = "available")]
	pub position: String,
	pub symbol: Option<String>,
	pub name: Option<String>,
	pub token_program: Option<String>,
	pub decimals: i32,
	pub quantity_raw: String,
	#[db(default = false)]
	pub is_nft: bool,
	#[db(default = "clean")]
	pub spam_verdict: String,
	pub price_currency_code: Option<String>,
	pub unit_price: Option<String>,
	pub value_minor: Option<i64>,
	pub price_source: Option<String>,
	#[db(default = "unpriced")]
	pub price_quality: String,
	pub price_confidence: Option<String>,
	pub price_as_of: Option<Timestamp>,
	pub cost_basis_minor: Option<i64>,
	pub realized_pnl_minor: Option<i64>,
	pub pnl_as_of: Option<Timestamp>,
	pub metadata_json: Option<String>,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Per-network sync cursor and error state for multi-chain wallets.
#[table(
	name = "wallet_network_state",
	unique(wallet_id, network)
)]
#[derive(Clone)]
pub struct WalletNetworkState {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub wallet_id: Id<Wallet>,
	pub network: String,
	pub last_read_at: Option<Timestamp>,
	pub last_error: Option<String>,
	pub history_cursor: Option<String>,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Hourly rate-limit window for wallet preview lookups.
#[table(name = "wallet_preview_rate_window", on_account_merge = custom)]
#[derive(Clone)]
pub struct WalletPreviewRateWindow {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub window_start: Timestamp,
	pub request_count: i32,
}

/// Indexed on-chain transaction for a wallet.
#[table(
	name = "wallet_transaction",
	unique(wallet_id, network, signature),
	index(wallet_id, occurred_at)
)]
#[derive(Clone)]
pub struct WalletTransaction {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub wallet_id: Id<Wallet>,
	pub network: String,
	pub signature: String,
	pub slot: i64,
	pub occurred_at: Option<Timestamp>,
	pub description: String,
	pub tx_type: String,
	pub source: String,
	pub interpretation_confidence: Option<String>,
	pub programs_json: Option<String>,
	pub native_transfers_json: Option<String>,
	pub token_transfers_json: Option<String>,
	pub pnl_currency_code: Option<String>,
	pub cost_basis_minor: Option<i64>,
	pub proceeds_minor: Option<i64>,
	pub realized_pnl_minor: Option<i64>,
	pub category: Option<String>,
	pub tags: Option<Json<Vec<String>>>,
	pub memo: Option<String>,
	pub raw_json: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}
