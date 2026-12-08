//! The relay route against a stand-in for Serverpod's web server, which
//! records what it was sent.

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
async fn sealed_chats_pass_through_with_only_the_headers_the_relay_needs() {
	let (relay, seen, server) = serve().await;
	let response = app(relay)
		.oneshot(
			Request::post("/private-ai/v1/chat/completions")
				.header("authorization", "Bearer session-token")
				.header("content-type", "application/json")
				.header("ehbp-encapsulated-key", "aa".repeat(32))
				.header("x-tinfoil-enclave-url", "https://router.inf6.tinfoil.sh")
				.header("x-tinfoil-model", "deepseek-v4-1-flash")
				.header("x-tinfoil-max-output-tokens", "8192")
				.header("cookie", "session=secret")
				.header("x-forwarded-for", "203.0.113.9")
				.body(Body::from("sealed bytes"))
				.unwrap(),
		)
		.await
		.unwrap();
	server.abort();

	assert_eq!(response.status(), StatusCode::OK);
	assert_eq!(response.headers()["ehbp-response-nonce"], "ab");
	assert_eq!(response.headers()["cache-control"], "no-store");
	assert!(!response.headers().contains_key("x-tinfoil-usage-metrics"));
	let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
	assert_eq!(&body[..], b"\x00sealed reply");

	let seen = seen.0.lock().unwrap();
	let (method, path, headers, body) = &seen[0];
	assert_eq!(method, "POST");
	assert_eq!(path, "/private-ai/v1/chat/completions");
	assert_eq!(&body[..], b"sealed bytes");
	assert_eq!(headers["authorization"], "Bearer session-token");
	assert_eq!(headers["x-tinfoil-model"], "deepseek-v4-1-flash");
	assert_eq!(headers["x-openbudget-relayed"], "1");
	assert!(!headers.contains_key("cookie"));
	assert!(!headers.contains_key("x-forwarded-for"));
}

#[tokio::test]
async fn refusals_and_attestation_come_back_as_serverpod_sent_them() {
	let (relay, seen, server) = serve().await;
	let router = app(relay);
	let refused = router
		.clone()
		.oneshot(
			Request::post("/private-ai/v1/chat/completions")
				.body(Body::from("plain text"))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(refused.status(), StatusCode::BAD_REQUEST);

	let unpaid = router
		.clone()
		.oneshot(
			Request::post("/private-ai/v1/audio/transcriptions")
				.body(Body::from(vec![0_u8; 1024 * 1024]))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(unpaid.status(), StatusCode::PAYMENT_REQUIRED);

	let attestation = router
		.oneshot(
			Request::get("/private-ai/attestation")
				.header("tinfoil-sdk", "tinfoil-js")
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
	assert_eq!(seen[2].0, "GET");
	assert_eq!(seen[2].2["tinfoil-sdk"], "tinfoil-js");
}

#[tokio::test]
async fn oversized_bodies_and_loops_never_reach_serverpod() {
	let (relay, seen, server) = serve().await;
	let router = app(relay);
	let large = router
		.clone()
		.oneshot(
			Request::post("/private-ai/v1/chat/completions")
				.body(Body::from(vec![0_u8; 512 * 1024 + 1]))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(large.status(), StatusCode::PAYLOAD_TOO_LARGE);

	let looped = router
		.oneshot(
			Request::post("/private-ai/v1/chat/completions")
				.header("x-openbudget-relayed", "1")
				.body(Body::from("sealed"))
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
