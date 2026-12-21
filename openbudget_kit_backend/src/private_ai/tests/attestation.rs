//! `GET /private-ai/attestation`: the key gate, the fixed upstream, the
//! local cache, one fetch for concurrent misses, a remembered failure, and
//! the earlier cache headers. The native relay's earlier
//! tests of this route (credentials stripped, cache headers kept, oversized
//! bundles and an unreachable upstream refused) are kept here against the
//! scripted provider.

use axum::body::Body;
use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::Method;
use axum::http::Request;
use axum::http::StatusCode;

use super::fake;
use super::fake::FakeEnclave;
use crate::private_ai::config;
use crate::private_ai::transport::EnclaveError;
use crate::private_ai::transport::EnclaveResponse;

fn bundle(status: u16) -> Result<EnclaveResponse, EnclaveError> {
	let mut headers = HeaderMap::new();
	// Served as JSON whatever the provider labels it.
	headers.insert("content-type", HeaderValue::from_static("text/html"));
	headers.insert("cache-control", HeaderValue::from_static("no-cache"));
	headers.insert("set-cookie", HeaderValue::from_static("upstream=1"));
	Ok(EnclaveResponse {
		status,
		headers,
		body: Bytes::from_static(br#"{"domain":"router.inf6.tinfoil.sh"}"#),
	})
}

fn get() -> Request<Body> {
	Request::get("/private-ai/attestation")
		.header("authorization", "Bearer synthetic-session-token")
		.header("cookie", "session=synthetic")
		.header("x-forwarded-for", "203.0.113.9")
		.body(Body::empty())
		.unwrap()
}

#[tokio::test]
async fn attestation_strips_credentials_and_preserves_cache_headers() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::attestation(|_| bundle(200));
	let reply = fake::send(&fake::router(&state, &enclave), get()).await;

	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.text(), r#"{"domain":"router.inf6.tinfoil.sh"}"#);
	assert_eq!(reply.headers["content-type"], "application/json");
	assert_eq!(reply.headers["x-content-type-options"], "nosniff");
	assert_eq!(reply.headers["cache-control"], "public, max-age=300");
	assert!(reply.headers.get("set-cookie").is_none());
	let request = enclave.last();
	assert_eq!(request.method, Method::GET);
	assert_eq!(request.url.as_str(), config::ATTESTATION_URL);
	let names: Vec<&str> = request.headers.iter().map(|(n, _)| n.as_str()).collect();
	assert_eq!(names, ["accept"]);
	assert!(request.body.is_empty());
	assert_eq!(request.max_response_bytes, config::MAX_ATTESTATION_BYTES);
}

#[tokio::test]
async fn a_bundle_is_fetched_once_and_served_from_memory() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::attestation(|_| bundle(200));
	let router = fake::router(&state, &enclave);
	for _ in 0..3 {
		assert_eq!(fake::send(&router, get()).await.status, StatusCode::OK);
	}
	assert_eq!(enclave.sent_count(), 1);
}

#[tokio::test]
async fn a_server_without_the_provider_key_never_fetches_a_bundle() {
	let state = fake::state(false).await;
	let enclave = FakeEnclave::attestation(|_| bundle(200));
	let reply = fake::send(&fake::router(&state, &enclave), get()).await;
	assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(reply.text().contains("private_ai_unavailable"));
	assert_eq!(enclave.sent_count(), 0);
}

#[tokio::test]
async fn oversized_failed_or_unreachable_bundles_are_a_bad_gateway() {
	for answer in [
		Err(EnclaveError::TooLarge),
		Err(EnclaveError::NotSent),
		Err(EnclaveError::Lost),
		bundle(500),
		bundle(302),
	] {
		let state = fake::state(true).await;
		let enclave = FakeEnclave::attestation(move |_| answer.clone());
		let reply = fake::send(&fake::router(&state, &enclave), get()).await;
		assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
		assert!(reply.text().contains("attestation_unavailable"));
		assert_eq!(reply.headers["cache-control"], "no-store");
	}
}

#[tokio::test]
async fn a_bundle_host_that_resolves_inside_this_network_is_never_called() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::attestation(|_| bundle(200));
	enclave.resolve_to(vec!["169.254.169.254".parse().unwrap()]);
	let reply = fake::send(&fake::router(&state, &enclave), get()).await;
	assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
	assert_eq!(enclave.sent_count(), 0);
}

#[tokio::test]
async fn only_get_and_options_are_answered() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::attestation(|_| bundle(200));
	let request = Request::post("/private-ai/attestation").body(Body::from("{}")).unwrap();
	let reply = fake::send(&fake::router(&state, &enclave), request).await;
	assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
	assert_eq!(enclave.sent_count(), 0);
}

#[tokio::test]
async fn concurrent_misses_make_one_fetch() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::gated_attestation(|_| bundle(200));
	let router = fake::router(&state, &enclave);
	let waiting: Vec<_> = (0..5)
		.map(|_| {
			let router = router.clone();
			tokio::spawn(async move { fake::send(&router, get()).await })
		})
		.collect();
	while enclave.entered.load(std::sync::atomic::Ordering::SeqCst) == 0 {
		tokio::task::yield_now().await;
	}
	enclave.open(1);
	for reply in waiting {
		assert_eq!(reply.await.unwrap().status, StatusCode::OK);
	}
	assert_eq!(enclave.sent_count(), 1);
}

#[tokio::test]
async fn a_failed_fetch_is_remembered_instead_of_repeated() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::attestation(|_| Err(EnclaveError::Lost));
	let router = fake::router(&state, &enclave);
	for _ in 0..4 {
		let reply = fake::send(&router, get()).await;
		assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
		assert!(reply.text().contains("attestation_unavailable"));
	}
	assert_eq!(enclave.sent_count(), 1, "one provider call during the retry window");
}
