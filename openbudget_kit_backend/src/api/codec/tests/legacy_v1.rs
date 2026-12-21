//! Keep the installed client's wire names independent of the evolving API crate.

use axum::body::Bytes;
use axum::body::to_bytes;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use serde::Deserialize;
use serde_json::json;

use super::transaction_page;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::spending_cuts::SetTargetArgs;

const JSON: &str = "application/json";
const JSON_RESPONSE: &str = "application/json; charset=utf-8";
const LKW: &str = "application/vnd.leptoskit.wire.v1";
const ACCEPT_LKW: &str = "application/vnd.leptoskit.wire.v1, application/json;q=0.9";

fn headers(content_type: &'static str, accept: &'static str) -> HeaderMap {
	let mut headers = HeaderMap::new();
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
	headers.insert(header::ACCEPT, HeaderValue::from_static(accept));
	headers
}

fn requests(json: &'static [u8]) -> [(HeaderMap, Bytes); 3] {
	let wire = leptoskit_wire::from_json_value(
		&serde_json::from_slice(json).unwrap(),
		leptoskit_wire::Options::lz4().human_readable(true),
	)
	.unwrap();
	[
		(HeaderMap::new(), Bytes::from_static(json)),
		(headers(JSON, JSON), Bytes::from_static(json)),
		(headers(LKW, ACCEPT_LKW), Bytes::from(wire)),
	]
}

#[test]
fn set_target_preserves_minor_units_and_omitted_options() {
	for (headers, body) in requests(
		br#"{"entityId":"00000000-0000-4000-8000-000000000001","monthlyTargetMinor":4294967297}"#,
	) {
		let args: SetTargetArgs = decode_body(&headers, &body).unwrap();
		assert_eq!(args.entity_id, "00000000-0000-4000-8000-000000000001");
		assert_eq!(args.monthly_target_minor, 4_294_967_297);
		assert_eq!(args.baseline_window_days, None);
		assert!(!args.reset_baseline);
		assert_eq!(args.note, None);
	}
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Page {
	items: Vec<Item>,
	next_cursor: Option<String>,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Item {
	account_currency_code: String,
	account_name: String,
	transaction: Transaction,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Transaction {
	account_id: String,
	date: String,
	amount_minor: i64,
}

async fn response_body(response: Response, status: StatusCode, content_type: &str) -> Bytes {
	assert_eq!(response.status(), status);
	assert_eq!(response.headers()[header::CONTENT_TYPE], content_type);
	assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
	to_bytes(response.into_body(), 64 * 1024).await.unwrap()
}

async fn read_page(response: Response, content_type: &str) -> Page {
	let bytes = response_body(response, StatusCode::OK, content_type).await;
	if content_type == LKW {
		serde_json::from_value(leptoskit_wire::to_json_value(&bytes).unwrap()).unwrap()
	} else {
		serde_json::from_slice(&bytes).unwrap()
	}
}

#[tokio::test]
async fn transaction_page_survives_additive_fields() {
	let mut page = transaction_page();
	page.next_cursor = Some("opaque-next".into());
	let mut extended = serde_json::to_value(&page).unwrap();
	extended["items"][0]["bookedJournalId"] = json!("journal-1");
	extended["items"][0]["transaction"]["externalId"] = json!("external-1");

	for (headers, expected) in [
		(HeaderMap::new(), JSON_RESPONSE),
		(headers(JSON, JSON), JSON_RESPONSE),
		(headers(LKW, ACCEPT_LKW), LKW),
		(headers(LKW, JSON), JSON_RESPONSE),
		(headers(JSON, ACCEPT_LKW), LKW),
	] {
		let format = WireFormat::negotiate(&headers);
		let original = read_page(encode_response(format, &page), expected).await;
		assert_eq!(original.next_cursor.as_deref(), Some("opaque-next"));
		assert_eq!(original.items.len(), 1);
		let item = &original.items[0];
		assert_eq!(item.account_name, "Current");
		assert_eq!(item.account_currency_code, "GBP");
		assert_eq!(item.transaction.account_id, "acc-1");
		assert_eq!(item.transaction.date, "2026-12-01T00:00:00Z");
		assert_eq!(item.transaction.amount_minor, -1_250);
		let updated = read_page(encode_response(format, &extended), expected).await;
		assert_eq!(updated, original);
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Exception {
	class_name: String,
	code: String,
	message: String,
}

async fn assert_exception(error: ApiError, status: StatusCode, name: &str) {
	let body = response_body(error.into_response(), status, JSON_RESPONSE).await;
	let exception: Exception = serde_json::from_slice(&body).unwrap();
	assert_eq!(exception.class_name, name);
	assert_eq!(exception.code, name);
	assert!(!exception.message.trim().is_empty());
}

#[tokio::test]
async fn journal_conflict_keeps_both_exception_names() {
	assert_exception(
		ApiError::journal_draft_changed(),
		StatusCode::CONFLICT,
		"JournalDraftChangedException",
	)
	.await;
}

#[tokio::test]
async fn malformed_writes_return_json_before_mutation() {
	let missing = requests(br#"{"entityId":"00000000-0000-4000-8000-000000000001"}"#);
	let mistyped = requests(
		br#"{"entityId":"00000000-0000-4000-8000-000000000001","monthlyTargetMinor":"100"}"#,
	);
	let corrupt = [
		(headers(JSON, JSON), Bytes::from_static(b"{")),
		(headers(LKW, ACCEPT_LKW), Bytes::from_static(b"LKW")),
	];
	for (headers, body) in missing.into_iter().chain(mistyped).chain(corrupt) {
		let Err(error) = decode_body::<SetTargetArgs>(&headers, &body) else {
			panic!("malformed request reached the spending target writer");
		};
		assert_exception(error, StatusCode::BAD_REQUEST, "ValidationException").await;
	}
}
