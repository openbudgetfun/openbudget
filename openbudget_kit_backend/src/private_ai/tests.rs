//! The relay route against a stand-in enclave upstream, which records what
//! it was sent.

use std::future::IntoFuture;
use std::sync::Arc;
use std::sync::Mutex;

use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::body::to_bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::Request;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::any;
use tower::ServiceExt;

use super::PrivateAiRelay;

/// One request the stand-in received: method, path, headers and body.
type Received = (String, String, HeaderMap, Bytes);

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Received>>>);

async fn upstream(
	State(seen): State<Seen>,
	method: axum::http::Method,
	uri: axum::http::Uri,
	headers: HeaderMap,
	body: Bytes,
) -> axum::response::Response {
	seen.0.lock().unwrap().push((
		method.to_string(),
		uri.path().to_owned(),
		headers.clone(),
		body.clone(),
	));
	match uri.path() {
		"/private-ai/attestation" => (
			StatusCode::OK,
			[
				("content-type", "application/json"),
				("cache-control", "public, max-age=300"),
				("set-cookie", "upstream=1"),
			],
			r#"{"domain":"router.inf6.tinfoil.sh"}"#,
		)
			.into_response(),
		"/private-ai/v1/chat/completions" if headers.contains_key("ehbp-encapsulated-key") => (
			StatusCode::OK,
			[
				("content-type", "application/json"),
				("ehbp-response-nonce", "ab"),
				("x-tinfoil-usage-metrics", "prompt=1,completion=1"),
			],
			Bytes::from_static(b"\x00sealed reply"),
		)
			.into_response(),
		"/private-ai/v1/chat/completions" => {
			(StatusCode::BAD_REQUEST, "The request is not sealed.").into_response()
		}
		"/private-ai/v1/audio/transcriptions" => (StatusCode::PAYMENT_REQUIRED, "").into_response(),
		_ => StatusCode::NOT_FOUND.into_response(),
	}
}

async fn serve() -> (PrivateAiRelay, Seen, tokio::task::JoinHandle<()>) {
	let seen = Seen::default();
	let app = Router::new()
		.route("/{*path}", any(upstream))
		.with_state(seen.clone());
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let address = listener.local_addr().unwrap();
	let server = tokio::spawn(async move {
		axum::serve(listener, app).into_future().await.unwrap();
	});
	let relay = PrivateAiRelay::new(&format!("http://{address}")).unwrap();
	(relay, seen, server)
}

fn app(relay: PrivateAiRelay) -> Router {
	relay.router()
}

#[test]
fn only_https_or_loopback_origins_are_accepted() {
	assert!(PrivateAiRelay::new("https://app.openbudget.app").is_some());
	assert!(PrivateAiRelay::new("http://127.0.0.1:8082").is_some());
	assert!(PrivateAiRelay::new("http://localhost:8082/").is_some());
	assert!(PrivateAiRelay::new("http://app.openbudget.app").is_none());
	assert!(PrivateAiRelay::new("https://app.openbudget.app/api").is_none());
	assert!(PrivateAiRelay::new("https://user:pass@app.openbudget.app").is_none());
	assert!(PrivateAiRelay::new("not a url").is_none());
}

#[tokio::test]
async fn chat_and_transcription_fail_closed_without_forwarding_credentials_or_reaching_upstream() {
	let (relay, seen, server) = serve().await;
	let router = app(relay);

	let sealed_chat = router
		.clone()
		.oneshot(
			Request::post("/private-ai/v1/chat/completions")
				.header("authorization", "Bearer synthetic-session-token")
				.header("content-type", "application/json")
				.header("ehbp-encapsulated-key", "aa".repeat(32))
				.header("x-tinfoil-enclave-url", "https://router.inf6.tinfoil.sh")
				.header("x-tinfoil-model", "deepseek-v4-1-flash")
				.header("x-tinfoil-max-output-tokens", "8192")
				.header("cookie", "session=synthetic")
				.header("x-forwarded-for", "203.0.113.9")
				.body(Body::from("synthetic sealed bytes"))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(sealed_chat.status(), StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(sealed_chat.headers()["content-type"], "application/json");
	assert_eq!(sealed_chat.headers()["cache-control"], "no-store");
	let body = to_bytes(sealed_chat.into_body(), usize::MAX).await.unwrap();
	assert_eq!(&body[..], br#"{"error":"private_ai_unavailable"}"#);

	let unauthenticated_chat = router
		.clone()
		.oneshot(
			Request::post("/private-ai/v1/chat/completions")
				.header("ehbp-encapsulated-key", "bb".repeat(32))
				.body(Body::from("synthetic sealed bytes"))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(
		unauthenticated_chat.status(),
		StatusCode::SERVICE_UNAVAILABLE
	);
	let body = to_bytes(unauthenticated_chat.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(&body[..], br#"{"error":"private_ai_unavailable"}"#);

	let authenticated_transcription = router
		.clone()
		.oneshot(
			Request::post("/private-ai/v1/audio/transcriptions")
				.header("authorization", "Bearer synthetic-session-token")
				.body(Body::from(vec![0_u8; 64]))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(
		authenticated_transcription.status(),
		StatusCode::SERVICE_UNAVAILABLE
	);
	assert_eq!(
		authenticated_transcription.headers()["content-type"],
		"application/json"
	);
	assert_eq!(
		authenticated_transcription.headers()["cache-control"],
		"no-store"
	);
	let body = to_bytes(authenticated_transcription.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(&body[..], br#"{"error":"private_ai_unavailable"}"#);

	let unauthenticated_transcription = router
		.oneshot(
			Request::post("/private-ai/v1/audio/transcriptions")
				.body(Body::from(vec![0_u8; 64]))
				.unwrap(),
		)
		.await
		.unwrap();
	server.abort();
	assert_eq!(
		unauthenticated_transcription.status(),
		StatusCode::SERVICE_UNAVAILABLE
	);
	let body = to_bytes(unauthenticated_transcription.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(&body[..], br#"{"error":"private_ai_unavailable"}"#);
	assert!(seen.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn attestation_strips_credentials_and_preserves_cache_headers() {
	let (relay, seen, server) = serve().await;
	let attestation = app(relay)
		.oneshot(
			Request::get("/private-ai/attestation")
				.header("authorization", "Bearer synthetic-session-token")
				.header("proxy-authorization", "Bearer synthetic-proxy-token")
				.header("cookie", "session=synthetic")
				.header("x-forwarded-for", "203.0.113.9")
				.header("accept", "application/json")
				.header("tinfoil-sdk", "tinfoil-js")
				.header("tinfoil-sdk-version", "1.4.0")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	server.abort();

	assert_eq!(attestation.status(), StatusCode::OK);
	assert_eq!(
		attestation.headers()["cache-control"],
		"public, max-age=300"
	);
	assert!(!attestation.headers().contains_key("set-cookie"));
	let body = to_bytes(attestation.into_body(), usize::MAX).await.unwrap();
	assert_eq!(&body[..], br#"{"domain":"router.inf6.tinfoil.sh"}"#);

	let seen = seen.0.lock().unwrap();
	assert_eq!(seen.len(), 1);
	let (method, path, headers, body) = &seen[0];
	assert_eq!(method, "GET");
	assert_eq!(path, "/private-ai/attestation");
	assert!(body.is_empty());
	assert_eq!(headers["accept"], "application/json");
	assert_eq!(headers["tinfoil-sdk"], "tinfoil-js");
	assert_eq!(headers["tinfoil-sdk-version"], "1.4.0");
	assert_eq!(headers["x-openbudget-relayed"], "1");
	assert!(!headers.contains_key("authorization"));
	assert!(!headers.contains_key("proxy-authorization"));
	assert!(!headers.contains_key("cookie"));
	assert!(!headers.contains_key("x-forwarded-for"));
}

#[tokio::test]
async fn oversized_attestation_bodies_and_loops_never_reach_upstream() {
	let (relay, seen, server) = serve().await;
	let router = app(relay);
	let large = router
		.clone()
		.oneshot(
			Request::get("/private-ai/attestation")
				.body(Body::from("unexpected body"))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(large.status(), StatusCode::PAYLOAD_TOO_LARGE);

	let looped = router
		.oneshot(
			Request::get("/private-ai/attestation")
				.header("x-openbudget-relayed", "1")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	server.abort();
	assert_eq!(looped.status(), StatusCode::LOOP_DETECTED);
	assert!(seen.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unreachable_server_is_a_bad_gateway() {
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let address = listener.local_addr().unwrap();
	drop(listener);
	let relay = PrivateAiRelay::new(&format!("http://{address}")).unwrap();
	let response = app(relay)
		.oneshot(
			Request::get("/private-ai/attestation")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
}
