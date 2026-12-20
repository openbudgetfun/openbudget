//! Port of `tax_line_coding_test.dart`, plus the envelope default.

use openbudget_db::AuditEvent;
use openbudget_db::Envelope;
use openbudget_db::NewLedgerPeriodLock;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::code;
use super::date;
use super::line;
use super::message;

async fn set_line(book: &Book, line: &TransactionLine, args: Value) -> super::Result<Value> {
	let mut args = args;
	args["transactionLineId"] = json!(line.id.to_string());
	book.call("setLineTax", args).await
}

fn only_line(view: &Value) -> &Value {
	let lines = view["lines"].as_array().unwrap();
	assert_eq!(lines.len(), 1);
	&lines[0]
}

async fn profiled() -> Book {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	book
}

#[tokio::test]
async fn code_business_use_and_sales_tax_are_stored_exactly() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	let view = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment", "businessUsePercent": 50, "salesTaxMinor": -2000}),
	)
	.await
	.unwrap();
	let coded = only_line(&view);
	assert_eq!(coded["taxCategoryCode"], "gb.ind.employment");
	assert_eq!(coded["businessUsePercent"], 50);
	assert_eq!(coded["salesTaxMinor"], -2000);
	assert_eq!(coded["id"], json!(target.id.to_string()));
	assert_eq!(view["transaction"]["amountMinor"], -10000);
	assert_eq!(view["accountCurrencyCode"], "GBP");
}

#[tokio::test]
async fn null_fields_leave_the_others_unchanged() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment", "businessUsePercent": 50, "salesTaxMinor": -2000}),
	)
	.await
	.unwrap();
	let view = set_line(&book, &target, json!({})).await.unwrap();
	let coded = only_line(&view);
	assert_eq!(coded["taxCategoryCode"], "gb.ind.employment");
	assert_eq!(coded["businessUsePercent"], 50);
	assert_eq!(coded["salesTaxMinor"], -2000);
}

#[tokio::test]
async fn the_clear_flag_clears_only_the_category() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment", "businessUsePercent": 50, "salesTaxMinor": -2000}),
	)
	.await
	.unwrap();
	let view = set_line(&book, &target, json!({"clearTaxCategoryCode": true}))
		.await
		.unwrap();
	let coded = only_line(&view);
	assert_eq!(coded["taxCategoryCode"], Value::Null);
	assert_eq!(coded["businessUsePercent"], 50);
	assert_eq!(coded["salesTaxMinor"], -2000);
}

#[tokio::test]
async fn a_code_and_the_clear_flag_together_are_rejected() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	let result = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment", "clearTaxCategoryCode": true}),
	)
	.await;
	assert_eq!(code(result), "ValidationException");
}

#[tokio::test]
async fn business_use_outside_0_to_100_is_rejected_without_a_write() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	for value in [-1, 101] {
		let result = set_line(
			&book,
			&target,
			json!({"taxCategoryCode": "gb.ind.employment", "businessUsePercent": value}),
		)
		.await;
		assert_eq!(code(result), "ValidationException", "{value}");
	}
	assert_eq!(book.stored_line(target.id).await.tax_category_code, None);
}

#[tokio::test]
async fn sales_tax_outside_the_line_sign_and_size_is_rejected() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	for value in [2000, -10001] {
		let result = set_line(&book, &target, json!({"salesTaxMinor": value})).await;
		assert_eq!(code(result), "ValidationException", "{value}");
	}
	assert_eq!(book.stored_line(target.id).await.sales_tax_minor, None);
}

#[tokio::test]
async fn an_unknown_or_foreign_kind_code_is_rejected() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	for bad in ["gb.unknown", "gb.co.turnover"] {
		let result = set_line(&book, &target, json!({"taxCategoryCode": bad})).await;
		assert_eq!(code(result), "ValidationException", "{bad}");
	}
	assert_eq!(book.stored_line(target.id).await.tax_category_code, None);
}

#[tokio::test]
async fn coding_one_of_several_lines_preserves_every_other_fact() {
	let book = profiled().await;
	let account = book.named_account(&book.entity, "US checking", "USD").await;
	let first = book.envelope(&book.entity, "First").await;
	let second = book.envelope(&book.entity, "Second").await;
	let third = book.envelope(&book.entity, "Third").await;
	let (header, before) = book
		.txn(
			&account,
			date(2026, 6, 15),
			"Three lines",
			-30000,
			vec![
				line(-10000)
					.envelope(&first)
					.code("gb.ind.employment")
					.business(25)
					.sales(-1000)
					.memo("first"),
				line(-12000)
					.envelope(&second)
					.code("gb.ind.self_employment")
					.business(50)
					.sales(-2000)
					.memo("second"),
				line(-8000)
					.envelope(&third)
					.code("gb.ind.property")
					.memo("third"),
			],
		)
		.await;
	let view = set_line(
		&book,
		&before[1],
		json!({"taxCategoryCode": "gb.ind.tax_paid", "businessUsePercent": 75, "salesTaxMinor": -3000}),
	)
	.await
	.unwrap();
	let after = view["lines"].as_array().unwrap();
	assert_eq!(after.len(), 3);
	let header_view = &view["transaction"];
	assert_eq!(header_view["amountMinor"], header.amount_minor);
	assert_eq!(header_view["baseAmountMinor"], header.base_amount_minor);
	assert_eq!(header_view["fxRate"], json!(header.fx_rate));
	assert_eq!(header_view["description"], "Three lines");
	assert_eq!(header_view["accountId"], json!(account.id.to_string()));
	for index in [0, 2] {
		let was = &before[index];
		let now = &after[index];
		assert_eq!(now["id"], json!(was.id.to_string()));
		assert_eq!(now["amountMinor"], was.amount_minor);
		assert_eq!(now["baseAmountMinor"], was.base_amount_minor);
		assert_eq!(
			now["envelopeId"],
			json!(was.envelope_id.map(|id| id.to_string()))
		);
		assert_eq!(now["taxCategoryCode"], json!(was.tax_category_code));
		assert_eq!(now["businessUsePercent"], json!(was.business_use_percent));
		assert_eq!(now["salesTaxMinor"], json!(was.sales_tax_minor));
		assert_eq!(now["memo"], json!(was.memo));
	}
	assert_eq!(after[1]["id"], json!(before[1].id.to_string()));
	assert_eq!(after[1]["taxCategoryCode"], "gb.ind.tax_paid");
	assert_eq!(after[1]["businessUsePercent"], 75);
	assert_eq!(after[1]["salesTaxMinor"], -3000);
	let stored = TransactionLine::query()
		.filter(|l| l.transaction_id.eq(header.id))
		.all(&book.state.db)
		.await
		.unwrap();
	assert_eq!(stored.len(), 3);
	let account_after = openbudget_db::Account::query()
		.filter(|a| a.id.eq(account.id))
		.one(&book.state.db)
		.await
		.unwrap();
	assert_eq!(account_after.balance_minor, account.balance_minor);
}

#[tokio::test]
async fn a_reconciled_transaction_stays_untouched() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	let mut header = Transaction::query()
		.filter(|t| t.id.eq(target.transaction_id))
		.one(&book.state.db)
		.await
		.unwrap();
	header.status = "reconciled".into();
	header.save(&book.state.db).await.unwrap();
	let result = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment"}),
	)
	.await;
	assert_eq!(code(result), "ValidationException");
	assert_eq!(book.stored_line(target.id).await.tax_category_code, None);
}

#[tokio::test]
async fn a_period_locked_date_stays_untouched() {
	let book = Book::with(Spec {
		ledger: true,
		..Spec::default()
	})
	.await;
	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	NewLedgerPeriodLock {
		entity_id: book.entity.id,
		lock_date: super::at(2026, 6, 30),
		set_by: book.user,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let result = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment"}),
	)
	.await;
	assert_eq!(code(result), "ValidationException");
	assert_eq!(book.stored_line(target.id).await.tax_category_code, None);
}

#[tokio::test]
async fn a_transfer_leg_is_rejected_and_keeps_its_history() {
	let book = profiled().await;
	let from = book.named_account(&book.entity, "From", "GBP").await;
	let to = book.named_account(&book.entity, "To", "GBP").await;
	let [out, _] = book.transfer(&from, &to, date(2026, 6, 15), 5000).await;
	let result = set_line(&book, &out, json!({"taxCategoryCode": "gb.ind.employment"})).await;
	assert!(message(result).contains("transfer leg"));
	assert_eq!(book.stored_line(out.id).await.tax_category_code, None);
}

#[tokio::test]
async fn an_archived_entity_rejects_the_write() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	book.edit(&book.entity, |e| e.archived_at = Some(super::frozen()))
		.await;
	let result = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment"}),
	)
	.await;
	assert_eq!(code(result), "ValidationException");
}

#[tokio::test]
async fn another_owners_line_cannot_be_inspected_or_edited() {
	let book = profiled().await;
	let (stranger, theirs) = book.stranger(Spec::default()).await;
	book.call_as(
		stranger,
		"saveProfile",
		json!({"entityId": theirs.id.to_string(), "jurisdiction": "GB", "entityKind": "individual", "profileJson": "{}"}),
	)
	.await
	.unwrap();
	let account = book.account(&theirs, "GBP").await;
	let target = book.plain(&account).await;
	let result = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment"}),
	)
	.await;
	assert_eq!(code(result), "ForbiddenException");
	assert_eq!(book.stored_line(target.id).await.tax_category_code, None);
	// The owner can code the same line.
	let mine = book
		.call_as(
			stranger,
			"setLineTax",
			json!({"transactionLineId": target.id.to_string(), "taxCategoryCode": "gb.ind.employment"}),
		)
		.await
		.unwrap();
	assert_eq!(only_line(&mine)["taxCategoryCode"], "gb.ind.employment");
}

#[tokio::test]
async fn an_unknown_line_is_not_found() {
	let book = profiled().await;
	let result = book
		.call(
			"setLineTax",
			json!({"transactionLineId": uuid::Uuid::new_v4().to_string(), "taxCategoryCode": "gb.ind.employment"}),
		)
		.await;
	assert_eq!(code(result), "NotFoundException");
}

#[tokio::test]
async fn ledger_books_bump_the_revision_and_write_the_audit() {
	let book = Book::with(Spec {
		ledger: true,
		..Spec::default()
	})
	.await;
	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "GBP").await;
	let target = book.coded(&account, -10000, "gb.ind.employment").await;
	let view = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.self_employment"}),
	)
	.await
	.unwrap();
	assert_eq!(view["transaction"]["revision"], 1);
	let audits = AuditEvent::query()
		.filter(|a| a.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.unwrap();
	assert_eq!(audits.len(), 1);
	assert_eq!(audits[0].action, "transactionEdited");
	let payload: Value = serde_json::from_str(&audits[0].payload_json).unwrap();
	let lines = payload["before"]["lines"].as_array().unwrap();
	assert_eq!(lines.len(), 1);
	assert_eq!(lines[0]["taxCategoryCode"], "gb.ind.employment");
}

#[tokio::test]
async fn an_unchanged_line_writes_nothing() {
	let book = Book::with(Spec {
		ledger: true,
		..Spec::default()
	})
	.await;
	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "GBP").await;
	let target = book.coded(&account, -10000, "gb.ind.employment").await;
	let view = set_line(
		&book,
		&target,
		json!({"taxCategoryCode": "gb.ind.employment"}),
	)
	.await
	.unwrap();
	assert_eq!(view["transaction"]["revision"], 0);
	let audits = AuditEvent::query()
		.filter(|a| a.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.unwrap();
	assert!(audits.is_empty());
}

#[tokio::test]
async fn an_envelope_default_is_stored_and_cleared() {
	let book = profiled().await;
	let envelope = book.envelope(&book.entity, "Salary").await;
	let set = book
		.call(
			"setEnvelopeTaxCategory",
			json!({"envelopeId": envelope.id.to_string(), "code": "gb.ind.employment"}),
		)
		.await
		.unwrap();
	assert_eq!(set["taxCategoryCode"], "gb.ind.employment");
	let cleared = book
		.call(
			"setEnvelopeTaxCategory",
			json!({"envelopeId": envelope.id.to_string()}),
		)
		.await
		.unwrap();
	assert_eq!(cleared["taxCategoryCode"], Value::Null);
	let stored = Envelope::query()
		.filter(|e| e.id.eq(envelope.id))
		.one(&book.state.db)
		.await
		.unwrap();
	assert_eq!(stored.tax_category_code, None);
}

#[tokio::test]
async fn another_owners_envelope_cannot_be_coded() {
	let book = profiled().await;
	let (_, theirs) = book.stranger(Spec::default()).await;
	let envelope = book.envelope(&theirs, "Theirs").await;
	let result = book
		.call(
			"setEnvelopeTaxCategory",
			json!({"envelopeId": envelope.id.to_string(), "code": "gb.ind.employment"}),
		)
		.await;
	assert_eq!(code(result), "ForbiddenException");
	let stored = Envelope::query()
		.filter(|e| e.id.eq(envelope.id))
		.one(&book.state.db)
		.await
		.unwrap();
	assert_eq!(stored.tax_category_code, None);
}
