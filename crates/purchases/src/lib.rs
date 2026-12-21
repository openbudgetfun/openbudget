//! App Store and Google Play subscriptions for the phone apps.
//!
//! The native side wraps RevenueCat's SDK, which talks to the store and tells
//! RevenueCat about each purchase; RevenueCat then calls OpenBudget's server,
//! which records the plan. So this plugin never decides whether a person has
//! a plan: it opens the store's own purchase sheet and restores purchases,
//! and the app reads the plan from the server afterwards.
//!
//! Every method takes and answers one small JSON document, so the Swift and
//! Kotlin handlers stay short and the wire can be read in a review:
//!
//! | Method | Request | Answer |
//! | --- | --- | --- |
//! | 0 `status` | `{}` | `{"canPay": bool}` |
//! | 1 `configure` | `{"apiKey", "appUserId"}` | `{}` |
//! | 2 `products` | `{"productIds": [..]}` | `{"products": [Product]}` |
//! | 3 `purchase` | `{"productId"}` | `Purchase` |
//! | 4 `restore` | `{}` | `Customer` |
//! | 5 `customer` | `{}` | `Customer` |
//! | 6 `reconcile` | `{"appUserId", "expectedAttempt"?}` | [`Reconciliation`] |
//! | 7 `has_pending_purchases` | `{}` | `true` or `false` |
//!
//! A person closing the store sheet answers the bridge's `Cancelled`. A
//! store that refuses payments (parental controls, an unsupported country)
//! answers `PermissionDenied`. Nothing here carries a receipt, a payment
//! card or a store password: the store keeps those.

use serde::Deserialize;
use serde::Serialize;

mod reconciliation;
pub use reconciliation::Attempt;
pub use reconciliation::Reconciliation;
pub use reconciliation::reconcile;

/// The bridge name the Swift and Kotlin handlers register.
pub const PLUGIN: &str = "purchases";

/// Method ids, as the table above lists them.
pub mod method {
	pub const STATUS: u32 = 0;
	pub const CONFIGURE: u32 = 1;
	pub const PRODUCTS: u32 = 2;
	pub const PURCHASE: u32 = 3;
	pub const RESTORE: u32 = 4;
	pub const CUSTOMER: u32 = 5;
	pub const RECONCILE: u32 = 6;
	pub const HAS_PENDING_PURCHASES: u32 = 7;
}

/// The longest request any method accepts. Real ones are under 1 KiB.
pub const MAX_REQUEST_BYTES: usize = 4096;

/// Most products one read asks for; OpenBudget sells two plans.
pub const MAX_PRODUCTS: usize = 8;

/// Whether this device's store account may pay at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
	pub can_pay: bool,
}

/// Starts RevenueCat for the signed-in account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Configure {
	/// RevenueCat's public app key for this store.
	pub api_key: String,
	/// The OpenBudget account id. RevenueCat reports it back to the server
	/// as `app_user_id`, which is how a purchase reaches the account.
	pub app_user_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductsRequest {
	pub product_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseRequest {
	pub product_id: String,
}

/// A subscription as the store sells it here: the store's own price, in the
/// store account's currency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Product {
	/// The id the store and the server's product list use. On Google Play a
	/// subscription may answer `product:base-plan`; [`Product::matches`]
	/// compares the product part.
	pub id: String,
	/// The price in millionths of the currency unit, as both stores report
	/// it. Never a float.
	pub price_micros: i64,
	/// ISO 4217.
	pub currency_code: String,
	/// The store's own words for the price, such as "£19.99".
	pub price_text: String,
	/// ISO 8601 duration of one period, such as `P1M`, when the store says.
	#[serde(default)]
	pub period: Option<String>,
}

impl Product {
	/// Whether this is the store product `product_id`, ignoring a Google Play
	/// base plan suffix.
	#[must_use]
	pub fn matches(&self, product_id: &str) -> bool {
		self.id == product_id
			|| self
				.id
				.split_once(':')
				.is_some_and(|(product, _)| product == product_id)
	}

	/// The price in minor units of its currency (`decimals` places), rounded
	/// half away from zero. `None` when it does not fit.
	#[must_use]
	pub fn price_minor(&self, decimals: u8) -> Option<i64> {
		let scale = 10_i128.checked_pow(6_u32.checked_sub(u32::from(decimals))?)?;
		let micros = i128::from(self.price_micros);
		let half = scale / 2;
		let rounded = if micros >= 0 {
			(micros + half) / scale
		} else {
			(micros - half) / scale
		};
		i64::try_from(rounded).ok()
	}
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Products {
	pub products: Vec<Product>,
}

/// What the store says this account owns now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Customer {
	/// Product ids of subscriptions the store reports active.
	#[serde(default)]
	pub active_products: Vec<String>,
	/// The store's own page to change or cancel, when it gives one.
	#[serde(default)]
	pub management_url: Option<String>,
}

/// How a purchase ended, short of an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
	/// The store took payment.
	Purchased,
	/// The store is waiting on someone else, such as Ask to Buy or a pending
	/// payment method; the plan arrives when they approve.
	Pending,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
	pub outcome: Outcome,
	#[serde(default)]
	pub customer: Customer,
}

/// Why a store step did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
	/// This build or platform has no store plugin.
	#[error("store purchases are unavailable here")]
	Unavailable,
	/// The person closed the store's sheet.
	#[error("the purchase was cancelled")]
	Cancelled,
	/// The store account may not pay (parental controls, country, policy).
	#[error("this store account cannot make payments")]
	NotAllowed,
	/// Another store step is running.
	#[error("another store step is running")]
	Busy,
	/// The request did not fit the contract.
	#[error("the store request was not valid")]
	Invalid,
	/// The store or RevenueCat failed.
	#[error("the store did not finish")]
	Store,
}

/// Encodes a request, refusing one larger than [`MAX_REQUEST_BYTES`].
///
/// # Errors
///
/// [`Error::Invalid`] when it cannot be encoded or is too large.
pub fn encode<T: Serialize>(request: &T) -> Result<Vec<u8>, Error> {
	let bytes = serde_json::to_vec(request).map_err(|_| Error::Invalid)?;
	if bytes.len() > MAX_REQUEST_BYTES {
		return Err(Error::Invalid);
	}
	Ok(bytes)
}

/// Decodes an answer.
///
/// # Errors
///
/// [`Error::Store`] when the host answered something else.
pub fn decode<T: for<'de> Deserialize<'de>>(reply: &[u8]) -> Result<T, Error> {
	serde_json::from_slice(reply).map_err(|_| Error::Store)
}

/// Whether the store account can pay.
///
/// # Errors
///
/// See [`Error`].
pub async fn status() -> Result<Status, Error> {
	decode(&host::call(method::STATUS, &encode(&serde_json::json!({}))?).await?)
}

/// Starts RevenueCat for `configure.app_user_id`. Calling it again with
/// another account switches the account first.
///
/// # Errors
///
/// See [`Error`].
pub async fn configure(configure: &Configure) -> Result<(), Error> {
	if configure.api_key.trim().is_empty() || configure.app_user_id.trim().is_empty() {
		return Err(Error::Invalid);
	}
	host::call(method::CONFIGURE, &encode(configure)?).await?;
	Ok(())
}

/// The store's own prices for `product_ids`. A product the store does not
/// sell here is left out.
///
/// # Errors
///
/// See [`Error`].
pub async fn products(product_ids: &[String]) -> Result<Vec<Product>, Error> {
	if product_ids.is_empty() || product_ids.len() > MAX_PRODUCTS {
		return Err(Error::Invalid);
	}
	let request = ProductsRequest {
		product_ids: product_ids.to_vec(),
	};
	let reply: Products = decode(&host::call(method::PRODUCTS, &encode(&request)?).await?)?;
	Ok(reply.products)
}

/// Opens the store's purchase sheet for `product_id`.
///
/// # Errors
///
/// [`Error::Cancelled`] when the person closes it, and see [`Error`].
pub async fn purchase(product_id: &str) -> Result<Purchase, Error> {
	let request = PurchaseRequest {
		product_id: product_id.to_owned(),
	};
	decode(&host::call(method::PURCHASE, &encode(&request)?).await?)
}

/// Asks the store for purchases this store account already owns, so
/// RevenueCat reports them to the server again.
///
/// # Errors
///
/// See [`Error`].
pub async fn restore() -> Result<Customer, Error> {
	decode(&host::call(method::RESTORE, &encode(&serde_json::json!({}))?).await?)
}

/// What the store says this account owns now.
///
/// # Errors
///
/// See [`Error`].
pub async fn customer() -> Result<Customer, Error> {
	decode(&host::call(method::CUSTOMER, &encode(&serde_json::json!({}))?).await?)
}

/// Checks all local purchase claims without configuring or contacting the store.
/// Only `Ok(false)` establishes absence at the time of this check.
///
/// # Errors
///
/// A busy, unsupported or unreadable host cannot establish absence.
pub async fn has_pending_purchases() -> Result<bool, Error> {
	claim_presence(&host::call(method::HAS_PENDING_PURCHASES, b"{}").await?)
}

fn claim_presence(reply: &[u8]) -> Result<bool, Error> {
	match reply {
		b"true" => Ok(true),
		b"false" => Ok(false),
		_ => Err(Error::Store),
	}
}

#[cfg(all(feature = "guest", target_arch = "wasm32"))]
mod host {
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;

	use super::Error;

	pub(super) async fn call(method: u32, payload: &[u8]) -> Result<Vec<u8>, Error> {
		let client = Client::new(super::PLUGIN).map_err(bridge_error)?;
		client
			.call(MethodId(method), payload)
			.map_err(bridge_error)?
			.await
			.map(|reply| reply.to_vec())
			.map_err(bridge_error)
	}

	fn bridge_error(error: leptoskit_bridge::Error) -> Error {
		use leptoskit_bridge::Error as BridgeError;

		match error {
			BridgeError::Unavailable => Error::Unavailable,
			BridgeError::Cancelled => Error::Cancelled,
			BridgeError::PermissionDenied => Error::NotAllowed,
			BridgeError::Busy => Error::Busy,
			BridgeError::InvalidArgument | BridgeError::TooLarge => Error::Invalid,
			_ => Error::Store,
		}
	}
}

#[cfg(not(all(feature = "guest", target_arch = "wasm32")))]
mod host {
	use super::Error;

	pub(super) async fn call(_: u32, _: &[u8]) -> Result<Vec<u8>, Error> {
		Err(Error::Unavailable)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn product(id: &str, micros: i64) -> Product {
		Product {
			id: id.into(),
			price_micros: micros,
			currency_code: "GBP".into(),
			price_text: "£19.99".into(),
			period: Some("P1M".into()),
		}
	}

	#[test]
	fn the_wire_is_camel_case_json() {
		let request = encode(&Configure {
			api_key: "appl_public".into(),
			app_user_id: "0193-account".into(),
		})
		.unwrap();
		assert_eq!(
			String::from_utf8(request).unwrap(),
			r#"{"apiKey":"appl_public","appUserId":"0193-account"}"#
		);
		let purchase: Purchase = decode(
			br#"{"outcome":"pending","customer":{"activeProducts":[],"managementUrl":null}}"#,
		)
		.unwrap();
		assert_eq!(purchase.outcome, Outcome::Pending);
		let products: Products = decode(
			br#"{"products":[{"id":"ob_plus:monthly","priceMicros":19990000,"currencyCode":"GBP","priceText":"GBP 19.99"}]}"#,
		)
		.unwrap();
		assert_eq!(products.products[0].period, None);
		assert_eq!(decode::<Customer>(b"not json"), Err(Error::Store));
	}

	#[test]
	fn a_request_larger_than_the_limit_is_refused() {
		let request = ProductsRequest {
			product_ids: vec!["x".repeat(MAX_REQUEST_BYTES)],
		};
		assert_eq!(encode(&request), Err(Error::Invalid));
	}

	#[test]
	fn prices_turn_into_minor_units_without_floats() {
		assert_eq!(product("a", 19_990_000).price_minor(2), Some(1999));
		assert_eq!(product("a", 19_995_000).price_minor(2), Some(2000));
		assert_eq!(product("a", 2_500_000_000).price_minor(0), Some(2500));
		assert_eq!(product("a", 1_234_567).price_minor(3), Some(1235));
		assert_eq!(product("a", 1).price_minor(7), None);
	}

	#[test]
	fn a_google_play_base_plan_matches_its_product() {
		assert!(product("ob_plus", 0).matches("ob_plus"));
		assert!(product("ob_plus:monthly", 0).matches("ob_plus"));
		assert!(!product("ob_plus_x:monthly", 0).matches("ob_plus"));
	}

	#[tokio::test]
	async fn only_an_explicit_boolean_reports_local_claim_presence() {
		assert_eq!(method::RECONCILE, 6);
		assert_eq!(method::HAS_PENDING_PURCHASES, 7);
		assert_eq!(claim_presence(b"true"), Ok(true));
		assert_eq!(claim_presence(b"false"), Ok(false));
		for reply in [
			"",
			"0",
			"null",
			"{}",
			"[]",
			r#""false""#,
			"false true",
			"false\n",
			r#"{"noClaim":{}}"#,
		] {
			assert_eq!(claim_presence(reply.as_bytes()), Err(Error::Store));
		}
		assert_eq!(has_pending_purchases().await, Err(Error::Unavailable));
		assert_eq!(host::call(8, b"{}").await, Err(Error::Unavailable));
	}

	#[tokio::test]
	async fn without_a_host_every_step_is_unavailable_and_bad_input_is_refused() {
		assert_eq!(status().await, Err(Error::Unavailable));
		assert_eq!(restore().await, Err(Error::Unavailable));
		assert_eq!(purchase("ob_plus").await, Err(Error::Unavailable));
		assert_eq!(products(&[]).await, Err(Error::Invalid));
		assert_eq!(
			configure(&Configure {
				api_key: " ".into(),
				app_user_id: "a".into()
			})
			.await,
			Err(Error::Invalid)
		);
	}
}
