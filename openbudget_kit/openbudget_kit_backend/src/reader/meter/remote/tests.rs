use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use axum::Json;
use axum::Router;
use axum::http::HeaderMap;
use axum::routing::post;
use serde_json::Value;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::*;
use crate::reader::meter::Purpose;
use crate::reader::meter::Usage;

const KEY: &str = "synthetic-test-service-credential-0123";
const ATTEMPT: Attempt = Attempt {
	owner: Uuid::from_u128(2),
	id: Uuid::from_u128(3),
	purpose: Purpose::Reader,
};
const USAGE: Usage = Usage {
	prompt_tokens: 0,
	cached_tokens: 5,
	completion_tokens: 131_072,
};

fn reply(state: &str, seconds: i64) -> String {
	json!({"state":state, "expiresAt": (Utc::now() + chrono::TimeDelta::seconds(seconds)).to_rfc3339()}).to_string()
}

async fn serve(app: Router) -> (String, JoinHandle<()>) {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let address = listener.local_addr().unwrap();
	let task = tokio::spawn(async move {
		axum::serve(listener, app).await.unwrap();
	});
	(format!("http://{address}"), task)
}

async fn stub(
	handler: impl Fn(HeaderMap, Value) -> (Duration, StatusCode, String) + Send + Sync + 'static,
) -> (String, JoinHandle<()>) {
	let handler = Arc::new(handler);
	serve(Router::new().route(
		PATH,
		post(move |headers, Json(input)| {
			let (delay, status, body) = handler(headers, input);
			async move {
				tokio::time::sleep(delay).await;
				(status, body)
			}
		}),
	))
	.await
}

#[test]
fn meter_restricts_origins_and_validates_the_service_credential() {
	for allowed in [
		"http://127.0.0.1:8123",
		"http://[::1]:8123",
		"https://10.1.2.3",
		"https://usage.openbudget.internal",
		"https://[fd00::1]",
	] {
		assert_eq!(endpoint(allowed).unwrap().path(), PATH);
	}
	for denied in [
		"http://10.1.2.3",
		"http://usage.internal",
		"http://localhost",
		"https://192.0.2.1",
		"https://public.example",
		"https://u:p@10.0.0.1",
		"https://10.0.0.1/anything",
		"https://10.0.0.1/?a=1",
		"https://10.0.0.1/#fragment",
		"file:///tmp/example",
	] {
		assert!(endpoint(denied).is_none(), "{denied}");
	}
	assert!(HttpMeter::new("http://127.0.0.1", "", REQUEST_TIMEOUT).is_none());
	assert!(HttpMeter::new("", KEY, REQUEST_TIMEOUT).is_none());
	assert!(
		HttpMeter::new(
			"http://127.0.0.1",
			"synthetic-invalid key-with-spaces",
			REQUEST_TIMEOUT
		)
		.is_none()
	);
}

#[tokio::test]
async fn every_contract_refusal_has_its_own_result() {
	for (status, wire, expected) in [
		(400, "invalid_request", MeteringInvalidRequest),
		(401, "unauthorized", MeteringUnauthorized),
		(403, "entitlement_required", EntitlementRequired),
		(403, "byo_required", ByoRequired),
		(404, "reservation_missing", ReservationMissing),
		(404, "not_found", MeteringNotFound),
		(408, "request_timeout", MeteringRequestTimeout),
		(409, "attempt_conflict", AttemptConflict),
		(409, "reservation_expired", ReservationExpired),
		(413, "request_too_large", MeteringRequestTooLarge),
		(415, "unsupported_media_type", MeteringUnsupportedMediaType),
		(429, "allowance_exhausted", AllowanceExhausted),
		(429, "rate_limited", MeteringRateLimited),
		(503, "metering_unavailable", MeteringUnavailable),
		(400, "allowance_exhausted", MeteringProtocolError),
	] {
		let (origin, task) = stub(move |_, _| {
			(
				Duration::ZERO,
				StatusCode::from_u16(status).unwrap(),
				json!({"code":wire}).to_string(),
			)
		})
		.await;
		let meter = HttpMeter::new(&origin, KEY, REQUEST_TIMEOUT).unwrap();
		assert_eq!(
			meter.reserve(ATTEMPT).await.unwrap_err(),
			expected,
			"{wire}"
		);
		task.abort();
	}
}

#[tokio::test]
async fn wire_commands_keep_counts_and_do_not_release_unreported_usage() {
	let calls = Arc::new(Mutex::new(Vec::new()));
	let seen = Arc::clone(&calls);
	let (origin, task) = stub(move |headers, body| {
		assert_eq!(headers[KEY_HEADER], KEY);
		assert!(headers.get("authorization").is_none());
		assert_eq!(headers[CONTENT_TYPE], "application/json");
		let state = match body["operation"].as_str().unwrap() {
			"reserve" => "reserved",
			"settle" => "settled",
			"release" => "released",
			unexpected => panic!("unexpected operation {unexpected}"),
		};
		seen.lock().unwrap().push(body);
		(Duration::ZERO, StatusCode::OK, reply(state, 300))
	})
	.await;
	let meter = HttpMeter::new(&origin, KEY, REQUEST_TIMEOUT).unwrap();
	assert!(!meter.reserve(ATTEMPT).await.unwrap().expired());
	meter
		.settle(ATTEMPT, Settlement::Charged(USAGE))
		.await
		.unwrap();
	let second = Attempt {
		id: Uuid::from_u128(4),
		..ATTEMPT
	};
	meter.reserve(second).await.unwrap();
	meter.settle(second, Settlement::Released).await.unwrap();
	meter
		.settle(second, Settlement::UnreportedUsage)
		.await
		.unwrap();
	let spoken = Attempt {
		id: Uuid::from_u128(5),
		purpose: Purpose::Speech,
		..ATTEMPT
	};
	meter.reserve(spoken).await.unwrap();
	meter
		.settle(spoken, Settlement::Heard { seconds: 12 })
		.await
		.unwrap();
	// Dart refuses a longer recording, so it never leaves the reader.
	assert_eq!(
		meter
			.settle(spoken, Settlement::Heard { seconds: 601 })
			.await
			.unwrap_err(),
		MeteringAnomaly
	);
	let calls = calls.lock().unwrap();
	assert_eq!(
		calls.as_slice(),
		[
			json!({"operation":"reserve","attemptId": ATTEMPT.id,"userId":ATTEMPT.owner,"purpose":"reader"}),
			json!({"operation":"settle","attemptId": ATTEMPT.id,"userId":ATTEMPT.owner,"purpose":"reader",
			"promptTokens":0, "cachedTokens":5, "completionTokens":131072}),
			json!({"operation":"reserve","attemptId": second.id,"userId":second.owner,"purpose":"reader"}),
			json!({"operation":"release","attemptId": second.id,"userId":second.owner,"purpose":"reader"}),
			json!({"operation":"reserve","attemptId": spoken.id,"userId":spoken.owner,"purpose":"speech"}),
			json!({"operation":"settle","attemptId": spoken.id,"userId":spoken.owner,"purpose":"speech",
			"audioSeconds":12}),
		]
	);
	task.abort();
}

#[tokio::test]
async fn reserve_rejects_terminal_or_expired_leases() {
	for (state, seconds, expected) in [
		("reserved", -1, ReservationExpired),
		("settled", 300, ReservationAlreadySettled),
		("released", 300, ReservationAlreadyReleased),
	] {
		let (origin, task) =
			stub(move |_, _| (Duration::ZERO, StatusCode::OK, reply(state, seconds))).await;
		let meter = HttpMeter::new(&origin, KEY, REQUEST_TIMEOUT).unwrap();
		assert_eq!(meter.reserve(ATTEMPT).await.unwrap_err(), expected);
		task.abort();
	}
}

#[tokio::test]
async fn a_late_paid_reply_replays_identical_counts_and_only_charges_once() {
	#[derive(Default)]
	struct Ledger {
		calls: Vec<Value>,
		charges: std::collections::HashMap<String, Value>,
	}
	let ledger = Arc::new(Mutex::new(Ledger::default()));
	let state = Arc::clone(&ledger);
	let (origin, task) = stub(move |_, body| {
		let mut ledger = state.lock().unwrap();
		let id = body["attemptId"].as_str().unwrap().to_owned();
		ledger.calls.push(body.clone());
		let delay = match ledger.charges.entry(id) {
			std::collections::hash_map::Entry::Occupied(entry) => {
				assert_eq!(entry.get(), &body);
				Duration::ZERO
			}
			std::collections::hash_map::Entry::Vacant(entry) => {
				entry.insert(body);
				Duration::from_millis(400)
			}
		};
		(delay, StatusCode::OK, reply("settled", -10))
	})
	.await;
	let meter = HttpMeter::new(&origin, KEY, Duration::from_millis(100)).unwrap();
	meter
		.settle(ATTEMPT, Settlement::Charged(USAGE))
		.await
		.unwrap();
	let ledger = ledger.lock().unwrap();
	assert_eq!(ledger.charges.len(), 1);
	assert_eq!(ledger.calls.len(), 2);
	assert_eq!(ledger.calls[0], ledger.calls[1]);
	assert_eq!(ledger.calls[1]["attemptId"], ATTEMPT.id.to_string());
	assert_eq!(ledger.calls[1]["promptTokens"], 0);
	assert_eq!(ledger.calls[1]["completionTokens"], 131_072);
	task.abort();
}

#[tokio::test]
async fn slow_or_unreadable_success_reports_unconfirmed_settlement() {
	for (delay, response) in [
		(Duration::from_secs(1), reply("settled", 10)),
		(Duration::ZERO, "malformed reply".into()),
		(Duration::ZERO, " ".repeat(MAX_REPLY_BYTES + 1)),
	] {
		let (origin, task) = stub(move |_, _| (delay, StatusCode::OK, response.clone())).await;
		let meter = HttpMeter::new(&origin, KEY, Duration::from_millis(60)).unwrap();
		assert_eq!(
			meter.settle(ATTEMPT, Settlement::Charged(USAGE)).await,
			Err(MeteringSettlementUnconfirmed)
		);
		task.abort();
	}
}

#[tokio::test]
async fn unavailable_listener_fails_closed_and_redirects_never_carry_the_key() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());
	drop(listener);
	let meter = HttpMeter::new(&origin, KEY, Duration::from_millis(60)).unwrap();
	assert_eq!(
		meter.reserve(ATTEMPT).await.unwrap_err(),
		MeteringUnavailable
	);
	assert_eq!(
		meter.settle(ATTEMPT, Settlement::Charged(USAGE)).await,
		Err(MeteringUnavailable)
	);

	let reached = Arc::new(AtomicBool::new(false));
	let observed = Arc::clone(&reached);
	let app = Router::new()
		.route(
			PATH,
			post(|| {
				async {
					(
						StatusCode::TEMPORARY_REDIRECT,
						[("location", "/redirected")],
					)
				}
			}),
		)
		.route(
			"/redirected",
			post(move || {
				observed.store(true, Ordering::Relaxed);
				async { StatusCode::NO_CONTENT }
			}),
		);
	let (origin, task) = serve(app).await;
	assert_eq!(
		HttpMeter::new(&origin, KEY, REQUEST_TIMEOUT)
			.unwrap()
			.reserve(ATTEMPT)
			.await
			.unwrap_err(),
		MeteringProtocolError
	);
	assert!(!reached.load(Ordering::Relaxed));
	task.abort();
}
