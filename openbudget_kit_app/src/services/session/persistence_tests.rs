use std::future::ready;

use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use openbudget_messages::En;
use openbudget_messages::Messages;
use leptoskit::reactive::GetUntracked;
use serde_json::json;
use tokio::task::LocalSet;

use super::*;
use crate::routes::Plan;
use crate::test_api::Fixture;
use crate::test_api::mount;

fn login(index: u8, account: &str) -> AuthSuccess {
	AuthSuccess {
		auth_strategy: "jwt".into(),
		token: test_secret(index, "access"),
		token_expires_at: Some((chrono::Utc::now() + chrono::TimeDelta::minutes(5)).to_rfc3339()),
		refresh_token: Some(test_secret(index, "refresh")),
		auth_user_id: account.into(),
		scope_names: Vec::new(),
	}
}

fn test_secret(index: u8, kind: &str) -> String {
	format!("{kind}-{}-{index}", std::process::id())
}

fn guest(api: &Fixture, store: &Store) -> Session {
	Session::with_store(api.session.client().clone(), store.clone(), true)
}

async fn signed_in(api: &Fixture, store: &Store) -> Session {
	let session = guest(api, store);
	session
		.sign_in_persisted(login(1, "first"), 0)
		.await
		.unwrap();
	session
}

fn check_refresh(request: &crate::test_api::Request, index: u8) {
	assert_eq!(request.path, "jwtRefresh/refreshAccessToken");
	assert!(request.token.is_none());
	assert!(request.body["refreshToken"].as_str() == Some(test_secret(index, "refresh").as_str()));
}

fn restore(session: Session) -> tokio::task::JoinHandle<()> {
	tokio::spawn(async move { session.restore(|_| ready(())).await })
}

#[tokio::test]
async fn restore_defers_the_sign_in_gate_and_renders_the_original_deep_link() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let store = Store::test();
			signed_in(&api, &store).await;
			let session = guest(&api, &store);
			let route = Plan::new("studio");
			let (mut tester, navigation) = mount(session.clone(), route.clone());
			assert!(tester.get_by_text("Opening OpenBudget…").is_ok());
			assert!(tester.get_by_test_id("brand-mark").is_ok());
			assert!(tester.find_all(&Finder::label("Password")).is_empty());

			let restoring = restore(session.clone());
			let request = api.next().await;
			check_refresh(&request, 1);
			request.reply(serde_json::to_value(login(2, "first")).unwrap());
			restoring.await.unwrap();
			tester.pump();

			assert!(session.is_signed_in());
			assert_eq!(navigation.current(), route.into());
			assert!(tester.find_all(&Finder::label("Password")).is_empty());
			assert!(tester.get_by_text("Opening OpenBudget…").is_err());
			let record = store.read().await.unwrap().unwrap();
			assert!(
				record
					.refresh
					.is_some_and(|value| value.expose() == test_secret(2, "refresh"))
			);
		})
		.await;
}

#[tokio::test]
async fn without_the_hint_entry_screens_draw_while_a_sign_in_is_restored() {
	LocalSet::new()
		.run_until(async {
			let api = Fixture::signed_out().await;
			let session = guest(&api, &Store::test());
			hint::assume_present(false);

			let (tester, _) = mount(session.clone(), crate::routes::Login);
			assert!(tester.get_by_text("Opening OpenBudget…").is_err());
			assert_eq!(tester.find_all(&Finder::label("Password")).len(), 1);

			// A screen that needs a sign-in still waits for it.
			let (tester, _) = mount(session, Plan::new("studio"));
			assert!(tester.get_by_text("Opening OpenBudget…").is_ok());
			hint::assume_present(true);
		})
		.await;
}

#[tokio::test]
async fn a_refused_restore_clears_storage_and_shows_one_sign_in() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let store = Store::test();
			signed_in(&api, &store).await;
			let session = guest(&api, &store);
			let (mut tester, _) = mount(session.clone(), Plan::new("studio"));

			let restoring = restore(session);
			let request = api.next().await;
			check_refresh(&request, 1);
			request.fail(
				400,
				json!({"__className": "RefreshTokenExpiredException"}),
			);
			restoring.await.unwrap();
			tester.pump();
			assert_eq!(tester.find_all(&Finder::label("Password")).len(), 1);
			assert!(store.read().await.unwrap().is_none());

			restore(guest(&api, &store)).await.unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_page_closed_mid_refresh_restores_with_the_same_credential() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	signed_in(&api, &store).await;
	let closed = restore(guest(&api, &store));
	let request = api.next().await;
	check_refresh(&request, 1);
	closed.abort();
	assert!(closed.await.unwrap_err().is_cancelled());
	drop(request);

	// The server takes a traded token once more for a few seconds.
	let reopened = guest(&api, &store);
	let restoring = restore(reopened.clone());
	let request = api.next().await;
	check_refresh(&request, 1);
	request.reply(serde_json::to_value(login(2, "first")).unwrap());
	restoring.await.unwrap();
	assert!(reopened.is_signed_in());
	assert!(
		store
			.read()
			.await
			.unwrap()
			.unwrap()
			.refresh
			.is_some_and(|value| value.expose() == test_secret(2, "refresh"))
	);
}

#[tokio::test]
async fn a_renewal_the_device_cannot_save_leaves_the_last_one_to_try_again() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	signed_in(&api, &store).await;
	let session = guest(&api, &store);
	let restoring = restore(session.clone());
	let request = api.next().await;
	check_refresh(&request, 1);
	store.fail_next_credential_write();
	request.reply(serde_json::to_value(login(2, "first")).unwrap());
	restoring.await.unwrap();
	assert!(!session.is_signed_in());
	assert!(session.unreachable());

	let reopened = guest(&api, &store);
	let restoring = restore(reopened.clone());
	let request = api.next().await;
	check_refresh(&request, 1);
	request.reply(serde_json::to_value(login(3, "first")).unwrap());
	restoring.await.unwrap();
	assert!(reopened.is_signed_in());
	api.quiet().await;
}

#[tokio::test]
async fn a_server_that_does_not_answer_keeps_the_saved_sign_in() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let store = Store::test();
			signed_in(&api, &store).await;
			let session = guest(&api, &store);
			let (mut tester, _) = mount(session.clone(), Plan::new("studio"));

			let restoring = restore(session.clone());
			let request = api.next().await;
			check_refresh(&request, 1);
			request.fail(500, json!({"code": "InternalError"}));
			restoring.await.unwrap();
			tester.pump();
			assert!(!session.is_signed_in());
			assert!(tester.get_by_text(En.sign_in_unreachable()).is_ok());
			assert_eq!(tester.find_all(&Finder::label("Password")).len(), 1);

			let again = crate::test_api::button(En.sign_in_restore_again());
			crate::test_api::press(&mut tester, &again).await;
			let request = api.next().await;
			check_refresh(&request, 1);
			request.hang_up();
			crate::test_api::wait_for(&mut tester, En.sign_in_unreachable()).await;

			crate::test_api::press(&mut tester, &again).await;
			let request = api.next().await;
			check_refresh(&request, 1);
			request.reply(serde_json::to_value(login(2, "first")).unwrap());
			while session.restoring() {
				tokio::task::yield_now().await;
			}
			assert!(session.is_signed_in());
			assert!(!session.unreachable());
		})
		.await;
}

#[tokio::test]
async fn an_open_session_survives_a_refresh_the_server_could_not_answer() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	let session = signed_in(&api, &store).await;
	for outcome in [503, 429] {
		let renewing = session.clone();
		let inflight = tokio::spawn(async move {
			renewing
				.request(|_, _| {
					async {
						Err::<(), _>(Error::Server {
							status: 401,
							exception: None,
						})
					}
				})
				.await
		});
		let request = api.next().await;
		check_refresh(&request, 1);
		request.fail(outcome, json!({}));
		assert!(matches!(
			inflight.await.unwrap(),
			Err(SessionError::Request(_))
		));
		assert!(session.is_signed_in());
		assert!(!session.credentials_expired());
	}
	assert!(store.read().await.unwrap().unwrap().refresh.is_some());
}

#[tokio::test]
async fn concurrent_restores_use_successive_credentials() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	signed_in(&api, &store).await;
	let first = guest(&api, &store);
	let second = guest(&api, &store);
	let first_restore = restore(first.clone());
	let request = api.next().await;
	check_refresh(&request, 1);
	let second_restore = restore(second.clone());
	api.quiet().await;
	request.reply(serde_json::to_value(login(2, "first")).unwrap());

	let next = api.next().await;
	check_refresh(&next, 2);
	next.reply(serde_json::to_value(login(3, "first")).unwrap());
	first_restore.await.unwrap();
	second_restore.await.unwrap();
	assert!(first.is_signed_in() && second.is_signed_in());
	assert!(
		store
			.read()
			.await
			.unwrap()
			.unwrap()
			.refresh
			.is_some_and(|value| value.expose() == test_secret(3, "refresh"))
	);
}

#[tokio::test]
async fn sign_out_clears_before_the_network_and_survives_its_failure() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	let session = signed_in(&api, &store).await;
	let logout = tokio::spawn(async move { session.logout().await });
	let request = api.next().await;
	assert_eq!(request.path, "auth/signOut");
	assert!(store.read().await.unwrap().is_none());
	request.hang_up();
	assert!(logout.await.unwrap().is_err());

	let reopened = guest(&api, &store);
	restore(reopened.clone()).await.unwrap();
	assert!(!reopened.is_signed_in());
	api.quiet().await;
}

#[tokio::test]
async fn replacing_a_login_discards_previous_account_state_and_signs_out_peers() {
	let api = Fixture::signed_out().await;
	let store = Store::test();
	let session = signed_in(&api, &store).await;
	let peer = guest(&api, &store);
	peer.accept(login(1, "first").into(), session.saved_login());
	let before = session.generation();
	session.remember_email("previous@example.invalid");
	session.entry_email.set("previous@example.invalid".into());
	session.sidebar_collapsed.set(true);
	assert!(session.begin_journal_create(before, "studio"));
	session
		.sign_in_persisted(login(2, "second"), before)
		.await
		.unwrap();

	assert!(session.is_account("second"));
	assert!(session.email().is_none());
	assert!(session.entry_email.get_untracked().is_empty());
	assert!(!session.sidebar_collapsed.get_untracked());
	assert!(!session.journal_create_blocked(before, "studio"));
	assert!(peer.forget_other_login(session.binding().as_deref()));
	assert!(!peer.is_signed_in());
	assert!(peer.signed_out());
}

#[tokio::test]
async fn a_host_without_a_store_uses_only_its_ephemeral_session() {
	let mut api = Fixture::signed_out().await;
	let client = api.session.client().clone();
	api.session
		.sign_in_persisted(login(1, "first"), 0)
		.await
		.unwrap();
	assert!(api.session.is_signed_in());
	let reopened = Session::new(client);
	restore(reopened.clone()).await.unwrap();
	assert!(!reopened.is_signed_in());
	assert!(reopened.memory_only.get_untracked());
	api.quiet().await;
}

#[test]
fn credential_debug_and_decode_errors_do_not_contain_values() {
	let value = test_secret(1, "opaque");
	let secret = Secret::new(value.clone());
	assert_eq!(format!("{secret:?}"), "[REDACTED]");
	let malformed = Secret::new(format!("<{value}>"));
	let Err(error) = Record::decode(&malformed, "test", false, false, false, now_ms()) else {
		panic!("invalid credential record was accepted");
	};
	assert!(!error.to_string().contains(&value));
	assert!(!format!("{error:?}").contains(&value));
}

#[tokio::test]
async fn native_restore_uses_unexpired_access_without_a_refresh_request() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test_backend(true);
	let mut auth = login(1, "first");
	auth.token_expires_at = Some((chrono::Utc::now() + chrono::TimeDelta::minutes(2)).to_rfc3339());
	guest(&api, &store)
		.sign_in_persisted(auth, 0)
		.await
		.unwrap();

	let reopened = guest(&api, &store);
	restore(reopened.clone()).await.unwrap();
	assert!(reopened.is_account("first"));
	api.quiet().await;
}

#[test]
fn records_are_bound_to_the_expected_api_and_version() {
	let input = Secret::new(r#"{"v":1,"api":"test","session":"binding"}"#.into());
	assert!(Record::decode(&input, "test", false, false, false, now_ms()).is_ok());
	assert!(matches!(
		Record::decode(&input, "other", false, false, false, now_ms()),
		Err(StoreError::Invalid)
	));

	let input = Secret::new(r#"{"v":2,"api":"test","session":"binding"}"#.into());
	assert!(matches!(
		Record::decode(&input, "test", false, false, false, now_ms()),
		Err(StoreError::Invalid)
	));
}

#[tokio::test]
async fn expired_access_sign_out_uses_the_latest_refresh_after_deleting_storage() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	let session = guest(&api, &store);
	let mut expired = login(1, "first");
	expired.token_expires_at =
		Some((chrono::Utc::now() - chrono::TimeDelta::minutes(1)).to_rfc3339());
	session.sign_in_persisted(expired, 0).await.unwrap();
	let mut record = store.read().await.unwrap().unwrap();
	record.refresh = Some(Secret::new(test_secret(2, "refresh")));
	store.write(&record).await.unwrap();

	let logging_out = session.clone();
	let logout = tokio::spawn(async move { logging_out.logout().await });
	let request = api.next().await;
	check_refresh(&request, 2);
	assert!(!session.is_signed_in());
	assert!(store.test_contents().is_none());
	request.reply(serde_json::to_value(login(3, "first")).unwrap());

	let request = api.next().await;
	assert_eq!(request.path, "auth/signOut");
	assert!(
		request.token.as_deref() == Some(format!("Bearer {}", test_secret(3, "access")).as_str())
	);
	assert!(store.test_contents().is_none());
	request.reply(json!(null));
	logout.await.unwrap().unwrap();
	api.quiet().await;
}

#[tokio::test]
async fn offline_logout_reports_both_failed_cleanup_and_unconfirmed_revocation() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	let session = signed_in(&api, &store).await;
	store.fail_next_delete();
	let revoke = async {
		let request = api.next().await;
		assert_eq!(request.path, "auth/signOut");
		assert!(!session.is_signed_in());
		request.hang_up();
	};
	let (outcome, ()) = futures::join!(session.logout(), revoke);
	assert!(outcome.is_err());
	let notice = session.logout_notice().unwrap();
	assert!(notice.contains("saved sign-in"));
	assert!(notice.contains("server session"));
	assert!(notice.contains("Account settings → Sign out other devices"));
	api.quiet().await;
}

#[tokio::test]
async fn failed_storage_delete_leaves_a_tombstone_until_next_launch() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	let session = signed_in(&api, &store).await;
	store.fail_next_delete();

	let logging_out = session.clone();
	let logout = tokio::spawn(async move { logging_out.logout().await });
	let request = api.next().await;
	assert_eq!(request.path, "auth/signOut");
	let raw = store.test_contents().unwrap();
	assert!(!raw.expose().contains(&test_secret(1, "refresh")));
	assert!(!raw.expose().contains(&test_secret(1, "access")));
	assert!(raw.expose().contains("signed-out"));
	request.reply(json!(null));

	assert!(logout.await.unwrap().is_err());
	let notice = session.logout_notice().unwrap();
	assert!(notice.contains("saved sign-in"));
	assert!(!notice.contains("Sign out other devices"));
	let restarted = guest(&api, &store);
	restore(restarted.clone()).await.unwrap();
	assert!(!restarted.is_signed_in());
	assert!(store.test_contents().is_none());
	api.quiet().await;
}

#[tokio::test]
async fn sign_out_clears_during_a_pending_refresh_and_never_installs_its_result() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	let session = signed_in(&api, &store).await;
	let renewing = session.clone();
	let inflight = tokio::spawn(async move {
		renewing
			.request(|_, _| {
				async {
					Err::<(), _>(Error::Server {
						status: 401,
						exception: None,
					})
				}
			})
			.await
	});
	let rotation = api.next().await;
	check_refresh(&rotation, 1);
	assert!(session.quiescent_requests().is_none());

	let logging_out = session.clone();
	let logout = tokio::spawn(async move { logging_out.logout().await });
	let first_logout = api.next().await;
	assert_eq!(
		first_logout.path,
		"auth/signOut"
	);
	assert!(!session.is_signed_in());
	assert!(store.test_contents().is_none());
	first_logout.reply(json!(null));
	logout.await.unwrap().unwrap();
	assert_eq!(session.lock_state().active_requests, 1);

	rotation.reply(serde_json::to_value(login(2, "first")).unwrap());
	let late_logout = api.next().await;
	assert_eq!(late_logout.path, "auth/signOut");
	late_logout.reply(json!(null));

	assert!(inflight.await.unwrap().is_err());
	assert_eq!(session.lock_state().active_requests, 0);
	assert!(!session.is_signed_in());
	assert!(store.test_contents().is_none());
}

#[tokio::test]
async fn exact_browser_record_has_only_the_refresh_secret_and_immutable_sign_in_time() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test_web();
	signed_in(&api, &store).await;
	let record = store.read().await.unwrap().unwrap();
	let original_stamp = record.signed_in_at.unwrap();
	let encoded = store.test_contents().unwrap();
	let wanted = json!({
		"api": "test", "refresh": test_secret(1, "refresh"), "session": record.binding,
		"signedInAt": original_stamp, "v": 2,
	})
	.to_string();
	assert!(encoded.expose() == wanted);

	let restoring = restore(guest(&api, &store));
	let request = api.next().await;
	check_refresh(&request, 1);
	assert!(store.test_contents().unwrap().expose() == wanted);
	request.reply(serde_json::to_value(login(2, "first")).unwrap());
	restoring.await.unwrap();

	let encoded = store.test_contents().unwrap();
	let wanted = json!({
		"api": "test", "refresh": test_secret(2, "refresh"), "session": record.binding,
		"signedInAt": original_stamp, "v": 2,
	})
	.to_string();
	assert!(encoded.expose() == wanted);
}

#[test]
fn the_browser_refuses_the_old_version_and_out_of_range_lifetime() {
	let now = 2_000_000_000_000;
	let lifetime = 30 * 24 * 60 * 60 * 1000;
	let stored = |version, at| {
		Secret::new(
			json!({
				"v": version, "api": "test", "session": "binding", "signedInAt": at,
				"refresh": test_secret(1, "refresh"),
			})
			.to_string(),
		)
	};
	assert!(
		Record::decode(
			&stored(2, now - lifetime + 1),
			"test",
			false,
			true,
			true,
			now
		)
		.is_ok()
	);
	for (version, at) in [(1, now), (2, now - lifetime), (2, now + lifetime)] {
		assert!(matches!(
			Record::decode(&stored(version, at), "test", false, true, true, now),
			Err(StoreError::Invalid)
		));
	}
	assert!(Record::decode(&stored(2, now - lifetime), "test", false, true, false, now).is_ok());
}

#[tokio::test]
async fn native_cleanup_marker_blocks_restore_when_the_secure_store_refuses_writes() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test_backend(true);
	let session = signed_in(&api, &store).await;
	store.fail_next_tombstone();
	store.fail_next_delete();

	let logging_out = session.clone();
	let logout = tokio::spawn(async move { logging_out.logout().await });
	let request = api.next().await;
	assert_eq!(request.path, "auth/signOut");
	assert!(
		store
			.read()
			.await
			.unwrap()
			.is_some_and(|record| record.refresh.is_some())
	);
	request.reply(json!(null));
	assert!(logout.await.unwrap().is_err());

	let restarted = guest(&api, &store);
	restore(restarted.clone()).await.unwrap();
	assert!(!restarted.is_signed_in());
	assert!(store.test_contents().is_none());
	api.quiet().await;
}

#[tokio::test]
async fn a_reinstall_discards_surviving_native_credentials_before_restore() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test_backend(true);
	signed_in(&api, &store).await;
	store.simulate_reinstall();

	let reinstalled = guest(&api, &store);
	restore(reinstalled.clone()).await.unwrap();
	assert!(!reinstalled.is_signed_in());
	assert!(store.test_contents().is_none());
	api.quiet().await;
}

#[tokio::test]
async fn a_deleted_account_leaves_no_saved_sign_in_on_the_device() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let store = Store::test();
			// Signed in on this device and done restoring, as after a launch.
			let session = Session::with_store(api.session.client().clone(), store.clone(), false);
			// From a server that lets people delete their own account.
			let mut first = login(1, "first");
			first
				.scope_names
				.push(openbudget_api::SELF_SERVE_DELETION_SCOPE.to_owned());
			session.sign_in_persisted(first, 0).await.unwrap();
			assert!(store.read().await.unwrap().is_some());
			let budget = json!({
				"id": "home", "name": "Household", "ownerId": "first", "kind": "individual",
				"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
				"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
				"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
				"updatedAt": "2026-01-01"
			});
			let (mut tester, navigation) =
				mount(session.clone(), crate::routes::DeleteAccount::new("home"));
			crate::test_api::resize(&mut tester, 390.0, 2200.0);
			let mut asked = 0;
			tokio::time::timeout(crate::test_api::WAIT, async {
				while navigation.current() != crate::routes::Route::Login {
					tester.pump();
					for (label, step) in [("Delete my account", 0), ("Delete forever", 1)] {
						let ready = tester
							.find_all(&crate::test_api::button(label))
							.first()
							.is_some_and(|found| found.props.enabled != Some(false));
						if asked == step && ready {
							crate::test_api::press(&mut tester, &crate::test_api::button(label)).await;
							asked += 1;
						}
						if asked == 1
							&& !tester
								.find_all(&Finder::label(En.account_life_confirm_type_word()))
								.is_empty()
						{
							crate::account_lifecycle_tests::type_confirmation(&mut tester);
						}
					}
					if let Ok(Some(request)) =
						tokio::time::timeout(std::time::Duration::from_millis(10), api.requests.recv()).await
					{
						match request.path.as_str() {
							"entity/list" => request.reply(json!([budget.clone()])),
							"account/list" => request.reply(json!([])),
							"entity/get" => request.reply(budget.clone()),
							"settings/deleteAccount" => request.reply(serde_json::Value::Null),
							other => panic!("unexpected request to {other}"),
						}
					}
				}
			})
			.await
			.unwrap_or_else(|_| panic!("the sign-in page should open (asked {asked})\n{}", tester.describe()));

			assert!(!session.is_signed_in());
			assert!(
				store.read().await.unwrap().is_none(),
				"the saved sign-in is gone from the device"
			);
			let reopened = guest(&api, &store);
			restore(reopened.clone()).await.unwrap();
			assert!(!reopened.is_signed_in());
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn verification_rotates_the_current_binding_without_persisting_codes() {
	use openbudget_api::verification::Change;
	use openbudget_api::verification::Changed;
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let store = Store::test();
			let session = signed_in(&api, &store).await;
			let generation = session.generation();
			let before = store.read().await.unwrap().unwrap();
			let task = {
				let session = session.clone();
				tokio::task::spawn_local(async move {
					session
						.verification(
							generation,
							Change::ConfirmTotp {
								code: "123456".into(),
							},
						)
						.await
				})
			};
			let request = api
				.expect(
					"auth/verification",
					Some(&test_secret(1, "access")),
					json!({"action":"confirmTotp","code":"123456"}),
				)
				.await;
			request.reply(
				json!({"result":"rotated","login":login(2,"first"),"codes":{"codes":["TESTS-ONLY1"]}}),
			);
			assert!(matches!(
				task.await.unwrap().unwrap(),
				Changed::Rotated { codes: Some(_), .. }
			));
			let after = store.read().await.unwrap().unwrap();
			assert_eq!(before.binding, after.binding);
			assert_eq!(session.generation(), generation);
			assert_eq!(after.refresh.unwrap().expose(), test_secret(2, "refresh"));
			assert_eq!(
				session.begin_request_for(generation).unwrap(),
				test_secret(2, "access")
			);
		})
		.await;
}

#[tokio::test]
async fn failed_verification_rotation_never_keeps_using_a_retired_session() {
	use openbudget_api::verification::Change;
	use openbudget_api::verification::Proof;
	for other_account in [false, true] {
		let mut api = Fixture::signed_out().await;
		let store = Store::test();
		let session = signed_in(&api, &store).await;
		let generation = session.generation();
		let verify = session.verification(
			generation,
			Change::StepUp {
				proof: Proof::Code {
					code: "123456".into(),
				},
			},
		);
		let response = async {
			let request = api.next().await;
			let account = if other_account {
				"second"
			} else {
				store.fail_next_credential_write();
				"first"
			};
			request.reply(json!({"result":"rotated","login":login(2,account),"codes":null}));
			if !other_account {
				expect_logout(&mut api, 2).await;
			}
		};
		let (answer, ()) = futures::join!(verify, response);
		assert!(answer.is_err());
		assert!(!session.is_signed_in());
		assert!(session.expired());
		assert_eq!(
			store
				.read()
				.await
				.unwrap()
				.unwrap()
				.refresh
				.unwrap()
				.expose(),
			test_secret(1, "refresh")
		);
	}
}

async fn expect_logout(api: &mut Fixture, index: u8) {
	api.expect(
		"auth/signOut",
		Some(&test_secret(index, "access")),
		json!({}),
	)
	.await
	.reply(json!(null));
}

#[tokio::test]
async fn logout_during_verification_revokes_the_late_rotation_without_restoring_it() {
	use openbudget_api::verification::Change;

	for store in [
		Store::memory(),
		Store::test_backend(true),
		Store::test_web(),
	] {
		let mut api = Fixture::signed_out().await;
		let session = signed_in(&api, &store).await;
		let verify = session.verification(
			session.generation(),
			Change::ConfirmTotp {
				code: "123456".into(),
			},
		);
		let response = async {
			let rotation = api.next().await;
			assert_eq!(rotation.path, "auth/verification");
			let (logout, ()) = futures::join!(session.logout(), expect_logout(&mut api, 1));
			logout.unwrap();
			assert!(!session.is_signed_in());
			assert!(store.test_contents().is_none());
			rotation.reply(json!({"result":"rotated","login":login(2,"first"),"codes":null}));
			expect_logout(&mut api, 2).await;
		};
		let (answer, ()) = futures::join!(verify, response);
		assert!(matches!(answer, Err(SessionError::Changed)));
		assert!(!session.is_signed_in());
		assert!(!session.expired());
		assert!(store.test_contents().is_none());
		assert_eq!(session.lock_state().active_requests, 0);
	}
}

#[tokio::test]
async fn verification_never_sends_a_change_for_a_superseded_saved_refresh() {
	use openbudget_api::verification::Change;

	let mut api = Fixture::signed_out().await;
	let store = Store::test_web();
	let session = signed_in(&api, &store).await;
	let mut record = store.read().await.unwrap().unwrap();
	record.refresh = Some(Secret::new(test_secret(2, "refresh")));
	store.write(&record).await.unwrap();
	let result = session
		.verification(session.generation(), Change::DisableTotp)
		.await;
	assert!(matches!(result, Err(SessionError::Changed)));
	api.quiet().await;
}

#[tokio::test]
async fn late_verification_leaves_a_replacement_login_intact_in_this_or_another_tab() {
	use openbudget_api::verification::Change;

	for same_tab in [false, true] {
		let mut api = Fixture::signed_out().await;
		let store = Store::test_web();
		let session = signed_in(&api, &store).await;
		let other = if same_tab {
			session.clone()
		} else {
			guest(&api, &store)
		};
		let verify = session.verification(
			session.generation(),
			Change::ConfirmTotp {
				code: "123456".into(),
			},
		);
		let response = async {
			let rotation = api.next().await;
			assert_eq!(rotation.path, "auth/verification");
			other
				.sign_in_persisted(login(3, "second"), other.generation())
				.await
				.unwrap();
			rotation.reply(json!({"result":"rotated","login":login(2,"first"),"codes":null}));
			expect_logout(&mut api, 2).await;
		};
		let (answer, ()) = futures::join!(verify, response);
		assert!(matches!(answer, Err(SessionError::Changed)));
		assert_eq!(
			other.begin_request_for(other.generation()).unwrap(),
			test_secret(3, "access")
		);
		assert!(!other.expired());
		let saved = store.read().await.unwrap().unwrap();
		assert_eq!(Some(saved.binding), other.binding());
		assert_eq!(saved.refresh.unwrap().expose(), test_secret(3, "refresh"));
	}
}

#[tokio::test]
async fn stale_tab_logout_uses_the_verified_tabs_refresh_even_before_local_expiry() {
	use openbudget_api::verification::Change;
	use openbudget_api::verification::Changed;

	for offline in [false, true] {
		let mut api = Fixture::signed_out().await;
		let store = Store::test_web();
		let verifying = signed_in(&api, &store).await;
		let stale = guest(&api, &store);
		stale.accept(login(1, "first").into(), verifying.saved_login());
		let verify = verifying.verification(
			verifying.generation(),
			Change::ConfirmTotp {
				code: "123456".into(),
			},
		);
		let reply = async {
			api.expect(
				"auth/verification",
				Some(&test_secret(1, "access")),
				json!({"action":"confirmTotp","code":"123456"}),
			)
			.await
			.reply(json!({"result":"rotated","login":login(2,"first"),"codes":null}));
		};
		let (result, ()) = futures::join!(verify, reply);
		assert!(matches!(result, Ok(Changed::Rotated { .. })));
		let record = store.read().await.unwrap().unwrap();
		assert!(!stale.forget_other_login(Some(&record.binding)));
		assert_eq!(
			stale.begin_request_for(stale.generation()).unwrap(),
			test_secret(1, "access")
		);

		let revoke = async {
			let request = api.next().await;
			check_refresh(&request, 2);
			assert!(!stale.is_signed_in());
			assert!(store.test_contents().is_none());
			assert!(verifying.forget_other_login(None));
			if offline {
				request.hang_up();
			} else {
				// A later sign-in can finish before this network round trip.
				stale
					.sign_in_persisted(login(4, "second"), stale.generation())
					.await
					.unwrap();
				request.reply(serde_json::to_value(login(3, "first")).unwrap());
				expect_logout(&mut api, 3).await;
			}
		};
		let (result, ()) = futures::join!(stale.logout(), revoke);
		assert!(!verifying.is_signed_in());
		if offline {
			assert!(result.is_err());
			let notice = stale.logout_notice().unwrap();
			assert!(notice.contains("server session"));
			assert!(notice.contains("Account settings → Sign out other devices"));
			assert!(!stale.is_signed_in());
			assert!(store.test_contents().is_none());
		} else {
			result.unwrap();
			assert_eq!(stale.account_id().as_deref(), Some("second"));
			assert!(stale.logout_notice().is_none());
			let saved = store.read().await.unwrap().unwrap();
			assert_eq!(saved.refresh.unwrap().expose(), test_secret(4, "refresh"));
		}
		api.quiet().await;
	}
}

#[tokio::test]
async fn stale_tab_logout_never_trades_or_clears_a_replacement_binding() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test_web();
	let stale = signed_in(&api, &store).await;
	let other = guest(&api, &store);
	other
		.sign_in_persisted(login(2, "second"), other.generation())
		.await
		.unwrap();
	let (result, ()) = futures::join!(stale.logout(), expect_logout(&mut api, 1));
	result.unwrap();
	assert!(!stale.is_signed_in());
	assert_eq!(other.account_id().as_deref(), Some("second"));
	let saved = store.read().await.unwrap().unwrap();
	assert_eq!(Some(saved.binding), other.binding());
	assert_eq!(saved.refresh.unwrap().expose(), test_secret(2, "refresh"));
	api.quiet().await;
}
