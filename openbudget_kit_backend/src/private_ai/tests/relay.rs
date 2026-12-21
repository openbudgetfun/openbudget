//! The relay routes: the earlier `private_ai_test` groups "when the relay
//! forwards a sealed request" and "when the relay refuses", then the
//! properties the relay keeps for privacy and metering.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use chrono::Utc;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use uuid::Uuid;

use super::fake;
use super::fake::FakeEnclave;
use super::fake::sealed;
use crate::api::guide::tests::support;
use crate::api::guide::usage;
use crate::api::guide::usage::Purpose;
use crate::billing::PLUS_PLAN_ID;
use crate::billing::PRIVATE_PLAN_ID;
use crate::private_ai::config;
use crate::private_ai::metrics;
use crate::private_ai::transport::EnclaveError;

const DEEPSEEK: config::ModelRate = config::CHAT_MODELS[0].1;

// Given privacy mode, when the relay forwards a sealed request
#[tokio::test]
async fn then_it_adds_the_key_caps_the_output_and_charges_the_reported_cost() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| {
		sealed(
			Some("prompt=500,completion=80,total=580,model=deepseek-v4-1-flash,cost_usd=0.00081"),
			200,
		)
	});
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;

	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.text(), "sealed-reply");
	assert_eq!(reply.headers["ehbp-response-nonce"], "cd".repeat(32));
	assert_eq!(reply.headers["cache-control"], "no-store");
	assert!(reply.headers.get("set-cookie").is_none());
	assert_eq!(enclave.sent_count(), 1);
	let request = enclave.last();
	assert_eq!(request.url.as_str(), "https://inference.tinfoil.sh/v1/chat/completions");
	let header = |name: &str| {
		request
			.headers
			.iter()
			.find(|(n, _)| n.as_str() == name)
			.map(|(_, v)| v.to_str().unwrap().to_owned())
	};
	assert_eq!(header("authorization").as_deref(), Some("Bearer tinfoil-test-key"));
	assert_eq!(header("ehbp-encapsulated-key"), Some(fake::sealed_key()));
	assert_eq!(header("x-tinfoil-max-output-tokens").as_deref(), Some("8192"));
	assert_eq!(header("x-tinfoil-completion-count").as_deref(), Some("1"));
	assert_eq!(header("x-tinfoil-request-usage-metrics").as_deref(), Some("true"));
	assert_eq!(header("cookie"), None);
	assert_eq!(request.body.len(), 2000);

	let charges = fake::charges(&state, user).await;
	assert_eq!(charges.len(), 1);
	assert_eq!(charges[0].provider, "enclave");
	assert_eq!(charges[0].model, "deepseek-v4-1-flash");
	assert_eq!(charges[0].cost_micro_usd, 810);
	assert_eq!(charges[0].prompt_tokens, 500);
	let holds = fake::holds(&state, user).await;
	assert_eq!(holds.len(), 1);
	assert_eq!(holds[0].state, usage::SETTLED);
	assert_eq!(holds[0].purpose, "privateAi");
}

#[tokio::test]
async fn then_a_reply_without_usage_costs_the_whole_hold() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;

	let charges = fake::charges(&state, user).await;
	assert_eq!(charges.len(), 1);
	assert_eq!(charges[0].cost_micro_usd, metrics::chat_hold_micro_usd(DEEPSEEK, 2000));
}

/// The earlier relay released this hold. A server error may come after the
/// model ran, which the provider bills either way, so it now costs the
/// whole hold; see `a_refused_call_without_usage_releases_the_hold`.
#[tokio::test]
async fn then_a_failed_call_without_usage_costs_the_whole_hold() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 500));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;

	assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
	let charges = fake::charges(&state, user).await;
	assert_eq!(charges.len(), 1);
	assert_eq!(charges[0].cost_micro_usd, metrics::chat_hold_micro_usd(DEEPSEEK, 2000));
	assert_eq!(fake::holds(&state, user).await[0].state, usage::SETTLED);
}

#[tokio::test]
async fn then_an_unreachable_enclave_releases_the_hold() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| Err(EnclaveError::NotSent));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;

	assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
	assert!(reply.text().contains("enclave_unreachable"));
	assert!(fake::charges(&state, user).await.is_empty());
	assert_eq!(fake::holds(&state, user).await[0].state, usage::RELEASED);
}

#[tokio::test]
async fn a_refused_call_without_usage_releases_the_hold() {
	for status in [400, 401, 413, 429] {
		let state = fake::state(true).await;
		let (user, token) = fake::person(&state).await;
		support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
		let enclave = FakeEnclave::answering(move |_| sealed(None, status));
		let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
		assert_eq!(reply.status.as_u16(), status);
		assert!(fake::charges(&state, user).await.is_empty(), "{status}");
		assert_eq!(fake::holds(&state, user).await[0].state, usage::RELEASED, "{status}");
	}
}

#[tokio::test]
async fn a_call_lost_after_it_was_sent_costs_the_whole_hold() {
	for answer in [Err(EnclaveError::Lost), sealed(None, 408), sealed(None, 504)] {
		let state = fake::state(true).await;
		let (user, token) = fake::person(&state).await;
		support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
		let enclave = FakeEnclave::answering(move |_| answer.clone());
		fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
		let charges = fake::charges(&state, user).await;
		assert_eq!(charges.len(), 1);
		assert_eq!(charges[0].cost_micro_usd, metrics::chat_hold_micro_usd(DEEPSEEK, 2000));
		assert_eq!(fake::holds(&state, user).await[0].state, usage::SETTLED);
	}
}

#[tokio::test]
async fn a_report_for_another_model_is_no_report() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(Some("prompt=1,completion=1,model=gpt-oss-120b,cost_usd=0.000001"), 200));
	fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	let charges = fake::charges(&state, user).await;
	assert_eq!(charges[0].cost_micro_usd, metrics::chat_hold_micro_usd(DEEPSEEK, 2000));
	assert_eq!(charges[0].model, "deepseek-v4-1-flash");
}

// Given privacy mode, when the relay refuses
#[tokio::test]
async fn then_an_anonymous_caller_is_asked_to_sign_in() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	let anonymous = fake::send(&router, fake::chat(None, &[], 2000)).await;
	let forged = fake::send(&router, fake::chat(Some("not-a-session"), &[], 2000)).await;
	assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
	assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
	assert!(anonymous.text().contains("sign_in_required"));
	assert_eq!(enclave.sent_count(), 0);
}

#[tokio::test]
async fn then_the_plus_plan_is_not_enough() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PLUS_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(reply.status, StatusCode::PAYMENT_REQUIRED);
	assert!(reply.text().contains("private_plan_required"));
	assert_eq!(enclave.sent_count(), 0);
	assert!(fake::holds(&state, user).await.is_empty());
}

#[tokio::test]
async fn then_an_unsealed_body_is_never_forwarded() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	for key in ["", "abc", &"zz".repeat(32), &"ab".repeat(33)] {
		let reply = fake::send(&router, fake::chat(Some(&token), &[("ehbp-encapsulated-key", key)], 2000)).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{key}");
		assert!(reply.text().contains("sealed_body_required"));
	}
	assert_eq!(enclave.sent_count(), 0);
}

#[tokio::test]
async fn then_another_host_or_model_is_refused() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	for host in [
		"https://example.com",
		"https://inference.tinfoil.sh.example.com",
		"http://inference.tinfoil.sh",
		"https://inference.tinfoil.sh:8443",
		"https://user:pw@inference.tinfoil.sh",
		"https://inference.tinfoil.sh/v1",
		"https://127.0.0.1",
		"",
	] {
		let other = fake::send(&router, fake::chat(Some(&token), &[("x-tinfoil-enclave-url", host)], 2000)).await;
		assert_eq!(other.status, StatusCode::BAD_REQUEST, "{host}");
		assert!(other.text().contains("enclave_not_allowed"), "{host}");
	}
	let model = fake::send(&router, fake::chat(Some(&token), &[("x-tinfoil-model", "some-other-model")], 2000)).await;
	assert_eq!(model.status, StatusCode::BAD_REQUEST);
	assert!(model.text().contains("model_not_allowed"));
	// A speech model is not a chat model, nor the other way round.
	let swapped = fake::send(&router, fake::chat(Some(&token), &[("x-tinfoil-model", "whisper-large-v3-turbo")], 2000)).await;
	assert_eq!(swapped.status, StatusCode::BAD_REQUEST);
	let swapped = fake::send(&router, fake::audio(Some(&token), &[("x-tinfoil-model", "deepseek-v4-1-flash")], 2000)).await;
	assert_eq!(swapped.status, StatusCode::BAD_REQUEST);
	assert_eq!(enclave.sent_count(), 0);
	assert!(enclave.lookups.lock().unwrap().is_empty());
}

/// A real-looking provider name is still not an enclave: the key goes only
/// to the domain a fetched attestation bundle named.
#[tokio::test]
async fn a_provider_subdomain_no_bundle_named_receives_nothing() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	for host in ["https://docs.tinfoil.sh", "https://status.tinfoil.sh", "https://tinfoil.sh"] {
		let reply = fake::send(&router, fake::chat(Some(&token), &[("x-tinfoil-enclave-url", host)], 2000)).await;
		assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{host}");
		assert!(reply.text().contains("enclave_not_allowed"), "{host}");
	}
	assert_eq!(enclave.sent_count(), 0);
	assert!(fake::holds(&state, user).await.is_empty());
	assert!(!enclave.lookups.lock().unwrap().iter().any(|h| h != "atc.tinfoil.sh"));
	// The bundle is read once for all three, and the named domain works.
	assert_eq!(enclave.bundles.load(Ordering::SeqCst), 1);
	let named = fake::send(&router, fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(named.status, StatusCode::OK);
}

/// Nothing of the body is read for a caller without the plan.
#[tokio::test]
async fn a_caller_without_the_plan_is_refused_before_the_body_is_read() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PLUS_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let polled = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let flag = Arc::clone(&polled);
	let body = axum::body::Body::from_stream(futures_util::stream::poll_fn(move |_| {
		flag.store(true, Ordering::SeqCst);
		std::task::Poll::Ready(Some(Ok::<_, std::io::Error>(axum::body::Bytes::from_static(b"x"))))
	}));
	let mut request = fake::chat(Some(&token), &[], 0);
	*request.body_mut() = body;
	let reply = fake::send(&fake::router(&state, &enclave), request).await;
	assert_eq!(reply.status, StatusCode::PAYMENT_REQUIRED);
	assert!(!polled.load(Ordering::SeqCst), "the body was read");
	assert_eq!(enclave.bundles.load(Ordering::SeqCst), 0);
}

/// A body that never finishes is given up on.
#[tokio::test]
async fn a_body_that_never_finishes_is_refused() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = crate::private_ai::PrivateAiRelay::with_transport(
		state.clone(),
		Arc::clone(&enclave) as Arc<dyn crate::private_ai::transport::EnclaveTransport>,
	)
	.read_timeout(std::time::Duration::from_millis(50))
	.router::<()>();
	let body = axum::body::Body::from_stream(futures_util::stream::pending::<Result<axum::body::Bytes, std::io::Error>>());
	let mut request = fake::chat(Some(&token), &[], 0);
	*request.body_mut() = body;
	let reply = fake::send(&router, request).await;
	assert_eq!(reply.status, StatusCode::REQUEST_TIMEOUT);
	assert!(reply.text().contains("request_timeout"));
	assert_eq!(enclave.sent_count(), 0);
	assert!(fake::holds(&state, user).await.is_empty());
}

#[tokio::test]
async fn then_a_server_without_the_provider_key_says_so() {
	let state = fake::state(false).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	let chat = fake::send(&router, fake::chat(Some(&token), &[], 2000)).await;
	let audio = fake::send(&router, fake::audio(Some(&token), &[], 2000)).await;
	assert_eq!(chat.status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(audio.status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(chat.text().contains("private_ai_unavailable"));
	assert_eq!(enclave.sent_count(), 0);
}

// The relay's own guarantees.

#[tokio::test]
async fn only_the_headers_the_relay_chose_reach_the_enclave() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(Some("prompt=1,completion=1"), 200));
	let reply = fake::send(
		&fake::router(&state, &enclave),
		fake::chat(Some(&token), &[("x-tinfoil-max-output-tokens", "100"), ("x-custom", "1")], 2000),
	)
	.await;
	assert_eq!(reply.status, StatusCode::OK);
	let request = enclave.last();
	let mut names: Vec<&str> = request.headers.iter().map(|(n, _)| n.as_str()).collect();
	names.sort_unstable();
	assert_eq!(
		names,
		[
			"accept",
			"authorization",
			"content-type",
			"ehbp-encapsulated-key",
			"x-tinfoil-completion-count",
			"x-tinfoil-max-output-tokens",
			"x-tinfoil-model",
			"x-tinfoil-request-usage-metrics",
		]
	);
	// The person's session never leaves: the only credential is the key.
	for (name, value) in &request.headers {
		assert!(!value.to_str().unwrap().contains(&token), "{name}");
	}
	let cap = request.headers.iter().find(|(n, _)| n == "x-tinfoil-max-output-tokens").unwrap();
	assert_eq!(cap.1, "100");
	// The pinned addresses are the ones the egress check resolved.
	assert_eq!(request.pinned, vec!["203.0.113.7".parse::<std::net::IpAddr>().unwrap()]);
	assert_eq!(*enclave.lookups.lock().unwrap(), vec!["atc.tinfoil.sh".to_owned(), "inference.tinfoil.sh".to_owned()]);
}

#[tokio::test]
async fn an_enclave_name_that_resolves_inside_this_network_is_never_called() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	for internal in ["10.0.0.7", "127.0.0.1", "169.254.169.254", "::1"] {
		enclave.resolve_to(vec!["203.0.113.7".parse().unwrap(), internal.parse().unwrap()]);
		let reply = fake::send(&router, fake::chat(Some(&token), &[], 2000)).await;
		assert_eq!(reply.status, StatusCode::BAD_GATEWAY, "{internal}");
	}
	assert_eq!(enclave.sent_count(), 0);
	assert!(fake::holds(&state, user).await.is_empty());
}

#[tokio::test]
async fn a_failed_call_that_reports_usage_is_still_charged() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(Some("prompt=1000,completion=500"), 500));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
	let charges = fake::charges(&state, user).await;
	assert_eq!(charges.len(), 1);
	// Priced at the ceiling rates: 1000 x $1/M + 500 x $4/M.
	assert_eq!(charges[0].cost_micro_usd, 3000);
}

/// The enclave produced the whole reply before it proved too large.
#[tokio::test]
async fn an_oversized_reply_costs_the_whole_hold() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| Err(EnclaveError::TooLarge));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
	assert!(reply.text().contains("reply_too_large"));
	assert_eq!(fake::holds(&state, user).await[0].state, usage::SETTLED);
	let charges = fake::charges(&state, user).await;
	assert_eq!(charges[0].cost_micro_usd, metrics::chat_hold_micro_usd(DEEPSEEK, 2000));
	assert_eq!(enclave.last().max_response_bytes, config::MAX_RESPONSE_BYTES);
}

/// A reply the enclave already produced is passed back even when the charge
/// cannot be recorded at once.
#[tokio::test]
async fn a_reply_is_passed_back_when_the_charge_cannot_be_recorded() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::gated(|_| sealed(Some("prompt=1,completion=1"), 200));
	let router = fake::router(&state, &enclave);
	let call = tokio::spawn({
		let router = router.clone();
		let request = fake::chat(Some(&token), &[], 2000);
		async move { fake::send(&router, request).await }
	});
	while enclave.entered.load(Ordering::SeqCst) == 0 {
		tokio::task::yield_now().await;
	}
	// The hold goes away under the call, so settling it fails.
	openbudget_db::AgentUsageReservation::query()
		.filter(|r| r.user_id.eq(user))
		.delete(&state.db)
		.await
		.unwrap();
	enclave.open(1);
	let reply = call.await.unwrap();
	assert_eq!(reply.status, StatusCode::OK);
	assert_eq!(reply.text(), "sealed-reply");
}

#[tokio::test]
async fn relay_answers_are_never_rendered_as_a_page() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| {
		let mut reply = sealed(None, 200).unwrap();
		reply.headers.insert("content-type", axum::http::HeaderValue::from_static("text/html"));
		Ok(reply)
	});
	let router = fake::router(&state, &enclave);
	let reply = fake::send(&router, fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(reply.headers["content-type"], "application/octet-stream");
	assert_eq!(reply.headers["x-content-type-options"], "nosniff");
	let refused = fake::send(&router, fake::chat(None, &[], 10)).await;
	assert_eq!(refused.headers["content-type"], "application/json");
	assert_eq!(refused.headers["x-content-type-options"], "nosniff");
}

#[tokio::test]
async fn bodies_over_the_chat_and_audio_limits_are_refused_before_any_hold() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);

	let chat = fake::send(&router, fake::chat(Some(&token), &[], config::MAX_CHAT_REQUEST_BYTES + 1)).await;
	assert_eq!(chat.status, StatusCode::PAYLOAD_TOO_LARGE);
	assert!(chat.text().contains("request_too_large"));
	let empty = fake::send(&router, fake::chat(Some(&token), &[], 0)).await;
	assert_eq!(empty.status, StatusCode::PAYLOAD_TOO_LARGE);
	let audio = fake::send(&router, fake::audio(Some(&token), &[], config::MAX_AUDIO_REQUEST_BYTES + 1)).await;
	assert_eq!(audio.status, StatusCode::PAYLOAD_TOO_LARGE);
	assert_eq!(enclave.sent_count(), 0);
	assert!(fake::holds(&state, user).await.is_empty());

	// Exactly at the limits is accepted; audio may be larger than chat.
	let chat = fake::send(&router, fake::chat(Some(&token), &[], config::MAX_CHAT_REQUEST_BYTES)).await;
	assert_eq!(chat.status, StatusCode::OK);
	let audio = fake::send(&router, fake::audio(Some(&token), &[], config::MAX_CHAT_REQUEST_BYTES * 4)).await;
	assert_eq!(audio.status, StatusCode::OK);
	assert_eq!(enclave.sent_count(), 2);
}

#[tokio::test]
async fn a_transcription_holds_and_by_default_charges_five_cents() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let reply = fake::send(&fake::router(&state, &enclave), fake::audio(Some(&token), &[("content-type", "multipart/form-data; boundary=x")], 4000)).await;
	assert_eq!(reply.status, StatusCode::OK);
	let request = enclave.last();
	assert_eq!(request.url.as_str(), "https://inference.tinfoil.sh/v1/audio/transcriptions");
	let content_type = request.headers.iter().find(|(n, _)| n == "content-type").unwrap();
	assert_eq!(content_type.1, "multipart/form-data; boundary=x");
	let charges = fake::charges(&state, user).await;
	assert_eq!(charges[0].cost_micro_usd, config::AUDIO_HOLD_MICRO_USD);
	assert_eq!(charges[0].model, "whisper-large-v3-turbo");
}

#[tokio::test]
async fn a_spent_allowance_is_refused_before_the_enclave() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	openbudget_db::NewAgentUsageRecord {
		user_id: user,
		conversation_id: None,
		provider: "zen".into(),
		model: "earlier".into(),
		prompt_tokens: 0,
		cached_tokens: 0,
		completion_tokens: 0,
		cost_micro_usd: crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD,
		allowance_period_start: None,
		allowance_period_end: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
	assert!(reply.text().contains("allowance_exhausted"));
	assert_eq!(enclave.sent_count(), 0);
}

/// A call starts only when what is left covers its whole hold, so one call
/// cannot overdraw the allowance by more than the enclave exceeding its caps.
#[tokio::test]
async fn a_call_whose_hold_is_more_than_what_is_left_does_not_start() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let hold = metrics::chat_hold_micro_usd(DEEPSEEK, 2000);
	openbudget_db::NewAgentUsageRecord {
		user_id: user,
		conversation_id: None,
		provider: "enclave".into(),
		model: "earlier".into(),
		prompt_tokens: 0,
		cached_tokens: 0,
		completion_tokens: 0,
		cost_micro_usd: crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD - hold + 1,
		allowance_period_start: None,
		allowance_period_end: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(enclave.sent_count(), 0);
}

/// Sequential on SQLite: four live holds, then a fifth request. The
/// PostgreSQL module races them.
#[tokio::test]
async fn a_fifth_sealed_request_in_flight_is_refused() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	for _ in 0..usage::MAX_PRIVATE_HOLDS {
		usage::reserve(&state.db, Uuid::new_v4(), user, Purpose::PrivateAi, Some(1000), Utc::now())
			.await
			.expect("hold");
	}
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let reply = fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
	assert_eq!(enclave.sent_count(), 0);
}

#[tokio::test]
async fn a_caller_who_leaves_mid_call_is_still_charged_what_the_enclave_reported() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::gated(|_| sealed(Some("prompt=10,completion=10,cost_usd=0.000123"), 200));
	let router = fake::router(&state, &enclave);
	let call = tokio::spawn({
		let router = router.clone();
		let request = fake::chat(Some(&token), &[], 2000);
		async move { fake::send(&router, request).await }
	});
	while enclave.entered.load(Ordering::SeqCst) == 0 {
		tokio::task::yield_now().await;
	}
	// The client goes away while the enclave is still answering.
	call.abort();
	assert!(call.await.unwrap_err().is_cancelled());
	enclave.open(1);
	let settled = async {
		loop {
			if fake::holds(&state, user).await.iter().any(|h| h.state == usage::SETTLED) {
				return;
			}
			tokio::time::sleep(std::time::Duration::from_millis(5)).await;
		}
	};
	tokio::time::timeout(std::time::Duration::from_secs(10), settled).await.expect("settled");
	assert_eq!(fake::charges(&state, user).await[0].cost_micro_usd, 123);
}

#[tokio::test]
async fn the_relay_stores_only_the_charge_and_never_a_conversation() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let enclave = FakeEnclave::answering(|_| sealed(Some("prompt=5,completion=5"), 200));
	fake::send(&fake::router(&state, &enclave), fake::chat(Some(&token), &[], 2000)).await;
	assert_eq!(AgentConversation::query().count(&state.db).await.unwrap(), 0);
	assert_eq!(AgentMessage::query().count(&state.db).await.unwrap(), 0);
	let charge = &fake::charges(&state, user).await[0];
	assert!(charge.conversation_id.is_none());
	assert_eq!((charge.prompt_tokens, charge.completion_tokens), (5, 5));
	// The relay's request type never prints a header value or the body.
	let shown = format!("{:?}", enclave.last());
	assert!(!shown.contains(fake::KEY));
	assert!(!shown.contains(&fake::sealed_key()));
}

#[tokio::test]
async fn preflights_and_every_answer_carry_the_earlier_cors_headers() {
	let state = fake::state(true).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	for path in [
		"/private-ai/v1/chat/completions",
		"/private-ai/v1/audio/transcriptions",
		"/private-ai/attestation",
	] {
		let request = axum::http::Request::builder()
			.method("OPTIONS")
			.uri(path)
			.body(axum::body::Body::empty())
			.unwrap();
		let reply = fake::send(&router, request).await;
		assert_eq!(reply.status, StatusCode::NO_CONTENT, "{path}");
		assert_eq!(reply.headers["access-control-allow-origin"], "*");
		assert_eq!(reply.headers["access-control-allow-methods"], "GET, POST, OPTIONS");
		assert!(reply.headers["access-control-allow-headers"].to_str().unwrap().contains("ehbp-encapsulated-key"));
		assert_eq!(reply.headers["access-control-expose-headers"], "ehbp-response-nonce");
		assert_eq!(enclave.sent_count(), 0);
	}
	let refused = fake::send(&router, fake::chat(None, &[], 10)).await;
	assert_eq!(refused.headers["access-control-allow-origin"], "*");
	assert_eq!(refused.headers["cache-control"], "no-store");
	let _ = Arc::clone(&enclave);
}
