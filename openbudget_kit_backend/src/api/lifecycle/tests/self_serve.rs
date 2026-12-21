//! `OPENBUDGET_SELF_SERVE_ACCOUNT_DELETION`: off unless it is `true`. Off,
//! `settings/deleteAccount` refuses before reading anything and sign-ins
//! carry no deletion scope; the export and the support request still work.

use axum::http::StatusCode;
use serde_json::json;

use super::*;
use crate::api::lifecycle::SELF_SERVE_ACCOUNT_DELETION;
use crate::api::lifecycle::SELF_SERVE_DELETION_SCOPE;

/// A state with the setting at `value`, or unset.
async fn state_with(value: Option<&'static str>) -> BackendState {
	BackendState::new_with_providers(
		openbudget_db::open_in_memory().await.expect("in-memory db"),
		"https://app.openbudget.test",
		b"account-lifecycle-test-key",
		None,
		move |name| (name == SELF_SERVE_ACCOUNT_DELETION).then_some(value?.to_owned()),
	)
	.expect("state")
}

async fn scopes(state: &BackendState) -> Vec<String> {
	let address = format!("scope-{}@openbudget.test", uuid::Uuid::new_v4().simple());
	crate::api::auth::register_email_password(
		state,
		&address,
		PASSWORD,
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.expect("register")
	.scope_names
}

#[tokio::test]
async fn only_true_turns_self_serve_deletion_on() {
	for (value, on) in [
		(None, false),
		(Some(""), false),
		(Some("false"), false),
		(Some("1"), false),
		(Some("yes"), false),
		(Some("true"), true),
		(Some(" TRUE "), true),
	] {
		let state = state_with(value).await;
		assert_eq!(crate::api::lifecycle::self_serve_deletion(&state), on, "{value:?}");
		let expected: Vec<String> = if on {
			vec![SELF_SERVE_DELETION_SCOPE.to_owned()]
		} else {
			Vec::new()
		};
		assert_eq!(scopes(&state).await, expected, "{value:?}");
	}
}

#[tokio::test]
async fn off_the_server_refuses_self_serve_deletion_and_deletes_nothing() {
	let state = state_with(None).await;
	let person = sign_up(&state).await;
	let book = create_book(&state, &person, "Kept", "individual").await;

	let refused = rpc(&state, Some(&person.token), "settings", "deleteAccount", json!({}))
		.await
		.unwrap_err();
	assert_eq!(refused.status, StatusCode::FORBIDDEN);
	assert_eq!(refused.code, "SelfServeDeletionUnavailableException");
	assert!(refused.message.contains("deletion request"), "{}", refused.message);

	assert!(account_exists(&state, person.user).await);
	assert_eq!(state.resolve_user_token(&person.token).await.unwrap(), person.user);
	let listed = ok(rpc(&state, Some(&person.token), "entity", "list", json!({})).await);
	assert_eq!(listed[0]["id"], book["id"]);

	// Without a session it is still a sign-in problem, not the setting.
	let anonymous = rpc(&state, None, "settings", "deleteAccount", json!({}))
		.await
		.unwrap_err();
	assert_eq!(anonymous.code, AUTH_REQUIRED);

	// The export is not behind the setting.
	let link = ok(rpc(&state, Some(&person.token), "settings", "createExportLink", json!({})).await);
	assert!(link.as_str().is_some_and(|url| url.contains("/account/export/")), "{link}");
}

#[tokio::test]
async fn on_the_server_deletes_the_account() {
	let state = state_with(Some("true")).await;
	let person = sign_up(&state).await;
	create_book(&state, &person, "Gone", "individual").await;
	ok(rpc(&state, Some(&person.token), "settings", "deleteAccount", json!({})).await);
	assert!(!account_exists(&state, person.user).await);
}
