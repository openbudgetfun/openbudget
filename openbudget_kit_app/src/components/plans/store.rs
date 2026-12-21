//! The phone stores, through the native `purchases` plugin.
//!
//! The plugin opens the store's own sheet; the plan itself arrives from the
//! server once RevenueCat reports the purchase. Tests replace the plugin
//! with [`Stub`], which records every step and answers what a test scripts.

mod recovery;

use std::sync::Arc;
use std::sync::Mutex;

use leptoskit::prelude::*;
use leptoskit::reactive::ArcRwSignal;
use openbudget_api::Offer;
use openbudget_api::Plan;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_plugin_purchases::Configure;
use openbudget_plugin_purchases::Customer;
use openbudget_plugin_purchases::Error;
use openbudget_plugin_purchases::Outcome;
use openbudget_plugin_purchases::Product;
use openbudget_plugin_purchases::Purchase;

use self::recovery::Pending;
pub(super) use self::recovery::check_status;
pub(super) use self::recovery::matches_plan;
use super::Action;
use super::Mode;
use super::Offering;
use super::Page;
use super::Platform;
use crate::admission;
use crate::routes::Navigation;
use crate::routes::Plans;
use crate::routes::Route;
use crate::services::session::Session;
use crate::services::session::SessionSlot;
use crate::services::tasks;

pub(super) struct Screen {
	navigation: Navigation,
	route: Plans,
	generation: u64,
	account: Option<String>,
	selection: Arc<()>,
}

impl Screen {
	pub(super) fn new(session: &Session, navigation: &Navigation, route: &Plans) -> Self {
		Self {
			navigation: navigation.clone(),
			route: route.clone(),
			generation: session.generation(),
			account: session.account_id(),
			selection: Arc::new(()),
		}
	}

	pub(super) fn current(&self, session: &Session) -> bool {
		self.generation == session.generation()
			&& self
				.account
				.as_ref()
				.is_some_and(|id| !id.trim().is_empty())
			&& session.account_id() == self.account
			&& self.navigation.current() == Route::Plans(self.route.clone())
	}

	pub(super) fn changed(&mut self) {
		self.selection = Arc::new(());
	}
}

/// Session-wide so leaving Plans cannot open a second sheet. Only the
/// operation state survives navigation, never store customer data.
#[derive(Clone, Default)]
struct Billing {
	phase: ArcRwSignal<Arc<Phase>>,
	pending: Arc<Mutex<Option<Pending>>>,
	// RevenueCat configuration changes the user of the shared native SDK.
	plugin: Arc<futures::lock::Mutex<()>>,
}

impl SessionSlot for Billing {
	fn on_sign_out(&self) {
		self.pending().take();
		self.phase.set(Arc::default());
	}

	fn on_accept(&self, _: bool, _: bool) {
		// Even signing back into the same account starts a new generation.
		self.on_sign_out();
	}
}

#[derive(Clone, Default)]
pub(super) enum Phase {
	#[default]
	Open,
	Busy(Action),
	Pending,
	Unconfirmed,
	AwaitingPlan,
}

impl Phase {
	const UNCONFIRMED: &str = "Store result unconfirmed. Check your subscriptions and plan status before making another purchase.";

	pub(super) fn running(&self) -> Option<Action> {
		match self {
			Self::Busy(action) => Some(*action),
			_ => None,
		}
	}

	pub(super) fn blocked(&self) -> Option<&'static str> {
		match self {
			Self::Open => None,
			Self::Busy(_) => Some(En.plan_busy()),
			Self::Pending => Some(En.plan_purchase_pending()),
			Self::Unconfirmed => Some(Self::UNCONFIRMED),
			Self::AwaitingPlan => {
				Some("Waiting for your plan to update. Check plan status without paying again.")
			}
		}
	}

	pub(super) fn recovery(&self) -> bool {
		matches!(self, Self::Pending | Self::Unconfirmed | Self::AwaitingPlan)
	}
}

pub(super) fn phase(session: &Session) -> Arc<Phase> {
	session.slot::<Billing>().phase.get()
}

#[cfg(any(test, feature = "ios", feature = "android"))]
pub(crate) fn has_unfinished_purchase(session: &Session) -> bool {
	let billing = session.slot::<Billing>();
	billing
		.phase
		.with_untracked(|p| !matches!(**p, Phase::Open))
		|| billing.pending().is_some()
		|| billing.plugin.try_lock().is_none()
}

pub(super) fn busy(session: &Session) -> bool {
	session
		.slot::<Billing>()
		.phase
		.with_untracked(|p| p.running().is_some())
}

struct Attempt {
	billing: Billing,
	ticket: Arc<Phase>,
	previous: Arc<Phase>,
	dispatched: bool,
}

impl Attempt {
	fn owns(&self) -> bool {
		self.billing
			.phase
			.with_untracked(|p| Arc::ptr_eq(p, &self.ticket))
	}

	fn finish(&self, next: Phase) {
		if self.owns() {
			// Explicit restore remains available during recovery. Its callback
			// cannot replace a purchase's guard or complete its permit.
			self.billing.phase.set(if self.previous.recovery() {
				Arc::new((*self.previous).clone())
			} else {
				Arc::new(next)
			});
		}
	}
}

impl Drop for Attempt {
	fn drop(&mut self) {
		// Dropping the future cannot undo a native sheet.
		self.finish(if self.dispatched {
			Phase::Unconfirmed
		} else {
			Phase::Open
		});
	}
}

enum Reply {
	Confirmed(&'static str),
	NothingToRestore,
	Pending,
	Unconfirmed,
}

impl Reply {
	fn purchased(product: &Product, purchase: Purchase) -> Self {
		let active = &purchase.customer.active_products;
		match purchase.outcome {
			Outcome::Pending => Self::Pending,
			Outcome::Purchased if active.iter().any(|id| product.matches(id)) => {
				Self::Confirmed(En.plan_purchased())
			}
			Outcome::Purchased => Self::Unconfirmed,
		}
	}

	fn restored(customer: Customer) -> Self {
		if customer.active_products.is_empty() {
			Self::NothingToRestore
		} else {
			Self::Confirmed(En.plan_restored())
		}
	}
}

#[derive(Clone)]
pub(super) struct Intent {
	session: Session,
	generation: u64,
	page: Page,
	platform: Platform,
	epoch: Arc<Phase>,
	selection: Arc<()>,
	plan: Plan,
	product: Option<Product>,
	offer: Offer,
}

impl Intent {
	pub(super) fn new(
		session: &Session,
		page: Page,
		product: Option<Product>,
		enabled: bool,
	) -> Option<Self> {
		if !enabled {
			return None;
		}
		let Offering::Ready(offer) = page.offering.get_untracked() else {
			return None;
		};
		Some(Self {
			session: session.clone(),
			generation: session.generation(),
			page,
			platform: super::platform(),
			epoch: phase(session),
			selection: page.phone?.with(|s| s.selection.clone()),
			plan: page.choice.get_untracked(),
			product,
			offer,
		})
	}

	fn valid(&self) -> bool {
		let page = self.page;
		if !page.current(&self.session)
			|| self.platform != super::platform()
			|| page.running.try_get_untracked() != Some(None)
			|| page.mode.try_get_untracked() != Some(Mode::Ready(None))
			|| page
				.offering
				.try_with_untracked(|o| matches!(o, Offering::Ready(v) if v == &self.offer))
				!= Some(true)
		{
			return false;
		}
		let Some(store @ Store::Ready(_)) = page.store.try_get_untracked() else {
			return false;
		};
		let Some(product) = &self.product else {
			// Restore applies to the account, even when this plan isn't sold.
			return true;
		};
		page.phone.is_some_and(|screen| {
			screen.try_with_untracked(|s| Arc::ptr_eq(&s.selection, &self.selection)) == Some(true)
		}) && page.choice.try_get_untracked() == Some(self.plan)
			&& (self.plan != Plan::Private || page.privacy.try_get_untracked() == Some(true))
			&& store.product(self.plan) == Some(product)
			&& self
				.offer
				.plan(self.plan)
				.and_then(|sold| sold.store_products.first())
				.is_some_and(|id| product.matches(id))
	}

	pub(super) fn start(&self) {
		let billing = self.session.slot::<Billing>();
		if !billing.phase.with_untracked(|p| {
			Arc::ptr_eq(p, &self.epoch)
				&& (matches!(**p, Phase::Open) || self.product.is_none() && p.recovery())
		}) || !self.valid()
		{
			return;
		}
		let action = if self.product.is_some() {
			Action::Purchase
		} else {
			Action::Restore
		};
		let ticket = Arc::new(Phase::Busy(action));
		billing.phase.set(ticket.clone());
		self.page.notice.set(None);
		self.page.problem.set(None);
		let intent = self.clone();
		let attempt = Attempt {
			billing,
			ticket,
			previous: self.epoch.clone(),
			dispatched: false,
		};
		tasks::spawn(intent.submit(attempt));
	}

	async fn submit(self, mut attempt: Attempt) {
		if !attempt.owns() || !self.valid() {
			return;
		}
		let admission = match admission::check() {
			None => Ok(admission::Permit::disabled()),
			Some(check) => check.await,
		};
		let Ok(permit) = admission else {
			if attempt.owns() && self.valid() {
				self.page.problem.try_set(Some(
					"Store not opened. Check for an app update or check your plan status.".into(),
				));
			}
			return;
		};
		let lock = attempt.billing.plugin.try_lock();
		if lock.is_none() || !attempt.owns() || !self.valid() {
			tasks::spawn(permit.settle());
			if attempt.owns() && self.page.current(&self.session) {
				self.page.problem.try_set(Some(
					"Store not opened. Review the current plan and store availability.".into(),
				));
			}
			return;
		}
		let (result, restore_permit) = match &self.product {
			Some(product) => {
				let Some(user) = self.session.account_id() else {
					tasks::spawn(permit.settle());
					return;
				};
				let available = recovery::peek(&user).await;
				if !attempt.owns() || !self.valid() {
					tasks::spawn(permit.settle());
					return;
				}
				if !matches!(available, Ok(None)) || attempt.billing.pending().is_some() {
					if let Ok(Some((id, _))) = available {
						attempt
							.billing
							.pending()
							.get_or_insert_with(|| Pending::inherited(id));
						attempt.finish(Phase::Pending);
					} else {
						self.page.problem.try_set(Some(recovery::UNVERIFIED.into()));
					}
					tasks::spawn(permit.settle());
					return;
				}
				*attempt.billing.pending() = Some(Pending::live(self.plan, permit));
				attempt.dispatched = true;
				let reply = purchase(&product.id).await;
				if attempt.owns()
					&& self.generation == self.session.generation()
					&& self.session.account_id().as_ref() == Some(&user)
					&& !matches!(reply, Err(Error::Cancelled | Error::NotAllowed))
				{
					// Capture the first local correlation before another view can
					// replace it. This peek never queries the store.
					if let Ok(Some((id, true))) = recovery::peek(&user).await
						&& attempt.owns() && let Some(pending) = attempt.billing.pending().as_mut()
					{
						pending.bind(id);
					}
				}
				(
					reply.map(|purchase| Reply::purchased(product, purchase)),
					None,
				)
			}
			None => {
				attempt.dispatched = true;
				(restore().await.map(Reply::restored), Some(permit))
			}
		};
		drop(lock);
		if !attempt.owns()
			|| self.generation != self.session.generation()
			|| !self.session.is_signed_in()
		{
			return;
		}
		let (next, message) = match result {
			Ok(Reply::Pending) => {
				attempt.finish(Phase::Pending);
				return;
			}
			Ok(Reply::Confirmed(message)) => (Phase::AwaitingPlan, message),
			Ok(Reply::NothingToRestore) => (Phase::Open, En.plan_restore_nothing()),
			Err(Error::Cancelled) => {
				let message = if self.product.is_some() {
					En.plan_purchase_cancelled()
				} else {
					"Restore cancelled."
				};
				(Phase::Open, message)
			}
			Err(Error::NotAllowed) => (Phase::Open, En.plan_store_cannot_pay()),
			// None of these proves that the store did nothing. Drop keeps
			// the guard and leaves the host's hold outstanding.
			Ok(Reply::Unconfirmed)
			| Err(Error::Store | Error::Unavailable | Error::Invalid | Error::Busy) => return,
		};
		let check_plan = matches!(next, Phase::AwaitingPlan);
		if let Some(permit) = restore_permit {
			tasks::spawn(permit.settle());
		} else {
			let mut pending = attempt.billing.pending();
			if let Some(payment) = pending.as_mut() {
				payment.complete();
			}
			if !check_plan {
				pending.take();
			}
		}
		attempt.finish(next);
		if self.page.current(&self.session) {
			self.page.notice.try_set(Some(message.into()));
			if check_plan {
				super::wait_for_plan(self.session, self.page);
			}
		}
	}
}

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

/// Starts the store for the signed-in account and reads prices for the plans
/// the server sells through it.
pub(super) async fn prepare(
	offer: &Offer,
	platform: Platform,
	session: &Session,
	page: Page,
) -> Store {
	let billing = session.slot::<Billing>();
	// Never queue configuration behind a sheet from a previous account.
	let Some(_lock) = billing.plugin.try_lock() else {
		return Store::NotSetUp;
	};
	if !page.current(session) {
		return Store::NotSetUp;
	}
	let (Some(api_key), Some(app_user_id)) = (key(offer, platform), session.account_id()) else {
		return Store::NotSetUp;
	};
	let wanted: Vec<(Plan, String)> = offer
		.plans
		.iter()
		.filter_map(|plan| Some((plan.plan()?, plan.store_products.first()?.clone())))
		.collect();
	if wanted.is_empty()
		|| api_key.trim().is_empty()
		|| wanted.iter().any(|(_, id)| id.trim().is_empty())
	{
		return Store::NotSetUp;
	}
	let configure = Configure {
		api_key: api_key.to_owned(),
		app_user_id,
	};
	if self::configure(&configure).await.is_err() || !page.current(session) {
		return Store::NotSetUp;
	}
	let epoch = phase(session);
	if matches!(*epoch, Phase::Open) {
		let claim = recovery::peek(&configure.app_user_id).await;
		if !page.current(session) || !Arc::ptr_eq(&epoch, &phase(session)) {
			return Store::NotSetUp;
		}
		if let Ok(Some((id, _))) = claim {
			billing
				.pending()
				.get_or_insert_with(|| Pending::inherited(id));
			billing.phase.set(Arc::new(Phase::Pending));
		}
	}
	match status().await {
		Ok(status) if status.can_pay && page.current(session) => {}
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
				let product = found.iter().find(|product| {
					product.matches(&id)
						&& product.price_micros > 0
						&& !product.currency_code.trim().is_empty()
				})?;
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
	pub(crate) static TEST_CALLBACK: std::cell::RefCell<Option<tokio::sync::oneshot::Receiver<()>>> = const { std::cell::RefCell::new(None) };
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
	pub claim: Result<Option<(u32, bool)>, Error>,
	pub purchase_claim: Option<(u32, bool)>,
	pub verified: Result<Option<u32>, Error>,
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
			claim: Ok(None),
			purchase_claim: None,
			verified: Ok(None),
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

#[cfg(test)]
async fn callback<T>(result: Result<T, Error>) -> Result<T, Error> {
	if let Some(wait) = TEST_CALLBACK.take() {
		wait.await.map_err(|_| Error::Store)?;
	}
	result
}

/// Opens the store's purchase sheet for `product_id`.
async fn purchase(product_id: &str) -> Result<Purchase, Error> {
	#[cfg(test)]
	return callback(scripted(|store| {
		store.calls.push(format!("purchase {product_id}"));
		store.claim = Ok(store.purchase_claim);
		store.purchase.clone()
	}))
	.await;
	#[cfg(not(test))]
	openbudget_plugin_purchases::purchase(product_id).await
}

/// Restores what this store account already bought.
async fn restore() -> Result<Customer, Error> {
	#[cfg(test)]
	return callback(scripted(|store| {
		store.calls.push("restore".into());
		store.restore.clone()
	}))
	.await;
	#[cfg(not(test))]
	openbudget_plugin_purchases::restore().await
}

/// The store's own page to change or cancel, when it gives one.
pub(super) async fn management_url(session: &Session, page: Page) -> Option<String> {
	// Legacy customer reads can consume a claim without returning its ID.
	// Use the general subscriptions page whenever evidence may be outstanding.
	let billing = session.slot::<Billing>();
	let _lock = billing.plugin.try_lock()?;
	if !page.current(session)
		|| !matches!(*phase(session), Phase::Open)
		|| billing.pending().is_some()
	{
		return None;
	}
	if recovery::peek(&session.account_id()?).await != Ok(None) || !page.current(session) {
		return None;
	}
	#[cfg(test)]
	let customer = scripted(|store| {
		store.calls.push("customer".into());
		Ok(store.customer.clone())
	});
	#[cfg(not(test))]
	let customer = openbudget_plugin_purchases::customer().await;
	customer.ok()?.management_url
}
