//! Ports of `accounts/account_endpoint_test.dart` and
//! `accounts/account_delete_concurrency_test.dart`.

use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Journal;
use openbudget_db::JournalLine;
use openbudget_db::NewInstitution;
use openbudget_db::NewJournal;
use openbudget_db::NewJournalLine;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;
use serde_json::Value;
use serde_json::json;

use super::super::writer::MAX_SAFE_MINOR;
use super::*;

/// The old `createAccount` helper: the endpoint's positional and named
/// arguments, with the book's defaults.
fn create_args(book: &Book, extra: Value) -> Value {
	let mut args = json!({
		"entityId": book.eid(),
		"name": "Checking",
		"kind": "checking",
		"currencyCode": book.entity.base_currency_code,
	});
	for (key, value) in extra.as_object().expect("object") {
		args[key] = value.clone();
	}
	args
}

async fn create(book: &Book, extra: Value) -> Result<Value, ApiError> {
	book.call("account", "create", create_args(book, extra)).await
}

async fn created(book: &Book, extra: Value) -> Account {
	let wire = create(book, extra).await.unwrap_or_else(|e| panic!("{} {}", e.code, e.message));
	book.reload(Id::from_uuid(s(&wire, "id").parse().expect("uuid"))).await
}

async fn transactions_of(book: &Book, account: &Account) -> Vec<Transaction> {
	Transaction::query()
		.filter(|t| t.account_id.eq(account.id))
		.all(&book.state.db)
		.await
		.expect("transactions")
}

async fn line_count(book: &Book, transaction: &Transaction) -> usize {
	TransactionLine::query()
		.filter(|l| l.transaction_id.eq(transaction.id))
		.all(&book.state.db)
		.await
		.expect("lines")
		.len()
}

async fn account_count(book: &Book) -> usize {
	Account::query()
		.filter(|a| a.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.expect("accounts")
		.len()
}

async fn valuations(book: &Book, account: &Account) -> Value {
	book.ok("account", "listValuations", json!({"accountId": account.id.to_string()})).await
}

async fn archive(book: &Book) {
	let mut entity = book.entity.clone();
	entity.archived_at = Some(leptoskit_db::now());
	entity.save(&book.state.db).await.expect("archive");
	book.state.invalidate_entity(entity.id);
}

// ---- create ----

#[tokio::test]
async fn stores_a_signed_opening_transaction_and_the_cached_balance() {
	let book = Book::new().await;
	expect_code(
		anonymous(&book.state, "account", "create", json!({"entityId": book.eid(), "name": "Current", "kind": "checking", "currencyCode": "GBP"})).await,
		AUTH_REQUIRED,
	);
	assert_eq!(Account::query().filter(|a| a.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 0);
	let account = created(&book, json!({"openingBalanceMinor": 12500, "onBudget": true, "note": "  main current account  "})).await;
	let rows = transactions_of(&book, &account).await;
	assert_eq!(account.balance_source, "transactions");
	assert_eq!(account.balance_minor, 12500);
	assert!(account.on_budget);
	assert_eq!(account.note.as_deref(), Some("main current account"));
	assert_eq!(account.sort_order, 0);
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].kind, "openingBalance");
	assert_eq!(rows[0].amount_minor, 12500);
	assert_eq!(rows[0].base_amount_minor, 12500);
	assert_eq!(rows[0].fx_rate, "1");
	assert_eq!(rows[0].date, book.day(0));
	assert_eq!(line_count(&book, &rows[0]).await, 1);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn keeps_a_liability_opening_balance_signed() {
	let book = Book::new().await;
	let account = created(&book, json!({"name": "Car loan", "kind": "loan", "openingBalanceMinor": -250000})).await;
	let rows = transactions_of(&book, &account).await;
	assert_eq!(account.balance_minor, -250000);
	assert!(!account.on_budget);
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].kind, "openingBalance");
	assert_eq!(rows[0].amount_minor, -250000);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn creates_a_valuations_account_with_its_first_dated_value() {
	let book = Book::new().await;
	let opened = book.day(-10);
	let account = created(
		&book,
		json!({"name": "House", "kind": "property", "openingBalanceMinor": 30000000, "openingDate": iso(opened)}),
	)
	.await;
	let values = valuations(&book, &account).await;
	assert_eq!(account.balance_source, "valuations");
	assert_eq!(account.balance_minor, 30000000);
	assert_eq!(values.as_array().unwrap().len(), 1);
	assert_eq!(s(&values[0], "valuationDate"), iso(opened));
	assert_eq!(n(&values[0], "valueMinor"), 30000000);
	assert_eq!(s(&values[0], "source"), "manual");
	assert!(transactions_of(&book, &account).await.is_empty());
}

#[tokio::test]
async fn missing_fx_rolls_the_account_and_its_fact_back() {
	let book = Book::new().await;
	let result = create(
		&book,
		json!({"name": "Euro account", "currencyCode": "EUR", "openingBalanceMinor": 1000, "openingDate": iso(book.day(-2))}),
	)
	.await;
	expect_code(result, FX_UNAVAILABLE);
	assert_eq!(account_count(&book).await, 0);
	let count = Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(count, 0);
}

#[tokio::test]
async fn stores_the_real_market_rate_for_a_foreign_opening() {
	let book = Book::new().await;
	let opened = book.day(-2);
	book.seed_market_rate("EUR", "GBP", opened, "1.1", "0.8").await;
	let account = created(
		&book,
		json!({"name": "Euro account", "currencyCode": "EUR", "openingBalanceMinor": 1000, "openingDate": iso(opened)}),
	)
	.await;
	let rows = transactions_of(&book, &account).await;
	assert_eq!(account.balance_minor, 1000);
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].fx_rate_source, "market");
	assert_ne!(rows[0].fx_rate, "1");
	assert_eq!(rows[0].base_amount_minor, 727);
	book.expect_balances_consistent().await;
}

/// The account setup makes when its currency is not the budget's: no opening
/// date, on budget, and the balance in the account's own minor units.
#[tokio::test]
async fn a_dollar_account_from_setup_counts_in_a_pound_budgets_totals() {
	let book = Book::new().await;
	let args = json!({
		"name": "Dollars", "currencyCode": "USD", "balanceSource": "transactions", "onBudget": true,
		"openingBalanceMinor": 240_050, "openingDate": null,
	});
	let month = json!({"entityId": book.eid(), "month": clock::month_of(book.day(0))});
	expect_code(create(&book, args.clone()).await, FX_UNAVAILABLE);
	assert_eq!(account_count(&book).await, 0);
	let plan = book.ok("budget", "getMonth", month.clone()).await;
	assert_eq!(n(&plan["summary"], "readyToAssignMinor"), 0);

	book.seed_market_rate("USD", "GBP", book.day(0), "1", "0.8")
		.await;
	let account = created(&book, args).await;
	assert_eq!(account.currency_code, "USD");
	assert_eq!(account.balance_minor, 240_050);
	let plan = book.ok("budget", "getMonth", month).await;
	assert_eq!(n(&plan["summary"], "readyToAssignMinor"), 192_040);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn a_zero_opening_writes_no_transaction_but_still_validates() {
	let book = Book::new().await;
	let account = created(&book, json!({"openingBalanceMinor": 0})).await;
	assert!(transactions_of(&book, &account).await.is_empty());
	assert_eq!(account.balance_minor, 0);
	expect_code(
		create(&book, json!({"name": "Bad date", "openingBalanceMinor": 0, "openingDate": "2026-01-01T12:00:00.000Z"})).await,
		VALIDATION,
	);
	expect_code(
		create(&book, json!({"name": "Too early", "openingBalanceMinor": 0, "openingDate": iso(book.day(2))})).await,
		VALIDATION,
	);
	let property = created(&book, json!({"name": "Zero house", "kind": "property", "openingBalanceMinor": 0})).await;
	assert_eq!(valuations(&book, &property).await.as_array().unwrap().len(), 1);
	assert_eq!(property.balance_minor, 0);
}

#[tokio::test]
async fn rejects_invalid_names_currencies_amounts_and_institutions() {
	let book = Book::new().await;
	expect_code(create(&book, json!({"name": "   "})).await, VALIDATION);
	expect_code(create(&book, json!({"currencyCode": "ZZZ"})).await, VALIDATION);
	expect_code(create(&book, json!({"openingBalanceMinor": MAX_SAFE_MINOR + 1})).await, VALIDATION);
	expect_code(create(&book, json!({"institutionId": uuid::Uuid::now_v7().to_string()})).await, NOT_FOUND);
}

#[tokio::test]
async fn normalises_a_supported_lowercase_currency_code() {
	let book = Book::new().await;
	let account = created(&book, json!({"currencyCode": "gbp"})).await;
	assert_eq!(account.currency_code, "GBP");
}

#[tokio::test]
async fn rejects_disallowed_sources_and_on_budget_valuation_accounts() {
	let book = Book::new().await;
	expect_code(create(&book, json!({"name": "Crypto", "kind": "crypto", "balanceSource": "transactions"})).await, VALIDATION);
	expect_code(create(&book, json!({"name": "Cash", "kind": "cash", "balanceSource": "valuations"})).await, VALIDATION);
	expect_code(create(&book, json!({"name": "House plan", "kind": "property", "onBudget": true})).await, VALIDATION);
	assert_eq!(account_count(&book).await, 0);
}

#[tokio::test]
async fn an_archived_entity_rejects_every_account_write() {
	let book = Book::new().await;
	let account = created(&book, json!({"openingBalanceMinor": 1000})).await;
	archive(&book).await;
	let id = account.id.to_string();
	expect_code(create(&book, json!({"name": "New"})).await, VALIDATION);
	expect_code(book.call("account", "update", json!({"accountId": id, "name": "Renamed"})).await, VALIDATION);
	expect_code(book.call("account", "close", json!({"accountId": id})).await, VALIDATION);
	expect_code(book.call("account", "delete", json!({"accountId": id})).await, VALIDATION);
}

// ---- read and ownership ----

#[tokio::test]
async fn lists_one_entity_and_every_owned_entity_only() {
	let book = Book::new().await;
	let checking = created(&book, json!({"name": "Checking"})).await;
	let savings = created(&book, json!({"name": "Savings"})).await;
	let other = book.add_entity(|_| {}).await;
	let other_account = book
		.ok(
			"account",
			"create",
			json!({"entityId": other.id.to_string(), "name": "Brokerage", "kind": "investment", "currencyCode": "GBP"}),
		)
		.await;
	let listed = book.ok("account", "list", json!({"entityId": book.eid()})).await;
	let all = book.ok("account", "listAll", json!({})).await;
	assert_eq!(ids(&listed), vec![checking.id.to_string(), savings.id.to_string()]);
	let all = ids(&all);
	for id in [checking.id.to_string(), savings.id.to_string(), s(&other_account, "id")] {
		assert!(all.contains(&id));
	}
}

#[tokio::test]
async fn rejects_another_owner_on_every_read_and_write() {
	let book = Book::new().await;
	let account = created(&book, json!({"openingBalanceMinor": 1000})).await;
	let stranger = book.stranger().await;
	let id = account.id.to_string();
	let st = &book.state;
	expect_code(call(st, stranger, "account", "get", json!({"accountId": id})).await, NOT_FOUND);
	expect_code(call(st, stranger, "account", "list", json!({"entityId": book.eid()})).await, FORBIDDEN);
	expect_code(call(st, stranger, "account", "update", json!({"accountId": id, "name": "Mine"})).await, NOT_FOUND);
	expect_code(call(st, stranger, "account", "close", json!({"accountId": id})).await, NOT_FOUND);
	expect_code(call(st, stranger, "account", "delete", json!({"accountId": id})).await, NOT_FOUND);
	assert_eq!(call(st, stranger, "account", "listAll", json!({})).await.unwrap(), json!([]));
}

#[tokio::test]
async fn missing_accounts_are_not_found() {
	let book = Book::new().await;
	expect_code(book.call("account", "get", json!({"accountId": uuid::Uuid::now_v7().to_string()})).await, NOT_FOUND);
}

#[tokio::test]
async fn get_balances_reports_cached_cleared_and_uncleared_sums() {
	let book = Book::new().await;
	let account = created(&book, json!({"openingBalanceMinor": 1000})).await;
	let mut tx = book.write(&account, book.day(0), 500, &[]).await;
	tx.status = "cleared".into();
	tx.save(&book.state.db).await.unwrap();
	let balances = book.ok("account", "getBalances", json!({"accountId": account.id.to_string()})).await;
	assert_eq!(s(&balances, "accountId"), account.id.to_string());
	assert_eq!(s(&balances, "currencyCode"), "GBP");
	assert_eq!(n(&balances, "balanceMinor"), 1500);
	assert_eq!(n(&balances, "clearedMinor"), 500);
	assert_eq!(n(&balances, "unclearedMinor"), 1000);
	let property = created(&book, json!({"name": "House", "kind": "property", "openingBalanceMinor": 9000})).await;
	let valued = book.ok("account", "getBalances", json!({"accountId": property.id.to_string()})).await;
	assert_eq!(n(&valued, "balanceMinor"), 9000);
	assert_eq!(n(&valued, "clearedMinor"), 0);
	assert_eq!(n(&valued, "unclearedMinor"), 0);
	book.expect_balances_consistent().await;
}

// ---- update ----

#[tokio::test]
async fn updates_metadata_without_moving_the_cached_balance() {
	let book = Book::new().await;
	let institution = NewInstitution {
		slug: format!("bank-{}", uuid::Uuid::new_v4()),
		name: "Test Bank".into(),
		website: None,
		plaid_institution_id: None,
		is_digital_bank: false,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let account = created(&book, json!({"openingBalanceMinor": 1000, "note": "before"})).await;
	let id = account.id.to_string();
	let renamed = book
		.ok(
			"account",
			"update",
			json!({"accountId": id, "name": "  Current account  ", "institutionId": institution.id.to_string(), "note": "  after  ", "sortOrder": 7}),
		)
		.await;
	assert_eq!(s(&renamed, "name"), "Current account");
	assert_eq!(s(&renamed, "institutionId"), institution.id.to_string());
	assert_eq!(s(&renamed, "note"), "after");
	assert_eq!(n(&renamed, "sortOrder"), 7);
	assert_eq!(n(&renamed, "balanceMinor"), 1000);
	expect_code(
		book.call("account", "update", json!({"accountId": id, "institutionId": uuid::Uuid::now_v7().to_string()})).await,
		NOT_FOUND,
	);
	assert_eq!(book.reload(account.id).await.institution_id, Some(institution.id));
	let cleared = book.ok("account", "update", json!({"accountId": id, "note": "", "clearInstitution": true})).await;
	assert!(cleared["note"].is_null());
	assert!(cleared["institutionId"].is_null());
	assert_eq!(n(&cleared, "balanceMinor"), 1000);
}

#[tokio::test]
async fn changes_kind_only_within_one_liability_and_source_group() {
	let book = Book::new().await;
	let checking = created(&book, json!({"onBudget": true})).await;
	let id = checking.id.to_string();
	let savings = book.ok("account", "update", json!({"accountId": id, "kind": "savings"})).await;
	assert_eq!(s(&savings, "kind"), "savings");
	assert_eq!(savings["onBudget"], json!(true));
	expect_code(book.call("account", "update", json!({"accountId": id, "kind": "investment"})).await, VALIDATION);
	let card = created(&book, json!({"name": "Card", "kind": "creditCard"})).await;
	expect_code(book.call("account", "update", json!({"accountId": card.id.to_string(), "kind": "cash"})).await, VALIDATION);
	let investment = created(&book, json!({"name": "Brokerage", "kind": "investment"})).await;
	let asset = book.ok("account", "update", json!({"accountId": investment.id.to_string(), "kind": "otherAsset"})).await;
	assert_eq!(s(&asset, "kind"), "otherAsset");
}

#[tokio::test]
async fn on_budget_changes_only_before_ordinary_transactions() {
	let book = Book::new().await;
	let account = created(&book, json!({"openingBalanceMinor": 1000, "onBudget": true})).await;
	let id = account.id.to_string();
	let off = book.ok("account", "update", json!({"accountId": id, "onBudget": false})).await;
	assert_eq!(off["onBudget"], json!(false));
	let on = book.ok("account", "update", json!({"accountId": id, "onBudget": true})).await;
	assert_eq!(on["onBudget"], json!(true));
	book.write(&account, book.day(0), -100, &[]).await;
	expect_code(book.call("account", "update", json!({"accountId": id, "onBudget": false})).await, VALIDATION);
	assert!(book.reload(account.id).await.on_budget);
	let loan = created(&book, json!({"name": "Mortgage", "kind": "mortgage"})).await;
	expect_code(book.call("account", "update", json!({"accountId": loan.id.to_string(), "onBudget": true})).await, VALIDATION);
	book.expect_balances_consistent().await;
}

// ---- reorder ----

#[tokio::test]
async fn applies_an_exact_order_and_returns_it() {
	let book = Book::new().await;
	let first = created(&book, json!({"name": "First"})).await;
	let second = created(&book, json!({"name": "Second"})).await;
	let third = created(&book, json!({"name": "Third"})).await;
	let ordered = book
		.ok(
			"account",
			"reorder",
			json!({"entityId": book.eid(), "accountIds": [third.id.to_string(), first.id.to_string(), second.id.to_string()]}),
		)
		.await;
	let names: Vec<String> = ordered.as_array().unwrap().iter().map(|a| s(a, "name")).collect();
	assert_eq!(names, ["Third", "First", "Second"]);
	let orders: Vec<i64> = ordered.as_array().unwrap().iter().map(|a| n(a, "sortOrder")).collect();
	assert_eq!(orders, [0, 1, 2]);
	let listed = book.ok("account", "list", json!({"entityId": book.eid()})).await;
	let names: Vec<String> = listed.as_array().unwrap().iter().map(|a| s(a, "name")).collect();
	assert_eq!(names, ["Third", "First", "Second"]);
}

#[tokio::test]
async fn rejects_duplicates_foreign_and_missing_ids_atomically() {
	let book = Book::new().await;
	let first = created(&book, json!({"name": "First"})).await;
	let second = created(&book, json!({"name": "Second"})).await;
	let other = book.add_entity(|_| {}).await;
	let foreign = book
		.ok("account", "create", json!({"entityId": other.id.to_string(), "name": "Foreign", "kind": "checking", "currencyCode": "GBP"}))
		.await;
	let (a, b) = (first.id.to_string(), second.id.to_string());
	for list in [json!([a, a, b]), json!([a, s(&foreign, "id")]), json!([a])] {
		expect_code(book.call("account", "reorder", json!({"entityId": book.eid(), "accountIds": list})).await, VALIDATION);
	}
	assert_eq!(book.reload(first.id).await.sort_order, first.sort_order);
	assert_eq!(book.reload(second.id).await.sort_order, second.sort_order);
}

// ---- close and reopen ----

#[tokio::test]
async fn closes_only_a_zero_balance_and_reopens() {
	let book = Book::new().await;
	let zero = created(&book, json!({"name": "Empty"})).await;
	let closed = book.ok("account", "close", json!({"accountId": zero.id.to_string()})).await;
	assert!(closed["closedAt"].is_string());
	let listed = book.ok("account", "list", json!({"entityId": book.eid()})).await;
	assert!(ids(&listed).contains(&zero.id.to_string()));
	let reopened = book.ok("account", "reopen", json!({"accountId": zero.id.to_string()})).await;
	assert!(reopened["closedAt"].is_null());
	let funded = created(&book, json!({"name": "Funded", "openingBalanceMinor": 500})).await;
	expect_code(book.call("account", "close", json!({"accountId": funded.id.to_string()})).await, VALIDATION);
	assert!(book.reload(funded.id).await.closed_at.is_none());
}

#[tokio::test]
async fn a_closed_valuation_account_rejects_valuation_writes() {
	let book = Book::new().await;
	let property = created(&book, json!({"name": "House", "kind": "property", "openingBalanceMinor": 0})).await;
	let id = property.id.to_string();
	book.ok("account", "close", json!({"accountId": id})).await;
	expect_code(
		book.call("account", "setValuation", json!({"accountId": id, "valuationDate": iso(book.day(-1)), "valueMinor": 1000})).await,
		VALIDATION,
	);
	let valuation = valuations(&book, &property).await[0].clone();
	expect_code(book.call("account", "deleteValuation", json!({"valuationId": s(&valuation, "id")})).await, VALIDATION);
	book.ok("account", "reopen", json!({"accountId": id})).await;
	let saved = book
		.ok("account", "setValuation", json!({"accountId": id, "valuationDate": iso(book.day(0)), "valueMinor": 1000}))
		.await;
	assert_eq!(n(&saved, "valueMinor"), 1000);
	assert_eq!(book.reload(property.id).await.balance_minor, 1000);
}

// ---- valuations ----

#[tokio::test]
async fn keeps_the_latest_date_as_the_cache_not_the_latest_insert() {
	let book = Book::new().await;
	let property = created(&book, json!({"name": "House", "kind": "property"})).await;
	let id = property.id.to_string();
	for (offset, value) in [(-5, 100), (-1, 300), (-3, 200)] {
		book.ok("account", "setValuation", json!({"accountId": id, "valuationDate": iso(book.day(offset)), "valueMinor": value}))
			.await;
	}
	assert_eq!(book.reload(property.id).await.balance_minor, 300);
	let values = valuations(&book, &property).await;
	let dates: Vec<String> = values.as_array().unwrap().iter().map(|v| s(v, "valuationDate")).collect();
	assert_eq!(dates, [iso(book.day(-1)), iso(book.day(-3)), iso(book.day(-5))]);
	book.ok("account", "setValuation", json!({"accountId": id, "valuationDate": iso(book.day(-1)), "valueMinor": 350}))
		.await;
	assert_eq!(book.reload(property.id).await.balance_minor, 350);
	book.ok("account", "deleteValuation", json!({"valuationId": s(&values[0], "id")})).await;
	assert_eq!(book.reload(property.id).await.balance_minor, 200);
	for value in valuations(&book, &property).await.as_array().unwrap() {
		book.ok("account", "deleteValuation", json!({"valuationId": s(value, "id")})).await;
	}
	assert_eq!(book.reload(property.id).await.balance_minor, 0);
}

#[tokio::test]
async fn rejects_invalid_dates_amounts_sources_and_owners() {
	let book = Book::new().await;
	let checking = created(&book, json!({})).await;
	let set = |account: &Account, date: String, value: i64| {
		json!({"accountId": account.id.to_string(), "valuationDate": date, "valueMinor": value})
	};
	expect_code(book.call("account", "setValuation", set(&checking, iso(book.day(0)), 100)).await, VALIDATION);
	let property = created(&book, json!({"name": "House", "kind": "property"})).await;
	expect_code(book.call("account", "setValuation", set(&property, iso(book.day(1)), 100)).await, VALIDATION);
	expect_code(
		book.call("account", "setValuation", set(&property, "2026-01-01T08:00:00.000Z".into(), 100)).await,
		VALIDATION,
	);
	expect_code(
		book.call("account", "setValuation", set(&property, iso(book.day(-1)), MAX_SAFE_MINOR + 1)).await,
		VALIDATION,
	);
	let mut args = set(&property, iso(book.day(-1)), 100);
	args["note"] = json!("  survey  ");
	let saved = book.ok("account", "setValuation", args).await;
	assert_eq!(s(&saved, "note"), "survey");
	let stranger = book.stranger().await;
	expect_code(call(&book.state, stranger, "account", "setValuation", set(&property, iso(book.day(-1)), 100)).await, NOT_FOUND);
	expect_code(
		call(&book.state, stranger, "account", "deleteValuation", json!({"valuationId": s(&saved, "id")})).await,
		NOT_FOUND,
	);
}

// ---- delete ----

#[tokio::test]
async fn removes_the_account_its_transactions_and_its_valuations() {
	let book = Book::new().await;
	let checking = created(&book, json!({"openingBalanceMinor": 1000})).await;
	let property = created(&book, json!({"name": "House", "kind": "property", "openingBalanceMinor": 5000})).await;
	book.ok("account", "delete", json!({"accountId": checking.id.to_string()})).await;
	book.ok("account", "delete", json!({"accountId": property.id.to_string()})).await;
	assert_eq!(account_count(&book).await, 0);
	assert!(transactions_of(&book, &checking).await.is_empty());
	let left = AccountValuation::query()
		.filter(|v| v.account_id.eq(property.id))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(left, 0);
}

/// Seeds a 400 transfer `from` → `to` and returns both legs and the link.
async fn seed_transfer(book: &Book, from: &Account, to: &Account) -> (Transaction, Transaction, Transfer) {
	let out = book.write(from, book.day(0), -400, &[]).await;
	let incoming = book.write(to, book.day(0), 400, &[]).await;
	let link = book.link_transfer(&out, &incoming).await;
	(out, incoming, link)
}

async fn exists_tx(book: &Book, id: Id<Transaction>) -> bool {
	Transaction::query().filter(|t| t.id.eq(id)).exists(&book.state.db).await.unwrap()
}

#[tokio::test]
async fn reverses_a_surviving_transfer_peer_through_the_writer() {
	let book = Book::new().await;
	let from = created(&book, json!({"name": "From"})).await;
	let to = created(&book, json!({"name": "To", "openingBalanceMinor": 1000})).await;
	let (out, incoming, link) = seed_transfer(&book, &from, &to).await;
	assert_eq!(book.reload(to.id).await.balance_minor, 1400);
	book.ok("account", "delete", json!({"accountId": from.id.to_string()})).await;
	assert!(!Account::query().filter(|a| a.id.eq(from.id)).exists(&book.state.db).await.unwrap());
	assert_eq!(book.reload(to.id).await.balance_minor, 1000);
	assert!(!exists_tx(&book, out.id).await);
	assert!(!exists_tx(&book, incoming.id).await);
	assert!(!Transfer::query().filter(|t| t.id.eq(link.id)).exists(&book.state.db).await.unwrap());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn journal_lines_on_its_ledger_account_protect_it() {
	let book = Book::new().await;
	let ledger_entity = book.add_entity(|e| e.accounting_mode = "ledger".into()).await;
	let account = book
		.ok("account", "create", json!({"entityId": ledger_entity.id.to_string(), "name": "Bank", "kind": "checking", "currencyCode": "GBP"}))
		.await;
	let ledger_id = account["ledgerAccountId"].as_str().expect("linked ledger account").to_owned();
	let journal = NewJournal {
		entity_id: ledger_entity.id,
		date: book.day(0),
		reference: String::new(),
		narration: None,
		status: "draft".into(),
		source: "manual".into(),
		source_transaction_id: None,
		source_revision: None,
		posted_at: None,
		posted_by: None,
		reversal_of_journal_id: None,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	NewJournalLine {
		journal_id: journal.id,
		ledger_account_id: Id::from_uuid(ledger_id.parse().unwrap()),
		description: None,
		line_number: 0,
		debit_minor: 100,
		credit_minor: 0,
		currency_code: "GBP".into(),
		base_debit_minor: 100,
		base_credit_minor: 0,
		fx_rate: "1".into(),
		fx_rate_date: book.day(0),
		fx_rate_source: "identity".into(),
		tax_code: None,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let id = s(&account, "id");
	expect_code(book.call("account", "delete", json!({"accountId": id})).await, VALIDATION);
	assert_eq!(account_count_in(&book, &ledger_entity).await, 1);
	JournalLine::query().filter(|l| l.journal_id.eq(journal.id)).delete(&book.state.db).await.unwrap();
	Journal::query().filter(|j| j.id.eq(journal.id)).delete(&book.state.db).await.unwrap();
	book.ok("account", "delete", json!({"accountId": id})).await;
	assert_eq!(account_count_in(&book, &ledger_entity).await, 0);
}

async fn account_count_in(book: &Book, entity: &Entity) -> usize {
	Account::query().filter(|a| a.entity_id.eq(entity.id)).all(&book.state.db).await.unwrap().len()
}

/// The old notifications test checked realtime events publish only after
/// commit. Native has no realtime channel (see the report), so this keeps
/// the half that still applies: every failed write leaves nothing behind.
#[tokio::test]
async fn publishes_only_after_the_commit_and_never_on_rollback() {
	let book = Book::new().await;
	let account = created(&book, json!({"openingBalanceMinor": 1000})).await;
	assert_eq!(account.balance_minor, 1000);
	expect_code(
		create(&book, json!({"name": "Euro", "currencyCode": "EUR", "openingBalanceMinor": 1000, "openingDate": iso(book.day(-2))})).await,
		FX_UNAVAILABLE,
	);
	assert_eq!(account_count(&book).await, 1);
	let loan = created(&book, json!({"name": "Loan", "kind": "mortgage"})).await;
	expect_code(book.call("account", "update", json!({"accountId": loan.id.to_string(), "onBudget": true})).await, VALIDATION);
	assert!(!book.reload(loan.id).await.on_budget);
	let property = created(&book, json!({"name": "House", "kind": "property"})).await;
	expect_code(
		book.call("account", "setValuation", json!({"accountId": property.id.to_string(), "valuationDate": iso(book.day(1)), "valueMinor": 5000})).await,
		VALIDATION,
	);
	assert_eq!(book.reload(property.id).await.balance_minor, 0);
}

// ---- account deletion lock order (account_delete_concurrency_test) ----
//
// The earlier tests held Postgres row locks with a helper session to force
// each interleaving. SQLite runs one writer at a time, so here both writes
// start together and the database orders them; every test checks the same
// end state: no deadlock, no orphan transfer, consistent balances. The
// register-side writes (deleting or editing a leg) are the minimal direct
// equivalents, since the register workstream owns that writer.

/// Deletes a transfer leg and its peer the way the register writer does.
async fn delete_transfer_leg(book: &Book, leg: Id<Transaction>) -> Result<(), ApiError> {
	book.state
		.db
		.transaction(async |tx| {
			let Some(row) = Transaction::query().filter(|t| t.id.eq(leg)).first(tx).await? else {
				return Err(ApiError::not_found("Transaction not found"));
			};
			let link = Transfer::query()
				.filter(|t| t.from_transaction_id.eq(leg) | t.to_transaction_id.eq(leg))
				.first(tx)
				.await?;
			let mut legs = vec![row];
			if let Some(link) = link {
				let peer = if link.from_transaction_id == leg { link.to_transaction_id } else { link.from_transaction_id };
				if let Some(peer) = Transaction::query().filter(|t| t.id.eq(peer)).first(tx).await? {
					legs.push(peer);
				}
			}
			for leg in legs {
				super::super::writer::move_balance(tx, leg.account_id, -leg.amount_minor).await?;
				leg.destroy(tx).await?;
			}
			Ok(())
		})
		.await
}

/// Edits a transaction's memo the way the register writer does.
async fn edit_memo(book: &Book, id: Id<Transaction>) -> Result<(), ApiError> {
	book.state
		.db
		.transaction(async |tx| {
			let Some(mut row) = Transaction::query().filter(|t| t.id.eq(id)).first(tx).await? else {
				return Err(ApiError::not_found("Transaction not found"));
			};
			row.memo = Some("edited while the account deletes".into());
			row.revision += 1;
			row.save(tx).await?;
			Ok(())
		})
		.await
}

async fn delete_account(book: &Book, id: Id<Account>) -> Result<Value, ApiError> {
	book.call("account", "delete", json!({"accountId": id.to_string()})).await
}

async fn expect_no_orphan_transfer(book: &Book) {
	for link in Transfer::query().all(&book.state.db).await.unwrap() {
		assert!(exists_tx(book, link.from_transaction_id).await && exists_tx(book, link.to_transaction_id).await);
	}
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_two_linked_accounts_are_deleted_in_either_order_then_both_go_without_orphan_legs() {
	let book = Book::new().await;
	let from = book.add_account(|a| a.name = "From".into()).await;
	let to = book.add_account(|a| a.name = "To".into()).await;
	seed_transfer(&book, &from, &to).await;
	let (first, second) = tokio::join!(delete_account(&book, from.id), delete_account(&book, to.id));
	first.expect("the first delete commits");
	second.expect("the second delete commits");
	assert_eq!(account_count(&book).await, 0);
	expect_no_orphan_transfer(&book).await;
}

#[tokio::test]
async fn when_an_account_delete_and_a_transfer_leg_delete_run_in_either_order_then_no_leg_survives_alone() {
	let book = Book::new().await;
	let from = book.add_account(|a| a.name = "From".into()).await;
	let to = book.add_account(|a| a.name = "To".into()).await;
	let (out, _, _) = seed_transfer(&book, &from, &to).await;
	let (leg, account) = tokio::join!(delete_transfer_leg(&book, out.id), delete_account(&book, to.id));
	leg.expect("the writer delete reached the leg first");
	account.expect("the account still exists, so its delete must succeed");
	assert!(!Account::query().filter(|a| a.id.eq(to.id)).exists(&book.state.db).await.unwrap());
	expect_no_orphan_transfer(&book).await;
}

#[tokio::test]
async fn when_an_account_delete_and_a_transaction_edit_run_in_either_order_then_balances_stay_consistent() {
	let book = Book::new().await;
	let from = book.add_account(|a| a.name = "From".into()).await;
	let to = book.add_account(|a| a.name = "To".into()).await;
	seed_transfer(&book, &from, &to).await;
	let ordinary = book.write(&from, book.day(0), -100, &[]).await;
	let (deleted, edited) = tokio::join!(delete_account(&book, from.id), edit_memo(&book, ordinary.id));
	deleted.expect("the account delete must commit");
	if let Err(error) = edited {
		assert_eq!(error.code, NOT_FOUND, "the edit either wins or finds its transaction deleted");
	}
	assert!(!Account::query().filter(|a| a.id.eq(from.id)).exists(&book.state.db).await.unwrap());
	expect_no_orphan_transfer(&book).await;
}

#[tokio::test]
async fn when_an_account_delete_and_a_transfer_edit_run_in_either_order_then_no_leg_survives_alone() {
	let book = Book::new().await;
	let from = book.add_account(|a| a.name = "From".into()).await;
	let to = book.add_account(|a| a.name = "To".into()).await;
	let (_, incoming, _) = seed_transfer(&book, &from, &to).await;
	let (deleted, edited) = tokio::join!(delete_account(&book, to.id), edit_memo(&book, incoming.id));
	deleted.expect("the account delete must commit");
	if let Err(error) = edited {
		assert_eq!(error.code, NOT_FOUND, "the edit either wins or finds its transaction deleted");
	}
	assert!(!Account::query().filter(|a| a.id.eq(to.id)).exists(&book.state.db).await.unwrap());
	expect_no_orphan_transfer(&book).await;
}

#[tokio::test]
async fn when_a_transfer_commits_before_an_account_delete_then_the_delete_removes_both_legs_cleanly() {
	// The earlier server let the transfer commit between the delete's
	// discovery and its re-read and then failed the delete. Native deletes
	// re-read every transfer inside their own transaction, so whichever
	// order SQLite picks, the outcome is clean: either the transfer lands
	// first and the delete removes both legs, or the delete lands first and
	// the transfer finds its account gone.
	let book = Book::new().await;
	let target = book.add_account(|a| a.name = "Target".into()).await;
	let peer = book.add_account(|a| a.name = "Peer".into()).await;
	let entity = book.entity.clone();
	let transfer = book.state.db.transaction(async |tx| {
		let draft = |amount: i64| super::super::writer::Draft {
			date: book.day(0),
			amount_minor: amount,
			kind: "standard",
			payee_id: None,
			description: String::new(),
			memo: None,
			external_id: None,
			recurring_id: None,
			lines: Vec::new(),
		};
		let source = Account::query().filter(|a| a.id.eq(target.id)).first(tx).await?;
		let Some(source) = source else {
			return Err(ApiError::not_found("Account not found"));
		};
		let out = super::super::writer::insert(tx, &entity, &source, draft(-400)).await?;
		let incoming = super::super::writer::insert(tx, &entity, &peer, draft(400)).await?;
		openbudget_db::NewTransfer {
			from_transaction_id: out.id,
			to_transaction_id: incoming.id,
		}
		.insert(tx)
		.await?;
		Ok::<_, ApiError>(())
	});
	let (created, deleted) = tokio::join!(transfer, delete_account(&book, target.id));
	deleted.expect("the delete commits");
	if let Err(error) = created {
		assert_eq!(error.code, NOT_FOUND, "the transfer either lands first or finds its account gone");
	}
	assert_eq!(book.reload(peer.id).await.balance_minor, 0);
	expect_no_orphan_transfer(&book).await;
}
