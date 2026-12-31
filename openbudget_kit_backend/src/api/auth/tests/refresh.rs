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
async fn signing_out_the_rotated_bearer_ends_cached_reads_and_refresh() {
	let state = state_without_mail().await;
	let info = request_info_from_headers(&HeaderMap::new());
	let first = register_email_password(&state, "logout@example.test", "OldPassword123!", &info)
		.await
		.unwrap();
	let body = refresh(
		&state,
		first.refresh_token.as_deref().unwrap(),
		StatusCode::OK,
	)
	.await;
	let current: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
	assert!(
		as_cached_read(state.resolve_user_token(&current.token))
			.await
			.is_ok()
	);
	for bearer in [&first.token, &current.token] {
		let mut headers = HeaderMap::new();
		headers.insert(
			header::AUTHORIZATION,
			format!("Bearer {bearer}").parse().unwrap(),
		);
		handle_sign_out(State(state.clone()), headers)
			.await
			.unwrap();
		assert_eq!(
			as_cached_read(state.resolve_user_token(&current.token))
				.await
				.is_ok(),
			bearer == &first.token,
		);
	}
	refresh(
		&state,
		current.refresh_token.as_deref().unwrap(),
		StatusCode::UNAUTHORIZED,
	)
	.await;
}
