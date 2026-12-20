//! Port of `tax_universal_categories_test.dart`.
//!
//! The earlier tests also checked that the transaction writer accepts and
//! refuses universal codes; the native writer belongs to the register, so
//! here the same catalogue rule is pinned through `setLineTax`, which shares
//! it.

use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::universal::universal_categories_for;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::code;
use super::date;
use super::line_with;

async fn kenya() -> (Book, openbudget_db::Entity) {
	let book = Book::new().await;
	let kenya = book.add_entity(Spec::kenya()).await;
	(book, kenya)
}

async fn code_line(
	book: &Book,
	line: &openbudget_db::TransactionLine,
	code: &str,
) -> super::Result<Value> {
	book.call(
		"setLineTax",
		json!({"transactionLineId": line.id.to_string(), "taxCategoryCode": code}),
	)
	.await
}

#[tokio::test]
async fn kenyan_lines_accept_universal_codes() {
	let (book, kenya) = kenya().await;
	let account = book.account(&kenya, "KES").await;
	let target = book.plain(&account).await;
	let view = code_line(&book, &target, "universal.income.employment")
		.await
		.unwrap();
	assert_eq!(
		view["lines"][0]["taxCategoryCode"],
		"universal.income.employment"
	);
}

#[tokio::test]
async fn a_kenyan_envelope_default_needs_a_pack_profile_through_the_tax_rpc() {
	let (book, kenya) = kenya().await;
	let envelope = book.envelope(&kenya, "Other").await;
	let updated = book
		.call(
			"setEnvelopeTaxCategory",
			json!({"envelopeId": envelope.id.to_string(), "code": "universal.income.other"}),
		)
		.await;
	// The envelope default needs a profile; Kenya has no pack to hold one.
	assert_eq!(code(updated), "ValidationException");
}

#[tokio::test]
async fn the_kenyan_category_list_is_the_universal_catalogue() {
	let (book, kenya) = kenya().await;
	let list = book
		.call("listCategories", json!({"entityId": kenya.id.to_string()}))
		.await
		.unwrap();
	let codes = list
		.as_array()
		.unwrap()
		.iter()
		.map(|c| c["code"].as_str().unwrap().to_owned())
		.collect::<Vec<_>>();
	let expected = universal_categories_for(EntityKind::Individual)
		.iter()
		.map(|c| c.code.to_owned())
		.collect::<Vec<_>>();
	assert_eq!(codes, expected);
	assert!(codes.contains(&"universal.income.employment".to_owned()));
	assert!(!codes.contains(&"gb.ind.employment".to_owned()));
}

#[tokio::test]
async fn a_universal_code_outside_individual_books_is_rejected() {
	let (book, kenya) = kenya().await;
	let account = book.account(&kenya, "KES").await;
	let target = book.plain(&account).await;
	assert_eq!(
		code(code_line(&book, &target, "universal.expense.software").await),
		"ValidationException"
	);
}

#[tokio::test]
async fn an_unknown_universal_code_is_rejected() {
	let (book, kenya) = kenya().await;
	let account = book.account(&kenya, "KES").await;
	let target = book.plain(&account).await;
	assert_eq!(
		code(code_line(&book, &target, "universal.income.unknown").await),
		"ValidationException"
	);
}

#[tokio::test]
async fn a_pack_code_is_rejected_without_a_pack() {
	let (book, kenya) = kenya().await;
	let account = book.account(&kenya, "KES").await;
	let target = book.plain(&account).await;
	assert_eq!(
		code(code_line(&book, &target, "gb.ind.employment").await),
		"ValidationException"
	);
}

#[tokio::test]
async fn the_kenyan_report_still_declines() {
	let (book, kenya) = kenya().await;
	let account = book.account(&kenya, "KES").await;
	book.coded(&account, 250000, "universal.income.employment")
		.await;
	let result = book
		.call(
			"getReport",
			json!({"entityId": kenya.id.to_string(), "startYear": 2026}),
		)
		.await;
	assert_eq!(code(result), "ValidationException");
}

async fn sole_trader() -> Book {
	let book = Book::with(Spec::kind(EntityKind::SoleTrader)).await;
	book.save_profile(&book.entity).await.unwrap();
	book
}

#[tokio::test]
async fn a_mapped_universal_code_lands_under_its_gb_code() {
	let book = sole_trader().await;
	let account = book.account(&book.entity, "GBP").await;
	book.coded_on(
		&account,
		date(2026, 6, 10),
		-50000,
		"universal.expense.software",
	)
	.await;
	let report = book
		.call(
			"getReport",
			json!({"entityId": book.entity.id.to_string(), "startYear": 2026}),
		)
		.await
		.unwrap();
	let office = line_with(&report, "gb.se.phone_office").unwrap();
	assert_eq!(office["amountMinor"], 50000);
	assert_eq!(office["entryCount"], 1);
	assert_eq!(report["uncategorizedCount"], 0);
	assert!(
		!report["assumptions"]
			.as_array()
			.unwrap()
			.iter()
			.any(|a| a.as_str().unwrap().contains("Caveat"))
	);
}

#[tokio::test]
async fn an_unmapped_universal_code_counts_as_uncategorised_with_a_caveat() {
	let book = sole_trader().await;
	let account = book.account(&book.entity, "GBP").await;
	book.coded_on(
		&account,
		date(2026, 6, 10),
		-30000,
		"universal.expense.meals",
	)
	.await;
	let report = book
		.call(
			"getReport",
			json!({"entityId": book.entity.id.to_string(), "startYear": 2026}),
		)
		.await
		.unwrap();
	assert!(line_with(&report, "gb.se.phone_office").is_none());
	assert_eq!(report["uncategorizedCount"], 1);
	assert_eq!(
		report["assumptions"]
			.as_array()
			.unwrap()
			.iter()
			.filter(|a| a.as_str().unwrap().contains("Caveat"))
			.count(),
		1
	);
}
