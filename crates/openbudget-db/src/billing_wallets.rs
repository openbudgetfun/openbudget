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
	/// When the provider created the last webhook event applied to this row.
	/// A delivery older than this one changes nothing.
	pub provider_event_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// One billing provider webhook event that has been applied. A redelivery of
/// the same event id is acknowledged without being applied again.
#[table(name = "billing_event", unique(provider, event_id))]
#[derive(Clone)]
pub struct BillingEvent {
	pub id: Id<Self>,
	pub provider: String,
	pub event_id: String,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// A Stripe Checkout session this server created, binding the session to the
/// account that started it and that account's Stripe customer.
#[table(name = "stripe_checkout", index(user_id))]
#[derive(Clone)]
pub struct StripeCheckout {
	pub id: Id<Self>,
	#[db(unique)]
	pub session_id: String,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub customer_id: String,
	pub plan_id: String,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// One Solana subscription period's charge, reserved before any transfer is
/// signed. `(subscription_address, period_start)` is charged at most once, and
/// `open_key` (the subscription address while a charge is unresolved) allows
/// one unresolved charge per subscription. The signed transaction is stored
/// before it is submitted so an uncertain outcome is looked up, never
/// replaced by a fresh transfer.
#[table(
	name = "solana_billing_payment",
	unique(subscription_address, period_start),
	index(user_id),
	index(status)
)]
#[derive(Clone)]
pub struct SolanaBillingPayment {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// `first` (the subscription's opening charge) or `renewal`.
	pub kind: String,
	pub subscription_address: String,
	pub subscriber_address: String,
	pub period_start: Timestamp,
	pub period_end: Timestamp,
	/// `reserved`, `submitted`, `confirmed` or `failed`.
	pub status: String,
	#[db(unique)]
	pub open_key: Option<String>,
	pub signature: Option<String>,
	pub transaction_base64: Option<String>,
	pub last_valid_block_height: Option<i64>,
	pub lease_holder: Option<String>,
	pub lease_until: Option<Timestamp>,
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
