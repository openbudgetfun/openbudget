//! The phone stores, through the native `purchases` plugin.
//!
//! The plugin opens the store's own sheet; the plan itself arrives from the
//! server once RevenueCat reports the purchase. Tests replace the plugin
//! with [`Stub`], which records every step and answers what a test scripts.

use openbudget_api::Offer;
use openbudget_api::Plan;
use openbudget_plugin_purchases::Configure;
use openbudget_plugin_purchases::Customer;
use openbudget_plugin_purchases::Error;
use openbudget_plugin_purchases::Product;
use openbudget_plugin_purchases::Purchase;

use super::Platform;

/// What the store can do on this phone for this server.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Store {
	/// Not a phone, or the page has not asked yet.
	Idle,
	/// Reading the store's prices.
	Loading,
	/// The server would not record a store purchase, or this build has no
	/// store plugin.
	NotSetUp,
	/// The store account may not pay.
	CannotPay,
	/// The store's products for each plan, as the store prices them here.
	Ready(Vec<(Plan, Product)>),
}

impl Store {
	/// The store's product for `plan`, when it sells it here.
	pub(crate) fn product(&self, plan: Plan) -> Option<&Product> {
		match self {
			Self::Ready(products) => products
				.iter()
				.find(|(sold, _)| *sold == plan)
				.map(|(_, product)| product),
			_ => None,
		}
	}
}

/// The store's public key for this phone, when the server records its
/// purchases.
pub(crate) fn key(offer: &Offer, platform: Platform) -> Option<&str> {
	match platform {
		Platform::Ios => offer.store.apple_api_key.as_deref(),
		Platform::Android => offer.store.google_api_key.as_deref(),
		Platform::Web | Platform::Desktop => None,
	}
}

/// Starts the store for `account_id` and reads its prices for the plans
/// the server sells through it.
pub(crate) async fn prepare(offer: &Offer, platform: Platform, account_id: Option<String>) -> Store {
	let (Some(api_key), Some(app_user_id)) = (key(offer, platform), account_id) else {
		return Store::NotSetUp;
	};
	let wanted: Vec<(Plan, String)> = offer
		.plans
		.iter()
		.filter_map(|plan| Some((plan.plan()?, plan.store_products.first()?.clone())))
		.collect();
	if wanted.is_empty() {
		return Store::NotSetUp;
	}
	let configure = Configure {
		api_key: api_key.to_owned(),
		app_user_id,
	};
	if self::configure(&configure).await.is_err() {
		return Store::NotSetUp;
	}
	match status().await {
		Ok(status) if status.can_pay => {}
		Ok(_) | Err(Error::NotAllowed) => return Store::CannotPay,
		Err(_) => return Store::NotSetUp,
	}
	let ids: Vec<String> = wanted.iter().map(|(_, id)| id.clone()).collect();
	let Ok(found) = products(&ids).await else {
		return Store::NotSetUp;
	};
	Store::Ready(
		wanted
			.into_iter()
			.filter_map(|(plan, id)| {
				let product = found.iter().find(|product| product.matches(&id))?;
				Some((plan, product.clone()))
			})
			.collect(),
	)
}

#[cfg(test)]
thread_local! {
	/// The store the tests script; `None` answers as a build without the
	/// plugin does.
	pub(crate) static TEST_STORE: std::cell::RefCell<Option<Stub>> = const { std::cell::RefCell::new(None) };
}

/// A scripted store for tests.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct Stub {
	/// Every step, in order, such as `configure appl_x test-user`.
	pub calls: Vec<String>,
	pub can_pay: bool,
	pub products: Vec<Product>,
	pub purchase: Result<Purchase, Error>,
	pub restore: Result<Customer, Error>,
	pub customer: Customer,
}

#[cfg(test)]
impl Default for Stub {
	fn default() -> Self {
		Self {
			calls: Vec::new(),
			can_pay: true,
			products: Vec::new(),
			purchase: Err(Error::Store),
			restore: Ok(Customer::default()),
			customer: Customer::default(),
		}
	}
}

/// Runs `step` against the scripted store; a test without one answers as a
/// build without the plugin does.
#[cfg(test)]
fn scripted<T>(step: impl FnOnce(&mut Stub) -> Result<T, Error>) -> Result<T, Error> {
	TEST_STORE.with_borrow_mut(|store| store.as_mut().map_or(Err(Error::Unavailable), step))
}

async fn configure(configure: &Configure) -> Result<(), Error> {
	#[cfg(test)]
	return scripted(|store| {
		store.calls.push(format!(
			"configure {} {}",
			configure.api_key, configure.app_user_id
		));
		Ok(())
	});
	#[cfg(not(test))]
	openbudget_plugin_purchases::configure(configure).await
}

async fn status() -> Result<openbudget_plugin_purchases::Status, Error> {
	#[cfg(test)]
	return scripted(|store| {
		store.calls.push("status".into());
		Ok(openbudget_plugin_purchases::Status {
			can_pay: store.can_pay,
		})
	});
	#[cfg(not(test))]
	openbudget_plugin_purchases::status().await
}

async fn products(ids: &[String]) -> Result<Vec<Product>, Error> {
	#[cfg(test)]
	return scripted(|store| {
		store.calls.push(format!("products {}", ids.join(",")));
		Ok(store.products.clone())
	});
	#[cfg(not(test))]
	openbudget_plugin_purchases::products(ids).await
}

/// Opens the store's purchase sheet for `product_id`.
pub(crate) async fn purchase(product_id: &str) -> Result<Purchase, Error> {
	#[cfg(test)]
	return scripted(|store| {
		store.calls.push(format!("purchase {product_id}"));
		store.purchase.clone()
	});
	#[cfg(not(test))]
	openbudget_plugin_purchases::purchase(product_id).await
}

/// Restores what this store account already bought.
pub(crate) async fn restore() -> Result<Customer, Error> {
	#[cfg(test)]
	return scripted(|store| {
		store.calls.push("restore".into());
		store.restore.clone()
	});
	#[cfg(not(test))]
	openbudget_plugin_purchases::restore().await
}

/// The store's own page to change or cancel, when it gives one.
pub(crate) async fn management_url() -> Option<String> {
	#[cfg(test)]
	let customer = scripted(|store| {
		store.calls.push("customer".into());
		Ok(store.customer.clone())
	});
	#[cfg(not(test))]
	let customer = openbudget_plugin_purchases::customer().await;
	customer.ok()?.management_url
}
