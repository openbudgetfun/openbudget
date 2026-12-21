//! Apple's server-to-server notices. The fixtures are notices signed once
//! with a throwaway key whose private half was discarded; only its public
//! modulus and the signatures are kept, and each notice is assembled here.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use openbudget_db::Connection;
use leptoskit_auth::SessionToken;
use serde_json::json;
use tower::ServiceExt;

use super::*;

const KEY_N: &str = "8rA3_tIheUAv3aPLO91Zshx4lUyReuSDx5ZURBPxtgNRKPd4dSRgxJdSRMBksixRhYbcH3WKu-Ra5PQhPIQTY224Xfz1XhLA-PSkCq4mIQ-Qizj2zrY837z01-jSH9zJd1temq_rd9mO7n0Ns1DP7DJ_ChFTftQo9y7izJK3NsGHHW7Q1EVwvqaTIJ9ihNxPKftgN_I9NwJKUGFQAtN3b4OvgGvTpNs1yrIYBevP2sAGLoX_fIC9TNlLQxmCz70tQvR0G-xx33i7CizA3MAsSmFfLxPhjwZyZWL7eLjipFh4PyFwUpCq69G4xlWwlHWU-psDueMbqM5BXfY1Pfk8OQ";
const CONSENT_REVOKED: (&str, &str, &str) = (
	r#"{"kid":"test-apple-kid","alg":"RS256"}"#,
	r#"{"iss":"https://appleid.apple.com","aud":"app.openbudget.signin","iat":1765000000,"jti":"j-consent-revoked","events":"{\"type\":\"consent-revoked\",\"sub\":\"001234.apple-sub\",\"event_time\":1765000000000}"}"#,
	"aM25LoUbpOhRoIEW59G5Q-P3t7R620gYuHEo6bVCK6aewMzCZy4OfHw1T_5FYER8vAnvKwaZ9PzMS2_A0zDCZ-VnzagB17OZnNMhDisdQAggEPsmsu09bpkNLqduNKHVKzqyIteQB8EGaSAf4l-VNmFjrTQ7gPLFRaJ1r89SeUJSi2Pvgeokl--65fD8IYufFqSV2jrVPtiQkJDrAlmxJ_dvcxlnadlDb03nR3bv4WCq9CZiUkaW4w9aVSMghZLqGhePiw73p57WQL-MY3MX--LDU7vIRNHQwzf5eALRKs_uZANMiNmn3mxIsLi_kpN7VNPOqZX0NcX3t0pb-NjNHQ",
);
const ACCOUNT_DELETE: (&str, &str, &str) = (
	r#"{"kid":"test-apple-kid","alg":"RS256"}"#,
	r#"{"iss":"https://appleid.apple.com","aud":"com.openbudget.app","iat":1765000000,"jti":"j-account-delete","events":"{\"type\":\"account-delete\",\"sub\":\"001234.apple-sub\",\"event_time\":1765000000000}"}"#,
	"rW7dbPW6TO_BaYUJOKCitd8U7uFtyiBc05eHigsek82_7NwJ06-hMYsjOACtaSP8XQUVpyMEeRIAYZUc_q2kBOJBPoBcGh6v5KUZHlr4UNKFINdoyHingdXrhKspmTZh1v_7O2QDmg0cZ_DLeUg_8MMIaUdOqwD27alfjw1qi9glsMV1FNKYa3rtafEXNtTt0o4xN6ojjuxpLTN8p5IaBCRjzdla_MD5KZUDwPDe3Y2kuZ8w01R6jXCVTkmjTzCFf6v_Ir7ziGR0hVIZum_KWhWQYhKPj5A7qh6Gqt2uBs_6IpiByk5aHNygFKpNsf11I1Qb3qqXgA6Dz2k_gqVRXA",
);
const EMAIL_DISABLED: (&str, &str, &str) = (
	r#"{"kid":"test-apple-kid","alg":"RS256"}"#,
	r#"{"iss":"https://appleid.apple.com","aud":"app.openbudget.signin","iat":1765000000,"jti":"j-email-disabled","events":"{\"type\":\"email-disabled\",\"sub\":\"001234.apple-sub\",\"event_time\":1765000000000}"}"#,
	"c6ILaIWUzGEwUw2Flu0wL9PDIYZiyA1x5UYhUVoWyg4u7dflG4NZh42X0EHRqcty0F0Iy4FlxOe8zoCUwNsb3zM5GvrB9zkSQSFO-og7csGUpO8X8hMslKDHvUqQhT9W93Yme_krCTK5l_QVc5jB1-wyTGRH55x7wvqMp-I1WsTZgJAy3vvELgrYAXtXIRunvMYjOwVEVhKfoxXAgeDYTo8n_3PHmrHfgfOtnWENVEqzpymzbZbnPbdzx7bD0l9gehWhLaJfgnm-9a1FSJqnqCj4156PkORW3JoAHUurdcXkIhICbnjO9w-gp2Rw_3ZisEy8a1CbvTZz26-6GWeipQ",
);
const OTHER_AUDIENCE: (&str, &str, &str) = (
	r#"{"kid":"test-apple-kid","alg":"RS256"}"#,
	r#"{"iss":"https://appleid.apple.com","aud":"com.someone.else","iat":1765000000,"jti":"j-consent-revoked","events":"{\"type\":\"consent-revoked\",\"sub\":\"001234.apple-sub\",\"event_time\":1765000000000}"}"#,
	"UYVCApXO6bcbxcfskrWRd1GL9P1D8BOZb8lHAaZDOn3qNZ772WKwneGu8VCHYxVOL8Wb4R2EoP7iKoxpY_QdyLUkn3uHnbOfaIMnoMQplyPnixMM34AUg0j8BX7Mb06Y8r7hZC0xLJTZ_08GU7-cYNmiIJmhvrA4BqTqo12In053WMuP228Tdiro6x01eHEfYEh8cfOvlgshtHChjqsJ8yh4qSGFZ6qQsu_FbrzYIbWnXtAOXReNgFBldASIYfJsX6M49KZ2tu01E0kVae6PP2EuXHmq_CoI7GL-UqlSbRZ73nayw0DeMeSE3kqdE-Pey8-cJwTgprmRQ4mav1ul3g",
);
const OTHER_ISSUER: (&str, &str, &str) = (
	r#"{"kid":"test-apple-kid","alg":"RS256"}"#,
	r#"{"iss":"https://evil.example","aud":"app.openbudget.signin","iat":1765000000,"jti":"j-consent-revoked","events":"{\"type\":\"consent-revoked\",\"sub\":\"001234.apple-sub\",\"event_time\":1765000000000}"}"#,
	"wQS-q8_DJFD6wOizGcnuzwjX2ha8-d5c5mh4nOgWdSvaDCt-3cGmLszPBgVnUJhsuh5WLB4wVZ-zgmOgD0MS2LRqjEks3dJ-4vkLr0YL3FiS-yClgPO_962Xiw7tRu7CNAKV9M1AhRcsMyplUevsMbgLbZ9WKZYLn2tjiumYNazApnvIuXmK1Nbp4FieyMA9VZzAoqI1VT31t2PqySKtNRktyepDUJdnp1Qk75Qg7HbtIKZ4E80o6PkrNA23AlifaPhdvEsVEqppKzh8jFKnYSWT9-J_KgjjS8_A0P69J4E1QYSf5vdCUU36kxfRqRVouZleRhEdYB1lStku3O7V_w",
);
const UNKNOWN_KEY: (&str, &str, &str) = (
	r#"{"kid":"other-kid","alg":"RS256"}"#,
	r#"{"iss":"https://appleid.apple.com","aud":"app.openbudget.signin","iat":1765000000,"jti":"j-consent-revoked","events":"{\"type\":\"consent-revoked\",\"sub\":\"001234.apple-sub\",\"event_time\":1765000000000}"}"#,
	"f3nCcUnjAhl70We9iZhYpdaWbiBZNyN0NyStLBaraIzB27Lje1bsqbo7DZ_HyhpL4seTyu2h1F_89i1Atnun4VX1pqg7u11MHujoeQ46W8omlVnjB6TdpdqQWQaiXJBbvKm7sKf0rYd9uUNjXfuxuW_STYAJ3r-RcE-Lc4LO5ZZvMWnydYrsjb2bm_6uHctD5cfMkjri8b197ngKxnKWOylMkokoOgStIc7SnKoSNuJr7o1sKBeIRSxp4Msw1zSVHqZQc4hsmloOeUkObQ2aH_L8WEAhrOAFw651ARCiMUhiREyEmsFg1Dg9-v9DZmvDWIzmLj_p4JFeC9tI5BQFiw",
);
const OTHER_PERSON: (&str, &str, &str) = (
	r#"{"kid":"test-apple-kid","alg":"RS256"}"#,
	r#"{"iss":"https://appleid.apple.com","aud":"app.openbudget.signin","iat":1765000000,"jti":"j-consent-revoked","events":"{\"type\":\"consent-revoked\",\"sub\":\"009999.someone-else\",\"event_time\":1765000000000}"}"#,
	"ivy-IzcvYV4OxOHF1PBKV2XLOaLSQZAqj8cFE9KltYQXbpCqiBlGh1DPGhCFqrrCeyFDNaqZep5ikmQLeAd7phVf3hgbBqh46m1x4nSC-A_aFveYakVTKQF-2ynvAANg52A6NytXHKIAGfvqnLMu1Pdf7k5xgQjJ3RHdU19r4CSfyFNUyhKr_4awbC3c42Ou_k6ZHB4hUM_bvM4To2UYmY9XxW-7g5EWVv5-sJusx-Az9_9g3rNgt3qMoDme3fFA45lE6Vs-ZlBKi89Zvh1RNS82Gw4WU0TOlXk82ytrInkBhu4NkSq3kgWQbpBmMUDgZ7DmXHdq509LlHFdBj8RjA",
);

const SERVICES_ID: &str = "app.openbudget.signin";
const NOW: i64 = 1_765_000_100;

fn notice((header, claims, signature): (&str, &str, &str)) -> String {
	format!(
		"{}.{}.{signature}",
		URL_SAFE_NO_PAD.encode(header),
		URL_SAFE_NO_PAD.encode(claims)
	)
}

/// The fixture key set, counting how often it was asked for.
#[derive(Default)]
struct TestKeys {
	asked: AtomicUsize,
	refreshed: AtomicUsize,
}

#[async_trait]
impl AppleKeys for TestKeys {
	async fn keys(&self, refresh: bool) -> Option<Value> {
		self.asked.fetch_add(1, Ordering::SeqCst);
		if refresh {
			self.refreshed.fetch_add(1, Ordering::SeqCst);
		}
		Some(json!({"keys": [
			{"kty": "EC", "kid": "test-apple-kid", "x": "AA", "y": "AA"},
			{"kty": "RSA", "kid": "test-apple-kid", "use": "sig", "alg": "RS256", "n": KEY_N, "e": "AQAB"},
		]}))
	}
}

fn audiences() -> Vec<String> {
	vec![SERVICES_ID.to_owned(), "com.openbudget.app".to_owned()]
}

#[test]
fn a_genuine_notice_is_read() {
	crate::api::access_tests::big_stack(a_genuine_notice_is_read_body);
}

async fn a_genuine_notice_is_read_body() {
	let keys = TestKeys::default();
	let read = verify(&keys, &notice(CONSENT_REVOKED), &audiences(), NOW).await.unwrap();
	assert_eq!(read.kind, "consent-revoked");
	assert_eq!(read.subject, "001234.apple-sub");
	let deleted = verify(&keys, &notice(ACCOUNT_DELETE), &audiences(), NOW).await.unwrap();
	assert_eq!(deleted.kind, "account-delete");
	assert_eq!(keys.refreshed.load(Ordering::SeqCst), 0);
}

#[test]
fn anything_apple_did_not_sign_for_this_app_is_refused() {
	crate::api::access_tests::big_stack(anything_apple_did_not_sign_for_this_app_is_refused_body);
}

async fn anything_apple_did_not_sign_for_this_app_is_refused_body() {
	let keys = TestKeys::default();
	for fixture in [OTHER_AUDIENCE, OTHER_ISSUER, UNKNOWN_KEY] {
		assert!(verify(&keys, &notice(fixture), &audiences(), NOW).await.is_none());
	}
	// An unknown key id asks Apple for its keys again.
	assert!(keys.refreshed.load(Ordering::SeqCst) >= 1);

	// A claim changed after signing.
	let (header, claims, signature) = CONSENT_REVOKED;
	let changed = claims.replace("001234.apple-sub", "001234.apple-suc");
	assert!(verify(&keys, &notice((header, &changed, signature)), &audiences(), NOW).await.is_none());
	// No signature, another algorithm, garbage.
	let unsigned = notice((r#"{"kid":"test-apple-kid","alg":"none"}"#, claims, ""));
	assert!(verify(&keys, &unsigned, &audiences(), NOW).await.is_none());
	let hs256 = notice((r#"{"kid":"test-apple-kid","alg":"HS256"}"#, claims, signature));
	assert!(verify(&keys, &hs256, &audiences(), NOW).await.is_none());
	for garbage in ["", "a.b", "a.b.c.d", "...."] {
		assert!(verify(&keys, garbage, &audiences(), NOW).await.is_none());
	}
	// Issued in the future.
	assert!(verify(&keys, &notice(CONSENT_REVOKED), &audiences(), 1_764_000_000).await.is_none());
	// Too old: a day after it was issued it is no longer read.
	let issued = 1_765_000_000;
	let last = issued + super::MAX_NOTICE_AGE_SECONDS;
	assert!(verify(&keys, &notice(CONSENT_REVOKED), &audiences(), last).await.is_some());
	assert!(verify(&keys, &notice(CONSENT_REVOKED), &audiences(), last + 1).await.is_none());
}

async fn state_with_apple() -> BackendState {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let mut state = BackendState::new_with_providers(
		db,
		"https://budget.example",
		&[1; 32],
		None,
		|name| (name == SERVICES_ID_SETTING).then(|| SERVICES_ID.to_owned()),
	)
	.unwrap();
	state.apple_keys = Arc::new(TestKeys::default());
	crate::api::guide::clock::pin(&state, chrono::DateTime::from_timestamp(NOW, 0));
	state
}

async fn post(state: &BackendState, content_type: &str, body: String) -> StatusCode {
	crate::api::router::<()>(state.clone())
		.oneshot(
			Request::post("/hooks/apple-notification")
				.header(header::CONTENT_TYPE, content_type)
				.body(Body::from(body))
				.unwrap(),
		)
		.await
		.unwrap()
		.status()
}

#[test]
fn a_withdrawn_consent_signs_the_linked_account_out_everywhere() {
	crate::api::access_tests::big_stack(a_withdrawn_consent_signs_the_linked_account_out_everywhere_body);
}

async fn a_withdrawn_consent_signs_the_linked_account_out_everywhere_body() {
	let state = state_with_apple().await;
	let mut sessions = Vec::new();
	let mut account = None;
	for email in ["apple-person@example.com", "other-person@example.com"] {
		let registered = crate::api::auth::register_email_password(
			&state,
			email,
			"Example-password-ForTests-47!",
			&RequestInfo::default(),
		)
		.await
		.unwrap();
		let id: openbudget_db::Id<leptoskit_auth::Account> =
			openbudget_db::Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).unwrap());
		account.get_or_insert(id);
		sessions.push(registered.token);
	}
	// The link Sign in with Apple leaves, as the SDK stores it.
	state
		.db
		.execute(openbudget_db::Statement::new(
			"INSERT INTO auth_identities \
			 (id, account_id, provider, subject, email_verified, created_at) \
			 VALUES ($1, $2, 'apple', '001234.apple-sub', false, $3)",
			vec![
				openbudget_db::Value::Uuid(uuid::Uuid::new_v4()),
				openbudget_db::Value::Uuid(account.unwrap().uuid()),
				openbudget_db::Value::Timestamp(chrono::Utc::now()),
			],
		))
		.await
		.unwrap();
	let live = |token: &String| {
		let state = state.clone();
		let token = token.clone();
		async move { state.auth.resolve(&SessionToken::new(&token)).await.unwrap().is_some() }
	};

	// Notices for other people, other events or nobody change nothing.
	let form = |fixture| {
		serde_urlencoded::to_string([("payload", notice(fixture))]).unwrap()
	};
	for fixture in [EMAIL_DISABLED, OTHER_PERSON] {
		assert_eq!(
			post(&state, "application/x-www-form-urlencoded", form(fixture)).await,
			StatusCode::OK
		);
	}
	assert!(live(&sessions[0]).await && live(&sessions[1]).await);

	// Forged notices are refused and change nothing.
	assert_eq!(
		post(&state, "application/x-www-form-urlencoded", form(OTHER_AUDIENCE)).await,
		StatusCode::BAD_REQUEST
	);
	assert_eq!(post(&state, "text/plain", "nonsense".into()).await, StatusCode::BAD_REQUEST);
	assert!(live(&sessions[0]).await);

	// Apple's JSON body works as well as a form. A withdrawn consent ends
	// sessions but leaves personal access tokens.
	let pat = crate::api::agent_tokens::create(&state.db, account.unwrap(), "cli", false, false)
		.await
		.unwrap()
		.token;
	let pat_works = || {
		let state = state.clone();
		let pat = pat.clone();
		async move {
			crate::api::agent_tokens::authenticate(&state.db, &pat, chrono::Utc::now())
				.await
				.unwrap()
				.is_some()
		}
	};
	let body = json!({"payload": notice(CONSENT_REVOKED)}).to_string();
	assert_eq!(post(&state, "application/json", body.clone()).await, StatusCode::OK);
	assert!(!live(&sessions[0]).await);
	assert!(pat_works().await);
	assert!(live(&sessions[1]).await);
	let (status, _) = (
		crate::api::router::<()>(state.clone())
			.oneshot(
				Request::post("/agentToken/list")
					.header(header::AUTHORIZATION, format!("Bearer {}", sessions[0]))
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from("{}"))
					.unwrap(),
			)
			.await
			.unwrap()
			.status(),
		(),
	);
	assert_eq!(status, StatusCode::UNAUTHORIZED);

	// A withdrawn consent keeps the link: the person may consent again.
	let links = || {
		let state = state.clone();
		async move {
			leptoskit_auth::Identity::query()
				.filter(|identity| identity.provider.eq("apple".to_owned()))
				.count(&state.db.system("openbudget-test"))
				.await
				.unwrap()
		}
	};
	assert_eq!(links().await, 1);

	// A deleted Apple account ends the sessions started since and removes
	// the link, and the same notice sent again is still answered.
	let again = state
		.auth
		.sign_in_with_password(
			"apple-person@example.com",
			"Example-password-ForTests-47!",
			&RequestInfo::default(),
		)
		.await
		.unwrap();
	let leptoskit_auth::SignInStep::SignedIn(again) = again else {
		panic!("expected a session");
	};
	let again = again.token.expose().to_owned();
	assert!(live(&again).await);
	// The same notice delivered again is answered but not applied again.
	assert_eq!(post(&state, "application/json", body).await, StatusCode::OK);
	assert!(live(&again).await);
	let deleted = json!({"payload": notice(ACCOUNT_DELETE)}).to_string();
	assert_eq!(post(&state, "application/json", deleted.clone()).await, StatusCode::OK);
	assert!(!live(&again).await);
	assert!(!pat_works().await);
	assert!(live(&sessions[1]).await);
	assert_eq!(links().await, 0);
	assert_eq!(post(&state, "application/json", deleted).await, StatusCode::OK);

	// A day after it was issued, a notice is refused.
	crate::api::guide::clock::pin(&state, chrono::DateTime::from_timestamp(1_765_000_000 + super::MAX_NOTICE_AGE_SECONDS + 1, 0));
	let late = json!({"payload": notice(ACCOUNT_DELETE)}).to_string();
	assert_eq!(post(&state, "application/json", late).await, StatusCode::BAD_REQUEST);
}

#[test]
fn without_apple_sign_in_the_route_is_not_found() {
	crate::api::access_tests::big_stack(without_apple_sign_in_the_route_is_not_found_body);
}

async fn without_apple_sign_in_the_route_is_not_found_body() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let state = BackendState::new(db, "https://budget.example", &[1; 32], None).unwrap();
	let body = json!({"payload": notice(CONSENT_REVOKED)}).to_string();
	assert_eq!(post(&state, "application/json", body).await, StatusCode::NOT_FOUND);
}
