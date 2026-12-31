//! Signing in, registering, resetting a password and an expired session,
//! against a stub server: every error beside its field with the next step,
//! recovery when a reset is uncertain, and the sign-in sheet over the screen it ended on.

use leptoskit::native::Role;
use leptoskit::native::reactive::GetUntracked;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::entry_form::UNANSWERED;
use crate::components::entry_form::UNREACHABLE;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Register;
use crate::routes::ResetPassword;
use crate::routes::Route;
use crate::test_api::*;

const EMAIL: &str = "sam@example.com";
const REFUSED: &str = "That email and password do not match. Check both, or reset your password.";

fn alert(text: &str) -> Finder {
	Finder::aria_role(Role::Alert, text)
}

fn value(tester: &WidgetTester, label: &str) -> Option<String> {
	tester
		.find(&Finder::label(label))
		.unwrap()
		.props
		.value
		.clone()
}

/// The latest request for focus on the field labelled `label`.
fn focus_of(tester: &WidgetTester, label: &str) -> Option<u64> {
	tester
		.find(&Finder::label(label))
		.unwrap()
		.props
		.focus_request
}

fn type_in(tester: &mut WidgetTester, label: &str, text: &str) {
	tester.enter_text(&Finder::label(label), text).unwrap();
}

async fn entry(
	api: &Fixture,
	route: impl Into<Route>,
) -> (WidgetTester, crate::routes::Navigation) {
	let (mut tester, navigation) = mount(api.session.clone(), route);
	resize(&mut tester, 390.0, 1400.0);
	(tester, navigation)
}

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn signed_in_as(user: &str, token: &str) -> Value {
	let mut auth = auth(token);
	auth["authUserId"] = json!(user);
	auth
}

impl Fixture {
	/// Asserts nothing is sent but a wide window's sidebar account list.
	async fn quiet_but_sidebar(&mut self) {
		while let Ok(Some(request)) =
			tokio::time::timeout(std::time::Duration::from_millis(120), self.requests.recv()).await
		{
			assert_eq!(request.path, "account/list", "nothing else is sent");
			request.reply(json!([]));
		}
	}

	/// The next request, skipping a wide window's sidebar account list.
	async fn wanted(&mut self, path: &str) -> Request {
		loop {
			let request = self.next().await;
			if request.path == "account/list" {
				request.reply(json!([]));
				continue;
			}
			assert_eq!(request.path, path);
			return request;
		}
	}
}

// ── Sign in ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn sign_in_checks_each_field_before_sending_and_says_what_to_do_beside_it() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, _) = entry(&api, Login).await;
			assert_eq!(focus_of(&tester, "Email"), None);

			tester.tap(&button("Sign in")).unwrap();
			tester.find(&alert("Enter your email address.")).unwrap();
			// Focus moves to the field the error is about.
			let first = focus_of(&tester, "Email");
			assert!(first.is_some());
			// The field itself says it is wrong, and why.
			let email = tester.find(&Finder::label("Email")).unwrap();
			assert_eq!(
				email.props.aria.as_ref().unwrap().description.as_deref(),
				Some("Enter your email address.")
			);

			type_in(&mut tester, "Email", "sam");
			// Typing clears the error it was about.
			absent(&tester, &alert("Enter your email address."));
			tester.tap(&button("Sign in")).unwrap();
			tester
				.find(&alert(
					"Check the email address. It needs an @, as in sam@example.com.",
				))
				.unwrap();
			// Each new error asks again.
			let to_email = focus_of(&tester, "Email");
			assert_ne!(to_email, first);

			type_in(&mut tester, "Email", EMAIL);
			assert_eq!(focus_of(&tester, "Password"), None);
			tester.tap(&button("Sign in")).unwrap();
			tester.find(&alert("Enter your password.")).unwrap();
			assert!(focus_of(&tester, "Password").is_some());
			assert_eq!(
				focus_of(&tester, "Email"),
				to_email,
				"an error about the password leaves the email alone"
			);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_refused_sign_in_keeps_what_was_typed_and_leads_to_a_reset() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, navigation) = entry(&api, Login).await;
			type_in(&mut tester, "Email", EMAIL);
			type_in(&mut tester, "Password", "wrong horse");
			tester.tap(&button("Sign in")).unwrap();
			let before = focus_of(&tester, "Password");
			api.expect(
				"emailIdp/login",
				None,
				json!({"email": EMAIL, "password": "wrong horse"}),
			)
			.await
			.fail(400, json!({}));
			wait_for_widget(&mut tester, &alert(REFUSED)).await;
			// The refusal is said beside the password, and focus goes there.
			assert_ne!(focus_of(&tester, "Password"), before);
			assert!(focus_of(&tester, "Password").is_some());
			assert_eq!(value(&tester, "Email").as_deref(), Some(EMAIL));
			assert_eq!(
				api.session.entry_email.get_untracked(),
				EMAIL,
				"the email stays for the other entry screens"
			);
			// No resting Retry: Sign in is the way to try again.
			absent(&tester, &button("Retry"));

			tester.tap(&link("Forgot your password?")).unwrap();
			assert_eq!(navigation.current(), ResetPassword.into());
			wait_for_widget(&mut tester, &Finder::label("Email")).await;
			assert_eq!(value(&tester, "Email").as_deref(), Some(EMAIL));
		})
		.await;
}

#[tokio::test]
async fn a_server_that_cannot_be_reached_is_said_above_the_button() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, navigation) = entry(&api, Login).await;
			type_in(&mut tester, "Email", EMAIL);
			type_in(&mut tester, "Password", "correct horse");

			tester.tap(&button("Sign in")).unwrap();
			api.next().await.hang_up();
			wait_for(&mut tester, UNREACHABLE).await;

			tester.tap(&button("Sign in")).unwrap();
			api.next().await.fail(503, json!({}));
			wait_for(&mut tester, UNANSWERED).await;

			tester.tap(&button("Sign in")).unwrap();
			api.next().await.reply(auth("fresh"));
			wait_for_widget(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Your budgets"),
			)
			.await;
			assert!(api.session.is_signed_in());
			assert_eq!(api.session.email().as_deref(), Some(EMAIL));
			let _ = navigation;
		})
		.await;
}

// ── Register ────────────────────────────────────────────────────────────

#[tokio::test]
async fn registration_says_where_the_code_went_and_can_send_another() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, _) = entry(&api, Register).await;
			tester.get_by_text("Step 1 of 3").unwrap();
			tester.get(&Finder::label("Step 1 of 3: Your email")).unwrap();
			tester.tap(&button("Send a code")).unwrap();
			tester.find(&alert("Enter your email address.")).unwrap();
			api.quiet().await;

			type_in(&mut tester, "Email", EMAIL);
			tester.tap(&button("Send a code")).unwrap();
			api.expect("emailIdp/startRegistration", None, json!({"email": EMAIL}))
				.await
				.reply(json!("request-1"));
			wait_for(
				&mut tester,
				"We sent a code to sam@example.com. It can take a minute to arrive.",
			)
			.await;
			tester.get_by_text("Step 2 of 3").unwrap();
			tester.get(&Finder::label("Step 2 of 3: The code")).unwrap();
			let code = tester.find(&Finder::label("Verification code")).unwrap();
			assert_eq!(
				code.props.aria.as_ref().unwrap().description.as_deref(),
				Some("Type the code from the email."),
				"the field says what goes in it"
			);

			type_in(&mut tester, "Verification code", "1111");
			tester.tap(&button("Continue")).unwrap();
			let before = focus_of(&tester, "Verification code");
			api.expect(
				"emailIdp/verifyRegistrationCode",
				None,
				json!({"accountRequestId": "request-1", "verificationCode": "1111"}),
			)
			.await
			.fail(400, json!({}));
			let wrong = "That code did not work. Check the newest email, or send a new code.";
			wait_for_widget(&mut tester, &alert(wrong)).await;
			assert_ne!(focus_of(&tester, "Verification code"), before);
			assert_eq!(value(&tester, "Verification code").as_deref(), Some("1111"));

			tester.tap(&button("Send a new code")).unwrap();
			api.expect("emailIdp/startRegistration", None, json!({"email": EMAIL}))
				.await
				.reply(json!("request-2"));
			wait_for(&mut tester, "A new code is on its way to sam@example.com.").await;
			absent(&tester, &alert(wrong));

			tester.tap(&button("Use a different email")).unwrap();
			tester.get_by_text("Step 1 of 3").unwrap();
			assert_eq!(value(&tester, "Email").as_deref(), Some(EMAIL));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_refused_password_says_to_try_a_longer_one() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, navigation) = entry(&api, Register).await;
			type_in(&mut tester, "Email", EMAIL);
			tester.tap(&button("Send a code")).unwrap();
			api.next().await.reply(json!("request"));
			wait_for_widget(&mut tester, &Finder::label("Verification code")).await;
			type_in(&mut tester, "Verification code", "004321");
			tester.tap(&button("Continue")).unwrap();
			api.next().await.reply(json!("registration"));
			wait_for_widget(&mut tester, &button("Create account")).await;

			tester.tap(&button("Create account")).unwrap();
			tester.find(&alert("Choose a password.")).unwrap();
			type_in(&mut tester, "Password", "short");
			tester.tap(&button("Create account")).unwrap();
			api.expect(
				"emailIdp/finishRegistration",
				None,
				json!({"registrationToken": "registration", "password": "short"}),
			)
			.await
			.fail(400, json!({}));
			wait_for_widget(
				&mut tester,
				&alert(
					"That password was not accepted. Try a longer one, or send a new code if it \
					 keeps failing.",
				),
			)
			.await;

			type_in(&mut tester, "Password", "a much longer passphrase");
			tester.tap(&button("Create account")).unwrap();
			api.next().await.reply(auth("new-account"));
			// Home opens the budgets once it is drawn.
			wait_for_widget(&mut tester, &Finder::test_id("picker-pencil")).await;
			api.wanted("entity/list").await.reply(json!([]));
			wait_for_widget(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Set up your budget"),
			)
			.await;
			assert_eq!(api.session.email().as_deref(), Some(EMAIL));
			let _ = navigation;
		})
		.await;
}

// ── Reset ───────────────────────────────────────────────────────────────

fn reset_refused(reason: &str) -> Value {
	json!({
		"className": "PasswordResetException",
		"data": {"reason": reason}
	})
}

#[tokio::test]
async fn a_reset_says_why_a_code_failed_then_signs_in_with_the_new_password() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, navigation) = entry(&api, ResetPassword).await;
			tester
				.find(&Finder::aria_role(Role::Heading, "Reset password"))
				.unwrap();
			type_in(&mut tester, "Email", EMAIL);
			tester.tap(&button("Send a code")).unwrap();
			api.expect("emailIdp/startPasswordReset", None, json!({"email": EMAIL}))
				.await
				.reply(json!("reset-1"));
			// It never says whether an account uses the email.
			wait_for(
				&mut tester,
				"If an account uses sam@example.com, a code is on its way. It can take a minute \
				 to arrive.",
			)
			.await;

			for (reason, said) in [
				(
					"expired",
					"That code has expired. Send a new code and use the newest email.",
				),
				(
					"tooManyAttempts",
					"Too many tries with that code. Send a new code, then enter it.",
				),
				(
					"invalid",
					"That code did not work. Check the newest email, or send a new code.",
				),
			] {
				type_in(&mut tester, "Verification code", "2222");
				tester.tap(&button("Continue")).unwrap();
				api.expect(
					"emailIdp/verifyPasswordResetCode",
					None,
					json!({"passwordResetRequestId": "reset-1", "verificationCode": "2222"}),
				)
				.await
				.fail(400, reset_refused(reason));
				wait_for_widget(&mut tester, &alert(said)).await;
			}

			type_in(&mut tester, "Verification code", "3333");
			tester.tap(&button("Continue")).unwrap();
			api.next().await.reply(json!("finish"));
			wait_for_widget(&mut tester, &Finder::label("New password")).await;
			type_in(&mut tester, "New password", "abc");
			tester.tap(&button("Change password")).unwrap();
			api.expect(
				"emailIdp/finishPasswordReset",
				None,
				json!({"finishPasswordResetToken": "finish", "newPassword": "abc"}),
			)
			.await
			.fail(400, reset_refused("policyViolation"));
			wait_for_widget(
				&mut tester,
				&alert(
					"That password was not accepted. Choose a longer one you do not use anywhere \
					 else.",
				),
			)
			.await;

			type_in(&mut tester, "New password", "a much longer passphrase");
			tester.tap(&button("Change password")).unwrap();
			api.next().await.reply(json!({"ok": true}));
			api.expect(
				"emailIdp/login",
				None,
				json!({"email": EMAIL, "password": "a much longer passphrase"}),
			)
			.await
			.reply(auth("after-reset"));
			// Home opens the budgets once it is drawn.
			wait_for_widget(&mut tester, &Finder::test_id("picker-pencil")).await;
			api.wanted("entity/list").await.reply(json!([]));
			wait_for_widget(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Set up your budget"),
			)
			.await;
			assert!(api.session.is_signed_in());
			let _ = navigation;
		})
		.await;
}

async fn submit_reset(api: &mut Fixture) -> (WidgetTester, crate::routes::Navigation, Request) {
	let (mut tester, navigation) = entry(api, ResetPassword).await;
	type_in(&mut tester, "Email", EMAIL);
	tester.tap(&button("Send a code")).unwrap();
	api.next().await.reply(json!("reset"));
	wait_for_widget(&mut tester, &Finder::label("Verification code")).await;
	type_in(&mut tester, "Verification code", "1234");
	tester.tap(&button("Continue")).unwrap();
	api.next().await.reply(json!("finish"));
	wait_for_widget(&mut tester, &Finder::label("New password")).await;
	type_in(&mut tester, "New password", "a much longer passphrase");
	tester.tap(&button("Change password")).unwrap();
	let finish = api
		.expect(
			"emailIdp/finishPasswordReset",
			None,
			json!({"finishPasswordResetToken": "finish", "newPassword": "a much longer passphrase"}),
		)
		.await;
	(tester, navigation, finish)
}

#[tokio::test]
async fn an_unconfirmed_reset_offers_sign_in_with_only_the_email() {
	LocalSet::new()
		.run_until(async {
			for outcome in [
				"disconnected",
				"invalid",
				"null",
				"array",
				"incomplete challenge",
				"ambiguous",
				"timeout",
				"unavailable",
			] {
				let mut api = Fixture::signed_out().await;
				let (mut tester, navigation, finish) = submit_reset(&mut api).await;
				match outcome {
					"disconnected" => finish.hang_up(),
					"invalid" => finish.reply(json!({"ok": false})),
					"null" => finish.reply(Value::Null),
					"array" => finish.reply(json!([true])),
					"incomplete challenge" => {
						finish.reply(json!({"second_factor":{
							"factors":["totp"], "expires_in":300
						}}))
					}
					"ambiguous" => {
						finish.reply(
							json!({"ok":true, "second_factor":reset_challenge()["second_factor"]}),
						)
					}
					"timeout" => finish.fail(408, json!({})),
					_ => finish.fail(503, json!({})),
				}
				wait_for_widget(
					&mut tester,
					&alert("OpenBudget could not confirm whether your password changed."),
				)
				.await;
				wait_for(
					&mut tester,
					"Try signing in with your new password first. If that does not work, send a new code.",
				)
				.await;
				absent(&tester, &button("Change password"));
				tester.find(&button("Send a new code")).unwrap();
				assert!(!api.session.is_signed_in());
				api.quiet().await;
				if outcome == "disconnected" {
					guard(&mut tester, "unconfirmed password reset");
				}
				tester.tap(&button("Sign in")).unwrap();
				assert_eq!(navigation.current(), Login.into());
				assert_eq!(value(&tester, "Email").as_deref(), Some(EMAIL));
				assert_eq!(value(&tester, "Password").unwrap_or_default(), "");
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn an_unusable_reset_token_offers_a_fresh_code_without_replaying_the_password() {
	LocalSet::new()
		.run_until(async {
			for (status, body, message) in [
				(
					400,
					reset_refused("expired"),
					"That code has expired or has already been used.",
				),
				(
					400,
					reset_refused("tooManyAttempts"),
					"Too many tries with that code.",
				),
				(
					400,
					json!({}),
					"OpenBudget could not complete this password reset.",
				),
				(
					403,
					json!({}),
					"OpenBudget could not complete this password reset.",
				),
				(
					429,
					json!({}),
					"OpenBudget could not complete this password reset.",
				),
			] {
				let mut api = Fixture::signed_out().await;
				let (mut tester, _navigation, finish) = submit_reset(&mut api).await;
				finish.fail(status, body);
				wait_for_widget(&mut tester, &alert(message)).await;
				tester.find(&button("Sign in")).unwrap();
				absent(&tester, &button("Change password"));
				api.quiet().await;
				tester.tap(&button("Send a new code")).unwrap();
				api.expect("emailIdp/startPasswordReset", None, json!({"email": EMAIL}))
					.await
					.reply(json!("fresh"));
				wait_for_widget(&mut tester, &Finder::label("Verification code")).await;
				type_in(&mut tester, "Verification code", "4567");
				tester.tap(&button("Continue")).unwrap();
				api.expect(
					"emailIdp/verifyPasswordResetCode",
					None,
					json!({"passwordResetRequestId": "fresh", "verificationCode": "4567"}),
				)
				.await
				.reply(json!("fresh-token"));
				wait_for_widget(&mut tester, &Finder::label("New password")).await;
				assert_eq!(value(&tester, "New password").unwrap_or_default(), "");
				assert!(!api.session.is_signed_in());
				api.quiet().await;
			}
		})
		.await;
}

fn reset_challenge() -> Value {
	json!({"second_factor":{"token":"pending","factors":["totp"],"expires_in":300}})
}

async fn submit_second_step(api: &mut Fixture, tester: &mut WidgetTester, code: &str) -> Request {
	wait_for_widget(tester, &Finder::label("Authenticator code")).await;
	type_in(tester, "Authenticator code", code);
	tester.tap(&button("Verify")).unwrap();
	api.expect(
		"auth/challenge",
		None,
		json!({"action":"complete","token":"pending","proof":{"kind":"code","code":code}}),
	)
	.await
}

#[tokio::test]
async fn an_uncertain_or_expired_deferred_reset_discards_the_challenge_and_offers_recovery() {
	LocalSet::new()
		.run_until(async {
			for outcome in [
				"disconnected",
				"malformed",
				"empty token",
				"unavailable",
				"expired",
			] {
				let mut api = Fixture::signed_out().await;
				let (mut tester, navigation, finish) = submit_reset(&mut api).await;
				finish.reply(reset_challenge());
				let complete = submit_second_step(&mut api, &mut tester, "123456").await;
				match outcome {
					"disconnected" => complete.hang_up(),
					"malformed" => complete.reply(json!({"ok":true})),
					"empty token" => complete.reply(auth("")),
					"unavailable" => complete.fail(503, json!({})),
					_ => complete.fail(410, json!({})),
				}
				let message = if outcome == "expired" {
					"Verification expired. Start a new password reset."
				} else {
					"OpenBudget could not confirm whether your password changed."
				};
				wait_for_widget(&mut tester, &alert(message)).await;
				absent(&tester, &Finder::label("Authenticator code"));
				absent(&tester, &button("Verify"));
				absent(&tester, &button("Change password"));
				tester.find(&button("Sign in")).unwrap();
				tester.find(&button("Send a new code")).unwrap();
				assert!(!api.session.is_signed_in());
				api.quiet().await;
				if outcome == "expired" {
					tester.tap(&button("Send a new code")).unwrap();
					api.expect("emailIdp/startPasswordReset", None, json!({"email":EMAIL}))
						.await
						.reply(json!("fresh"));
					wait_for_widget(&mut tester, &Finder::label("Verification code")).await;
					assert_eq!(value(&tester, "Verification code").unwrap_or_default(), "");
				} else {
					tester.tap(&button("Sign in")).unwrap();
					assert_eq!(navigation.current(), Login.into());
					assert_eq!(value(&tester, "Password").unwrap_or_default(), "");
				}
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn a_wrong_code_can_retry_the_deferred_reset_without_sending_the_password_again() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, _, finish) = submit_reset(&mut api).await;
			finish.reply(reset_challenge());
			submit_second_step(&mut api, &mut tester, "123456")
				.await
				.fail(400, json!({}));
			wait_for_widget(
				&mut tester,
				&alert("That code didn’t work. Try a new or unused code."),
			)
			.await;
			assert!(!api.session.is_signed_in());
			submit_second_step(&mut api, &mut tester, "234567")
				.await
				.reply(auth("verified"));
			wait_for_widget(&mut tester, &Finder::test_id("picker-pencil")).await;
			api.wanted("entity/list").await.reply(json!([]));
			assert!(api.session.is_signed_in());
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn expiry_during_login_after_a_confirmed_reset_keeps_the_confirmation() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, _, finish) = submit_reset(&mut api).await;
			finish.reply(json!({"ok":true}));
			api.wanted("emailIdp/login").await.reply(reset_challenge());
			submit_second_step(&mut api, &mut tester, "123456")
				.await
				.fail(410, json!({}));
			wait_for(
				&mut tester,
				"Your password is changed. Sign in with it to open your budgets.",
			)
			.await;
			absent(&tester, &button("Send a new code"));
			assert!(!api.session.is_signed_in());
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_changed_password_that_cannot_sign_in_says_so_and_offers_sign_in() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, navigation, finish) = submit_reset(&mut api).await;
			finish.reply(json!({"ok": true}));
			api.next().await.hang_up();
			wait_for(
				&mut tester,
				"Your password is changed. Sign in with it to open your budgets.",
			)
			.await;
			tester.tap(&button("Sign in")).unwrap();
			assert_eq!(navigation.current(), Login.into());
			assert_eq!(value(&tester, "Email").as_deref(), Some(EMAIL));
		})
		.await;
}

// ── An expired session ──────────────────────────────────────────────────

/// Mounts Settings at 1440, then lets its session expire: the change and
/// the read after it are refused, and so is the refresh.
async fn expired_on_settings(api: &mut Fixture) -> (WidgetTester, crate::routes::Navigation) {
	let (mut tester, navigation) = mount(
		api.session.clone(),
		More {
			entity_id: "home".into(),
		},
	);
	resize(&mut tester, 1440.0, 1200.0);
	api.wanted("entity/get").await.reply(household());
	wait_for(&mut tester, "This budget").await;
	type_in(&mut tester, "Name", "Home");
	tester.tap(&button("Save name")).unwrap();
	api.wanted("entity/update").await.fail(401, json!({}));
	api.wanted("entity/get").await.fail(401, json!({}));
	api.expect(
		"jwtRefresh/refreshAccessToken",
		None,
		json!({"refreshToken": "refresh-token"}),
	)
	.await
	.fail(401, json!({}));
	// The web and native hosts redraw the sheet's region on its own; the
	// test surface draws a region only while building the tree, so a
	// resize builds it again here.
	resize(&mut tester, 1440.0, 1201.0);
	wait_for_widget(
		&mut tester,
		&Finder::aria_role(Role::Heading, "Sign in again"),
	)
	.await;
	(tester, navigation)
}

#[tokio::test]
async fn an_expired_session_signs_in_over_the_screen_and_returns_exactly_there() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = expired_on_settings(&mut api).await;
			let path = navigation.current().href().as_str().to_owned();
			// The screen is still there beneath the sheet, as it was.
			assert!(
				!tester
					.find_all(&Finder::aria_role(Role::Heading, "More"))
					.is_empty()
			);
			tester
				.get_by_text(
					"A change that was on its way is not sent again by itself. Sending needs the \
					 server, so check it once you are back.",
				)
				.unwrap();

			type_in(&mut tester, "Email", EMAIL);
			type_in(&mut tester, "Password", "correct horse");
			tester.tap(&button("Sign in")).unwrap();
			api.expect(
				"emailIdp/login",
				None,
				json!({"email": EMAIL, "password": "correct horse"}),
			)
			.await
			.reply(signed_in_as("test-user", "again"));
			// The same screen is read again with the new session, and the
			// rename that may have happened is not sent again.
			wait_gone(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Sign in again"),
			)
			.await;
			assert_eq!(navigation.current().href().as_str(), path);
			let read = api.wanted("entity/get").await;
			assert_eq!(read.token.as_deref(), Some("Bearer again"));
			read.reply(household());
			wait_for(&mut tester, "This budget").await;
			api.quiet_but_sidebar().await;
		})
		.await;
}

#[tokio::test]
async fn someone_else_signing_in_on_the_sheet_starts_from_their_own_budgets() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = expired_on_settings(&mut api).await;
			type_in(&mut tester, "Email", "alex@example.com");
			type_in(&mut tester, "Password", "another horse");
			tester.tap(&button("Sign in")).unwrap();
			api.wanted("emailIdp/login")
				.await
				.reply(signed_in_as("someone-else", "theirs"));
			// Their own budgets are read, not the screen the other session
			// was on.
			wait_for_widget(&mut tester, &Finder::test_id("picker-pencil")).await;
			let list = api.wanted("entity/list").await;
			assert_eq!(list.token.as_deref(), Some("Bearer theirs"));
			list.reply(json!([]));
			wait_for_widget(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Set up your budget"),
			)
			.await;
			assert!(!matches!(navigation.current(), Route::More(_)));
			absent(&tester, &Finder::aria_role(Role::Heading, "Sign in again"));
		})
		.await;
}

#[tokio::test]
async fn use_another_account_signs_out_and_starts_over() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = expired_on_settings(&mut api).await;
			tester.tap(&button("Use another account")).unwrap();
			tokio::time::timeout(WAIT, async {
				while navigation.current() != Login.into() {
					tester.pump();
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				}
			})
			.await
			.unwrap();
			assert!(!api.session.credentials_expired());
			wait_gone(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Sign in again"),
			)
			.await;
			wait_for_widget(&mut tester, &Finder::aria_role(Role::Heading, "Sign in")).await;
		})
		.await;
}

// ── Every width ─────────────────────────────────────────────────────────

/// Each entry screen, its later steps and errors, and the expired sheet,
/// at every width: one primary, at most two boxed secondaries, no resting
/// Retry, nothing past the window's sides and touch-sized controls on
/// phones.
#[tokio::test]
async fn every_entry_screen_keeps_one_primary_and_fits_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let screens: [(&str, Route); 4] = [
				("welcome", Home.into()),
				("sign in", Login.into()),
				("register", Register.into()),
				("reset", ResetPassword.into()),
			];
			for (name, route) in screens {
				let mut api = Fixture::signed_out().await;
				let (mut tester, _) = entry(&api, route).await;
				guard(&mut tester, name);
				api.quiet().await;
			}

			// Errors beside the fields.
			let api = Fixture::signed_out().await;
			let (mut tester, _) = entry(&api, Login).await;
			tester.tap(&button("Sign in")).unwrap();
			tester.find(&alert("Enter your email address.")).unwrap();
			guard(&mut tester, "sign in with an error");

			// The code step, refused, with the way to send another.
			for (route, start, verify, name) in [
				(
					Route::from(Register),
					"emailIdp/startRegistration",
					"emailIdp/verifyRegistrationCode",
					"register's code step",
				),
				(
					Route::from(ResetPassword),
					"emailIdp/startPasswordReset",
					"emailIdp/verifyPasswordResetCode",
					"reset's code step",
				),
			] {
				let mut api = Fixture::signed_out().await;
				let (mut tester, _) = entry(&api, route).await;
				type_in(&mut tester, "Email", EMAIL);
				tester.tap(&button("Send a code")).unwrap();
				api.wanted(start).await.reply(json!("request-1"));
				wait_for_widget(&mut tester, &Finder::label("Verification code")).await;
				type_in(&mut tester, "Verification code", "1111");
				tester.tap(&button("Continue")).unwrap();
				api.wanted(verify).await.fail(400, json!({}));
				wait_for(
					&mut tester,
					"That code did not work. Check the newest email, or send a new code.",
				)
				.await;
				guard(&mut tester, name);
			}

			let mut api = Fixture::new().await;
			let (mut tester, _) = expired_on_settings(&mut api).await;
			guard(&mut tester, "the expired sheet over Settings");
		})
		.await;
}

// ── Your budgets ─────────────────────────────────────────────────────────

#[tokio::test]
async fn a_phone_budget_card_says_what_is_left_to_assign_and_spent_this_month() {
	LocalSet::new()
		.run_until(async {
			crate::components::budget_picker::PHONE_FIGURES.with(|reads| reads.set(true));
			let mut api = Fixture::new().await;
			let (mut tester, _navigation) = entry(&api, crate::routes::Budgets::new()).await;
			let mut company = household();
			company["id"] = json!("prints");
			company["name"] = json!("Prints Ltd");
			company["kind"] = json!("company");
			api.wanted("entity/list")
				.await
				.reply(json!([household(), company]));
			wait_for_widget(&mut tester, &Finder::text("Household")).await;
			for _ in 0..2 {
				let request = api.wanted("report/monthSummaries").await;
				let month = request.body["toMonth"].as_i64().unwrap_or(202612);
				request.reply(json!([{
					"month": month, "incomeMinor": 0, "uncategorizedMinor": 0,
					"fxDifferenceMinor": 0, "allocatedMinor": 0, "activityMinor": -12_500,
					"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0,
					"readyToAssignMinor": 4_000, "availableMinor": 0
				}]));
			}
			wait_for_widget(&mut tester, &Finder::text("TO ASSIGN")).await;
			assert_eq!(tester.find_all(&Finder::text("£125.00")).len(), 2);
			assert_eq!(tester.find_all(&Finder::text("£40.00")).len(), 2);
			crate::components::budget_picker::PHONE_FIGURES.with(|reads| reads.set(false));
		})
		.await;
}

#[tokio::test]
async fn a_desk_adds_up_personal_budgets_in_one_currency_above_the_cards() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _navigation) = entry(&api, crate::routes::Budgets::new()).await;
			crate::test_api::resize(&mut tester, 1440.0, 900.0);
			let mut cottage = household();
			cottage["id"] = json!("cottage");
			cottage["name"] = json!("Cottage");
			let mut company = household();
			company["id"] = json!("prints");
			company["name"] = json!("Prints Ltd");
			company["kind"] = json!("company");
			api.wanted("entity/list")
				.await
				.reply(json!([household(), cottage, company]));
			wait_for_widget(&mut tester, &Finder::text("Household")).await;
			for _ in 0..3 {
				let request = api.wanted("report/monthSummaries").await;
				let month = request.body["toMonth"].as_i64().unwrap_or(202612);
				// The company's month is far larger, so adding it would show.
				let scale = if request.body.to_string().contains("prints") { 100 } else { 1 };
				request.reply(json!([{
					"month": month, "incomeMinor": 30_000 * scale, "uncategorizedMinor": 0,
					"fxDifferenceMinor": 0, "allocatedMinor": 0, "activityMinor": -12_500 * scale,
					"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0,
					"readyToAssignMinor": 4_000 * scale, "availableMinor": 0
				}]));
			}
			wait_for_widget(&mut tester, &Finder::test_id("budgets-totals")).await;
			// The two personal budgets added up, never the company's money.
			tester.find(&Finder::text("To assign across 2 personal budgets")).unwrap();
			tester.find(&Finder::text("£80.00")).unwrap();
			tester.find(&Finder::text("£600.00")).unwrap();
			tester.find(&Finder::text("£250.00")).unwrap();
			// Each card says what came in as well (wait for the company card's summary too).
			wait_for_widget(&mut tester, &Finder::text("£4,000.00")).await;
			assert_eq!(tester.find_all(&Finder::text("CAME IN")).len(), 3);
		})
		.await;
}
