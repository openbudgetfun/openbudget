//! The `/wallet/{method}` router: camelCase JSON through the shared codec,
//! secrets and provider payloads kept off the wire, unknown methods
//! answered 404, and every read refused without a session. The router
//! builds production wiring, so with no provider settings a chain read
//! fails closed and writes nothing.
//!
//! "wallet raw JSON is excluded from the protocol payload" is the
//! `wallet_math_test.dart` case ported here, because the native wire shape
//! is built by the router's JSON helpers.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use openbudget_db::Account;
use openbudget_db::Wallet;
use openbudget_db::WalletTransaction;
use serde_json::Value;
use serde_json::json;

use super::support::*;
use crate::api::codec::ApiError;
use crate::wallets::dispatch;

async fn call(book: &Book, method: &str, body: Value) -> Result<Value, ApiError> {
	call_with(book, &book.headers(), method, body).await
}

async fn call_with(
	book: &Book,
	headers: &HeaderMap,
	method: &str,
	body: Value,
) -> Result<Value, ApiError> {
	let response = Box::pin(dispatch(
		&book.state,
		method,
		headers,
		&Bytes::from(body.to_string()),
	))
	.await?;
	let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap();
	Ok(serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn an_unknown_method_is_not_found() {
	let book = Book::new().await;
	let error = call(&book, "create", json!({})).await.unwrap_err();
	assert_eq!(error.status, StatusCode::NOT_FOUND);
	assert_eq!(error.message, "Unknown endpoint: /wallet/create");
}

#[tokio::test]
async fn a_call_without_a_session_is_refused() {
	let book = Book::new().await;
	let error = call_with(
		&book,
		&HeaderMap::new(),
		"list",
		json!({"entityId": book.entity.id.to_string()}),
	)
	.await
	.unwrap_err();
	assert_eq!(error.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn connect_without_a_reader_key_fails_closed_and_writes_nothing() {
	let book = Book::new().await;
	let accounts_before = Account::query().all(&book.db).await.unwrap().len();
	let error = call(
		&book,
		"connect",
		json!({
			"entityId": book.entity.id.to_string(),
			"network": "solanaMainnet",
			"address": WALLET_A,
		}),
	)
	.await
	.unwrap_err();
	assert_eq!(error.code, "WalletProviderException");
	assert_eq!(error.status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(error.message.contains("No wallet data was changed"));
	assert!(Wallet::query().all(&book.db).await.unwrap().is_empty());
	assert_eq!(
		Account::query().all(&book.db).await.unwrap().len(),
		accounts_before
	);
}

#[tokio::test]
async fn sync_without_a_reader_key_fails_closed_and_leaves_the_wallet_untouched() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, Vec::new())))
		.await;
	let before = book.wallet(wallet.id).await.unwrap();
	let error = call(
		&book,
		"sync",
		json!({"walletId": wallet.id.to_string(), "force": true}),
	)
	.await
	.unwrap_err();
	assert_eq!(error.code, "WalletProviderException");
	let after = book.wallet(wallet.id).await.unwrap();
	assert_eq!(after.sync_status, before.sync_status);
	assert_eq!(after.last_synced_at, before.last_synced_at);
	assert_eq!(after.last_sync_error, before.last_sync_error);
}

#[tokio::test]
async fn list_answers_camel_case_json_without_the_descriptor() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, Vec::new())))
		.await;
	let listed = call(
		&book,
		"list",
		json!({"entityId": book.entity.id.to_string()}),
	)
	.await
	.unwrap();
	let rows = listed.as_array().unwrap();
	assert_eq!(rows.len(), 1);
	let row = rows[0].as_object().unwrap();
	assert_eq!(row["id"], wallet.id.to_string());
	assert_eq!(row["accountId"], wallet.account_id.to_string());
	assert_eq!(row["network"], "solanaMainnet");
	assert_eq!(row["syncStatus"], "synced");
	assert!(row.keys().all(|key| !key.contains('_')), "{row:?}");
	assert!(
		row.keys()
			.all(|key| !key.to_lowercase().contains("descriptor"))
	);
	let holdings = call(
		&book,
		"listHoldings",
		json!({"walletId": wallet.id.to_string()}),
	)
	.await
	.unwrap();
	assert_eq!(holdings[0]["valueMinor"], 15000);
}

#[tokio::test]
async fn wallet_raw_json_is_excluded_from_the_protocol_payload() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			None,
			vec![incoming("sig", Some(utc(2025, 12, 31)))],
		)))
		.await;
	let stored = WalletTransaction::query().all(&book.db).await.unwrap();
	assert!(
		stored[0].raw_json.is_some(),
		"the payload is kept on the server"
	);
	call(
		&book,
		"updateTransactionMetadata",
		json!({"walletTransactionId": stored[0].id.to_string(), "tags": ["tag"]}),
	)
	.await
	.unwrap();
	let listed = call(
		&book,
		"listTransactions",
		json!({"walletId": wallet.id.to_string()}),
	)
	.await
	.unwrap();
	let row = listed[0].as_object().unwrap();
	assert!(!row.contains_key("rawJson"));
	assert_eq!(row["tags"], json!(["tag"]));
}

#[tokio::test]
async fn network_states_keep_the_history_cursor_on_the_server() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, Vec::new())))
		.await;
	let states = call(
		&book,
		"listNetworkStates",
		json!({"walletId": wallet.id.to_string()}),
	)
	.await
	.unwrap();
	for state in states.as_array().unwrap() {
		assert!(
			state
				.as_object()
				.unwrap()
				.keys()
				.all(|key| !key.to_lowercase().contains("cursor"))
		);
	}
}

#[tokio::test]
async fn another_persons_wallet_is_refused_through_the_router() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, Vec::new())))
		.await;
	let other = book.other().await;
	let error = call(
		&other,
		"listHoldings",
		json!({"walletId": wallet.id.to_string()}),
	)
	.await
	.unwrap_err();
	assert!(
		["ForbiddenException", "NotFoundException"].contains(&error.code),
		"{}",
		error.code
	);
}

#[tokio::test]
async fn compound_cursor_visits_every_tied_and_undated_transaction_once() {
	let mut book = Book::new().await;
	let at = Some(utc(2025, 12, 31));
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			None,
			vec![
				incoming("a", at),
				incoming("b", at),
				incoming("c", at),
				incoming("d", None),
				incoming("e", None),
			],
		)))
		.await;
	let mut args = json!({"walletId":wallet.id.to_string(),"limit":1});
	let mut signatures = Vec::new();
	for index in 0..5 {
		let page = call(&book, "listTransactions", args.clone()).await.unwrap();
		assert_eq!(page.as_array().unwrap().len(), 1);
		let row = &page[0];
		assert_eq!(row["occurredAt"].is_null(), index >= 3);
		signatures.push(row["signature"].as_str().unwrap().to_owned());
		args["before"] = row["occurredAt"].clone();
		args["beforeId"] = row["id"].clone();
	}
	signatures.sort();
	assert_eq!(signatures, ["a", "b", "c", "d", "e"]);
	assert_eq!(
		call(&book, "listTransactions", args).await.unwrap(),
		json!([])
	);
}
