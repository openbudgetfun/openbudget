use std::future::ready;

use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use reactive_graph::traits::GetUntracked;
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
		token_expires_at: None,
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
				json!({"__className": "serverpod_auth_core.RefreshTokenExpiredException"}),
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
async fn an_interrupted_exchange_is_cleared_without_replay() {
	let mut api = Fixture::signed_out().await;
	let store = Store::test();
	signed_in(&api, &store).await;
	let old_session = guest(&api, &store);
	let old_guest = restore(old_session.clone());
	let request = api.next().await;
	check_refresh(&request, 1);
	assert!(store.read().await.unwrap().unwrap().refresh.is_none());
	store.fail_next_credential_write();
	request.reply(serde_json::to_value(login(2, "first")).unwrap());
	old_guest.await.unwrap();
	assert!(!old_session.is_signed_in());
	assert!(store.read().await.unwrap().unwrap().refresh.is_none());

	let reopened = guest(&api, &store);
	restore(reopened.clone()).await.unwrap();
	assert!(!reopened.is_signed_in());
	assert!(store.read().await.unwrap().is_none());
	api.quiet().await;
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
	assert_eq!(request.path, "serverpod_auth_core.status/signOutDevice");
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
	peer.accept(login(1, "first").into(), session.binding());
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
	let Err(error) = Record::decode(&malformed, "test", false) else {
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
	assert!(Record::decode(&input, "test", false).is_ok());
	assert!(matches!(
		Record::decode(&input, "other", false),
		Err(StoreError::Invalid)
	));

	let input = Secret::new(r#"{"v":2,"api":"test","session":"binding"}"#.into());
	assert!(matches!(
		Record::decode(&input, "test", false),
		Err(StoreError::Invalid)
	));
}
