use axum::http::Method;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::*;
use crate::api::state::as_cached_read;

async fn refresh(state: &BackendState, token: &str, expected: StatusCode) -> Vec<u8> {
	let request = Request::post("/jwtRefresh/refreshAccessToken")
		.header(header::CONTENT_TYPE, "application/json")
		.body(Body::from(json!({"refreshToken": token}).to_string()))
		.unwrap();
	let response = crate::api::router::<()>(state.clone())
		.oneshot(request)
		.await
		.unwrap();
	assert_eq!(response.status(), expected);
	to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap()
		.to_vec()
}

#[tokio::test]
async fn expired_grace_reuse_evicts_only_the_revoked_session_from_cached_reads() {
	let state = state_without_mail().await;
	let info = request_info_from_headers(&HeaderMap::new());
	let first = register_email_password(&state, "refresh@example.test", "OldPassword123!", &info)
		.await
		.unwrap();
	let other = register_email_password(&state, "other@example.test", "OldPassword123!", &info)
		.await
		.unwrap();
	let previous = first.refresh_token.unwrap();
	let body = refresh(&state, &previous, StatusCode::OK).await;
	let current: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
	let me = state
		.auth
		.resolve(&SessionToken::new(&current.token))
		.await
		.unwrap()
		.unwrap();
	state
		.db
		.execute(Statement::new(
			"UPDATE auth_sessions SET refreshed_at = ?1 WHERE id = ?2",
			vec![
				Sql::Timestamp(leptoskit_db::now() - chrono::Duration::minutes(11)),
				Sql::Uuid(me.session.uuid()),
			],
		))
		.await
		.unwrap();

	let read = |token| as_cached_read(state.resolve_user_token(token));
	assert!(read(&current.token).await.is_ok());
	assert!(read(&other.token).await.is_ok());
	// Simulate revocation on a different server. Only a cache hit can still
	// resolve this unrelated token until its normal read TTL elapses.
	state
		.auth
		.sign_out(&SessionToken::new(&other.token), &info)
		.await
		.unwrap();
	refresh(&state, "invalid", StatusCode::UNAUTHORIZED).await;
	assert!(read(&other.token).await.is_ok());
	refresh(&state, &previous, StatusCode::UNAUTHORIZED).await;
	assert!(read(&current.token).await.is_err());
	assert!(read(&other.token).await.is_ok());
	refresh(
		&state,
		current.refresh_token.as_deref().unwrap(),
		StatusCode::UNAUTHORIZED,
	)
	.await;
}

#[tokio::test]
async fn sdk_merge_offer_requires_a_session_and_cannot_be_accepted() {
	let state = state_without_mail().await;
	let info = request_info_from_headers(&HeaderMap::new());
	let login = register_email_password(&state, "offer@example.test", "OfferPassword123!", &info)
		.await
		.unwrap();
	let app = crate::api::router::<()>(state.clone()).layer(state.auth.layer());
	for method in [Method::GET, Method::HEAD] {
		let read = || Request::builder().method(method.clone()).uri("/auth/merge");
		let anonymous = app
			.clone()
			.oneshot(read().body(Body::empty()).unwrap())
			.await
			.unwrap();
		assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED, "{method}");

		let request = read()
			.header(header::AUTHORIZATION, format!("Bearer {}", login.token))
			.body(Body::empty())
			.unwrap();
		let response = app.clone().oneshot(request).await.unwrap();
		assert_eq!(response.status(), StatusCode::OK, "{method}");
		// A new account has no outstanding offer. HEAD omits the JSON body.
		let body = to_bytes(response.into_body(), 64).await.unwrap();
		if method == Method::GET {
			assert_eq!(body.as_ref(), b"null");
		} else {
			assert!(body.is_empty());
		}
	}
	let accept = Request::post("/auth/merge")
		.header(header::AUTHORIZATION, format!("Bearer {}", login.token))
		.header(header::CONTENT_TYPE, "application/json")
		.body(Body::from(
			json!({"mode": "move_login", "confirm": true}).to_string(),
		))
		.unwrap();
	assert_eq!(
		app.oneshot(accept).await.unwrap().status(),
		StatusCode::NOT_FOUND
	);
	assert!(state.resolve_user_token(&login.token).await.is_ok());
}

#[test]
fn signing_out_the_rotated_bearer_ends_cached_reads_and_refresh() {
	crate::api::access_tests::big_stack(sign_out_after_verification);
}

async fn sign_out_after_verification() {
	let state = state_without_mail().await;
	let info = request_info_from_headers(&HeaderMap::new());
	let (_, enrolled) = verification::enroll(&state).await;
	let first: AuthSuccessWire = serde_json::from_value(enrolled["login"].clone()).unwrap();
	let other = register_email_password(&state, "peer@example.test", "OtherPassword123!", &info)
		.await
		.unwrap();
	let app = crate::api::router::<()>(state.clone()).layer(state.auth.layer());
	let post = |path: &str, bearer: &str, body: Value| {
		let request = Request::post(path)
			.header(header::AUTHORIZATION, format!("Bearer {bearer}"))
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(body.to_string()))
			.unwrap();
		app.clone().oneshot(request)
	};
	// Supply valid credentials and the SDK's own casing. Even with the
	// session layer installed, only the first-party RPCs may end sessions.
	for path in [
		"/auth/refresh",
		"/auth/sign-out",
		"/auth/sessions/revoke",
		"/auth/sessions/revoke-others",
		"/auth/sessions/revoke-all",
		"/auth/password",
		"/auth/password/reset",
		"/auth/merge",
	] {
		let response = post(
			path,
			&first.token,
			json!({"refresh_token": first.refresh_token}),
		)
		.await
		.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
	}
	assert!(state.resolve_user_token(&first.token).await.is_ok());
	// A tab whose in-memory bearer predates verification must first trade
	// the binding's latest refresh, then sign out the resulting bearer.
	let body = refresh(
		&state,
		first.refresh_token.as_deref().unwrap(),
		StatusCode::OK,
	)
	.await;
	let current: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
	assert!(
		as_cached_read(state.resolve_user_token(&first.token))
			.await
			.is_err()
	);
	assert!(
		as_cached_read(state.resolve_user_token(&current.token))
			.await
			.is_ok()
	);
	assert!(
		as_cached_read(state.resolve_user_token(&other.token))
			.await
			.is_ok()
	);
	for bearer in [&first.token, &current.token] {
		let response = post("/auth/signOut", bearer, json!({})).await.unwrap();
		assert_eq!(response.status(), StatusCode::OK);
		assert_eq!(
			as_cached_read(state.resolve_user_token(&current.token))
				.await
				.is_ok(),
			bearer == &first.token,
		);
		assert!(
			as_cached_read(state.resolve_user_token(&other.token))
				.await
				.is_ok()
		);
	}
	for refresh_token in [first.refresh_token, current.refresh_token] {
		refresh(
			&state,
			refresh_token.as_deref().unwrap(),
			StatusCode::UNAUTHORIZED,
		)
		.await;
	}
	assert!(state.resolve_user_token(&other.token).await.is_ok());
	refresh(
		&state,
		other.refresh_token.as_deref().unwrap(),
		StatusCode::OK,
	)
	.await;
}
