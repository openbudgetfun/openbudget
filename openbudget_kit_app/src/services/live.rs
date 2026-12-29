//! One poll per displayed budget, shared by the shell and screen. A remembered
//! signal is disposed when its last reader leaves the screen. A return from
//! the background replaces the loop immediately, even during retry backoff.

use leptoskit::prelude::*;
use openbudget_api::BudgetChanges;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::session::Session;
use crate::remember_keyed;
use crate::routes::Navigation;

#[derive(Clone, Copy)]
pub(crate) enum Area {
	Header,
	Accounts,
	Register,
	Plan,
	Reports,
	Books,
	Members,
	Recurring,
	Proposals,
	Tax,
}

/// How far the parts of a budget that an [`Area`] shows have changed.
pub(crate) type Stamp = [i64; 5];

impl Area {
	fn stamp(self, r: BudgetChanges) -> Stamp {
		let mut stamp = [r.budget, 0, 0, 0, 0];
		stamp[1..].copy_from_slice(&match self {
			Self::Header => [0; 4],
			Self::Accounts => [r.accounts, r.register, 0, 0],
			Self::Register => [r.accounts, r.register, r.plan, 0],
			Self::Plan | Self::Reports => [r.plan, r.register, 0, 0],
			Self::Books => [r.books, 0, 0, 0],
			Self::Members => [r.members, 0, 0, 0],
			Self::Recurring => [r.recurring, r.accounts, r.plan, r.register],
			Self::Tax => [r.tax, r.books, r.plan, r.register],
			Self::Proposals => [r.proposals, 0, 0, 0],
		});
		stamp
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Update {
	Unchanged,
	Refresh,
	Deferred,
}

impl Update {
	pub(crate) fn notice(self) -> Option<Element> {
		(self == Self::Deferred).then(|| crate::components::calm::status(En.live_draft()))
	}
}

// Keep this call site common to every subscriber, including the driver.
fn snapshot(id: &str) -> RwSignal<Option<BudgetChanges>> {
	remember_keyed(id, || None)
}

/// A deferred revision is consumed only once editing or saving finishes.
/// The first successful poll also closes the gap between the screen's
/// initial read and starting the watch.
#[track_caller]
pub(crate) fn observe<K: std::hash::Hash + ?Sized>(
	id: &str,
	key: &K,
	area: Area,
	editing: bool,
) -> Update {
	let current = snapshot(id).get().map(|r| area.stamp(r));
	let seen = remember_keyed(&(id, key), || current);
	let baseline = remember_keyed(&(id, key, "first"), || current);
	let last = seen.get_untracked();
	if baseline.get_untracked().is_none() && current.is_some() {
		baseline.set(current);
	}
	if last == current || current.is_none() {
		return Update::Unchanged;
	}
	if editing {
		return if last.is_some() || current != baseline.get_untracked() {
			Update::Deferred
		} else {
			Update::Unchanged
		};
	}
	seen.set(current);
	Update::Refresh
}

#[cfg(not(all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
pub(crate) fn watch(_: &Session, _: &Navigation, _: &str, _: impl Fn() + 'static) {}

#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
pub(crate) fn watch(
	session: &Session,
	navigation: &Navigation,
	id: &str,
	removed: impl Fn() + 'static,
) {
	drive(session, navigation, id, removed);
}

#[cfg(any(
	test,
	all(target_arch = "wasm32", any(feature = "web", feature = "native"))
))]
fn drive(session: &Session, navigation: &Navigation, id: &str, removed: impl Fn() + 'static) {
	use openbudget_api::Error;
	use openbudget_api::ServerException;

	use super::foreground;
	use super::session::SessionError;
	let generation = session.generation();
	if unsupported(generation) {
		return;
	}
	let in_budget = crate::navigation::entity_id(&navigation.current()).is_some();
	let key = (generation, id, in_budget, foreground::returns_seen());
	let counters = snapshot(id);
	let alive = remember_keyed(&key, || ());
	remember_keyed(&key, || {
		let session = session.clone();
		let navigation = navigation.clone();
		let id = id.to_owned();
		super::tasks::spawn(async move {
			let active = || {
				alive.try_get_untracked().is_some()
					&& session.generation() == generation
					&& session.is_signed_in()
					&& (!in_budget
						|| crate::navigation::entity_id(&navigation.current()).as_ref()
							== Some(&id))
			};
			let mut delay = 5;
			while active() && foreground::VISIBLE.get() {
				let since = counters.get_untracked();
				let result = session.poll_budget_changes(&id, since).await;
				if !active() {
					return;
				}
				match result {
					Ok(next) => {
						if next.is_some() && next != since {
							counters.set(next);
						}
						delay = 5;
					}
					Err(SessionError::Request(Error::Server {
						exception: Some(ServerException::Forbidden),
						..
					})) => {
						session.forget_entity(&id);
						removed();
						return;
					}
					// A server without this route answers NotFound too. Only the
					// budget's own read tells a deleted budget from that.
					Err(SessionError::Request(Error::Server {
						exception: Some(ServerException::NotFound),
						..
					})) => {
						let budget = session
							.request(|client, token| {
								let id = id.clone();
								async move { client.entity(&token, &id).await }
							})
							.await;
						if !active() {
							return;
						}
						match budget {
							Err(SessionError::Request(Error::Server {
								exception: Some(ServerException::Forbidden | ServerException::NotFound),
								..
							})) => {
								session.forget_entity(&id);
								removed();
								return;
							}
							Ok(_) => {
								mark_unsupported(generation);
								return;
							}
							Err(_) => delay = (delay * 2).min(60),
						}
					}
					Err(_) => delay = (delay * 2).min(60),
				}
				if !wait(delay).await {
					return;
				}
			}
		});
	});
}

#[cfg(any(
	test,
	all(target_arch = "wasm32", any(feature = "web", feature = "native"))
))]
thread_local! {
	// The session generation whose server has no change counters, plus one;
	// zero while none is known. Signing in again asks the server afresh.
	static UNSUPPORTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(any(
	test,
	all(target_arch = "wasm32", any(feature = "web", feature = "native"))
))]
fn unsupported(generation: u64) -> bool {
	UNSUPPORTED.with(|known| known.get() == generation.wrapping_add(1))
}

#[cfg(any(
	test,
	all(target_arch = "wasm32", any(feature = "web", feature = "native"))
))]
fn mark_unsupported(generation: u64) {
	UNSUPPORTED.with(|known| known.set(generation.wrapping_add(1)));
}

#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
async fn wait(seconds: u64) -> bool {
	wait_ms(seconds * 1000).await
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
pub(crate) async fn wait_ms(milliseconds: u64) -> bool {
	leptoskit::query::try_sleep(std::time::Duration::from_millis(milliseconds))
		.await
		.is_ok()
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) async fn wait_ms(milliseconds: u64) -> bool {
	let Some(window) = web_sys::window() else {
		return false;
	};
	let timer = js_sys::Promise::new(&mut |resolve, reject| {
		if let Err(error) = window.set_timeout_with_callback_and_timeout_and_arguments_0(
			&resolve,
			milliseconds as i32,
		) {
			let _ = reject.call1(&wasm_bindgen::JsValue::NULL, &error);
		}
	});
	wasm_bindgen_futures::JsFuture::from(timer).await.is_ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
async fn wait(_: u64) -> bool {
	false
}

pub(crate) fn stamp(id: &str, area: Area) -> Stamp {
	now(id, area).unwrap_or_default()
}

/// As [`stamp`], or nothing until the server has said how the budget stands.
pub(crate) fn now(id: &str, area: Area) -> Option<Stamp> {
	snapshot(id).get().map(|changes| area.stamp(changes))
}

#[cfg(test)]
mod tests {
	use leptoskit::reactive::Owner;
	use leptoskit::remember::ScreenState;

	use super::*;

	fn changes(before: BudgetChanges, after: BudgetChanges, area: Area) -> bool {
		area.stamp(before) != area.stamp(after)
	}

	#[test]
	fn a_transaction_refreshes_summaries_reports_and_the_register() {
		let old = BudgetChanges::default();
		let next = BudgetChanges { register: 1, ..old };
		for area in [Area::Plan, Area::Accounts, Area::Reports, Area::Register] {
			assert!(changes(old, next, area));
		}
		for area in [Area::Books, Area::Members, Area::Proposals] {
			assert!(!changes(old, next, area));
		}
	}

	#[test]
	fn an_account_refreshes_summary_balances_but_not_spending_reports() {
		let old = BudgetChanges::default();
		let next = BudgetChanges { accounts: 1, ..old };
		assert!(changes(old, next, Area::Accounts));
		assert!(!changes(old, next, Area::Reports));
	}

	#[test]
	fn a_draft_defers_changes_and_catches_up_once_on_close() {
		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		let build = |id: &str, plan: i64, editing| {
			owner.with(|| {
				screen.provide();
				let mut result = Update::Unchanged;
				screen.build(|| {
					snapshot(id).set(Some(BudgetChanges {
						plan,
						..Default::default()
					}));
					result = observe("home", "editor", Area::Plan, editing);
					View()
				});
				result
			})
		};
		assert_eq!(build("home", 1, true), Update::Unchanged);
		assert_eq!(build("other", 8, true), Update::Unchanged);
		assert_eq!(build("home", 2, true), Update::Deferred);
		assert_eq!(build("home", 3, true), Update::Deferred);
		assert_eq!(build("home", 3, false), Update::Refresh);
		assert_eq!(build("home", 3, false), Update::Unchanged);
	}

	#[tokio::test]
	async fn only_a_successful_watch_with_unchanged_counters_preserves_review() {
		use serde_json::json;

		use crate::routes::Budgets;
		use crate::test_api::Fixture;
		tokio::task::LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let nav = Navigation::new(Budgets::new());
				let counters = BudgetChanges::default();
				for (since, success) in [
					(None, true),
					(Some(counters), true),
					(Some(counters), false),
				] {
					let before = api.session.quiescent_requests().unwrap();
					let owner = Owner::new();
					let screen = owner.with(ScreenState::new);
					owner.with(|| {
						screen.provide();
						screen.build(|| {
							snapshot("home").set(since);
							drive(&api.session, &nav, "home", || {});
							View()
						});
					});
					let body = json!({"entityId": "home", "since": since});
					let request = api.expect("entity/changes", Some("test-token"), body).await;
					assert!(api.session.quiescent_requests().is_none());
					if success {
						request.reply(json!(null));
					} else {
						request.fail(503, json!(null));
					}
					tokio::time::timeout(crate::test_api::WAIT, async {
						while api.session.quiescent_requests().is_none() {
							tokio::task::yield_now().await;
						}
					})
					.await
					.unwrap();
					assert_eq!(
						api.session.requests_unchanged(&before),
						success && since.is_some()
					);
				}
			})
			.await;
	}

	/// The list of accounts outlives the screens that show it. Money spent
	/// with a widget was counted while its dashboard was open, and Accounts
	/// then showed the list from before.
	#[tokio::test]
	async fn accounts_catch_up_with_a_change_no_screen_of_theirs_saw() {
		use serde_json::json;

		use crate::services::budget_accounts::BudgetAccounts;
		use crate::test_api::Fixture;
		tokio::task::LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let session = api.session.clone();
				let owner = Owner::new();
				let screen = owner.with(ScreenState::new);
				let build = |register| {
					owner.with(|| {
						screen.provide();
						screen.build(|| {
							snapshot("home").set(Some(BudgetChanges {
								register,
								..Default::default()
							}));
							let accounts = BudgetAccounts::for_budget(&session, "home");
							if register == 0 {
								accounts.refresh(&session, "home");
							}
							accounts.keep_up(&session, "home");
							View()
						});
					});
				};
				for register in 0..2 {
					build(register);
					let request = api.next().await;
					assert_eq!(request.path, "account/list");
					request.reply(json!([]));
					api.quiet().await;
				}
				// Nothing has changed since.
				build(1);
				api.quiet().await;
			})
			.await;
	}

	#[tokio::test]
	async fn one_watch_per_budget_and_a_revocation_closes_the_screen() {
		use serde_json::json;

		use crate::routes::Budgets;
		use crate::routes::Plan;
		use crate::routes::Route;
		use crate::test_api::Fixture;
		tokio::task::LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let owner = Owner::new();
				let screen = owner.with(ScreenState::new);
				let nav = Navigation::new(Plan::new("home"));
				let before = api.session.quiescent_requests().unwrap();
				for _ in 0..3 {
					owner.with(|| {
						screen.provide();
						screen.build(|| {
							let go = nav.clone();
							drive(&api.session, &nav, "home", move || {
								go.replace(Budgets::new())
							});
							View()
						});
					});
				}
				api.expect(
					"entity/changes",
					Some("test-token"),
					json!({"entityId":"home","since":null}),
				)
				.await
				.fail(403, json!({"code":"ForbiddenException"}));
				api.quiet().await;
				assert!(matches!(nav.current(), Route::Budgets(_)));
				assert!(!api.session.requests_unchanged(&before));
			})
			.await;
	}

	/// Drives the watch for "home" on the Plan screen from a fresh screen,
	/// as opening the budget again would. The screen lives while the
	/// returned owner does.
	fn open_plan(api: &crate::test_api::Fixture, nav: &Navigation) -> Owner {
		use crate::routes::Budgets;
		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		owner.with(|| {
			screen.provide();
			screen.build(|| {
				let go = nav.clone();
				drive(&api.session, nav, "home", move || go.replace(Budgets::new()));
				View()
			});
		});
		owner
	}

	fn household() -> serde_json::Value {
		serde_json::json!({
			"id":"home","name":"Household","ownerId":"test-user","kind":"individual","countryCode":"GB","timeZone":"UTC",
			"accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,"baseCurrencyCode":"GBP","includeInNetWorth":true
		})
	}

	#[tokio::test]
	async fn a_server_without_counters_leaves_the_screen_alone_and_stops_asking() {
		use serde_json::json;

		use crate::routes::Plan;
		use crate::routes::Route;
		use crate::test_api::Fixture;
		tokio::task::LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let nav = Navigation::new(Plan::new("home"));
				let _first = open_plan(&api, &nav);
				api.expect("entity/changes", Some("test-token"), json!({"entityId":"home","since":null}))
					.await
					.fail(404, json!({"code":"NotFoundException","message":"Unknown endpoint: /entity/changes"}));
				api.expect("entity/get", Some("test-token"), json!({"entityId":"home"}))
					.await
					.reply(household());
				api.quiet().await;
				assert!(matches!(nav.current(), Route::Plan(_)));
				// Opening the budget again asks nothing more of this server.
				let _again = open_plan(&api, &nav);
				api.quiet().await;
				assert!(matches!(nav.current(), Route::Plan(_)));
			})
			.await;
	}

	#[tokio::test]
	async fn a_deleted_budget_closes_its_screen() {
		use serde_json::json;

		use crate::routes::Plan;
		use crate::routes::Route;
		use crate::test_api::Fixture;
		tokio::task::LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let nav = Navigation::new(Plan::new("home"));
				let before = api.session.quiescent_requests().unwrap();
				let _screen = open_plan(&api, &nav);
				api.expect("entity/changes", Some("test-token"), json!({"entityId":"home","since":null}))
					.await
					.fail(404, json!({"code":"NotFoundException","message":"Budget not found."}));
				api.expect("entity/get", Some("test-token"), json!({"entityId":"home"}))
					.await
					.fail(404, json!({"code":"NotFoundException","message":"Budget not found."}));
				api.quiet().await;
				assert!(matches!(nav.current(), Route::Budgets(_)));
				assert!(!api.session.requests_unchanged(&before));
			})
			.await;
	}

	#[tokio::test]
	async fn home_rereads_months_for_register_writes_and_only_worth_for_account_writes() {
		use leptoskit_testing::WidgetTester;
		use serde_json::json;

		use crate::components::budget_picker;
		use crate::routes::Budgets;
		use crate::services::session;
		use crate::test_api::Fixture;
		use crate::test_api::wait_for;
		tokio::task::LocalSet::new().run_until(async {
			crate::navigation::TEST_WIDTH.set(390.);
			budget_picker::PHONE_FIGURES.set(true);
			budget_picker::READS_WORTH.set(true);
			let mut api = Fixture::new().await;
			let session = api.session.clone();
			let owner = Owner::new();
			let screen = owner.with(ScreenState::new);
			let changes = owner.with(|| RwSignal::new(BudgetChanges::default()));
			let nav = Navigation::new(Budgets::new());
			let mut tester = WidgetTester::new(move || owner.with(|| {
				screen.provide();
				session::install(Ok(session.clone()));
				screen.build(|| {
					let revision = snapshot("home");
					if revision.get_untracked() != Some(changes.get()) {
						revision.set(Some(changes.get()));
					}
					crate::navigation::render(&nav)
				})
			}), 390., 844.).unwrap();
			api.expect("entity/list", Some("test-token"), json!({"includeArchived":null})).await.reply(json!([{
				"id":"home","name":"Household","ownerId":"test-user","kind":"individual","countryCode":"GB","timeZone":"UTC",
				"accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,"baseCurrencyCode":"GBP","includeInNetWorth":true
			}]));
			wait_for(&mut tester, "Household").await;
			for (register, accounts, months) in [(0,0,1), (1,0,1), (1,1,0)] {
				changes.set(BudgetChanges {register, accounts, ..Default::default()});
				tester.pump();
				let mut reports = 0;
				for _ in 0..(2+months) {
					let request = api.next().await;
					match request.path.as_str() {
						"report/monthSummaries" => {
							reports+=1;
							assert_eq!(request.body["entityId"], "home");
							request.reply(json!([]));
						}
						"report/netWorth" => request.reply(json!({"currencyCode":"GBP","asOf":"2026-09-15","assetsMinor":100,"liabilitiesMinor":0,"netWorthMinor":100,
							"isComplete":true,"hasStaleRates":false,"missingCurrencyCodes":[],"currencies":[],"entities":[],"accounts":[]})),
						path => panic!("unexpected read {path}"),
					}
				}
				assert_eq!(reports,months);
				wait_for(&mut tester, En.worth_combined()).await;
				api.quiet().await;
			}
		}).await;
	}
}
