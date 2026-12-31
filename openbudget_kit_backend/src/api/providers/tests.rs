use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use leptoskit_auth::Auth;
use leptoskit_auth::Keys;
use leptoskit_auth::Mailbox;
use leptoskit_auth::ProviderFuture;
use leptoskit_auth::ProviderHttp;
use leptoskit_auth::ProviderRequest;
use leptoskit_auth::ProviderResponse;
use ring::rand::SystemRandom;
use ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING;
use ring::signature::EcdsaKeyPair;
use ring::signature::KeyPair;
use serde_json::Value;
use serde_json::json;
use sha2::Digest;
use sha2::Sha256;
use tower::ServiceExt;

use super::*;

const ORIGIN: &str = "https://budget.example";
const WEB: &str = "https://budget.example/auth/native/return";
const MOBILE: &str = "com.openbudget.app:/auth/native/return";

async fn post(state: &BackendState, path: &str, data: Value, status: StatusCode) -> Value {
	// Exercise the normal app transport on completion, and JSON on start.
	let (content_type, payload) = if path == "/auth/finishProvider" {
		(
			leptoskit_wire::CONTENT_TYPE,
			crate::api::codec::encode_lkw_bytes(&data).unwrap(),
		)
	} else {
		("application/json", serde_json::to_vec(&data).unwrap())
	};
	let response = crate::api::router::<()>(state.clone())
		.oneshot(
			Request::post(path)
				.header(header::CONTENT_TYPE, content_type)
				.body(Body::from(payload))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), status);
	assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
	let wire = response.headers()[header::CONTENT_TYPE] == leptoskit_wire::CONTENT_TYPE;
	let bytes = to_bytes(response.into_body(), 32768).await.unwrap();
	if wire {
		leptoskit_wire::to_json_value(&bytes).unwrap()
	} else {
		serde_json::from_slice(&bytes).unwrap()
	}
}

#[tokio::test]
async fn discovery_requires_complete_config_and_matching_returns() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let lookup = |key: &str| {
		Some(
			match key {
				"GOOGLE_CLIENT_ID" => "client",
				"GOOGLE_CLIENT_SECRET" => "test-only",
				"APPLE_SERVICES_ID" | "APPLE_TEAM_ID" | "APPLE_KEY_ID" => "test",
				"APPLE_PRIVATE_KEY" => "invalid",
				"OPENBUDGET_AUTH_PACKAGE_ID" => DEBUG_APP,
				_ => return None,
			}
			.to_owned(),
		)
	};
	let state =
		BackendState::new_with_providers(db.clone(), ORIGIN, &[1; 32], None, lookup).unwrap();
	for (address, expected) in [
		(WEB, json!(["google"])),
		(
			"com.openbudget.app.kitdebug:/auth/native/return",
			json!(["google"]),
		),
		(MOBILE, json!([])),
		("https://other.example/auth/native/return", json!([])),
	] {
		assert_eq!(
			post(
				&state,
				"/auth/providerOptions",
				json!({"returnTo": address}),
				StatusCode::OK
			)
			.await,
			expected
		);
	}
	for (provider, address) in [
		("apple", WEB),
		("google", MOBILE),
		("google", "com.openbudget.app.kitdebug://auth/native/return"),
		(
			"google",
			"com.openbudget.app.kitdebug:/auth/native/return?next=elsewhere",
		),
		("google", "https://other.example/auth/native/return"),
	] {
		post(
			&state,
			"/auth/startProvider",
			json!({"provider":provider,"returnTo":address}),
			StatusCode::BAD_REQUEST,
		)
		.await;
	}
	let partial = BackendState::new_with_providers(db, ORIGIN, &[1; 32], None, |key| {
		(key == "GOOGLE_CLIENT_ID").then(|| "only-id".to_owned())
	})
	.unwrap();
	assert!(partial.auth.providers().is_empty());
}

#[tokio::test]
async fn invalid_origin_or_package_disables_providers_before_reading_credentials() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	for origin in ["http://budget.example", "https://budget.example:0", ORIGIN] {
		let builder = Auth::builder(&db, Keys::single("test", [1; 32])).mailer(Mailbox::new());
		let (builder, _) = configure(builder, origin, |name| {
			assert_eq!(origin, ORIGIN);
			assert_eq!(name, "OPENBUDGET_AUTH_PACKAGE_ID");
			Some("com.other.app".into())
		});
		assert!(builder.build().unwrap().providers().is_empty());
	}
}

// Simulate only the external token and public-key endpoints. The SDK still
// has to redeem the code with the original verifier and check the signature.
struct Issuer {
	key: EcdsaKeyPair,
	grant: Arc<Mutex<Option<(Value, String)>>>,
}

impl ProviderHttp for Issuer {
	fn send(&self, request: ProviderRequest) -> ProviderFuture<'_> {
		Box::pin(async move {
			let body = match request.method {
				"GET" => {
					let point = self.key.public_key().as_ref();
					json!({"keys":[{
						"kty":"EC", "crv":"P-256", "alg":"ES256", "kid":"test", "use":"sig",
						"x": URL_SAFE_NO_PAD.encode(&point[1..33]),
						"y": URL_SAFE_NO_PAD.encode(&point[33..])
					}]})
				}
				"POST" => {
					let (claims, challenge) = self.grant.lock().unwrap().take().unwrap();
					let form: HashMap<String, String> =
						serde_urlencoded::from_str(&request.body.unwrap()).unwrap();
					assert_eq!(form["code"], "one-time");
					assert_eq!(
						URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes())),
						challenge
					);
					let header = json!({"alg":"ES256","kid":"test"});
					let input = format!(
						"{}.{}",
						URL_SAFE_NO_PAD.encode(header.to_string()),
						URL_SAFE_NO_PAD.encode(claims.to_string())
					);
					let sig = self
						.key
						.sign(&SystemRandom::new(), input.as_bytes())
						.unwrap();
					json!({"id_token": format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig.as_ref()))})
				}
				_ => panic!("unexpected provider request"),
			};
			Ok(ProviderResponse {
				status: 200,
				body: body.to_string().into_bytes(),
			})
		})
	}
}

#[tokio::test]
async fn apple_post_and_google_get_create_bound_rotating_sessions_without_email_linking() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let mut state = BackendState::new(db.clone(), ORIGIN, &[1; 32], None).unwrap();
	let rng = SystemRandom::new();
	let alg = &ECDSA_P256_SHA256_FIXED_SIGNING;
	let signing = EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
	let apple = EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
	let grant = Arc::new(Mutex::new(None));
	let issuer = Issuer {
		key: EcdsaKeyPair::from_pkcs8(alg, signing.as_ref(), &rng).unwrap(),
		grant: grant.clone(),
	};
	let builder = Auth::builder(&db, Keys::single("test", [1; 32]))
		.origin(ORIGIN)
		.mailer(state.mailbox.clone())
		.provider_http(issuer);
	let (builder, _) = configure(builder, ORIGIN, |name| {
		match name {
			"APPLE_PRIVATE_KEY" => Some(STANDARD.encode(apple.as_ref())),
			"OPENBUDGET_AUTH_PACKAGE_ID" => None,
			_ => Some("example".into()),
		}
	});
	state.auth = builder.build().unwrap();
	assert_eq!(state.auth.providers().len(), 2);

	let mut account = None;
	let mut recovery = None::<String>;
	for (provider, address, subject, status) in [
		("google", WEB, "first", StatusCode::OK),
		("google", MOBILE, "first", StatusCode::OK),
		("google", MOBILE, "second", StatusCode::CONFLICT),
		("apple", MOBILE, "first", StatusCode::OK),
		("apple", WEB, "first", StatusCode::OK),
	] {
		let start = post(
			&state,
			"/auth/startProvider",
			json!({
				"provider": provider, "returnTo": address,
			}),
			StatusCode::OK,
		)
		.await;
		let url = Url::parse(start["url"].as_str().unwrap()).unwrap();
		let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
		assert_eq!(
			params["redirect_uri"],
			format!("{ORIGIN}/auth/callback/{provider}")
		);
		assert_eq!(params["code_challenge_method"], "S256");
		let now = chrono::Utc::now().timestamp();
		let (iss, email) = if provider == "apple" {
			assert_eq!(params["response_mode"], "form_post");
			("https://appleid.apple.com", "fake@privaterelay.appleid.com")
		} else {
			("https://accounts.google.com", "fake@gmail.com")
		};
		*grant.lock().unwrap() = Some((
			json!({
				"iss":iss, "sub":subject, "aud":"example", "email":email, "email_verified":true,
				"iat":now, "exp":now+300, "nonce":params["nonce"]
			}),
			params["code_challenge"].clone(),
		));
		let query = format!("state={}&code=one-time", params["state"]);
		let callback = if provider == "apple" {
			let user = serde_urlencoded::to_string([("user", r#"{"name":{"firstName":"A & B"}}"#)])
				.unwrap();
			Request::post("/auth/callback/apple")
				.header(header::ORIGIN, iss)
				.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
				.body(Body::from(format!("{query}&{user}")))
				.unwrap()
		} else {
			Request::get(format!("/auth/callback/google?{query}"))
				.body(Body::empty())
				.unwrap()
		};
		let router = crate::api::router::<()>(state.clone());
		let relay = router.clone().oneshot(callback).await.unwrap();
		assert_eq!(relay.status(), StatusCode::SEE_OTHER);
		assert!(!relay.headers().contains_key(header::SET_COOKIE));
		let back = relay.headers()[header::LOCATION].to_str().unwrap();
		let returned = back.strip_prefix(&format!("{address}?")).unwrap();
		if provider == "apple" {
			let params: CallbackParams = serde_urlencoded::from_str(returned).unwrap();
			assert_eq!(
				params.user.as_deref(),
				Some(r#"{"name":{"firstName":"A & B"}}"#)
			);
		}
		if address == WEB {
			let page = router
				.oneshot(
					Request::get(format!("/auth/native/return?{returned}"))
						.body(Body::empty())
						.unwrap(),
				)
				.await
				.unwrap();
			assert_eq!(
				page.headers()[header::LOCATION],
				format!("/login#provider-return={returned}")
			);
			assert_eq!(page.headers()[header::CACHE_CONTROL], "no-store");
		}
		let mut finish = json!({"provider":provider, "query":returned, "token":"wrong"});
		post(
			&state,
			"/auth/finishProvider",
			finish.clone(),
			StatusCode::BAD_REQUEST,
		)
		.await;
		finish["token"] = start["token"].clone();
		let result = post(&state, "/auth/finishProvider", finish.clone(), status).await;
		post(
			&state,
			"/auth/finishProvider",
			finish,
			StatusCode::BAD_REQUEST,
		)
		.await;
		if status == StatusCode::CONFLICT {
			assert!(result.get("token").is_none());
			continue;
		}
		let result = if provider == "google" && address == MOBILE {
			assert!(result.get("token").is_none());
			assert!(result.get("refreshToken").is_none());
			let token = result["second_factor"]["token"].as_str().unwrap();
			assert!(state.resolve_user_token(token).await.is_err());
			post(
				&state,
				"/auth/challenge",
				json!({
					"action": "complete", "token": token,
					"proof": {"kind": "code", "code": recovery.take().unwrap()}
				}),
				StatusCode::OK,
			)
			.await
		} else {
			result
		};
		let login: openbudget_api::AuthSuccess = serde_json::from_value(result).unwrap();
		let id = state
			.resolve_user_token(&login.token)
			.await
			.unwrap()
			.to_string();
		assert_eq!(id, login.auth_user_id);
		if provider == "google" {
			assert_eq!(account.get_or_insert(id.clone()).as_str(), id);
		} else {
			assert_ne!(account.as_ref(), Some(&id));
		}
		let refresh = login.refresh_token.unwrap();
		let next = post(
			&state,
			"/jwtRefresh/refreshAccessToken",
			json!({"refreshToken": refresh}),
			StatusCode::OK,
		)
		.await;
		assert_eq!(next["authUserId"], id);
		assert_ne!(next["refreshToken"], refresh);
		if provider == "google" && address == WEB {
			let token = leptoskit_auth::SessionToken::new(next["token"].as_str().unwrap());
			let me = state.auth.resolve(&token).await.unwrap().unwrap();
			let setup = state.auth.begin_totp(&me).await.unwrap();
			let code = crate::api::auth::tests::verification::otp(&setup.secret, 0);
			let info = request_info_from_headers(&HeaderMap::new());
			let added = state.auth.confirm_totp(&me, &code, &info).await.unwrap();
			recovery = added.recovery_codes.unwrap().codes.pop();
		}
	}
}

/// The earlier server's `idp_settings_test`: a provider is on only when
/// every one of its settings is present, a blank or whitespace value counts
/// as missing, and nothing missing ever stops startup.
#[tokio::test]
async fn a_provider_is_on_only_with_every_setting_and_blank_values_are_missing() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let apple_key = STANDARD.encode(
		EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
			.unwrap()
			.as_ref(),
	);
	let all: HashMap<&str, String> = HashMap::from([
		("GOOGLE_CLIENT_ID", "client".to_owned()),
		("GOOGLE_CLIENT_SECRET", "test-only".to_owned()),
		("APPLE_SERVICES_ID", "app.openbudget.signin".to_owned()),
		("APPLE_TEAM_ID", "TEAMID1234".to_owned()),
		("APPLE_KEY_ID", "KEYID1234".to_owned()),
		("APPLE_PRIVATE_KEY", apple_key),
	]);
	let enabled = |values: HashMap<&'static str, String>| {
		let db = db.clone();
		async move {
			let state = BackendState::new_with_providers(db, ORIGIN, &[1; 32], None, move |key| {
				values.get(key).cloned()
			})
			.expect("missing provider settings never stop startup");
			let mut ids: Vec<String> = state.auth.providers().into_iter().map(|p| p.id).collect();
			ids.sort();
			ids
		}
	};

	assert!(enabled(HashMap::new()).await.is_empty());
	assert_eq!(enabled(all.clone()).await, ["apple", "google"]);
	let only_google: HashMap<_, _> = all
		.iter()
		.filter(|(key, _)| key.starts_with("GOOGLE"))
		.map(|(k, v)| (*k, v.clone()))
		.collect();
	assert_eq!(enabled(only_google).await, ["google"]);

	for missing in all.keys() {
		for blank in [None, Some(""), Some("   ")] {
			let mut values = all.clone();
			match blank {
				None => {
					values.remove(missing);
				}
				Some(text) => {
					values.insert(missing, text.to_owned());
				}
			}
			let ids = enabled(values).await;
			let provider = if missing.starts_with("GOOGLE") { "google" } else { "apple" };
			assert!(
				!ids.iter().any(|id| id == provider),
				"{provider} must be off without {missing} ({blank:?})"
			);
			assert_eq!(ids.len(), 1, "the other provider stays on without {missing}");
		}
	}
	// Values are trimmed before use.
	let mut padded = all.clone();
	padded.insert("GOOGLE_CLIENT_ID", "  client  ".to_owned());
	assert_eq!(enabled(padded).await, ["apple", "google"]);
}
