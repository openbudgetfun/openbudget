//! OpenBudget Plus: the plan a person holds and how it renews, or the plans
//! this server sells and the ways to pay for them here.
//!
//! Everything sold, and every price, comes from the server's offer
//! (`billing/getOffer`): the page offers a way to pay only when the server
//! says it can take that payment and record it. A plan is never granted by
//! the page: after a checkout, a store purchase or a wallet payment the page
//! reads the plan from the server again, a few times, because the provider's
//! notice to the server can land after the person is back.
//!
//! The ways to pay follow the stores' rules, as the earlier app did: on a
//! phone only the App Store or Google Play, never a card, USDC or a link to
//! them; the web offers a card or USDC; desktop apps offer a card. Private is
//! offered only once the server reports privacy mode available.
//!
//! Checkout comes back to this page as `…/more/plans?checkout=success` (or
//! `cancelled`), on the web and through a deep link. That address is never
//! taken as proof of payment.

mod store;
pub(crate) mod wallet;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Entitlement;
use openbudget_api::EntitlementSource;
use openbudget_api::EntitlementStatus;
use openbudget_api::Error;
use openbudget_api::Offer;
use openbudget_api::Plan;
use openbudget_api::PlanOffer;
use openbudget_api::ServerException;
use openbudget_messages::En;
use openbudget_messages::Messages;

use self::store::Store;
#[cfg(test)]
pub(crate) use self::store::Stub;
#[cfg(test)]
pub(crate) use self::store::TEST_CALLBACK;
#[cfg(test)]
pub(crate) use self::store::TEST_STORE;
#[cfg(any(test, phone_rollout))]
pub(crate) use self::store::has_unfinished_purchase;
use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::nest::brand_mark;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Plans;
use crate::services::session;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

/// Where the app runs, which decides the ways to pay it may offer.
/// A build constructs only its own platform, so the others look unused.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
	Ios,
	Android,
	Web,
	Desktop,
}

impl Platform {
	fn phone(self) -> bool {
		matches!(self, Self::Ios | Self::Android)
	}
}

/// One way to pay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rail {
	Card,
	Store,
	Solana,
}

/// The ways a platform may offer, in the order the page shows them.
/// Store purchases never appear beside a card or USDC.
pub(crate) fn rails_for(platform: Platform) -> &'static [Rail] {
	match platform {
		Platform::Ios | Platform::Android => &[Rail::Store],
		Platform::Web => &[Rail::Card, Rail::Solana],
		Platform::Desktop => &[Rail::Card],
	}
}

#[cfg(test)]
thread_local! {
	/// The platform the tests pin; the web unless a test sets another.
	pub(crate) static TEST_PLATFORM: std::cell::Cell<Platform> = const { std::cell::Cell::new(Platform::Web) };
}

#[allow(clippy::needless_return)]
fn platform() -> Platform {
	#[cfg(test)]
	return TEST_PLATFORM.get();
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return Platform::Web;
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web")), feature = "ios"))]
	return Platform::Ios;
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "web")),
		not(feature = "ios"),
		feature = "android"
	))]
	return Platform::Android;
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "web")),
		not(feature = "ios"),
		not(feature = "android")
	))]
	return Platform::Desktop;
}

/// The web app's origin, where Stripe sends the person back: this page's
/// own on the web, and the deployment's for a desktop build.
#[allow(clippy::needless_return)]
fn web_origin() -> String {
	#[cfg(test)]
	return "https://app.openbudget.test".into();
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return web_sys::window()
		.and_then(|window| window.location().origin().ok())
		.unwrap_or_else(|| openbudget_api::PRODUCTION_API_ORIGIN.into());
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
	return option_env!("OPENBUDGET_KIT_URL")
		.map(str::trim)
		.filter(|url| !url.is_empty())
		.unwrap_or(openbudget_api::PRODUCTION_API_ORIGIN)
		.trim_end_matches('/')
		.to_owned();
}

/// What checkout says when it sends the person back.
pub(crate) const CHECKOUT_SUCCESS: &str = "success";
pub(crate) const CHECKOUT_CANCELLED: &str = "cancelled";

/// This page on the web app, where checkout and the portal return.
fn page_url(entity_id: &str, checkout: Option<&str>) -> String {
	let base = format!("{}/budgets/{entity_id}/more/plans", web_origin());
	match checkout {
		Some(checkout) => format!("{base}?checkout={checkout}"),
		None => base,
	}
}

/// The store's own subscriptions page, where a store plan is changed.
fn store_management_url(source: EntitlementSource) -> Option<&'static str> {
	match source {
		EntitlementSource::AppStore => Some("https://apps.apple.com/account/subscriptions"),
		EntitlementSource::PlayStore => Some("https://play.google.com/store/account/subscriptions"),
		_ => None,
	}
}

/// How many times the page reads the plan after a payment, and how long it
/// waits before each read.
const POLL_READS: usize = 5;
const POLL_WAIT_MS: u32 = 2000;

#[derive(Clone, Debug, PartialEq)]
enum Mode {
	Loading,
	Failed,
	Ready(Option<Entitlement>),
}

/// The server's offer. A failed read sells nothing.
#[derive(Clone, Debug, PartialEq)]
enum Offering {
	Loading,
	Failed,
	Ready(Offer),
}

/// The step that is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
	Load,
	Checkout,
	Manage,
	Refresh,
	Purchase,
	Restore,
	Usdc,
	Checking,
}

#[derive(Clone, Copy)]
struct Page {
	phone: Option<RwSignal<store::Screen>>,
	mode: RwSignal<Mode>,
	offering: RwSignal<Offering>,
	/// Whether the server reports privacy mode available, which Private needs.
	privacy: RwSignal<bool>,
	store: RwSignal<Store>,
	choice: RwSignal<Plan>,
	running: RwSignal<Option<Action>>,
	/// The Solana wallets in this browser, by name.
	wallets: RwSignal<Vec<String>>,
	/// The step waiting for the person to choose one of several wallets.
	picking: RwSignal<Option<Approval>>,
	problem: RwSignal<Option<String>>,
	notice: RwSignal<Option<String>>,
}

/// What a wallet is asked to approve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Approval {
	/// Start the plan, or keep one that was cancelled.
	Start,
	Cancel,
}

impl Page {
	fn current(self, session: &Session) -> bool {
		self.phone.is_none_or(|screen| {
			screen.try_with_untracked(|screen| screen.current(session)) == Some(true)
		})
	}
}

/// The Settings section that opens the page.
pub(crate) fn section(navigation: &Navigation, entity_id: &str) -> Element {
	let navigation = navigation.clone();
	let entity_id = entity_id.to_owned();
	View()
		.class("w-full gap-1")
		.child(calm::section_heading(&En.plan_section_heading()))
		.child(
			Text(En.plan_section_body())
				.class("text-sm")
				.class(TEXT_INK_2),
		)
		.child(
			calm::navigation_row(En.plan_title())
				.on_press(move || navigation.navigate(Plans::new(entity_id.clone()))),
		)
}

/// A gated feature's explanation, with the way to the plans. Show it where
/// the server refused with `EntitlementRequiredException`; the server is
/// what gates, never this panel.
#[allow(dead_code)]
pub(crate) fn needs_plan(navigation: &Navigation, entity_id: &str, why: &str) -> Element {
	let navigation = navigation.clone();
	let entity_id = entity_id.to_owned();
	View()
		.test_id("needs-plan")
		.class("w-full gap-2 rounded-lg px-3 py-3")
		.class(tone_class("bg", GRAPE.wash))
		.child(Heading(3, En.plan_needs_plan()).class(DISPLAY).class("text-base"))
		.child(note(why.to_owned()))
		.child(
			SketchButton(En.plan_see_plans())
				.class("self-start")
				.on_press(move || navigation.navigate(Plans::new(entity_id.clone()))),
		)
}

/// What to say when a step fails, without the server's own words.
fn failure(error: &SessionError) -> String {
	match error {
		SessionError::Request(Error::Server {
			exception: Some(ServerException::BillingRailUnavailable),
			..
		}) => En.plan_failure_unavailable().to_owned(),
		_ => En.plan_failure_failed().to_owned(),
	}
}

async fn read_plan(session: &Session) -> Result<Option<Entitlement>, SessionError> {
	if platform().phone() {
		// The shared display type discards userId. Validate the returned owner
		// before using this mobile read as evidence for an interrupted purchase.
		let owner = session.account_id().ok_or(SessionError::SignedOut)?;
		return session
			.request(move |client, token| {
				let owner = owner.clone();
				async move {
					let value: serde_json::Value = client
						.call(
							"billing",
							"getEntitlement",
							&serde_json::json!({}),
							Some(&token),
						)
						.await?;
					if !value.is_null()
						&& value.get("userId").and_then(serde_json::Value::as_str)
							!= Some(owner.as_str())
					{
						return Err(Error::InvalidPayload);
					}
					serde_json::from_value(value).map_err(|_| Error::InvalidPayload)
				}
			})
			.await;
	}
	session
		.request(|client, token| async move { client.entitlement(&token).await })
		.await
}

/// Reads the plan, then what the server sells and whether Private can be
/// sold, one after another. After a checkout comes back paid, it keeps
/// reading the plan for a little while.
fn load(session: Session, page: Page, returned: Option<String>) {
	if !page.current(&session) {
		return;
	}
	page.mode.set(Mode::Loading);
	page.running.set(Some(Action::Load));
	if platform() == Platform::Web {
		wallet::watch(move |names| {
			page.wallets.try_set(names);
		});
	}
	tasks::spawn(async move {
		if !page.current(&session) {
			return;
		}
		let held = match read_plan(&session).await {
			_ if !page.current(&session) => return,
			Ok(held) => held,
			Err(_) => {
				page.mode.try_set(Mode::Failed);
				page.running.try_set(None);
				return;
			}
		};
		let holds = held.is_some();
		page.mode.try_set(Mode::Ready(held));
		if !holds {
			read_offer(&session, page).await;
		}
		if !page.current(&session) {
			return;
		}
		page.running.try_set(None);
		if !holds && returned.as_deref() == Some(CHECKOUT_SUCCESS) {
			wait_for_plan(session, page);
		}
	});
}

async fn read_offer(session: &Session, page: Page) {
	if !page.current(session) {
		return;
	}
	page.offering.try_set(Offering::Loading);
	let offer = session
		.request(|client, token| async move { client.billing_offer(&token).await })
		.await;
	if !page.current(session) {
		return;
	}
	let Ok(offer) = offer else {
		page.offering.try_set(Offering::Failed);
		return;
	};
	// Privacy mode's own answer decides whether Private can be sold. A failed
	// read leaves it unavailable.
	let privacy = session
		.request(|client, token| async move { client.private_ai_status(&token).await })
		.await
		.is_ok_and(|status| status.available);
	if !page.current(session) {
		return;
	}
	page.privacy.try_set(privacy);
	let platform = platform();
	if platform.phone() {
		page.store.try_set(Store::Loading);
		page.offering.try_set(Offering::Ready(offer.clone()));
		let prepared = store::prepare(&offer, platform, session, page).await;
		if page.current(session)
			&& page.offering.try_get_untracked() == Some(Offering::Ready(offer))
		{
			page.store.try_set(prepared);
		}
	} else {
		page.offering.try_set(Offering::Ready(offer));
	}
}

/// Runs one step at a time; a second press while one runs does nothing.
fn run(page: Page, action: Action, step: impl Future<Output = Result<(), String>> + 'static) {
	if page.running.get_untracked().is_some() {
		return;
	}
	page.running.set(Some(action));
	page.problem.set(None);
	tasks::spawn(async move {
		let outcome = step.await;
		if page.running.try_get_untracked().is_none() {
			return;
		}
		page.running.set(None);
		if let Err(problem) = outcome {
			page.problem.set(Some(problem));
		}
	});
}

/// Reads the plan a few times, waiting between reads, until it arrives.
fn wait_for_plan(session: Session, page: Page) {
	run(page, Action::Checking, async move {
		for _ in 0..POLL_READS {
			crate::services::reader::wait(POLL_WAIT_MS).await;
			if !page.current(&session) {
				return Ok(());
			}
			let result = read_plan(&session).await;
			if !page.current(&session) {
				return Ok(());
			}
			if let Ok(Some(held)) = result {
				let notice = if page.phone.is_none() || store::matches_plan(&session, &held) {
					En.plan_now_active()
				} else {
					"Store purchase not confirmed. Check your subscriptions and plan status."
				};
				page.mode.try_set(Mode::Ready(Some(held)));
				page.notice.try_set(Some(notice.to_owned()));
				return Ok(());
			}
		}
		page.notice.try_set(Some(if page.phone.is_some() {
			"Your plan hasn't arrived yet. Use Check plan status to refresh it.".into()
		} else {
			En.plan_still_waiting().to_owned()
		}));
		Ok(())
	});
}

async fn open(url: &str) -> Result<(), String> {
	crate::receipt_entry::open_link(url)
		.await
		.map_err(|()| En.plan_failure_failed().to_owned())
}

fn checkout(session: Session, page: Page, entity_id: String) {
	let plan = page.choice.get_untracked();
	page.notice.set(None);
	run(page, Action::Checkout, async move {
		let success = page_url(&entity_id, Some(CHECKOUT_SUCCESS));
		let cancel = page_url(&entity_id, Some(CHECKOUT_CANCELLED));
		let url = session
			.request(move |client, token| {
				let (success, cancel) = (success.clone(), cancel.clone());
				async move {
					client
						.create_stripe_checkout_for_plan(&token, plan, &success, &cancel)
						.await
				}
			})
			.await
			.map_err(|error| failure(&error))?;
		open(&url).await
	});
}

fn manage(session: Session, page: Page, entity_id: String, source: EntitlementSource) {
	run(page, Action::Manage, async move {
		if let Some(fallback) = store_management_url(source) {
			// The store's own page for this subscription, when the store on
			// this phone names one; its general page otherwise.
			let own = if platform().phone() {
				store::management_url(&session, page).await
			} else {
				None
			};
			if !page.current(&session) {
				return Ok(());
			}
			let url = own
				.filter(|url| url.starts_with("https://"))
				.unwrap_or_else(|| fallback.to_owned());
			return open(&url).await;
		}
		let back = page_url(&entity_id, None);
		let url = session
			.request(move |client, token| {
				let back = back.clone();
				async move { client.create_stripe_portal(&token, &back).await }
			})
			.await
			.map_err(|error| failure(&error))?;
		open(&url).await
	});
}

fn refresh(session: Session, page: Page) {
	if !page.current(&session) || page.phone.is_some() && store::busy(&session) {
		return;
	}
	run(page, Action::Refresh, async move {
		if !page.current(&session) {
			return Ok(());
		}
		let result = read_plan(&session).await;
		if !page.current(&session) {
			return Ok(());
		}
		let held = result.map_err(|_| En.plan_load_error().to_owned())?;
		let holds = held.is_some();
		let active = page.phone.is_some()
			&& held
				.as_ref()
				.is_some_and(|plan| store::matches_plan(&session, plan));
		page.mode.try_set(Mode::Ready(held));
		if active && !store::phase(&session).recovery() {
			page.notice.try_set(Some(En.plan_now_active().to_owned()));
		}
		if !holds && matches!(page.offering.get_untracked(), Offering::Failed) {
			read_offer(&session, page).await;
		}
		Ok(())
	});
}

/// Goes on with the browser's only wallet, or asks which one.
fn with_wallet(session: Session, page: Page, approval: Approval) {
	let only = page
		.wallets
		.with_untracked(|wallets| (wallets.len() == 1).then(|| wallets[0].clone()));
	match only {
		Some(name) => approve(session, page, approval, &name),
		None => page.picking.set(Some(approval)),
	}
}

fn approve(session: Session, page: Page, approval: Approval, name: &str) {
	page.picking.set(None);
	page.notice.set(None);
	let wallet = wallet::named(name);
	run(page, Action::Usdc, async move {
		let outcome = match approval {
			Approval::Start => wallet::subscribe(&session, &wallet).await,
			Approval::Cancel => wallet::cancel(&session, &wallet).await,
		};
		usdc_outcome(&session, page, outcome).await
	});
}

async fn usdc_outcome(session: &Session, page: Page, outcome: wallet::Outcome) -> Result<(), String> {
	use wallet::Outcome;
	let said = match outcome {
		Outcome::Confirmed | Outcome::Cancelled => {
			if let Ok(held) = read_plan(session).await {
				page.mode.try_set(Mode::Ready(held));
			}
			if outcome == Outcome::Cancelled {
				En.plan_usdc_cancelled()
			} else {
				En.plan_now_active()
			}
		}
		Outcome::Sent => En.plan_usdc_sent(),
		Outcome::OtherWallet(address) => return Err(En.plan_usdc_other_wallet(&address)),
		stopped => {
			return Err(match stopped {
				Outcome::NoWallet => En.plan_usdc_no_wallet(),
				Outcome::Unsupported => En.plan_usdc_unsupported(),
				Outcome::OtherAccount => En.plan_usdc_other_account(),
				Outcome::NeedsUsdc => En.plan_usdc_needs_usdc(),
				Outcome::NeedsSol => En.plan_usdc_needs_sol(),
				Outcome::Reset => En.plan_usdc_reset(),
				Outcome::Rejected => En.plan_usdc_rejected(),
				Outcome::Expired => En.plan_usdc_expired(),
				Outcome::Unavailable => En.plan_failure_unavailable(),
				_ => En.plan_failure_failed(),
			}
			.to_owned());
		}
	};
	page.notice.try_set(Some(said.to_owned()));
	Ok(())
}

/// The browser's wallets to choose from, while `approval` waits for one.
fn wallet_choice(session: &Session, page: Page, approval: Approval) -> Option<Element> {
	(page.picking.get() == Some(approval) && page.running.get().is_none()).then(|| {
		View()
			.role(Role::Group)
			.aria_label(En.plan_usdc_choose())
			.class("w-full gap-2")
			.child(Text(En.plan_usdc_choose()).class("text-sm font-semibold"))
			.child(View().class("flex-row flex-wrap gap-2").children(
				page.wallets.get().into_iter().map(|name| {
					let session = session.clone();
					SketchButton(name.clone())
						.class("max-w-[16rem]")
						.on_press(move || approve(session.clone(), page, approval, &name))
				}),
			))
	})
}

/// The day a period ends, such as 1 December 2026.
fn day(rfc3339: &str) -> String {
	chrono::DateTime::parse_from_rfc3339(rfc3339)
		.map(|at| {
			crate::services::display::date(at.date_naive())
				.unwrap_or_else(|| at.format("%-d %B %Y").to_string())
		})
		.unwrap_or_else(|_| rfc3339.to_owned())
}

/// An amount the server or store priced, masked while amounts are hidden.
fn money(minor: i64, currency_code: &str) -> String {
	openbudget_money::format_minor_for_code(minor, currency_code)
}

/// The included Money Guide usage, from the offer.
fn included(offer: &PlanOffer) -> String {
	money(offer.included_guide_usage_minor, &offer.currency_code)
}

/// A list of short headed lines, each behind a mark. What each line claims
/// is what the server gates: the included Money Guide and AI reading draw on
/// the plan's usage, and wallets are read more often.
fn benefits(include_privacy: bool, usage: Option<&str>) -> Element {
	let assistant = usage.map_or_else(
		|| En.plan_plus_summary().to_owned(),
		|usage| En.plan_benefit_assistant_body(usage),
	);
	let mut items: Vec<(String, String)> = vec![
		(En.plan_benefit_assistant_title().to_owned(), assistant),
		(
			En.plan_benefit_reading_title().to_owned(),
			En.plan_benefit_reading_body().to_owned(),
		),
		(
			En.plan_benefit_wallets_title().to_owned(),
			En.plan_benefit_wallets_body().to_owned(),
		),
	];
	if include_privacy {
		items.push((
			En.plan_benefit_privacy_title().to_owned(),
			En.plan_benefit_privacy_body().to_owned(),
		));
	}
	let title = En.plan_benefits_title();
	View()
		.class("w-full gap-2")
		.child(Heading(3, title).class(DISPLAY).class("text-base"))
		.child(
			View()
				.role(Role::List)
				.aria_label(title)
				.class("w-full gap-2")
				.children(items.into_iter().map(|(heading, body)| {
					View()
						.role(Role::ListItem)
						.class("w-full flex-row items-start gap-2")
						.child(
							View()
								.aria_hidden(true)
								.class("pt-0.5")
								.child(Icon::Check.draw("size-4", MINT.pen)),
						)
						.child(
							View()
								.class("min-w-0 flex-1")
								.child(Text(heading).class("text-sm font-semibold"))
								.child(Text(body).class("text-sm").class(TEXT_INK_2)),
						)
				})),
		)
}

/// On a wide screen, what each plan gives side by side: one row per thing,
/// one column per plan, each cell a tick, a dash or a short figure. Every
/// row is something the server gates.
fn compare(offer: &Offer) -> Element {
	#[derive(Clone)]
	enum Cell {
		Yes,
		No,
		Words(String),
	}
	let usage = |plan: Plan| offer.plan(plan).map(included);
	let sold: Vec<Plan> = [Plan::Plus, Plan::Private]
		.into_iter()
		.filter(|plan| offer.plan(*plan).is_some())
		.collect();
	let plan_cells = |pick: &dyn Fn(Plan) -> Cell| sold.iter().map(|plan| pick(*plan)).collect::<Vec<_>>();
	let rows: Vec<(&str, Cell, Vec<Cell>)> = vec![
		(En.plan_compare_budgets(), Cell::Yes, plan_cells(&|_| Cell::Yes)),
		(En.plan_compare_own_key(), Cell::Yes, plan_cells(&|_| Cell::Yes)),
		(
			En.plan_compare_usage(),
			Cell::No,
			plan_cells(&|plan| usage(plan).map_or(Cell::Yes, Cell::Words)),
		),
		(En.plan_compare_reading(), Cell::No, plan_cells(&|_| Cell::Yes)),
		(
			En.plan_compare_wallets(),
			Cell::Words(En.plan_compare_wallets_once().to_owned()),
			plan_cells(&|_| Cell::Words(En.plan_compare_wallets_often().to_owned())),
		),
		(
			En.plan_compare_privacy(),
			Cell::No,
			plan_cells(&|plan| if plan == Plan::Private { Cell::Yes } else { Cell::No }),
		),
	];
	let mark = |cell: &Cell| -> Element {
		let inner = match cell {
			Cell::Yes => View()
				.aria_label(En.plan_compare_yes())
				.child(Icon::Check.draw("size-5", MINT.pen)),
			Cell::No => Text("—").aria_label(En.plan_compare_no()).class(TEXT_INK_3),
			Cell::Words(words) => Text(words.clone()).class("text-sm font-semibold"),
		};
		View()
			.role(Role::Cell)
			.class("min-w-0 flex-1 basis-0 items-center justify-center px-2 py-2.5")
			.child(inner)
	};
	let head = |name: &str, hue: Hue| {
		View()
			.role(Role::ColumnHeader)
			.class("min-w-0 flex-1 basis-0 items-center px-2 py-2")
			.child(
				Text(name.to_owned())
					.class("rounded-md px-2 py-0.5 text-sm font-bold")
					.class(tone_class("bg", hue.wash))
					.class(tone_class("text", hue.pen)),
			)
	};
	let hue_of = |plan: Plan| match plan {
		Plan::Plus => GRAPE,
		Plan::Private => INDIGO,
	};
	let header = View()
		.role(Role::Row)
		.class("relative w-full flex-row items-end")
		.child(View().role(Role::ColumnHeader).class("min-w-0 flex-[2] basis-0"))
		.child(head(En.plan_free_name(), MINT))
		.children(sold.iter().map(|plan| head(plan_name(*plan), hue_of(*plan))))
		.child(calm::row_rule(calm::Rule::Light));
	let body = rows.into_iter().map(|(label, free, plans)| {
		View()
			.role(Role::Row)
			.class("relative w-full flex-row items-center")
			.child(
				Text(label.to_owned())
					.role(Role::RowHeader)
					.class("min-w-0 flex-[2] basis-0 py-2.5 pr-3 text-sm"),
			)
			.child(mark(&free))
			.children(plans.iter().map(mark))
			.child(calm::row_rule(calm::Rule::Light))
	});
	View()
		.class("w-full gap-2")
		.child(Heading(3, En.plan_compare_title()).class(DISPLAY).class("text-base"))
		.child(
			View()
				.role(Role::Table)
				.aria_label(En.plan_compare_title())
				.class("w-full")
				.child(header)
				.children(body),
		)
}

fn note(text: impl Into<String>) -> Element {
	Text(text.into()).class("text-sm").class(TEXT_INK_2)
}

fn plan_name(plan: Plan) -> &'static str {
	match plan {
		Plan::Plus => En.plan_plus_name(),
		Plan::Private => En.plan_private_name(),
	}
}

/// Why `plan` cannot be bought here at all, before looking at a way to pay.
fn plan_blocked(page: Page, plan: Plan) -> Option<&'static str> {
	(plan == Plan::Private && !page.privacy.get()).then(|| En.plan_private_not_yet())
}

/// The plans the server sells, chosen with a pair of chips, with the
/// chosen plan's price: the store's own on a phone, the server's elsewhere.
fn choose(page: Page, offer: &Offer, store: &Store) -> Element {
	let platform = platform();
	let sold: Vec<Plan> = [Plan::Plus, Plan::Private]
		.into_iter()
		.filter(|plan| offer.plan(*plan).is_some())
		.collect();
	let chosen = page.choice.get();
	let chosen = if sold.contains(&chosen) {
		chosen
	} else {
		sold.first().copied().unwrap_or(Plan::Plus)
	};
	let price_of = |plan: Plan| -> Option<String> {
		let sold = offer.plan(plan)?;
		let store_price = platform
			.phone()
			.then(|| store.product(plan))
			.flatten()
			.and_then(|product| {
				let decimals = openbudget_money::currency_decimals_for_code(&product.currency_code);
				Some(money(product.price_minor(decimals)?, &product.currency_code))
			});
		Some(store_price.unwrap_or_else(|| money(sold.price_minor, &sold.currency_code)))
	};
	// With nothing to pay with here, no plan is marked as chosen: there is
	// nothing to choose it for.
	let on_sale = platform.phone()
		|| sold.iter().any(|plan| {
			offer
				.plan(*plan)
				.is_some_and(|sold| sold.card || sold.usdc || !sold.store_products.is_empty())
		});
	let cards = sold.iter().enumerate().map(|(index, plan)| {
		let plan = *plan;
		let name = plan_name(plan);
		let here = chosen == plan;
		let marked = here && on_sale;
		let (hue, summary) = match plan {
			Plan::Plus => (GRAPE, En.plan_plus_summary()),
			Plan::Private => (INDIGO, En.plan_private_summary()),
		};
		let price = price_of(plan).unwrap_or_default();
		let mut price_text = Text(En.plan_price_per_month(&price))
			.class(FIGURES)
			.class("text-3xl");
		if here {
			price_text = price_text.test_id("plan-price");
		}
		// The billing currency sits under the chosen plan's price, where it
		// is read with it; a phone's store prices in its own currency.
		let billed = here
			.then(|| offer.plan(plan))
			.flatten()
			.filter(|_| !platform.phone())
			.map(|sold| note(En.plan_price_currency_note(&sold.currency_code)));
		// So is the Money Guide usage the chosen plan includes.
		let usage = here
			.then(|| offer.plan(plan))
			.flatten()
			.map(|sold| note(En.plan_included_usage(&included(sold))));
		let face = View()
			.class("w-full gap-2 px-4 py-4")
			.child(
				View()
					.class("w-full flex-row items-center justify-between gap-2")
					.child(Text(name).class(DISPLAY).class("text-xl"))
					.children(marked.then(|| {
						Text(format!("✓ {}", En.plan_chosen()))
							.class("rounded-md px-2 py-0.5 text-[0.8125rem] font-semibold")
							.class(tone_class("bg", hue.pen))
							.class(tone_class("text", crate::theme::PAPER))
					})),
			)
			.child(price_text)
			.children(billed)
			.child(note(summary))
			.children(usage)
			// Where nothing is sold, a wide screen says so on each paid card,
			// so the plans read the same whether or not they can be bought.
			.children((!on_sale && !platform.phone() && crate::navigation::full_sidebar_width()).then(|| {
				View().class("w-full flex-row pt-1").child(
					Text(En.plan_not_on_sale())
						.class("rounded-md border-2 px-2.5 py-1 text-[0.8125rem] font-semibold")
						.class(crate::theme::BG_PAPER)
						.class(tone_class("border", hue.pen))
						.class(tone_class("text", hue.pen)),
				)
			}));
		// Side by side, both cards are as tall as the taller one.
		let card = if crate::navigation::full_sidebar_width() {
			crate::components::sketch::tall_sticker(hue, 81 + index as i64, face)
		} else {
			crate::components::sketch::sticker(hue, 81 + index as i64, face)
		};
		Pressable(name.to_owned())
			.aria_pressed(here)
			.class("w-full min-w-0 rounded-xl min-[600px]:w-auto min-[600px]:flex-1")
			.child(card)
			.on_press(move || {
				if let Some(screen) = page.phone {
					if page.choice.try_get_untracked() != Some(plan) {
						screen.try_update(store::Screen::changed);
					}
				}
				page.choice.set(plan);
			})
	});
	// What comes without a plan sits first, so the plans read as what they
	// add to it. It is not a choice, so it is not pressable.
	let free = (!sold.is_empty()).then(|| {
		// Choosing a plan is offered only to someone without one, so Free
		// is what they have now.
		let face = View()
			.class("w-full gap-2 px-4 py-4")
			.child(
				View()
					.class("w-full flex-row items-center justify-between gap-2")
					.child(Text(En.plan_free_name()).class(DISPLAY).class("text-xl"))
					.child(
						Text(En.plan_free_current())
							.class("rounded-md border px-2 py-0.5 text-[0.8125rem] font-semibold")
							.class(crate::theme::BG_PAPER)
							.class(tone_class("border", crate::theme::MINT.pen))
							.class(tone_class("text", crate::theme::MINT.pen)),
					),
			)
			.child(Text(En.plan_free_price()).class(FIGURES).class("text-3xl"))
			.child(note(En.plan_free_summary()));
		let card = if crate::navigation::full_sidebar_width() {
			crate::components::sketch::tall_sticker(crate::theme::MINT, 80, face)
		} else {
			crate::components::sketch::sticker(crate::theme::MINT, 80, face)
		};
		View()
			.test_id("plan-free")
			.class("w-full min-w-0 min-[600px]:w-auto min-[600px]:flex-1")
			.child(card)
	});
	let mut block = View()
		.class("w-full gap-3")
		.child(calm::section_heading(&En.plan_choose_heading()))
		.child(
			View()
				.class("w-full gap-4 min-[600px]:flex-row min-[600px]:items-stretch")
				.children(free)
				.child(
					View()
						.role(Role::Group)
						.aria_label(En.plan_choose_heading())
						.class("w-full gap-4 min-[600px]:w-auto min-[600px]:flex-[2] min-[600px]:flex-row min-[600px]:items-stretch")
						.children(cards),
				),
		);
	if offer.plan(chosen).is_none() {
		return block;
	}
	block = block.child(note(En.plan_price_note()));
	if let Some(why) = plan_blocked(page, chosen) {
		block = block.child(note(why));
	}
	block
}

/// Whether the server takes no payment at all for the chosen plan, which
/// is then said once instead of beside each way to pay.
fn sells_nothing(page: Page, offer: &Offer) -> bool {
	let chosen = page.choice.get();
	plan_blocked(page, chosen).is_none()
		&& offer.plan(chosen).is_none_or(|sold| {
			!sold.card && !sold.usdc && sold.store_products.is_empty()
		})
}

fn no_wallet(page: Page) -> Option<&'static str> {
	page.wallets
		.with(Vec::is_empty)
		.then(|| En.plan_usdc_no_wallet())
}

/// The ways to pay on this platform, each a button with a plain note. A
/// way the server cannot take stays visible, switched off with its reason.
fn rails(session: &Session, page: Page, entity_id: &str, offer: &Offer, store: &Store) -> Element {
	let platform = platform();
	let running = page.running.get();
	let waiting = running.map(|_| En.plan_busy());
	let chosen = page.choice.get();
	let sold = offer.plan(chosen);
	let blocked = plan_blocked(page, chosen);
	let mut block = View()
		.class("w-full gap-3")
		.child(calm::section_heading(&En.plan_choose_rail()));
	// When the server sells nothing, that one line says so; each way to pay
	// then shows only its switched-off button, not the same reason again.
	let quiet = sells_nothing(page, offer);
	// A server that sells nothing has nothing to press: it says so once,
	// instead of showing ways to pay that are all switched off. A phone's
	// store says for itself why it cannot sell.
	if quiet && !platform.phone() {
		return View()
			.class("w-full gap-2")
			.test_id("plans-not-on-sale")
			.child(calm::section_heading(En.plan_not_on_sale()))
			.child(Text(En.plan_server_no_purchases()).class("w-full"));
	}
	if quiet {
		block = block.child(
			View()
				.class("w-full rounded-lg px-3 py-2.5")
				.class(BG_MIST)
				.child(Text(En.plan_server_no_purchases()).class("text-sm font-semibold")),
		);
	}
	for rail in rails_for(platform) {
		block = block.child(match rail {
			Rail::Card => {
				let session = session.clone();
				let entity_id = entity_id.to_owned();
				let label = if running == Some(Action::Checkout) {
					En.plan_opening()
				} else {
					En.plan_stripe_button()
				};
				let off = blocked
					.or_else(|| (!sold.is_some_and(|sold| sold.card)).then(|| En.plan_card_not_set_up()))
					.or(waiting);
				// A way that cannot be used looks like every other one that
				// cannot: the primary is kept for a way that works.
				let button = if off.is_some() {
					SketchButton(label)
				} else {
					SketchPrimary(label)
				};
				View()
					.class("w-full gap-1")
					.child(
						button
							.class("max-w-[16rem]")
							.class(if off.is_some() { "opacity-50" } else { "" })
							.unavailable(off)
							.on_press(move || checkout(session.clone(), page, entity_id.clone())),
					)
					.children((!quiet).then(|| {
						note(off.filter(|_| running.is_none()).unwrap_or(En.plan_stripe_note()))
					}))
			}
			Rail::Solana => {
				let pay = session.clone();
				let label = if running == Some(Action::Usdc) {
					En.plan_usdc_waiting()
				} else {
					En.plan_solana_button()
				};
				let off = blocked
					.or_else(|| (!sold.is_some_and(|sold| sold.usdc)).then(|| En.plan_usdc_not_set_up()))
					.or_else(|| no_wallet(page))
					.or(waiting);
				let price = sold.map(|sold| money(sold.price_minor, &sold.currency_code));
				View()
					.class("w-full gap-1")
					.child(
						SketchButton(label)
							.class("max-w-[16rem]")
							.class(if off.is_some() { "opacity-50" } else { "" })
							.unavailable(off)
							.on_press(move || with_wallet(pay.clone(), page, Approval::Start)),
					)
					.children(wallet_choice(session, page, Approval::Start))
					.children(match off.filter(|_| running.is_none() && !quiet) {
						Some(why) => Some(note(why)),
						None if quiet => None,
						None => price.map(|price| note(En.plan_usdc_note(&price))),
					})
			}
			Rail::Store => store_rail(session, page, platform, store, blocked, waiting),
		});
	}
	if platform == Platform::Desktop || (platform == Platform::Web && sold.is_some_and(|sold| sold.card)) {
		let session = session.clone();
		block = block
			.child(
				SketchButton(En.plan_refresh_button())
					.class("max-w-[16rem]")
					.unavailable(waiting)
					.on_press(move || refresh(session.clone(), page)),
			)
			.child(note(En.plan_refresh_note()));
	}
	block
}

fn store_rail(
	session: &Session,
	page: Page,
	platform: Platform,
	store: &Store,
	blocked: Option<&'static str>,
	waiting: Option<&'static str>,
) -> Element {
	let chosen = page.choice.get();
	let phase = store::phase(session);
	let running = page.running.get().or(phase.running());
	let waiting = waiting.or_else(|| running.map(|_| En.plan_busy()));
	let product = store.product(chosen).cloned();
	let reason = match store {
		Store::Idle | Store::Loading => Some(En.plan_store_loading()),
		Store::NotSetUp => Some(En.plan_store_not_set_up()),
		Store::CannotPay => Some(En.plan_store_cannot_pay()),
		Store::Ready(_) if product.is_none() => Some(En.plan_store_no_product()),
		Store::Ready(_) => None,
	};
	let off = blocked.or(reason).or(waiting).or_else(|| phase.blocked());
	let store_name = if platform == Platform::Ios {
		En.plan_source_app_store()
	} else {
		En.plan_source_play_store()
	};
	let label = if running == Some(Action::Purchase) {
		En.plan_opening()
	} else if platform == Platform::Ios {
		En.plan_store_apple_button()
	} else {
		En.plan_store_google_button()
	};
	let buy = {
		let intent = product
			.and_then(|product| store::Intent::new(session, page, Some(product), off.is_none()));
		SketchPrimary(label)
			.class("max-w-[16rem]")
			.unavailable(off)
			.on_press(move || {
				if let Some(intent) = &intent {
					intent.start();
				}
			})
	};
	let mut block = View().class("w-full gap-1").child(buy).child(note(
		off.filter(|_| running.is_none() && !phase.recovery())
			.map_or_else(|| En.plan_store_price_note(store_name), str::to_owned),
	));
	if let Some(message) = phase.blocked().filter(|_| phase.recovery()) {
		block = block.child(Status(message));
	}
	// Restoring needs the store set up, not a product for the chosen plan.
	if matches!(store, Store::Ready(_)) {
		let intent = store::Intent::new(session, page, None, waiting.is_none());
		block = block
			.child(
				SketchButton(En.plan_restore())
					.class("mt-2 max-w-[16rem]")
					.unavailable(waiting)
					.on_press(move || {
						if let Some(intent) = &intent {
							intent.start();
						}
					}),
			)
			.child(note(En.plan_restore_note()));
	}
	let session = session.clone();
	block.child(
		SketchButton("Check plan status")
			.class("mt-2 max-w-[16rem]")
			.unavailable(running.map(|_| En.plan_busy()))
			.on_press(move || store::check_status(session.clone(), page)),
	)
}

fn status_word(status: EntitlementStatus) -> (&'static str, Hue) {
	match status {
		EntitlementStatus::Active | EntitlementStatus::Unknown => (En.plan_status_active(), MINT),
		EntitlementStatus::PastDue => (En.plan_status_past_due(), SUN),
		EntitlementStatus::Canceled => (En.plan_status_canceled(), GRAPE),
		EntitlementStatus::Expired => (En.plan_status_expired(), SLATE),
	}
}

fn source_name(source: EntitlementSource) -> &'static str {
	match source {
		EntitlementSource::Stripe => En.plan_source_stripe(),
		EntitlementSource::AppStore => En.plan_source_app_store(),
		EntitlementSource::PlayStore => En.plan_source_play_store(),
		EntitlementSource::Solana => En.plan_source_solana(),
		EntitlementSource::Unknown => En.plan_source_other(),
	}
}

/// Whether a held plan is changed or cancelled on another page: the Stripe
/// portal or the store's own. A phone never links out to card billing. A
/// wallet plan is cancelled on this page, with [`wallet_actions`].
fn manage_here(platform: Platform, source: EntitlementSource) -> bool {
	match source {
		EntitlementSource::Stripe => !platform.phone(),
		EntitlementSource::AppStore | EntitlementSource::PlayStore => true,
		EntitlementSource::Solana | EntitlementSource::Unknown => false,
	}
}

/// What the paying wallet can do about a plan: cancel one that renews, or
/// keep one it cancelled.
fn wallet_step(status: EntitlementStatus) -> Option<(Approval, &'static str)> {
	match status {
		EntitlementStatus::Active | EntitlementStatus::PastDue => {
			Some((Approval::Cancel, En.plan_usdc_cancel()))
		}
		EntitlementStatus::Canceled => Some((Approval::Start, En.plan_usdc_keep())),
		EntitlementStatus::Expired | EntitlementStatus::Unknown => None,
	}
}

fn wallet_note(status: EntitlementStatus) -> Option<&'static str> {
	wallet_step(status).map(|(approval, _)| match approval {
		Approval::Cancel => En.plan_manage_solana_body(),
		Approval::Start => En.plan_usdc_keep_note(),
	})
}

/// The plan already held: its status, when it renews or ends, and where it
/// is managed.
fn held(session: &Session, page: Page, entity_id: &str, entitlement: &Entitlement) -> Element {
	let platform = platform();
	let running = page.running.get();
	let waiting = running.map(|_| En.plan_busy());
	let (word, hue) = status_word(entitlement.status);
	let end = day(&entitlement.current_period_end);
	let date = match entitlement.status {
		EntitlementStatus::Canceled => En.plan_ends_on(&end),
		EntitlementStatus::Expired => En.plan_ended_on(&end),
		_ => En.plan_renews_on(&end),
	};
	let title = match entitlement.plan() {
		Plan::Plus => En.plan_card_title_plus(),
		Plan::Private => En.plan_card_title_private(),
	};
	let mut card = View()
		.test_id("plan-held")
		.class("w-full gap-2 rounded-lg px-3 py-3")
		.class(tone_class("bg", hue.wash))
		.child(
			View()
				.class("flex-row flex-wrap items-center justify-between gap-2")
				.child(Heading(3, title).class(DISPLAY).class("text-lg"))
				.child(
					Text(word)
						.test_id("plan-status")
						.class("text-sm font-semibold"),
				),
		)
		.child(note(En.plan_source(source_name(entitlement.source))))
		.child(Text(date).class("text-base font-semibold"));
	if entitlement.status == EntitlementStatus::PastDue {
		card = card.child(note(En.plan_past_due_note()));
	}
	match entitlement.source {
		EntitlementSource::Solana if platform == Platform::Web => {
			card = card.children(wallet_note(entitlement.status).map(note));
		}
		EntitlementSource::Solana => card = card.child(note(En.plan_manage_on_web())),
		EntitlementSource::AppStore | EntitlementSource::PlayStore => {
			card = card.child(note(En.plan_manage_store_body()));
		}
		EntitlementSource::Stripe if platform.phone() => {
			card = card.child(note(En.plan_manage_on_web()));
		}
		_ => {}
	}
	let mut actions = View().class("flex-row flex-wrap gap-2");
	if manage_here(platform, entitlement.source) {
		let session = session.clone();
		let entity_id = entity_id.to_owned();
		let source = entitlement.source;
		let label = if running == Some(Action::Manage) {
			En.plan_opening()
		} else {
			En.plan_manage()
		};
		actions = actions.child(
			SketchPrimary(label)
				.unavailable(waiting)
				.on_press(move || manage(session.clone(), page, entity_id.clone(), source)),
		);
	}
	let wallet_step = (entitlement.source == EntitlementSource::Solana && platform == Platform::Web)
		.then(|| wallet_step(entitlement.status))
		.flatten();
	if let Some((approval, label)) = wallet_step {
		let session = session.clone();
		let label = if running == Some(Action::Usdc) {
			En.plan_usdc_waiting()
		} else {
			label
		};
		actions = actions.child(
			SketchButton(label)
				.class("max-w-[16rem]")
				.unavailable(no_wallet(page).or(waiting))
				.on_press(move || with_wallet(session.clone(), page, approval)),
		);
	}
	let choice = wallet_step.and_then(|(approval, _)| wallet_choice(session, page, approval));
	let missing = wallet_step.and_then(|_| no_wallet(page)).map(note);
	let session = session.clone();
	// A wallet's payment is confirmed before the page shows its plan.
	let checks_status = platform.phone() || entitlement.source == EntitlementSource::Solana;
	actions = actions.child(
		SketchButton(if checks_status {
			"Check plan status"
		} else {
			En.plan_refresh_button()
		})
		.class("max-w-[16rem]")
		.unavailable(waiting)
		.on_press(move || {
			if platform.phone() {
				store::check_status(session.clone(), page);
			} else {
				refresh(session.clone(), page);
			}
		}),
	);
	View()
		.class("w-full gap-4")
		.child(card)
		.child(actions)
		.children(choice)
		.children(missing)
		.child(benefits(entitlement.plan() == Plan::Private, None))
}

fn offer(session: &Session, page: Page, entity_id: &str) -> Element {
	let head = View()
		.class("w-full gap-1")
		.child(Heading(3, En.plan_hero_headline()).class(DISPLAY).class("text-xl"))
		.child(note(En.plan_hero_body()));
	let body = match page.offering.get() {
		Offering::Loading => calm::status(En.plan_loading()),
		Offering::Failed => {
			let session = session.clone();
			calm::error_retry(En.plan_offer_failed(), move || {
				let session = session.clone();
				// Recovery must still reach the entitlement endpoint when
				// the store catalogue is offline.
				if page.phone.is_some() && store::phase(&session).recovery() {
					store::check_status(session, page);
					return;
				}
				tasks::spawn(async move { read_offer(&session, page).await });
			})
		}
		Offering::Ready(offer) => {
			let store = page.store.get();
			let chosen = page.choice.get();
			let usage = offer.plan(chosen).map(included);
			let choose = choose(page, &offer, &store);
			// A wide screen compares the plans side by side; a phone lists
			// what the chosen one gives.
			let benefits = if navigation::full_sidebar_width() {
				compare(&offer)
			} else {
				benefits(chosen == Plan::Private, usage.as_deref())
			};
			let rails = || rails(session, page, entity_id, &offer, &store);
			if navigation::full_sidebar_width() && !platform().phone() && sells_nothing(page, &offer) {
				// Nothing to pay with: each paid card says so, the reason
				// follows the plans in one line, and what a plan gives takes
				// the whole width.
				View()
					.class("w-full gap-6")
					.child(
						View()
							.class("w-full gap-2")
							.test_id("plans-not-on-sale")
							.child(choose)
							.child(note(En.plan_server_no_purchases())),
					)
					.child(benefits)
			} else if navigation::full_sidebar_width() {
				// Wide screens give the plans the whole width, so each price
				// sits on one line, and put paying beside what a plan gives,
				// in its own card, so the whole choice fits on one screen.
				View()
					.class("w-full gap-6")
					.child(choose)
					.child(
						View()
							.class("w-full flex-row items-start gap-8")
							.child(View().class("min-w-0 flex-[3] basis-0 gap-5").child(benefits))
							.child(
								View().class("min-w-0 flex-[2] basis-0").child(
									crate::components::sketch::long_sticker(
										crate::theme::SKY,
										83,
										View().class("w-full gap-3 p-5").child(rails()),
									),
								),
							),
					)
			} else {
				View().class("w-full gap-5").child(choose).child(benefits).child(rails())
			}
		}
	};
	View().class("w-full gap-5").child(head).child(body)
}

/// The plan page.
pub(crate) fn page(route: &Plans, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let phone = platform().phone();
	let key = (
		&route.entity_id,
		generation,
		"plans",
		phone.then_some(&route.checkout),
	);
	let returned = route
		.checkout
		.clone()
		.filter(|checkout| [CHECKOUT_SUCCESS, CHECKOUT_CANCELLED].contains(&checkout.as_str()));
	let page = Page {
		phone: phone.then(|| {
			remember_keyed(&(key, "phone"), || {
				store::Screen::new(&session, navigation, route)
			})
		}),
		mode: remember_keyed(&(key, "mode"), || Mode::Loading),
		offering: remember_keyed(&(key, "offer"), || Offering::Loading),
		privacy: remember_keyed(&(key, "privacy"), || false),
		store: remember_keyed(&(key, "store"), || Store::Idle),
		choice: remember_keyed(&(key, "choice"), || Plan::Plus),
		running: remember_keyed(&(key, "running"), || None::<Action>),
		wallets: remember_keyed(&(key, "wallets"), Vec::<String>::new),
		picking: remember_keyed(&(key, "picking"), || None::<Approval>),
		problem: remember_keyed(&(key, "problem"), || None::<String>),
		notice: remember_keyed(&(key, "notice"), || {
			returned.as_deref().map(|checkout| {
				if checkout == CHECKOUT_SUCCESS {
					En.plan_checkout_success().to_owned()
				} else {
					En.plan_checkout_cancelled().to_owned()
				}
			})
		}),
	};
	{
		let session = session.clone();
		let returned = returned.clone();
		remember_keyed(&(key, "load"), move || {
			load(session, page, returned);
			true
		});
	}
	// Back from the browser or the store: read the plan again.
	if crate::services::foreground::came_back(&(key, "back")) && page.running.get_untracked().is_none() {
		refresh(session.clone(), page);
	}

	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action(En.plan_back()).on_press(move || {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			)
		})
	};
	let state = match page.mode.get() {
		Mode::Loading => calm::status(En.plan_loading()),
		Mode::Failed => {
			let session = session.clone();
			let returned = returned.clone();
			calm::error_retry(En.plan_load_error(), move || {
				load(session.clone(), page, returned.clone());
			})
		}
		Mode::Ready(None) => offer(&session, page, &route.entity_id),
		Mode::Ready(Some(entitlement)) => held(&session, page, &route.entity_id, &entitlement),
	};
	let body = calm::column(if navigation::full_sidebar_width() {
		"max-w-[76rem]"
	} else {
		"max-w-[44rem]"
	})
		.class("gap-5 pb-6")
		.class(GUTTER)
		.child(back.class("self-start"))
		.child(
			View()
				.class("flex-row items-center gap-3")
				.child(brand_mark("size-12"))
				.child(calm::title_in(En.plan_title(), GRAPE)),
		)
		.children(page.notice.get().map(|message| {
			Text(message)
				.role(Role::Status)
				.test_id("plan-notice")
				.class("text-sm font-semibold")
		}))
		.children(page.problem.get().map(|message| {
			Alert(message)
				.class("text-sm")
				.class(TEXT_OVERSPENT_PEN)
		}))
		.child(state);
	View()
		.class("h-full w-full")
		.class(BG_PAPER)
		.child(ScrollView().class("h-full w-full shrink-0").child(body))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn phones_offer_only_their_store_and_never_a_card() {
		assert_eq!(rails_for(Platform::Ios), &[Rail::Store]);
		assert_eq!(rails_for(Platform::Android), &[Rail::Store]);
		assert_eq!(rails_for(Platform::Web), &[Rail::Card, Rail::Solana]);
		assert_eq!(rails_for(Platform::Desktop), &[Rail::Card]);
	}

	#[test]
	fn period_ends_read_as_a_day() {
		assert_eq!(day("2026-12-01T00:00:00Z"), "1 December 2026");
		assert_eq!(day("not a date"), "not a date");
	}

	#[test]
	fn store_plans_are_managed_in_the_store() {
		assert!(store_management_url(EntitlementSource::AppStore).is_some());
		assert!(store_management_url(EntitlementSource::PlayStore).is_some());
		assert!(store_management_url(EntitlementSource::Stripe).is_none());
	}

	#[test]
	fn a_card_plan_is_never_managed_by_a_link_out_from_a_phone() {
		assert!(!manage_here(Platform::Ios, EntitlementSource::Stripe));
		assert!(!manage_here(Platform::Android, EntitlementSource::Stripe));
		assert!(manage_here(Platform::Web, EntitlementSource::Stripe));
		assert!(manage_here(Platform::Desktop, EntitlementSource::Stripe));
		assert!(manage_here(Platform::Ios, EntitlementSource::AppStore));
		assert!(!manage_here(Platform::Web, EntitlementSource::Solana));
	}

	#[test]
	fn checkout_comes_back_to_this_page() {
		assert_eq!(
			page_url("home", Some(CHECKOUT_SUCCESS)),
			"https://app.openbudget.test/budgets/home/more/plans?checkout=success"
		);
		assert_eq!(
			page_url("home", None),
			"https://app.openbudget.test/budgets/home/more/plans"
		);
	}
}
