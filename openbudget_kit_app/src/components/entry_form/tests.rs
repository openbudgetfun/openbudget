//! Real entry controls, a local API fixture and a delayed guest admission.
use std::cell::Cell;
use std::rc::Rc;

use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use serde_json::json;
use tokio::sync::oneshot;
use tokio::task::LocalSet;
use tokio::time::timeout;

use super::*;
use crate::test_api::*;

const EMAIL: &str = "user@example.test";
const PASSWORD: &str = "fixture-password";

pub(super) fn grant(count: &Rc<Cell<u32>>) -> admission::Permit {
	let count = count.clone();
	admission::grant(async move { count.set(count.get() + 1) })
}

pub(super) async fn settled(count: &Rc<Cell<u32>>, expected: u32) {
	timeout(WAIT, async {
		while Rc::strong_count(count) != 1 {
			tokio::task::yield_now().await;
		}
	})
	.await
	.unwrap();
	assert_eq!(count.get(), expected);
}

fn delay() -> (oneshot::Receiver<()>, oneshot::Sender<admission::Permit>) {
	let (started, wait) = oneshot::channel();
	let (send, receive) = oneshot::channel();
	admission::next(async move {
		started.send(()).unwrap();
		Ok(receive.await.unwrap())
	});
	(wait, send)
}

fn login(api: &Fixture) -> (WidgetTester, Navigation) {
	let (mut ui, nav) = mount(api.session.clone(), Login);
	ui.enter_text(&Finder::label("Email"), EMAIL).unwrap();
	ui.enter_text(&Finder::label("Password"), PASSWORD).unwrap();
	(ui, nav)
}

async fn request(api: &mut Fixture) -> Request {
	api.expect(
		"emailIdp/login",
		None,
		json!({"email": EMAIL, "password": PASSWORD}),
	)
	.await
}

#[tokio::test]
async fn one_login_waits_for_admission_and_settles_only_after_the_answer() {
	LocalSet::new()
		.run_until(async {
			for outcome in ["success", "refused", "unknown"] {
				let mut api = Fixture::signed_out().await;
				let (mut ui, nav) = login(&api);
				let (wait, send) = delay();
				ui.tap(&button("Sign in")).unwrap();
				timeout(WAIT, wait).await.unwrap().unwrap();
				assert_eq!(admission::LAST_SENSITIVE.get(), Some(false));
				assert_eq!(
					crate::components::calm_forms::press_enter_in(&mut ui, "Password"),
					leptoskit::native::EventOutcome::Handled
				);
				api.quiet().await;
				let count = Rc::new(Cell::new(0));
				assert!(send.send(grant(&count)).is_ok());
				let login = request(&mut api).await;
				assert_eq!(count.get(), 0);
				match outcome {
					"success" => login.reply(auth("access")),
					"refused" => login.fail(401, json!({})),
					_ => login.hang_up(),
				}
				settled(&count, u32::from(outcome != "unknown")).await;
				assert_eq!(api.session.is_signed_in(), outcome == "success");
				if outcome == "success" {
					assert_eq!(nav.current(), Route::Home);
				} else {
					wait_enabled(&mut ui, &button("Sign in")).await;
				}
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn disabled_or_unavailable_rollout_never_locks_out_login() {
	LocalSet::new()
		.run_until(async {
			for result in [
				Ok(admission::Permit::disabled()),
				Err(admission::feedback::UNAVAILABLE),
			] {
				let mut api = Fixture::signed_out().await;
				let (mut ui, _) = login(&api);
				admission::next(async move { result });
				ui.tap(&button("Sign in")).unwrap();
				request(&mut api).await.reply(auth("access"));
				api.quiet().await;
				assert!(api.session.is_account("test-user"));
			}
		})
		.await;
}

#[tokio::test]
async fn delayed_login_does_not_send_after_edits_navigation_or_session_replacement() {
	LocalSet::new()
		.run_until(async {
			for change in ["edit", "route", "account"] {
				let mut api = Fixture::signed_out().await;
				let (mut ui, nav) = login(&api);
				let (wait, send) = delay();
				ui.tap(&button("Sign in")).unwrap();
				timeout(WAIT, wait).await.unwrap().unwrap();
				match change {
					"edit" => {
						ui.enter_text(&Finder::label("Password"), "changed")
							.unwrap();
					}
					"route" => {
						nav.navigate(crate::routes::Register);
					}
					_ => api.session.sign_in(credentials("new")),
				}
				let count = Rc::new(Cell::new(0));
				assert!(send.send(grant(&count)).is_ok());
				settled(&count, 1).await;
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn registration_is_sensitive_and_never_resends_a_denied_request() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut ui, _) = mount(api.session.clone(), crate::routes::Register);
			ui.enter_text(&Finder::label("Email"), EMAIL).unwrap();
			for reason in [
				admission::feedback::DENIED,
				admission::feedback::UNAVAILABLE,
			] {
				admission::next(async move { Err(reason) });
				press(&mut ui, &button("Send a code")).await;
				wait_for(
					&mut ui,
					"Account creation paused. Check for an app update or sign in to an existing account.",
				)
				.await;
				assert_eq!(admission::LAST_SENSITIVE.get(), Some(true));
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn reset_protects_verification_and_keeps_the_last_hold_through_login() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut ui, nav) = mount(api.session.clone(), crate::routes::ResetPassword);
			ui.enter_text(&Finder::label("Email"), EMAIL).unwrap();
			admission::next(async { Err(admission::feedback::UNAVAILABLE) });
			press(&mut ui, &button("Send a code")).await;
			api.expect("emailIdp/startPasswordReset", None, json!({"email":EMAIL}))
				.await
				.reply(json!("challenge"));
			assert_eq!(admission::LAST_SENSITIVE.get(), Some(false));
			wait_for_widget(&mut ui, &Finder::label("Verification code")).await;
			ui.enter_text(&Finder::label("Verification code"), "004321")
				.unwrap();
			let count = Rc::new(Cell::new(0));
			let permit = grant(&count);
			admission::next(async move { Ok(permit) });
			press(&mut ui, &button("Continue")).await;
			let verify = api
				.expect(
					"emailIdp/verifyPasswordResetCode",
					None,
					json!({"passwordResetRequestId":"challenge","verificationCode":"004321"}),
				)
				.await;
			assert_eq!(count.get(), 0);
			verify.reply(json!("verified"));
			settled(&count, 1).await;
			wait_for_widget(&mut ui, &Finder::label("New password")).await;
			ui.enter_text(&Finder::label("New password"), PASSWORD)
				.unwrap();
			let permit = grant(&count);
			admission::next(async move { Ok(permit) });
			press(&mut ui, &button("Change password")).await;
			api.expect(
				"emailIdp/finishPasswordReset",
				None,
				json!({"finishPasswordResetToken":"verified","newPassword":PASSWORD}),
			)
			.await
			.reply(serde_json::Value::Null);
			assert_eq!(admission::LAST_SENSITIVE.get(), Some(false));
			let login = request(&mut api).await;
			assert_eq!(count.get(), 1);
			login.reply(auth("access"));
			settled(&count, 2).await;
			assert!(api.session.is_account("test-user"));
			assert_eq!(nav.current(), Route::Home);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn changing_email_invalidates_the_old_challenge_without_unlocking_a_new_request() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut ui, _) = mount(api.session.clone(), crate::routes::Register);
			ui.enter_text(&Finder::label("Email"), EMAIL).unwrap();
			press(&mut ui, &button("Send a code")).await;
			api.next().await.reply(json!("challenge"));
			wait_for_widget(&mut ui, &Finder::label("Verification code")).await;
			ui.enter_text(&Finder::label("Verification code"), "004321")
				.unwrap();
			let (wait, send) = delay();
			press(&mut ui, &button("Continue")).await;
			timeout(WAIT, wait).await.unwrap().unwrap();
			assert_eq!(admission::LAST_SENSITIVE.get(), Some(false));
			press(&mut ui, &button("Use a different email")).await;
			press(&mut ui, &button("Send a code")).await;
			let second = api
				.expect("emailIdp/startRegistration", None, json!({"email":EMAIL}))
				.await;
			let count = Rc::new(Cell::new(0));
			assert!(send.send(grant(&count)).is_ok());
			settled(&count, 1).await;
			wait_for_widget(&mut ui, &button("Sending…")).await;
			second.reply(json!("new-challenge"));
			wait_for_widget(&mut ui, &Finder::label("Verification code")).await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_verified_registration_still_needs_fresh_admission_before_account_creation() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut ui, nav) = mount(api.session.clone(), crate::routes::Register);
			ui.enter_text(&Finder::label("Email"), EMAIL).unwrap();
			admission::next(async { Ok(admission::Permit::disabled()) });
			press(&mut ui, &button("Send a code")).await;
			api.expect("emailIdp/startRegistration", None, json!({"email":EMAIL}))
				.await
				.reply(json!("challenge"));
			wait_for_widget(&mut ui, &Finder::label("Verification code")).await;
			ui.enter_text(&Finder::label("Verification code"), "004321")
				.unwrap();
			press(&mut ui, &button("Continue")).await;
			api.expect(
				"emailIdp/verifyRegistrationCode",
				None,
				json!({"accountRequestId":"challenge","verificationCode":"004321"}),
			)
			.await
			.reply(json!("verified"));
			wait_for_widget(&mut ui, &Finder::label("Password")).await;
			ui.enter_text(&Finder::label("Password"), PASSWORD).unwrap();
			admission::next(async { Err(admission::feedback::DENIED) });
			press(&mut ui, &button("Create account")).await;
			wait_for(
				&mut ui,
				"Account creation paused. Check for an app update or sign in to an existing account.",
			)
			.await;
			assert_eq!(admission::LAST_SENSITIVE.get(), Some(true));
			api.quiet().await;
			let count = Rc::new(Cell::new(0));
			let permit = grant(&count);
			admission::next(async move { Ok(permit) });
			press(&mut ui, &button("Create account")).await;
			let reply = api
				.expect(
					"emailIdp/finishRegistration",
					None,
					json!({"registrationToken":"verified","password":PASSWORD}),
				)
				.await;
			assert_eq!(count.get(), 0);
			reply.reply(auth("access"));
			settled(&count, 1).await;
			assert_eq!(nav.current(), Route::Home);
			assert!(api.session.is_signed_in());
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn login_reply_cannot_overwrite_a_new_session_or_redirect_a_departed_screen() {
	LocalSet::new()
		.run_until(async {
			for switched in [false, true] {
				let mut api = Fixture::signed_out().await;
				let (mut ui, nav) = login(&api);
				let count = Rc::new(Cell::new(0));
				let permit = grant(&count);
				admission::next(async move { Ok(permit) });
				press(&mut ui, &button("Sign in")).await;
				let pending = request(&mut api).await;
				if switched {
					let mut other = credentials("replacement");
					other.auth_user_id = "other".into();
					api.session.sign_in(other);
				} else {
					nav.navigate(crate::routes::ResetPassword);
				}
				let generation = api.session.generation();
				let route = nav.current();
				pending.reply(auth("late"));
				settled(&count, 1).await;
				assert_eq!(api.session.generation(), generation);
				assert_eq!(api.session.is_account("other"), switched);
				assert_eq!(nav.current(), route);
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn pending_login_keeps_the_session_empty_until_a_valid_second_factor() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut ui, nav) = login(&api);
			press(&mut ui, &button("Sign in")).await;
			request(&mut api).await.reply(json!({"second_factor":{
				"token":"pending-only", "factors":["passkey", "totp","recovery_code"],"expires_in":300
			}}));
			let label = Finder::label("Authenticator or recovery code");
			wait_for_widget(&mut ui, &label).await;
			assert!(ui.find_all(&button("Use a passkey")).is_empty());
			assert!(ui.find_all(&Finder::label("Password")).is_empty());
			assert!(!api.session.is_signed_in());
			for code in ["123456", "ABCDE-FGHIJ"] {
				ui.enter_text(&label, code).unwrap();
				press(&mut ui, &button("Verify")).await;
				let request = api
					.expect(
						"auth/challenge",
						None,
						json!({
							"action":"complete","token":"pending-only","proof":{"kind":"code","code":code}
						}),
					)
					.await;
				if code == "123456" {
					request.fail(400, json!({}));
					wait_enabled(&mut ui, &button("Verify")).await;
					assert!(!api.session.is_signed_in());
					assert_eq!(nav.current(), Route::Login);
				} else {
					request.reply(auth("verified"));
				}
			}
			timeout(WAIT, async {
				while nav.current() != Route::Home {
					tokio::task::yield_now().await;
				}
			})
			.await
			.unwrap();
			assert!(api.session.is_account("test-user"));
		})
		.await;
}

#[tokio::test]
async fn an_expired_challenge_returns_to_login_without_the_old_password() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut ui, _) = login(&api);
			press(&mut ui, &button("Sign in")).await;
			request(&mut api).await.reply(json!({"second_factor":{
				"token":"expired", "factors":["totp"],"expires_in":300
			}}));
			let label = Finder::label("Authenticator code");
			wait_for_widget(&mut ui, &label).await;
			ui.enter_text(&label, "123456").unwrap();
			press(&mut ui, &button("Verify")).await;
			api.next().await.fail(410, json!({}));
			wait_for_widget(&mut ui, &Finder::label("Password")).await;
			press(&mut ui, &button("Sign in")).await;
			wait_for(&mut ui, "Enter your password.").await;
			assert!(!api.session.is_signed_in());
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn reset_and_the_following_login_both_stop_at_a_pending_factor() {
	LocalSet::new()
		.run_until(async {
			for deferred in [true, false] {
				let mut api = Fixture::signed_out().await;
				let (mut ui, _) = mount(api.session.clone(), crate::routes::ResetPassword);
				ui.enter_text(&Finder::label("Email"), EMAIL).unwrap();
				press(&mut ui, &button("Send a code")).await;
				api.next().await.reply(json!("request"));
				wait_for_widget(&mut ui, &Finder::label("Verification code")).await;
				ui.enter_text(&Finder::label("Verification code"), "123456")
					.unwrap();
				press(&mut ui, &button("Continue")).await;
				api.next().await.reply(json!("verified"));
				wait_for_widget(&mut ui, &Finder::label("New password")).await;
				ui.enter_text(&Finder::label("New password"), PASSWORD)
					.unwrap();
				press(&mut ui, &button("Change password")).await;
				let reset = api
					.expect(
						"emailIdp/finishPasswordReset",
						None,
						json!({"finishPasswordResetToken":"verified","newPassword":PASSWORD}),
					)
					.await;
				let challenge = json!({"second_factor":{
					"token":"pending", "factors":["recovery_code"], "expires_in":300
				}});
				if deferred {
					reset.reply(challenge);
				} else {
					reset.reply(json!({"ok":true}));
					request(&mut api).await.reply(challenge);
				}
				wait_for_widget(&mut ui, &Finder::label("Recovery code")).await;
				assert!(!api.session.is_signed_in());
				api.quiet().await;
			}
		})
		.await;
}
