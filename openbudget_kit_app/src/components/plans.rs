//! OpenBudget Plus, under Settings: the plan a person holds and how it
//! renews, or the two plans and the ways to pay for them.
//!
//! The plan is read only when the sheet opens, so Settings itself sends
//! nothing more. Card checkout and the Stripe billing portal open in the
//! browser and come back to Settings.
//!
//! The payment rails follow the stores' rules, as the earlier app did: on a
//! phone only the App Store or Google Play is offered, never a card; the
//! web offers a card or USDC; desktop apps offer a card. LeptosKit has no
//! in-app purchase plugin yet, so a phone build says store purchases are
//! unavailable, and the wallet subscription is not in this app yet.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Entitlement;
use openbudget_api::EntitlementSource;
use openbudget_api::EntitlementStatus;
use openbudget_api::Error;
use openbudget_api::Plan;
use openbudget_api::ServerException;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::{self};
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

/// Where the app runs, which decides the payment rails it may offer.
/// A build constructs only its own platform, so the others look unused.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
	Ios,
	Android,
	Web,
	Desktop,
}

/// One way to pay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rail {
	Card,
	Store,
	Solana,
}

/// The rails a platform may offer, in the order the sheet shows them.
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

/// Settings for this budget, where checkout and the portal return.
fn return_url(entity_id: &str) -> String {
	format!("{}/budgets/{entity_id}/more", web_origin())
}

/// The store's own subscriptions page, where a store plan is changed.
fn store_management_url(source: EntitlementSource) -> Option<&'static str> {
	match source {
		EntitlementSource::AppStore => Some("https://apps.apple.com/account/subscriptions"),
		EntitlementSource::PlayStore => Some("https://play.google.com/store/account/subscriptions"),
		_ => None,
	}
}

#[derive(Clone, Debug, PartialEq)]
enum Mode {
	Loading,
	Failed,
	Ready(Option<Entitlement>),
}

/// The step that is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
	Checkout,
	Manage,
	Refresh,
}

#[derive(Clone, Copy)]
struct Sheet {
	mode: RwSignal<Mode>,
	choice: RwSignal<Plan>,
	running: RwSignal<Option<Action>>,
	problem: RwSignal<Option<String>>,
}

/// The Settings section that opens the sheet.
pub(crate) fn section(open: RwSignal<bool>) -> Element {
	View()
		.class("w-full gap-1")
		.child(calm::section_heading(&En.plan_section_heading()))
		.child(
			Text(En.plan_section_body())
				.class("text-sm")
				.class(TEXT_INK_2),
		)
		.child(calm::navigation_row(En.plan_title()).on_press(move || open.set(true)))
}

fn load(session: Session, sheet: Sheet) {
	sheet.mode.set(Mode::Loading);
	tasks::spawn(async move {
		let result = session
			.request(|client, token| async move { client.entitlement(&token).await })
			.await;
		sheet.mode.try_set(match result {
			Ok(entitlement) => Mode::Ready(entitlement),
			Err(_) => Mode::Failed,
		});
	});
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

/// Runs one step at a time; a second press while one runs does nothing.
fn run(sheet: Sheet, action: Action, step: impl Future<Output = Result<(), String>> + 'static) {
	if sheet.running.get_untracked().is_some() {
		return;
	}
	sheet.running.set(Some(action));
	sheet.problem.set(None);
	tasks::spawn(async move {
		let outcome = step.await;
		if sheet.running.try_get_untracked().is_none() {
			return;
		}
		sheet.running.set(None);
		if let Err(problem) = outcome {
			sheet.problem.set(Some(problem));
		}
	});
}

async fn open(url: &str) -> Result<(), String> {
	crate::receipt_entry::open_link(url)
		.await
		.map_err(|()| En.plan_failure_failed().to_owned())
}

fn checkout(session: Session, sheet: Sheet, entity_id: String) {
	let plan = sheet.choice.get_untracked();
	run(sheet, Action::Checkout, async move {
		let back = return_url(&entity_id);
		let url = session
			.request(move |client, token| {
				let back = back.clone();
				async move {
					client
						.create_stripe_checkout_for_plan(&token, plan, &back, &back)
						.await
				}
			})
			.await
			.map_err(|error| failure(&error))?;
		open(&url).await
	});
}

fn manage(session: Session, sheet: Sheet, entity_id: String, source: EntitlementSource) {
	run(sheet, Action::Manage, async move {
		if let Some(url) = store_management_url(source) {
			return open(url).await;
		}
		let back = return_url(&entity_id);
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

fn refresh(session: Session, sheet: Sheet) {
	run(sheet, Action::Refresh, async move {
		let entitlement = session
			.request(|client, token| async move { client.entitlement(&token).await })
			.await
			.map_err(|_| En.plan_load_error().to_owned())?;
		sheet.mode.try_set(Mode::Ready(entitlement));
		Ok(())
	});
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

/// A list of short headed lines, each behind a mark.
fn benefits(include_privacy: bool) -> Element {
	let mut items = vec![
		(En.plan_benefit_tax_title(), En.plan_benefit_tax_body()),
		(
			En.plan_benefit_assistant_title(),
			En.plan_benefit_assistant_body(),
		),
		(En.plan_benefit_agent_title(), En.plan_benefit_agent_body()),
	];
	if include_privacy {
		items.push((
			En.plan_benefit_privacy_title(),
			En.plan_benefit_privacy_body(),
		));
	}
	let title = En.plan_benefits_title();
	let items: Vec<(&str, &str)> = items;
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

fn note(text: impl Into<String>) -> Element {
	Text(text.into()).class("text-sm").class(TEXT_INK_2)
}

/// The two plans, chosen with a pair of chips.
fn choose(sheet: Sheet) -> Element {
	let chosen = sheet.choice.get();
	let (summary, price) = match chosen {
		Plan::Plus => (En.plan_plus_summary(), En.plan_plus_price()),
		Plan::Private => (En.plan_private_summary(), En.plan_private_price()),
	};
	View()
		.class("w-full gap-2")
		.child(calm::section_heading(&En.plan_choose_heading()))
		.child(
			View()
				.role(Role::Group)
				.aria_label(En.plan_choose_heading())
				.class("flex-row flex-wrap gap-2")
				.children([Plan::Plus, Plan::Private].map(|plan| {
					let name = match plan {
						Plan::Plus => En.plan_plus_name(),
						Plan::Private => En.plan_private_name(),
					};
					chip(name, name.to_owned(), chosen == plan, None)
						.on_press(move || sheet.choice.set(plan))
				})),
		)
		.child(
			Text(price)
				.test_id("plan-price")
				.class(FIGURES)
				.class("text-2xl"),
		)
		.child(note(summary))
		.child(note(En.plan_included_usage()))
		.child(note(En.plan_price_note()))
}

/// The ways to pay on this platform, each a button with a plain note.
fn rails(session: &Session, sheet: Sheet, entity_id: &str) -> Element {
	let platform = platform();
	let running = sheet.running.get();
	let waiting = running.map(|_| En.plan_busy());
	let mut block = View()
		.class("w-full gap-3")
		.child(calm::section_heading(&En.plan_choose_rail()));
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
				View()
					.class("w-full gap-1")
					.child(
						SketchPrimary(label)
							.class("max-w-[16rem]")
							.unavailable(waiting.clone())
							.on_press(move || checkout(session.clone(), sheet, entity_id.clone())),
					)
					.child(note(En.plan_stripe_note()))
			}
			Rail::Solana => View()
				.class("w-full gap-1")
				.child(
					SketchButton(En.plan_solana_button())
						.class("max-w-[16rem]")
						.unavailable(Some(En.plan_solana_unavailable())),
				)
				.child(note(En.plan_solana_unavailable())),
			Rail::Store => View()
				.class("w-full gap-1")
				.child(
					SketchPrimary(if platform == Platform::Ios {
						En.plan_store_apple_button()
					} else {
						En.plan_store_google_button()
					})
					.class("max-w-[16rem]")
					.unavailable(Some(En.plan_store_unavailable())),
				)
				.child(note(En.plan_store_unavailable())),
		});
	}
	if platform == Platform::Desktop {
		let session = session.clone();
		block = block
			.child(
				SketchButton(En.plan_refresh_button())
					.class("max-w-[16rem]")
					.unavailable(waiting)
					.on_press(move || refresh(session.clone(), sheet)),
			)
			.child(note(En.plan_refresh_note()));
	}
	block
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

/// The plan already held: its status, when it renews or ends, and where it
/// is managed.
fn held(session: &Session, sheet: Sheet, entity_id: &str, entitlement: &Entitlement) -> Element {
	let running = sheet.running.get();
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
		EntitlementSource::Solana => card = card.child(note(En.plan_manage_solana_body())),
		EntitlementSource::AppStore | EntitlementSource::PlayStore => {
			card = card.child(note(En.plan_manage_store_body()));
		}
		_ => {}
	}
	let mut actions = View().class("flex-row flex-wrap gap-2");
	if matches!(
		entitlement.source,
		EntitlementSource::Stripe | EntitlementSource::AppStore | EntitlementSource::PlayStore
	) {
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
				.unavailable(waiting.clone())
				.on_press(move || manage(session.clone(), sheet, entity_id.clone(), source)),
		);
	}
	let session = session.clone();
	actions = actions.child(
		SketchButton(En.plan_refresh_button())
			.unavailable(waiting)
			.on_press(move || refresh(session.clone(), sheet)),
	);
	View()
		.class("w-full gap-4")
		.child(card)
		.child(actions)
		.child(benefits(entitlement.plan() == Plan::Private))
}

fn offer(session: &Session, sheet: Sheet, entity_id: &str) -> Element {
	View()
		.class("w-full gap-5")
		.child(
			View()
				.class("w-full gap-1")
				.child(Heading(3, En.plan_hero_headline()).class(DISPLAY).class("text-xl"))
				.child(note(En.plan_hero_body())),
		)
		.child(choose(sheet))
		.child(benefits(sheet.choice.get() == Plan::Private))
		.child(rails(session, sheet, entity_id))
}

/// The sheet: the plan held, or the plans and the ways to pay.
pub(crate) fn sheet(session: &Session, entity_id: &str, open: RwSignal<bool>) -> Element {
	let generation = session.generation();
	let sheet = Sheet {
		mode: remember_keyed(&(generation, "plan"), || Mode::Loading),
		choice: remember_keyed(&(generation, "plan-choice"), || Plan::Plus),
		running: remember_keyed(&(generation, "plan-running"), || None::<Action>),
		problem: remember_keyed(&(generation, "plan-problem"), || None::<String>),
	};
	{
		let session = session.clone();
		remember_keyed(&(generation, "plan-load"), move || {
			load(session, sheet);
			true
		});
	}
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(Heading(2, En.plan_title()).class(DISPLAY).class("text-xl"))
		.child(icon_button(&En.plan_close(), Icon::Close).on_press(move || open.set(false)));
	let state = match sheet.mode.get() {
		Mode::Loading => calm::status(En.plan_loading()),
		Mode::Failed => {
			let session = session.clone();
			calm::error_retry(En.plan_load_error(), move || load(session.clone(), sheet))
		}
		Mode::Ready(None) => offer(session, sheet, entity_id),
		Mode::Ready(Some(entitlement)) => held(session, sheet, entity_id, &entitlement),
	};
	let body = View()
		.class("gap-5")
		.children(sheet.problem.get().map(|message| {
			Alert(message)
				.class("text-sm")
				.class(TEXT_OVERSPENT_PEN)
		}))
		.child(state)
		.child(
			Text(En.plan_price_currency_note())
				.class("text-sm")
				.class(TEXT_INK_3),
		);
	ledger_layout::sheet(
		&En.plan_title(),
		"settings-plan",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || open.set(false),
	)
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
}
