//! Read-only blockchain wallets: what an address holds, watching it as an
//! off-budget crypto account, reading it again on a cadence, and letting it
//! go.
//!
//! A wallet is never a key. The address parser refuses private keys,
//! recovery phrases and extended private keys before anything is stored,
//! logged or sent, and price services only ever see asset ids. A chain
//! whose reader or settings are missing fails closed: nothing is written
//! and no balance is made up.

pub mod address;
pub mod bitcoin;
mod chain_json;
pub mod decimal;
pub mod http;
pub mod interpreter;
pub mod jupiter;
pub mod magic_eden;
pub mod math;
pub mod network;
pub mod prices;
pub mod provider;
pub mod refresh;
pub mod service;
pub mod solana;
pub mod spam;
pub mod vendor;
pub mod xrpl;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::Response;
use chrono::DateTime;
use chrono::Utc;
use serde_json::Value;
use serde_json::json;
pub use service::Caller;
pub use service::Wallets;

use crate::BackendState;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::parse_id;

/// The time source every wallet rule reads, so tests can move it.
pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

/// Reads one server setting by its SCREAMING_SNAKE name.
pub type Settings = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Where wallet log lines go. Lines never carry an address, key or URL.
pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// The error a chain reader's failure becomes. Its code keeps the earlier
/// server's exception name, which the clients match on.
pub fn provider_error(message: impl Into<String>) -> ApiError {
	ApiError {
		status: StatusCode::SERVICE_UNAVAILABLE,
		code: "WalletProviderException",
		message: message.into(),
		reason: None,
		details: None,
	}
}

/// The error a preview past the hourly allowance becomes.
pub fn preview_rate_limited() -> ApiError {
	ApiError {
		status: StatusCode::TOO_MANY_REQUESTS,
		code: "WalletPreviewRateLimitedException",
		message: "Too many wallet previews. Try again in a little while.".into(),
		reason: None,
		details: None,
	}
}

fn text<'a>(args: &'a Value, field: &str) -> Result<&'a str, ApiError> {
	args.get(field)
		.and_then(Value::as_str)
		.ok_or_else(|| ApiError::validation(format!("{field} is required.")))
}

fn optional_text(args: &Value, field: &str) -> Result<Option<String>, ApiError> {
	match args.get(field) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::String(value)) => Ok(Some(value.clone())),
		Some(_) => Err(ApiError::validation(format!("{field} must be text."))),
	}
}

fn network_arg(value: Option<&Value>, field: &str) -> Result<network::Network, ApiError> {
	value
		.and_then(Value::as_str)
		.and_then(network::Network::from_name)
		.ok_or_else(|| ApiError::validation(format!("{field} is not a known wallet network.")))
}

fn networks_arg(args: &Value, field: &str) -> Result<Option<Vec<network::Network>>, ApiError> {
	match args.get(field) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::Array(items)) => {
			items
				.iter()
				.map(|item| network_arg(Some(item), field))
				.collect::<Result<Vec<_>, _>>()
				.map(Some)
		}
		Some(_) => {
			Err(ApiError::validation(format!(
				"{field} must be a list of networks."
			)))
		}
	}
}

fn tags_arg(args: &Value) -> Result<Option<Vec<String>>, ApiError> {
	match args.get("tags") {
		None | Some(Value::Null) => Ok(None),
		Some(Value::Array(items)) => {
			items
				.iter()
				.map(|item| {
					item.as_str()
						.map(str::to_owned)
						.ok_or_else(|| ApiError::validation("tags must be a list of text."))
				})
				.collect::<Result<Vec<_>, _>>()
				.map(Some)
		}
		Some(_) => Err(ApiError::validation("tags must be a list of text.")),
	}
}

/// Serves the `wallet/*` RPCs.
///
/// # Errors
///
/// The [`ApiError`] of the failed rule: authentication, access, validation,
/// a missing reader (`WalletProviderException`) or the preview allowance.
pub async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let format = WireFormat::negotiate(headers);
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	let wallets = Wallets::new(state.clone());
	let caller = Caller::User(user);
	let value = match method {
		"connect" => {
			let entity_id = parse_id(text(&args, "entityId")?, "entityId")?;
			let network = network_arg(args.get("network"), "network")?;
			let address = text(&args, "address")?;
			let wallet = wallets
				.connect(
					caller,
					entity_id,
					network,
					address,
					optional_text(&args, "label")?.as_deref(),
					optional_text(&args, "accountName")?.as_deref(),
					networks_arg(&args, "scanNetworks")?,
				)
				.await?;
			service::wallet_json(&wallet)
		}
		"preview" => {
			let entity_id = parse_id(text(&args, "entityId")?, "entityId")?;
			let address = text(&args, "address")?;
			serde_json::to_value(wallets.preview(user, entity_id, address).await?)
				.map_err(|error| ApiError::internal(error.to_string()))?
		}
		"supportedNetworks" => {
			json!(
				wallets
					.supported_networks()
					.into_iter()
					.map(network::Network::name)
					.collect::<Vec<_>>()
			)
		}
		"setScanNetworks" => {
			let wallet_id = parse_id(text(&args, "walletId")?, "walletId")?;
			let networks = networks_arg(&args, "networks")?;
			service::wallet_json(
				&wallets
					.set_scan_networks(caller, wallet_id, networks)
					.await?,
			)
		}
		"listNetworkStates" => {
			let wallet_id = parse_id(text(&args, "walletId")?, "walletId")?;
			Value::Array(
				wallets
					.list_network_states(caller, wallet_id)
					.await?
					.iter()
					.map(service::network_state_json)
					.collect(),
			)
		}
		"list" => {
			let entity_id = parse_id(text(&args, "entityId")?, "entityId")?;
			Value::Array(
				wallets
					.list(caller, entity_id)
					.await?
					.iter()
					.map(service::wallet_json)
					.collect(),
			)
		}
		"getForAccount" => {
			let account_id = parse_id(text(&args, "accountId")?, "accountId")?;
			wallets
				.get_for_account(caller, account_id)
				.await?
				.as_ref()
				.map_or(Value::Null, service::wallet_json)
		}
		"sync" => {
			let wallet_id = parse_id(text(&args, "walletId")?, "walletId")?;
			serde_json::to_value(wallets.sync(caller, wallet_id, false).await?)
				.map_err(|error| ApiError::internal(error.to_string()))?
		}
		"listHoldings" => {
			let wallet_id = parse_id(text(&args, "walletId")?, "walletId")?;
			Value::Array(
				wallets
					.list_holdings(caller, wallet_id)
					.await?
					.iter()
					.map(service::holding_json)
					.collect(),
			)
		}
		"setHoldingVerdict" => {
			let holding_id = parse_id(text(&args, "walletHoldingId")?, "walletHoldingId")?;
			let verdict = optional_text(&args, "verdict")?;
			service::holding_json(
				&wallets
					.set_holding_verdict(caller, holding_id, verdict.as_deref())
					.await?,
			)
		}
		"listTransactions" => {
			let wallet_id = parse_id(text(&args, "walletId")?, "walletId")?;
			let before = match optional_text(&args, "before")? {
				Some(raw) => Some(crate::api::budget::parse_timestamp(&raw)?),
				None => None,
			};
			let before_id = optional_text(&args, "beforeId")?
				.map(|id| parse_id(&id, "beforeId"))
				.transpose()?;
			let limit = match args.get("limit") {
				None | Some(Value::Null) => None,
				Some(value) => {
					Some(
						value
							.as_i64()
							.ok_or_else(|| ApiError::validation("limit must be a whole number."))?,
					)
				}
			};
			Value::Array(
				wallets
					.transaction_page(caller, wallet_id, before, before_id, limit)
					.await?
					.iter()
					.map(service::transaction_json)
					.collect(),
			)
		}
		"listTaxYearSummaries" => {
			let wallet_id = parse_id(text(&args, "walletId")?, "walletId")?;
			serde_json::to_value(wallets.list_tax_year_summaries(caller, wallet_id).await?)
				.map_err(|error| ApiError::internal(error.to_string()))?
		}
		"updateTransactionMetadata" => {
			let transaction_id =
				parse_id(text(&args, "walletTransactionId")?, "walletTransactionId")?;
			service::transaction_json(
				&wallets
					.update_transaction_metadata(
						caller,
						transaction_id,
						optional_text(&args, "category")?,
						tags_arg(&args)?,
						optional_text(&args, "memo")?,
					)
					.await?,
			)
		}
		"disconnect" => {
			let wallet_id = parse_id(text(&args, "walletId")?, "walletId")?;
			let delete_account = args
				.get("deleteAccount")
				.and_then(Value::as_bool)
				.unwrap_or(false);
			wallets
				.disconnect(caller, wallet_id, delete_account)
				.await?;
			Value::Null
		}
		_ => {
			return Err(ApiError::not_found(format!(
				"Unknown endpoint: /wallet/{method}"
			)));
		}
	};
	Ok(encode_response(format, &value))
}

/// Routes outside the RPC surface. Wallets have none.
pub fn router<S: Clone + Send + Sync + 'static>(_state: BackendState) -> Router<S> {
	Router::new()
}

/// Starts the hourly wallet refresh. See [`crate::background::spawn`].
///
/// Each run reads the wallets that are due (every 24 hours on the free
/// plan) and revalues the rest from one price sweep. A chain whose settings
/// are missing fails closed inside the run and changes nothing.
pub fn spawn_background(state: &BackendState) {
	let wallets = Wallets::new(state.clone());
	crate::background::start(
		state,
		crate::background::Job::new(
			"wallet-refresh",
			Duration::from_secs(60 * 60),
			Duration::from_secs(30 * 60),
			move |_state, _now| {
				let wallets = wallets.clone();
				async move {
				let report = refresh::run(&wallets).await;
				(wallets.log)(&format!(
					"wallet.refresh reads={} revaluations={} processed={} skipped={}",
					report.reads, report.revaluations, report.processed, report.skipped
				));
				Ok(crate::background::Report::default())
				}
			},
		),
	);
}
