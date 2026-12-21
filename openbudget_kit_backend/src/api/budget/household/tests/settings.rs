//! Settings. The earlier server's `test/settings` folder held only the
//! `settings.deleteAccount` suite, which this pass does not build (see the
//! module docs of `household/settings.rs`). These tests cover the methods
//! that are answered: `get`, `setReportingCurrency` and the native
//! `update`, under both endpoint names.

use openbudget_db::UserSettings;
use serde_json::json;

use super::*;

async fn settings_rows(book: &Book) -> usize {
	UserSettings::query()
		.filter(|s| s.user_id.eq(book.user))
		.count(&book.state.db)
		.await
		.expect("count") as usize
}

#[tokio::test]
async fn first_read_creates_settings_in_the_first_book_currency() {
	let book = Book::with(|e| e.base_currency_code = "EUR".into()).await;
	let settings = book.ok("settings", "get", json!({})).await;
	assert_eq!(s(&settings, "userId"), book.user.to_string());
	assert_eq!(s(&settings, "reportingCurrencyCode"), "EUR");
	assert_eq!(settings["privateGuide"], json!(false));
	let again = book.ok("userSettings", "get", json!({})).await;
	assert_eq!(s(&again, "id"), s(&settings, "id"));
	assert_eq!(settings_rows(&book).await, 1);
}

#[tokio::test]
async fn a_person_without_books_reports_in_usd() {
	let state = new_state().await;
	let user = new_user(&state).await;
	let settings = call(&state, user, "settings", "get", json!({})).await.expect("get");
	assert_eq!(s(&settings, "reportingCurrencyCode"), "USD");
}

#[tokio::test]
async fn set_reporting_currency_normalises_and_rejects_unsupported_codes() {
	let book = Book::new().await;
	let changed = book.ok("settings", "setReportingCurrency", json!({"currencyCode": " usd "})).await;
	assert_eq!(s(&changed, "reportingCurrencyCode"), "USD");
	let error = expect_code(
		book.call("settings", "setReportingCurrency", json!({"currencyCode": "XYZ"})).await,
		VALIDATION,
	);
	assert!(error.message.contains("Unsupported currency: XYZ"), "{}", error.message);
	let stored = book.ok("settings", "get", json!({})).await;
	assert_eq!(s(&stored, "reportingCurrencyCode"), "USD");
}

#[tokio::test]
async fn update_changes_only_the_named_fields() {
	// Turning privacy mode on needs what its own switch needs: a provider
	// key on the server and the Private plan.
	let state = crate::api::guide::tests::support::state_with(|name| {
		(name == crate::private_ai::config::API_KEY).then(|| "synthetic-provider-key".to_owned())
	})
	.await;
	let user = super::new_user(&state).await;
	crate::api::guide::tests::support::subscribe(&state, user, crate::billing::PRIVATE_PLAN_ID).await;
	let entity = super::entity_row(user).insert(&state.db).await.expect("entity");
	let book = Book { state, user, entity };
	let guided = book.ok("settings", "update", json!({"privateGuide": true})).await;
	assert_eq!(guided["privateGuide"], json!(true));
	assert_eq!(s(&guided, "reportingCurrencyCode"), "GBP");
	let moved = book.ok("userSettings", "update", json!({"reportingCurrencyCode": "JPY"})).await;
	assert_eq!(moved["privateGuide"], json!(true));
	assert_eq!(s(&moved, "reportingCurrencyCode"), "JPY");
	expect_code(book.call("settings", "update", json!({"reportingCurrencyCode": "XYZ"})).await, VALIDATION);
}

#[tokio::test]
async fn settings_belong_to_one_person() {
	let book = Book::new().await;
	let other = book.sibling().await;
	book.ok("settings", "setReportingCurrency", json!({"currencyCode": "CHF"})).await;
	let theirs = other.ok("settings", "get", json!({})).await;
	assert_eq!(s(&theirs, "userId"), other.user.to_string());
	assert_eq!(s(&theirs, "reportingCurrencyCode"), "GBP");
}

#[tokio::test]
async fn interleaved_first_reads_create_one_row() {
	let book = Book::new().await;
	let (first, second) = tokio::join!(
		book.call("settings", "get", json!({})),
		book.call("settings", "get", json!({})),
	);
	assert_eq!(s(&first.expect("first"), "id"), s(&second.expect("second"), "id"));
	assert_eq!(settings_rows(&book).await, 1);
}

#[tokio::test]
async fn settings_methods_require_login() {
	let state = new_state().await;
	for (endpoint, method, args) in [
		("settings", "get", json!({})),
		("settings", "setReportingCurrency", json!({"currencyCode": "USD"})),
		("userSettings", "update", json!({"privateGuide": true})),
	] {
		expect_code(anonymous(&state, endpoint, method, args).await, AUTH_REQUIRED);
	}
}

#[tokio::test]
async fn delete_account_is_not_answered_by_the_settings_endpoint() {
	let book = Book::new().await;
	let reply = super::super::dispatch(
		&book.state,
		book.user,
		"settings",
		"deleteAccount",
		crate::api::codec::WireFormat::Json,
		&json!({}),
	)
	.await
	.expect("dispatch");
	assert!(reply.is_none());
}
