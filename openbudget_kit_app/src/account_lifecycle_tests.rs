//! Account settings, deleting the account, exporting every budget and
//! deleting one budget, against a stub server.
//!
//! The first nine port the earlier app's account tests with their inputs
//! and assertions: two for the account deletion state (now the page and the
//! session), two for the account settings screen and five for the delete
//! account screen. Each keeps the earlier test's words in its name.

use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::budget_picker;
use crate::navigation;
use crate::routes::AccountSettings;
use crate::routes::Budgets;
use crate::routes::DeleteAccount;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::test_api::*;

const RENEWING: &str = "Cancel your OpenBudget Plus subscription before deleting your account.";
const FAILED: &str = "Could not delete your account. Please try again.";
const UNKNOWN: &str =
	"Could not confirm whether your account was deleted. Check your connection, then open this page again.";
/// What the stub server says in a refusal: never shown as it is.
const SERVER_WORDS: &str = "The server's own wording for this refusal.";
const PAYING: &str = "A payment you started for OpenBudget Plus may still be in progress. Try again once it shows as paid, or in two hours.";
const CONFIRM_ITS_YOU: &str = "Confirm it's you";
const NOTICE: &str =
	"Deleting your account is permanent. It cannot be undone and your data cannot be recovered.";

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn budget(id: &str, name: &str, owner: &str) -> Value {
	let mut budget = household();
	budget["id"] = json!(id);
	budget["name"] = json!(name);
	budget["ownerId"] = json!(owner);
	budget
}

impl Fixture {
	/// The next request that is not the budget shell's own read, which must
	/// be this one exactly.
	async fn account_call(&mut self, path: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			match request.path.as_str() {
				"entity/list" => request.reply(json!([household()])),
				"account/list" => request.reply(json!([])),
				"entity/get" => request.reply(household()),
				_ => {
					assert_eq!(request.path, path, "{}", request.body);
					assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
					assert_eq!(request.body, body, "body of {path}");
					return request;
				}
			}
		}
	}

	/// Answers the shell's reads until the stub is quiet, and fails on any
	/// other request.
	async fn only_shell(&mut self) {
		while let Ok(Some(request)) =
			tokio::time::timeout(std::time::Duration::from_millis(120), self.requests.recv())
				.await
		{
			match request.path.as_str() {
				"entity/list" => request.reply(json!([household()])),
				"account/list" => request.reply(json!([])),
				"entity/get" => request.reply(household()),
				other => panic!("unexpected request to {other}: {}", request.body),
			}
		}
	}
}

/// What the request to support says once it is sent.
const REQUEST_SENT: &str =
	"Request sent to support. Watch your email for verification. Your account is still active.";

/// A sign-in from a server that lets people delete their own account.
pub(crate) fn self_serve(token: &str) -> openbudget_api::AuthSuccess {
	let mut auth = credentials(token);
	auth.scope_names
		.push(openbudget_api::SELF_SERVE_DELETION_SCOPE.to_owned());
	auth
}

/// A stub server and a session signed in to a server that lets people
/// delete their own account, which every test here assumes unless it says
/// otherwise.
async fn self_serve_fixture() -> Fixture {
	let api = Fixture::new().await;
	api.session.sign_in(self_serve("test-token"));
	api
}

async fn open(api: &Fixture, route: impl Into<Route>) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(api.session.clone(), route);
	resize(&mut tester, 390.0, 2200.0);
	(tester, navigation)
}

/// More is taller than 2200 points: its account section is at the foot, so
/// these open it as the Settings tests do.
async fn open_more(api: &Fixture) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(
		api.session.clone(),
		crate::routes::More {
			entity_id: "home".into(),
		},
	);
	resize(&mut tester, 390.0, 2800.0);
	(tester, navigation)
}

async fn delete_page(api: &mut Fixture) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = open(api, DeleteAccount::new("home")).await;
	wait_for(&mut tester, NOTICE).await;
	(tester, navigation)
}

/// Types what the final button asks for: the fixture's session has no
/// remembered email, so the page asks for the fixed word.
pub(crate) fn type_confirmation(tester: &mut WidgetTester) {
	tester
		.enter_text(
			&Finder::label(En.account_life_confirm_type_word()),
			En.account_life_confirm_word(),
		)
		.unwrap();
	tester.pump();
}

/// Opens the confirmation, types the confirmation and confirms.
async fn confirm(tester: &mut WidgetTester) {
	press(tester, &button("Delete my account")).await;
	wait_for(tester, "Delete your account?").await;
	type_confirmation(tester);
	press(tester, &button("Delete forever")).await;
}

fn disabled(tester: &WidgetTester, finder: &Finder) {
	assert_eq!(
		tester.find(finder).unwrap().props.enabled,
		Some(false),
		"{finder:?} should be disabled"
	);
}

fn enabled(tester: &WidgetTester, finder: &Finder) {
	assert_ne!(
		tester.find(finder).unwrap().props.enabled,
		Some(false),
		"{finder:?} should be usable"
	);
}

#[test]
fn account_routes_round_trip_and_sit_under_more() {
	for (path, route) in [
		(
			"/budgets/home/more/account",
			Route::AccountSettings(AccountSettings::new("home")),
		),
		(
			"/budgets/home/more/delete-account",
			Route::DeleteAccount(DeleteAccount::new("home")),
		),
	] {
		let parsed = Route::parse(path).unwrap();
		assert_eq!(parsed, route);
		assert_eq!(parsed.href().as_str(), path);
		assert_eq!(navigation::entity_id(&parsed).as_deref(), Some("home"));
		assert_eq!(budget_picker::section_of(&parsed), Some("more"));
	}
}

// ── Deletion state (earlier `account_deletion_provider_test`) ───────────

#[tokio::test]
async fn delete_calls_delete_account_once_and_sets_the_state_to_unauthenticated() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.reply(Value::Null);
			tokio::time::timeout(WAIT, async {
				while navigation.current() != Route::Login {
					tester.pump();
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				}
			})
			.await
			.expect("the sign-in page should open");
			assert!(!api.session.is_signed_in());
			// The server ended every session: nothing is revoked.
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn a_refused_delete_keeps_the_user_signed_in_and_holds_the_error() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.fail(
					400,
					json!({"className": "ValidationException", "data": {"message": RENEWING}}),
				);
			wait_for(&mut tester, RENEWING).await;
			assert!(api.session.is_signed_in());
			assert_eq!(
				navigation.current(),
				Route::DeleteAccount(DeleteAccount::new("home"))
			);
		})
		.await;
}

// ── Account settings (earlier `account_settings_screen_test`) ───────────

#[tokio::test]
async fn account_settings_shows_who_is_signed_in_and_changes_the_password_by_email() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			api.session.remember_email("person@example.test");
			let (mut tester, navigation) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut tester, "person@example.test").await;
			tester.find(&Finder::text("Signed in as")).unwrap();
			absent(&tester, &Finder::text("Signs in with email and password"));
			absent(&tester, &Finder::text("Unavailable in this build"));
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			press(&mut tester, &button("Change password")).await;
			assert_eq!(navigation.current(), Route::ResetPassword);
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn account_settings_delete_account_opens_the_delete_page() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut tester, "Delete account").await;
			press(&mut tester, &button("Delete account")).await;
			wait_for(&mut tester, NOTICE).await;
			assert_eq!(
				navigation.current(),
				Route::DeleteAccount(DeleteAccount::new("home"))
			);
			enabled(&tester, &button("Delete my account"));
			api.only_shell().await;
		})
		.await;
}

// ── Delete account (earlier `delete_account_screen_test`) ───────────────

#[tokio::test]
async fn delete_account_explains_what_is_deleted() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (tester, _) = delete_page(&mut api).await;
			tester.find(&Finder::text(NOTICE)).unwrap();
			tester.find(&Finder::text("What gets deleted")).unwrap();
			let hint = En.account_life_subscription_hint();
			assert!(hint.contains("cancel it first"));
			tester.find(&Finder::text(hint)).unwrap();
			tester.find(&button("Delete my account")).unwrap();
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn delete_account_cancelling_the_confirmation_sends_nothing() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			press(&mut tester, &button("Delete my account")).await;
			wait_for(&mut tester, "Delete your account?").await;
			press(&mut tester, &button("Cancel")).await;
			wait_gone(&mut tester, &button("Delete forever")).await;
			api.only_shell().await;
			assert!(api.session.is_signed_in());
			assert_eq!(
				navigation.current(),
				Route::DeleteAccount(DeleteAccount::new("home"))
			);
		})
		.await;
}

#[tokio::test]
async fn delete_account_confirming_deletes_once_and_signs_out() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			let request = api.account_call("settings/deleteAccount", json!({})).await;
			// A second press while it runs sends nothing more.
			if let Some(again) = tester.find_all(&button("Delete forever")).first() {
				assert_eq!(again.props.enabled, Some(false));
			}
			request.reply(Value::Null);
			tokio::time::timeout(WAIT, async {
				while navigation.current() != Route::Login {
					tester.pump();
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				}
			})
			.await
			.expect("the sign-in page should open");
			assert!(!api.session.is_signed_in());
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn delete_account_renewing_subscription_says_so_and_stays_signed_in() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			// The server's own words differ, so seeing RENEWING proves the
			// page says its own text.
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.fail(
					400,
					json!({"className": "ValidationException", "data": {"message": SERVER_WORDS}}),
				);
			wait_for(&mut tester, RENEWING).await;
			assert!(api.session.is_signed_in());
			absent(&tester, &Finder::text(FAILED));
			absent(&tester, &Finder::text(SERVER_WORDS));
		})
		.await;
}

#[tokio::test]
async fn delete_account_any_other_failure_says_it_could_not_delete() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.fail(500, json!({}));
			wait_for(&mut tester, FAILED).await;
			assert!(api.session.is_signed_in());
			assert!(!tester.describe().contains("Exception"));
			// It can be tried again.
			enabled(&tester, &button("Delete my account"));
		})
		.await;
}

/// Answers the budget shell's reads while waiting for the page to land on
/// `route`.
async fn until_route(api: &mut Fixture, tester: &mut WidgetTester, navigation: &Navigation, route: Route) {
	tokio::time::timeout(WAIT, async {
		while navigation.current() != route {
			tester.pump();
			if let Ok(Some(request)) =
				tokio::time::timeout(std::time::Duration::from_millis(10), api.requests.recv()).await
			{
				match request.path.as_str() {
					"entity/list" => request.reply(json!([household()])),
					"account/list" => request.reply(json!([])),
					"entity/get" => request.reply(household()),
					other => panic!("unexpected request to {other}: {}", request.body),
				}
			}
		}
	})
	.await
	.unwrap_or_else(|_| panic!("the page never reached {route:?}"));
}

#[tokio::test]
async fn delete_account_asks_to_confirm_its_you_then_deletes_after_signing_in_again() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.fail(
					403,
					json!({"className": "ReauthenticationRequiredException", "data": {"message": SERVER_WORDS}}),
				);
			wait_for(&mut tester, CONFIRM_ITS_YOU).await;
			assert!(tester.get_by_text(En.account_life_sign_in_again_body()).is_ok());
			absent(&tester, &Finder::text(SERVER_WORDS));
			absent(&tester, &Finder::text(FAILED));
			assert!(api.session.is_signed_in(), "nothing changes until the person chooses");

			// Signing in again opens the sign-in sheet over this page.
			press(&mut tester, &button(En.account_life_sign_in_again_button())).await;
			assert!(api.session.credentials_expired());
			wait_for_widget(&mut tester, &Finder::label("Password")).await;
			assert_eq!(
				navigation.current(),
				Route::DeleteAccount(DeleteAccount::new("home"))
			);

			// A fresh sign-in returns to the page, which deletes this time.
			api.session.sign_in(self_serve("test-token"));
			wait_for(&mut tester, NOTICE).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.reply(Value::Null);
			until_route(&mut api, &mut tester, &navigation, Route::Login).await;
			assert!(!api.session.is_signed_in());
		})
		.await;
}

#[tokio::test]
async fn delete_account_while_a_payment_may_complete_says_so_in_its_own_words() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.fail(
					409,
					json!({"className": "PaymentInProgressException", "data": {"message": SERVER_WORDS}}),
				);
			wait_for(&mut tester, PAYING).await;
			absent(&tester, &Finder::text(SERVER_WORDS));
			assert!(api.session.is_signed_in());
			enabled(&tester, &button("Delete my account"));
		})
		.await;
}

#[tokio::test]
async fn a_lost_reply_finds_the_account_gone_and_signs_out() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			// The deletion went through, but its reply never arrives.
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.hang_up();
			// The page asks whether the account is still there; the server
			// no longer knows the session.
			tokio::time::timeout(WAIT, async {
				while navigation.current() != Route::Login {
					tester.pump();
					if let Ok(Some(request)) =
						tokio::time::timeout(std::time::Duration::from_millis(10), api.requests.recv()).await
					{
						assert_ne!(request.path, "settings/deleteAccount", "deletion is never sent twice");
						let class = if request.path == REFRESH_PATH {
							REFRESH_GONE.1
						} else {
							"AuthenticationRequiredException"
						};
						request.fail(401, json!({"className": class}));
					}
				}
			})
			.await
			.expect("the sign-in page should open");
			assert!(!api.session.is_signed_in());
			assert!(!api.session.credentials_expired());
			absent(&tester, &Finder::text(FAILED));
		})
		.await;
}

/// The answer the server gives a refresh once the account is deleted: its
/// refresh tokens went with it.
const REFRESH_GONE: (u16, &str) = (401, "RefreshTokenExpiredException");
const REFRESH_PATH: &str = "jwtRefresh/refreshAccessToken";

/// Answers the page's checks after a lost reply: the account is still
/// there for the first `there` checks, then gone, when the check is
/// refused and so is the refresh the session then tries, as the server
/// does for a deleted account. Returns the checks and the refreshes asked
/// for once the page settles (on the sign-in page, or `wait_text`).
async fn answer_checks(
	api: &mut Fixture,
	tester: &mut WidgetTester,
	navigation: &Navigation,
	there: usize,
	wait_text: &str,
) -> (usize, usize) {
	let mut checks = 0;
	let mut refreshes = 0;
	tokio::time::timeout(WAIT, async {
		while navigation.current() != Route::Login && tester.find_all(&Finder::text(wait_text)).is_empty() {
			tester.pump();
			if let Ok(Some(request)) =
				tokio::time::timeout(std::time::Duration::from_millis(5), api.requests.recv()).await
			{
				match request.path.as_str() {
					"entity/list" if checks < there => {
						checks += 1;
						request.reply(json!([household()]));
					}
					"entity/list" => {
						checks += 1;
						request.fail(401, json!({"className": "AuthenticationRequiredException"}));
					}
					REFRESH_PATH => {
						refreshes += 1;
						assert_eq!(request.body, json!({"refreshToken": "refresh-token"}));
						request.fail(REFRESH_GONE.0, json!({"className": REFRESH_GONE.1}));
					}
					"account/list" => request.reply(json!([])),
					"entity/get" => request.reply(household()),
					other => panic!("unexpected request to {other}: {}", request.body),
				}
			}
		}
	})
	.await
	.expect("the page should settle");
	(checks, refreshes)
}

#[tokio::test]
async fn a_lost_reply_and_a_deletion_still_committing_finds_the_account_gone_on_a_later_check() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.hang_up();
			// The first check runs before the deletion commits; a later one
			// finds the account gone.
			let (checks, refreshes) = answer_checks(&mut api, &mut tester, &navigation, 1, UNKNOWN).await;
			// Refused, and its refresh refused too: the account is gone. The
			// device signs out for good, with no sheet asking to sign in again.
			assert_eq!(navigation.current(), Route::Login);
			assert_eq!((checks, refreshes), (2, 1));
			assert!(!api.session.is_signed_in());
			assert!(!api.session.credentials_expired());
			absent(&tester, &Finder::text(FAILED));
			absent(&tester, &Finder::text(UNKNOWN));
		})
		.await;
}

#[tokio::test]
async fn a_lost_reply_with_the_account_still_there_says_it_could_not_be_confirmed() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.hang_up();
			let (checks, refreshes) =
				answer_checks(&mut api, &mut tester, &navigation, usize::MAX, UNKNOWN).await;
			assert_eq!((checks, refreshes), (4, 0), "the page asks a few times before it speaks");
			wait_for(&mut tester, UNKNOWN).await;
			absent(&tester, &Finder::text(FAILED));
			assert!(api.session.is_signed_in());
			assert_eq!(
				navigation.current(),
				Route::DeleteAccount(DeleteAccount::new("home"))
			);
		})
		.await;
}

#[tokio::test]
async fn the_final_button_waits_for_the_accounts_email() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			api.session.remember_email("person@example.test");
			let (mut tester, _) = delete_page(&mut api).await;
			press(&mut tester, &button("Delete my account")).await;
			wait_for(&mut tester, "Delete your account?").await;
			let label = En.account_life_confirm_type_email("person@example.test");
			let forever = button("Delete forever");
			disabled(&tester, &forever);
			crate::components::calm::assert_disabled_controls_say_why(&tester);

			tester.enter_text(&Finder::label(&label), "someone@example.test").unwrap();
			tester.pump();
			disabled(&tester, &forever);
			tester.enter_text(&Finder::label(&label), " Person@Example.test ").unwrap();
			tester.pump();
			enabled(&tester, &forever);
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn settings_lead_to_a_confirmed_deletion_and_the_sign_in_page() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = open_more(&api).await;
			api.only_shell().await;
			wait_for(&mut tester, "Your account").await;
			press(&mut tester, &link("Account settings")).await;
			wait_for(&mut tester, "Delete account").await;
			assert!(tester.get_by_text(En.account_life_export_files()).is_ok());
			press(&mut tester, &button("Delete account")).await;
			wait_for(&mut tester, NOTICE).await;
			assert!(tester.get_by_text(En.account_life_delete_emailed()).is_ok());
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.reply(Value::Null);
			until_route(&mut api, &mut tester, &navigation, Route::Login).await;
			assert!(!api.session.is_signed_in());
			api.only_shell().await;
		})
		.await;
}

// ── Export ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn export_hands_the_signed_link_to_the_platform() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut tester, "Export all budgets").await;
			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Export all budgets")).await;
			let link = "https://app.openbudget.test/account/export/token.json";
			api.account_call("settings/createExportLink", json!({}))
				.await
				.reply(json!(link));
			wait_for(&mut tester, En.account_life_export_opened()).await;
			assert_eq!(
				crate::receipt_entry::TEST_OPENED.take().unwrap(),
				vec![link.to_owned()]
			);
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn export_that_cannot_be_prepared_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut tester, "Export all budgets").await;
			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Export all budgets")).await;
			api.account_call("settings/createExportLink", json!({}))
				.await
				.fail(500, json!({}));
			wait_for(&mut tester, En.account_life_export_failed()).await;
			assert!(
				crate::receipt_entry::TEST_OPENED
					.take()
					.unwrap()
					.is_empty()
			);
			enabled(&tester, &button("Export all budgets"));
		})
		.await;
}

#[tokio::test]
async fn export_without_a_way_to_open_files_says_this_device_cannot_save() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut tester, "Export all budgets").await;
			// No test hook: this host has no browser to open.
			crate::receipt_entry::TEST_OPENED.set(None);
			press(&mut tester, &button("Export all budgets")).await;
			api.account_call("settings/createExportLink", json!({}))
				.await
				.reply(json!("https://app.openbudget.test/account/export/token.json"));
			wait_for(&mut tester, En.account_life_export_cannot_save()).await;
		})
		.await;
}

#[tokio::test]
async fn a_phone_opens_account_settings_before_the_budget_loads_and_returns_to_more() {
	LocalSet::new()
		.run_until(async {
			let api = self_serve_fixture().await;
			let more = crate::routes::More { entity_id: "home".into() };
			let (mut tester, navigation) = mount(api.session.clone(), more.clone());
			resize(&mut tester, 320.0, 568.0);
			let entry = link("Account settings");
			let frame = tester.get(&entry).unwrap().frame;
			assert!(frame.height >= 44.0 && frame.y >= 0.0 && frame.y + frame.height <= 568.0);
			assert!(frame.y + frame.height <= tester.get(&link("Goals")).unwrap().frame.y);
			press(&mut tester, &entry).await;
			wait_for(&mut tester, "Signed in").await;
			absent(&tester, &Finder::text("Signs in with email and password"));
			assert_eq!(
				navigation.current(),
				Route::AccountSettings(AccountSettings::new("home"))
			);
			press(&mut tester, &button("Back to More")).await;
			assert_eq!(navigation.current(), Route::More(more));
			assert!(!navigation.can_go_back());
		})
		.await;
}

#[tokio::test]
async fn desktop_account_settings_returns_to_the_budget_screen_that_opened_it() {
	LocalSet::new()
		.run_until(async {
			let api = self_serve_fixture().await;
			let origin = crate::routes::Reflect::new("home");
			let (mut tester, navigation) = mount(api.session.clone(), origin.clone());
			resize(&mut tester, 1440.0, 900.0);
			press(&mut tester, &link("Account settings")).await;
			wait_for(&mut tester, "Export all budgets").await;
			press(&mut tester, &button("Back to Budget")).await;
			assert_eq!(navigation.current(), Route::Reflect(origin));
			assert!(!navigation.can_go_back());
		})
		.await;
}

#[tokio::test]
async fn account_settings_opened_directly_stays_in_its_own_budget() {
	LocalSet::new()
		.run_until(async {
			let api = self_serve_fixture().await;
			let (mut tester, navigation) = open(&api, AccountSettings::new("home")).await;
			resize(&mut tester, 1440.0, 900.0);
			press(&mut tester, &button("Back to More")).await;
			assert_eq!(navigation.current().href().as_str(), "/budgets/home/more");
			assert!(!navigation.can_go_back());
		})
		.await;
}

// ── Deleting a budget from the list ─────────────────────────────────────

async fn picker(api: &mut Fixture, budgets: Value) -> WidgetTester {
	picker_and_navigation(api, budgets).await.0
}

async fn picker_and_navigation(api: &mut Fixture, budgets: Value) -> (WidgetTester, Navigation) {
	navigation::TEST_WIDTH.set(390.0);
	let (mut tester, navigation) = mount(api.session.clone(), Budgets::new());
	api.expect(
		"entity/list",
		Some("test-token"),
		json!({"includeArchived": null}),
	)
	.await
	.reply(budgets);
	resize(&mut tester, 390.0, 2200.0);
	wait_for_widget(&mut tester, &link("Household")).await;
	(tester, navigation)
}

#[tokio::test]
async fn only_owned_budgets_are_offered_and_the_name_must_match() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let mut tester = picker(
				&mut api,
				json!([
					household(),
					budget("shared", "Shared flat", "someone-else")
				]),
			)
			.await;
			press(&mut tester, &button("Delete a budget")).await;
			wait_for(&mut tester, En.account_life_budget_delete_intro()).await;
			tester.find(&button("Delete Household")).unwrap();
			absent(&tester, &button("Delete Shared flat"));

			press(&mut tester, &button("Delete Household")).await;
			wait_for(&mut tester, &En.budget_delete_warning("Household")).await;
			let confirm = button(En.budget_delete_confirm());
			disabled(&tester, &confirm);
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			tester
				.enter_text(&Finder::label("Type Household to confirm"), "household")
				.unwrap();
			tester.pump();
			disabled(&tester, &confirm);
			crate::components::calm::assert_disabled_controls_say_why(&tester);

			press(&mut tester, &button("Keep it")).await;
			wait_gone(&mut tester, &confirm).await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_deleted_budget_leaves_the_list_and_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let studio = budget("studio", "Studio", "test-user");
			let mut tester = picker(&mut api, json!([household(), studio.clone()])).await;
			press(&mut tester, &button("Delete a budget")).await;
			press(&mut tester, &button("Delete Studio")).await;
			tester
				.enter_text(&Finder::label("Type Studio to confirm"), "Studio")
				.unwrap();
			press(&mut tester, &button(En.budget_delete_confirm())).await;
			api.expect(
				"entity/delete",
				Some("test-token"),
				json!({"entityId": "studio", "confirmName": "Studio"}),
			)
			.await
			.reply(Value::Null);
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived": null}),
			)
			.await
			.reply(json!([household()]));
			wait_for(&mut tester, "Studio was deleted.").await;
			wait_for_widget(&mut tester, &link("Household")).await;
			absent(&tester, &link("Studio"));
			assert!(api.session.budget_entity("studio").is_none());
		})
		.await;
}

#[tokio::test]
async fn the_servers_refusals_are_said_in_plain_words() {
	LocalSet::new()
		.run_until(async {
			for (status, class, message) in [
				(
					400,
					"ValidationException",
					En.budget_delete_mismatch(),
				),
				(
					403,
					"ForbiddenException",
					En.budget_delete_owner(),
				),
				(500, "", En.budget_delete_failed()),
			] {
				let mut api = self_serve_fixture().await;
				let mut tester = picker(&mut api, json!([household()])).await;
				press(&mut tester, &button("Delete a budget")).await;
				press(&mut tester, &button("Delete Household")).await;
				tester
					.enter_text(&Finder::label("Type Household to confirm"), "Household")
					.unwrap();
				press(&mut tester, &button(En.budget_delete_confirm())).await;
				let request = api
					.expect(
						"entity/delete",
						Some("test-token"),
						json!({"entityId": "home", "confirmName": "Household"}),
					)
					.await;
				let body = if class.is_empty() {
					json!({})
				} else {
					json!({"className": class, "data": {"message": "x"}})
				};
				request.fail(status, body);
				wait_for(&mut tester, message).await;
				assert!(!tester.describe().contains("Exception"));
				// The budget stays and can be tried again.
				tester.find(&link("Household")).unwrap();
				enabled(&tester, &button(En.budget_delete_confirm()));
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn a_budget_already_gone_is_said_and_the_list_reloads() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let mut tester = picker(&mut api, json!([household()])).await;
			press(&mut tester, &button("Delete a budget")).await;
			press(&mut tester, &button("Delete Household")).await;
			tester
				.enter_text(&Finder::label("Type Household to confirm"), "Household")
				.unwrap();
			press(&mut tester, &button(En.budget_delete_confirm())).await;
			api.expect(
				"entity/delete",
				Some("test-token"),
				json!({"entityId": "home", "confirmName": "Household"}),
			)
			.await
			.fail(
				404,
				json!({"className": "NotFoundException", "data": {"message": "x"}}),
			);
			wait_for(&mut tester, En.account_life_budget_gone()).await;
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived": null}),
			)
			.await
			.reply(json!([]));
			wait_gone(&mut tester, &link("Household")).await;
		})
		.await;
}

// ── Which way to delete the account: the server's setting ───────────────

#[tokio::test]
async fn with_self_serve_deletion_more_and_your_budgets_open_the_delete_page() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = open_more(&api).await;
			api.only_shell().await;
			wait_for(&mut tester, "Your account").await;
			let entry = button(En.account_life_delete_entry());
			assert_eq!(tester.find_all(&entry).len(), 1, "one entry");
			press(&mut tester, &entry).await;
			absent(&tester, &button("Send deletion request"));
			until_route(
				&mut api,
				&mut tester,
				&navigation,
				Route::DeleteAccount(DeleteAccount::new("home")),
			)
			.await;
			wait_for(&mut tester, NOTICE).await;

			let mut api = self_serve_fixture().await;
			let (mut tester, navigation) = picker_and_navigation(&mut api, json!([household()])).await;
			let entry = button(En.account_life_delete_entry());
			assert_eq!(tester.find_all(&entry).len(), 1, "one entry");
			press(&mut tester, &entry).await;
			absent(&tester, &button("Send deletion request"));
			until_route(
				&mut api,
				&mut tester,
				&navigation,
				Route::DeleteAccount(DeleteAccount::new("home")),
			)
			.await;
		})
		.await;
}

#[tokio::test]
async fn a_refusal_offers_the_request_to_support() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = delete_page(&mut api).await;
			absent(&tester, &button("Send deletion request"));
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.fail(
					400,
					json!({"className": "ValidationException", "data": {"message": SERVER_WORDS}}),
				);
			wait_for(&mut tester, RENEWING).await;
			wait_for(&mut tester, En.account_life_ask_support_instead()).await;
			press(&mut tester, &button("Request account deletion")).await;
			press(&mut tester, &button("Send deletion request")).await;
			api.account_call("auth/requestAccountDeletion", json!({"confirm": true}))
				.await
				.reply(json!({"submitted": true}));
			wait_for(&mut tester, REQUEST_SENT).await;
			assert!(api.session.is_signed_in());
		})
		.await;
}

#[tokio::test]
async fn when_the_server_says_self_serve_is_off_the_page_turns_to_the_request() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut tester, _) = delete_page(&mut api).await;
			confirm(&mut tester).await;
			api.account_call("settings/deleteAccount", json!({}))
				.await
				.fail(
					403,
					json!({"className": "SelfServeDeletionUnavailableException", "data": {"message": SERVER_WORDS}}),
				);
			wait_for(&mut tester, En.account_life_delete_unavailable()).await;
			absent(&tester, &Finder::text(SERVER_WORDS));
			absent(&tester, &button("Delete my account"));
			press(&mut tester, &button("Request account deletion")).await;
			press(&mut tester, &button("Send deletion request")).await;
			api.account_call("auth/requestAccountDeletion", json!({"confirm": true}))
				.await
				.reply(json!({"submitted": true}));
			wait_for(&mut tester, REQUEST_SENT).await;
		})
		.await;
}

#[tokio::test]
async fn without_self_serve_deletion_every_way_in_is_the_request_to_support() {
	LocalSet::new()
		.run_until(async {
			// A sign-in without the scope, as from a server with the setting
			// off: the delete page opened by its address offers the request.
			let mut api = Fixture::new().await;
			assert!(!api.session.self_serve_deletion());
			let (mut tester, _) = open(&api, DeleteAccount::new("home")).await;
			wait_for(&mut tester, En.account_life_delete_unavailable()).await;
			absent(&tester, &Finder::text(NOTICE));
			absent(&tester, &button("Delete my account"));
			press(&mut tester, &button("Request account deletion")).await;
			press(&mut tester, &button("Send deletion request")).await;
			api.account_call("auth/requestAccountDeletion", json!({"confirm": true}))
				.await
				.reply(json!({"submitted": true}));
			wait_for(&mut tester, REQUEST_SENT).await;
			api.only_shell().await;

			// Account settings: the export, and the request instead of a way
			// to the delete page.
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut tester, "Export all budgets").await;
			tester.find(&button("Request account deletion")).unwrap();
			absent(&tester, &button(En.account_life_delete_title()));
			press(&mut tester, &button("Request account deletion")).await;
			wait_for(&mut tester, "Send deletion request").await;
			api.only_shell().await;
			assert_eq!(
				navigation.current(),
				Route::AccountSettings(AccountSettings::new("home"))
			);

			// Your budgets: the request, as before.
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = picker_and_navigation(&mut api, json!([household()])).await;
			press(&mut tester, &button("Request account deletion")).await;
			wait_for(&mut tester, "Send deletion request").await;
			assert_eq!(navigation.current(), Route::Budgets(Budgets::new()));
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn each_sign_in_carries_the_servers_setting() {
	let api = Fixture::new().await;
	assert!(!api.session.self_serve_deletion());
	api.session.sign_in(self_serve("test-token"));
	assert!(api.session.self_serve_deletion());
	api.session.sign_in(credentials("test-token"));
	assert!(!api.session.self_serve_deletion());
}

#[tokio::test]
async fn account_verification_is_opt_in_and_requires_confirmation_to_remove_a_method() {
	LocalSet::new()
		.run_until(async {
			let mut api = self_serve_fixture().await;
			let (mut ui, _) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut ui, "Two-step verification").await;
			api.only_shell().await;
			press(&mut ui, &button("Manage verification")).await;
			api.account_call("auth/verification", json!({"action":"status"}))
				.await
				.reply(json!({
					"result":"status","fresh":true, "passkeys":[],
					"status":{"totp":true,"recovery_codes":7,"passkeys":0}
				}));
			wait_for(&mut ui, "Remove authenticator app").await;
			absent(&ui, &button("Add a passkey"));
			press(&mut ui, &button("Remove authenticator app")).await;
			wait_for(&mut ui, "Remove authenticator").await;
			api.only_shell().await;
			press(&mut ui, &button("Close verification")).await;
			wait_for(&mut ui, "Manage verification").await;
			api.only_shell().await;
		})
		.await;
}

const OTHER_DEVICES: &str = "Sign out other devices";
const END_OTHERS: &str = "End other sessions";
const END_WARNING: &str =
	"This will end every other session on your account. You’ll stay signed in here.";

async fn confirm_other_devices(ui: &mut WidgetTester, api: &mut Fixture) -> Request {
	press(ui, &button(OTHER_DEVICES)).await;
	wait_for(ui, END_WARNING).await;
	press(ui, &button(END_OTHERS)).await;
	let request = api.account_call("auth/signOutOthers", json!({})).await;
	wait_for(ui, "Signing out other devices…").await;
	absent(ui, &button(END_OTHERS));
	absent(ui, &button(OTHER_DEVICES));
	request
}

#[tokio::test]
async fn sign_out_other_devices_requires_confirmation_and_keeps_the_current_session() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let generation = api.session.generation();
			let (mut ui, navigation) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut ui, OTHER_DEVICES).await;
			api.only_shell().await;
			press(&mut ui, &button(OTHER_DEVICES)).await;
			wait_for(&mut ui, END_WARNING).await;
			press(&mut ui, &button("Cancel sign-out")).await;
			wait_for(&mut ui, OTHER_DEVICES).await;
			absent(&ui, &button(END_OTHERS));
			api.only_shell().await;

			for (count, message) in [
				(2, "Ended 2 other sessions. You’re still signed in here."),
				(1, "Ended 1 other session. You’re still signed in here."),
				(0, "There were no other sessions to end."),
			] {
				confirm_other_devices(&mut ui, &mut api)
					.await
					.reply(json!({"ended":count}));
				wait_for(&mut ui, message).await;
				assert_eq!(navigation.current(), AccountSettings::new("home").into());
				assert!(api.session.is_signed_in());
				assert_eq!(api.session.generation(), generation);
				api.only_shell().await;
			}
		})
		.await;
}

#[tokio::test]
async fn sign_out_other_devices_handles_failure_and_ignores_a_late_reply_after_account_switch() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut ui, _) = open(&api, AccountSettings::new("home")).await;
			wait_for(&mut ui, OTHER_DEVICES).await;
			confirm_other_devices(&mut ui, &mut api).await.hang_up();
			let failure =
				"Couldn’t confirm sign-out on other devices. Check your connection and try again.";
			wait_for(&mut ui, failure).await;
			assert!(api.session.is_signed_in());
			api.only_shell().await;
			confirm_other_devices(&mut ui, &mut api)
				.await
				.fail(401, json!({"message":SERVER_WORDS}));
			wait_for(&mut ui, "Sign in again to end other sessions.").await;
			absent(&ui, &Finder::text(SERVER_WORDS));
			api.only_shell().await;
			let pending = confirm_other_devices(&mut ui, &mut api).await;
			let mut replacement = credentials("replacement");
			replacement.auth_user_id = "another-user".into();
			api.session.sign_in(replacement);
			ui.pump();
			pending.reply(json!({"ended":1}));
			tokio::time::timeout(WAIT, async {
				while api.session.quiescent_requests().is_none() {
					tokio::task::yield_now().await;
				}
			})
			.await
			.unwrap();
			wait_for(&mut ui, OTHER_DEVICES).await;
			assert_eq!(api.session.account_id().as_deref(), Some("another-user"));
			absent(
				&ui,
				&Finder::text("Ended 1 other session. You’re still signed in here."),
			);
			absent(&ui, &Finder::text(failure));
			api.only_shell().await;
		})
		.await;
}

#[tokio::test]
async fn offline_logout_points_to_sign_out_other_devices_without_issuing_it() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut login = credentials("test-token");
			login.token_expires_at = Some((chrono::Utc::now() + chrono::TimeDelta::minutes(5)).to_rfc3339());
			api.session.sign_in(login);
			let (mut ui, navigation) = open_more(&api).await;
			api.only_shell().await;
			press(&mut ui, &button("Sign out")).await;
			let request = api.account_call("auth/signOut", json!({})).await;
			assert_eq!(navigation.current(), Route::Login);
			assert!(!api.session.is_signed_in());
			request.hang_up();
			wait_for(&mut ui, "Signed out here. OpenBudget could not confirm the server session ended. When you’re online, sign in and choose Account settings → Sign out other devices.").await;
			api.only_shell().await;
		})
		.await;
}
