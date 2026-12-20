//! Port of `tax_summary_test.dart`.

use openbudget_core::tax::countries::country;
use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_db::NewWallet;
use openbudget_db::NewWalletTransaction;
use openbudget_db::Wallet;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::at;
use super::code;
use super::date;
use super::day;
use super::line;

async fn summary(
	book: &Book,
	entity: &openbudget_db::Entity,
	start_year: Option<i32>,
) -> super::Result<Value> {
	let mut args = json!({"entityId": entity.id.to_string()});
	if let Some(year) = start_year {
		args["startYear"] = json!(year);
	}
	book.call("getSummary", args).await
}

fn list(view: &Value, key: &str) -> Vec<Value> {
	view[key].as_array().unwrap().clone()
}

#[tokio::test]
async fn a_kenyan_header_describes_the_universal_year_and_rules() {
	let book = Book::new().await;
	let kenya = book.add_entity(Spec::kenya()).await;
	let view = summary(&book, &kenya, None).await.unwrap();
	assert_eq!(view["entityId"], json!(kenya.id.to_string()));
	assert_eq!(view["entityKind"], "individual");
	assert_eq!(view["countryCode"], "KE");
	assert_eq!(view["currencyCode"], "KES");
	assert_eq!(view["isUniversal"], true);
	assert_eq!(view["startYear"], 2026);
	assert_eq!(view["yearLabel"], "2026");
	assert_eq!(view["yearStart"], json!(day(2026, 1, 1)));
	assert_eq!(view["yearEnd"], json!(day(2027, 1, 1)));
	assert_eq!(view["rulesVersion"], Value::Null);
	assert_eq!(
		view["rulesVerifiedOn"],
		json!(
			super::super::midnight(country("KE").unwrap().verified_on_date().unwrap()).to_rfc3339()
		)
	);
	assert_eq!(view["disclaimerKey"], "taxSummaryDisclaimer");
	assert_eq!(view["generatedAt"], json!(at(2026, 11, 11).to_rfc3339()));
}

#[tokio::test]
async fn kenyan_totals_group_by_category_and_leave_out_of_scope_lines_out() {
	let book = Book::new().await;
	let kenya = book.add_entity(Spec::kenya()).await;
	let account = book.account(&kenya, "KES").await;
	book.coded_on(
		&account,
		date(2026, 3, 15),
		250000,
		"universal.income.employment",
	)
	.await;
	book.coded_on(
		&account,
		date(2026, 7, 1),
		50500,
		"universal.income.interest",
	)
	.await;
	book.coded_on(
		&account,
		date(2026, 4, 2),
		-30000,
		"universal.relief.pension",
	)
	.await;
	book.coded_on(
		&account,
		date(2026, 4, 2),
		-40000,
		"universal.tax.income_tax_withheld",
	)
	.await;
	book.coded_on(
		&account,
		date(2026, 5, 5),
		10000,
		"universal.out_of_scope.gifts_received",
	)
	.await;
	book.txn(&account, date(2026, 5, 6), "Uncoded", 9999, vec![])
		.await;
	let view = summary(&book, &kenya, Some(2026)).await.unwrap();
	assert_eq!(view["totalIncomeMinor"], 300500);
	let income = list(&view, "incomeTotals");
	assert_eq!(income.len(), 2);
	assert_eq!(income[0]["categoryCode"], "universal.income.employment");
	assert_eq!(income[0]["totalMinor"], 250000);
	assert_eq!(income[0]["entryCount"], 1);
	assert_eq!(income[1]["categoryCode"], "universal.income.interest");
	assert_eq!(income[1]["totalMinor"], 50500);
	assert_eq!(view["totalReliefMinor"], 30000);
	assert_eq!(
		list(&view, "reliefTotals")[0]["categoryCode"],
		"universal.relief.pension"
	);
	assert_eq!(view["totalTaxPaidMinor"], 40000);
	assert_eq!(
		list(&view, "taxPaidTotals")[0]["categoryCode"],
		"universal.tax.income_tax_withheld"
	);
	assert_eq!(view["totalExpenseMinor"], 0);
	for empty in [
		"expenseTotals",
		"salesTaxByRate",
		"salesTaxByQuarter",
		"wallets",
		"fxNotes",
		"rateSourcesUsed",
	] {
		assert!(list(&view, empty).is_empty(), "{empty}");
	}
	assert_eq!(view["uncategorizedCount"], 1);
	assert_eq!(view["salesTaxCollectedMinor"], 0);
	assert_eq!(view["salesTaxPaidMinor"], 0);
}

#[tokio::test]
async fn a_kenyan_company_uses_its_own_financial_year() {
	let book = Book::new().await;
	let company = book
		.add_entity(Spec {
			name: "Nairobi company",
			kind: EntityKind::Company,
			year_end: (6, 30),
			..Spec::kenya()
		})
		.await;
	let view = summary(&book, &company, Some(2026)).await.unwrap();
	assert_eq!(view["entityKind"], "company");
	assert_eq!(view["yearStart"], json!(day(2026, 7, 1)));
	assert_eq!(view["yearEnd"], json!(day(2027, 7, 1)));
	assert_eq!(view["yearLabel"], "2026/27");
}

async fn sole_trader() -> Book {
	let book = Book::with(Spec::kind(EntityKind::SoleTrader)).await;
	book.save_profile(&book.entity).await.unwrap();
	book
}

#[tokio::test]
async fn totals_convert_fx_apply_business_use_and_split_vat() {
	let book = sole_trader().await;
	let gbp = book.account(&book.entity, "GBP").await;
	let usd = book.account(&book.entity, "USD").await;
	book.rate(date(2026, 6, 14), "USD", "1").await;
	book.rate(date(2026, 6, 14), "GBP", "0.8").await;
	// A £1,200 sale carrying £200 output VAT: 20% over its net.
	book.txn(
		&gbp,
		date(2026, 6, 10),
		"Sale",
		120000,
		vec![
			line(120000)
				.code("universal.income.self_employment")
				.sales(20000),
		],
	)
	.await;
	// A $1,200 subscription carrying $200 input VAT, 60% business use.
	book.txn(
		&usd,
		date(2026, 6, 15),
		"Software",
		-120000,
		vec![
			line(-120000)
				.code("universal.expense.software")
				.business(60)
				.sales(-20000),
		],
	)
	.await;
	book.coded_on(&gbp, date(2026, 8, 1), -30000, "universal.expense.travel")
		.await;
	let view = summary(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(view["isUniversal"], false);
	assert_eq!(view["currencyCode"], "GBP");
	assert_eq!(view["yearStart"], json!(day(2026, 4, 6)));
	assert_eq!(view["yearEnd"], json!(day(2027, 4, 6)));
	assert_eq!(view["yearLabel"], "2026/27");
	let rules = openbudget_core::tax::rules::pack_for(TaxJurisdiction::Gb)
		.rule_set(2026)
		.unwrap();
	assert_eq!(
		view["rulesVersion"],
		json!(rules.version_for(TaxJurisdiction::Gb))
	);
	assert_eq!(
		view["rulesVerifiedOn"],
		json!(super::super::midnight(rules.verified_on).to_rfc3339())
	);
	// Net of output VAT; the subscription net of input VAT, converted once
	// at 0.8 and cut to 60% business use; travel whole.
	assert_eq!(view["totalIncomeMinor"], 100000);
	assert_eq!(
		list(&view, "incomeTotals")[0]["categoryCode"],
		"gb.se.turnover"
	);
	assert_eq!(view["totalExpenseMinor"], 78000);
	let expenses = list(&view, "expenseTotals");
	let software = expenses
		.iter()
		.find(|t| t["categoryCode"] == "gb.se.phone_office")
		.unwrap();
	assert_eq!(software["totalMinor"], 48000);
	assert_eq!(software["entryCount"], 1);
	let travel = expenses
		.iter()
		.find(|t| t["categoryCode"] == "gb.se.car_van_travel")
		.unwrap();
	assert_eq!(travel["totalMinor"], 30000);
	assert_eq!(view["salesTaxCollectedMinor"], 20000);
	assert_eq!(view["salesTaxPaidMinor"], 9600);
	let rates = list(&view, "salesTaxByRate");
	assert_eq!(rates.len(), 1);
	assert_eq!(rates[0]["ratePerMillion"], 200000);
	assert_eq!(rates[0]["collectedMinor"], 20000);
	assert_eq!(rates[0]["paidMinor"], 9600);
	let quarters = list(&view, "salesTaxByQuarter");
	assert_eq!(quarters.len(), 1);
	assert_eq!(quarters[0]["label"], "Q1");
	assert_eq!(quarters[0]["periodStart"], json!(day(2026, 4, 6)));
	assert_eq!(quarters[0]["periodEnd"], json!(day(2026, 7, 6)));
	assert_eq!(quarters[0]["collectedMinor"], 20000);
	assert_eq!(quarters[0]["paidMinor"], 9600);
	let notes = list(&view, "fxNotes");
	assert_eq!(notes.len(), 1);
	assert_eq!(notes[0]["currencyCode"], "USD");
	assert_eq!(notes[0]["fxRate"], "0.8");
	assert_eq!(notes[0]["fxRateDate"], json!(day(2026, 6, 14)));
	assert_eq!(notes[0]["fxRateSource"], "market");
	assert_eq!(notes[0]["isStale"], false);
	assert_eq!(notes[0]["lineCount"], 1);
	assert_eq!(notes[0]["convertedMinor"], 96000);
	assert_eq!(view["rateSourcesUsed"], json!(["market"]));
}

#[tokio::test]
async fn a_separate_vat_line_counts_as_tax_at_an_unknown_rate() {
	let book = sole_trader().await;
	let gbp = book.account(&book.entity, "GBP").await;
	book.coded_on(
		&gbp,
		date(2026, 6, 10),
		20000,
		"universal.tax.sales_tax_collected",
	)
	.await;
	book.coded_on(
		&gbp,
		date(2026, 6, 11),
		-5000,
		"universal.tax.sales_tax_paid",
	)
	.await;
	let view = summary(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(view["salesTaxCollectedMinor"], 20000);
	assert_eq!(view["salesTaxPaidMinor"], 5000);
	let rates = list(&view, "salesTaxByRate");
	assert_eq!(rates.len(), 1);
	assert_eq!(rates[0]["ratePerMillion"], Value::Null);
	assert_eq!(rates[0]["collectedMinor"], 20000);
	assert_eq!(rates[0]["paidMinor"], 5000);
	assert_eq!(view["totalIncomeMinor"], 0);
	assert_eq!(view["totalExpenseMinor"], 0);
}

#[tokio::test]
async fn a_9975_line_derives_its_rate_in_millionths() {
	let book = sole_trader().await;
	let gbp = book.account(&book.entity, "GBP").await;
	for (on, gross, tax) in [
		(date(2026, 6, 10), 10998, 998),
		(date(2026, 6, 11), 439900, 39900),
		(date(2026, 6, 12), 439901, 39901),
	] {
		book.txn(
			&gbp,
			on,
			"Sale",
			gross,
			vec![
				line(gross)
					.code("universal.income.self_employment")
					.sales(tax),
			],
		)
		.await;
	}
	let view = summary(&book, &book.entity, Some(2026)).await.unwrap();
	let rates = list(&view, "salesTaxByRate");
	assert_eq!(rates.len(), 3);
	assert_eq!(rates[0]["ratePerMillion"], 99750);
	assert_eq!(rates[0]["collectedMinor"], 39900);
	assert_eq!(rates[1]["ratePerMillion"], 99753);
	assert_eq!(rates[1]["collectedMinor"], 39901);
	assert_eq!(rates[2]["ratePerMillion"], 99800);
	assert_eq!(rates[2]["collectedMinor"], 998);
	assert_eq!(view["salesTaxCollectedMinor"], 80799);
}

#[tokio::test]
async fn out_of_period_and_uncategorised_lines_are_counted_right() {
	let book = sole_trader().await;
	let gbp = book.account(&book.entity, "GBP").await;
	book.txn(&gbp, date(2026, 6, 1), "Uncoded", 10000, vec![])
		.await;
	book.coded_on(&gbp, date(2025, 6, 1), 45000, "universal.income.other")
		.await;
	let view = summary(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(view["uncategorizedCount"], 1);
	assert_eq!(view["totalIncomeMinor"], 0);
}

#[tokio::test]
async fn an_unsupported_pack_year_or_a_missing_rate_declines() {
	let book = sole_trader().await;
	assert_eq!(
		code(summary(&book, &book.entity, Some(2019)).await),
		"TaxRulesUnavailableException"
	);
	let usd = book.account(&book.entity, "USD").await;
	book.coded(&usd, -120000, "universal.expense.software")
		.await;
	assert_eq!(
		code(summary(&book, &book.entity, Some(2026)).await),
		"FxRateUnavailableException"
	);
}

#[tokio::test]
async fn wallets_show_stored_fifo_estimates_with_their_caveats() {
	let book = sole_trader().await;
	let account = book.named_account(&book.entity, "Crypto", "USD").await;
	let wallet: Wallet = NewWallet {
		entity_id: book.entity.id,
		account_id: account.id,
		network: "solanaMainnet".into(),
		address: "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin".into(),
		scan_networks: None,
		descriptor_ciphertext: None,
		descriptor_nonce: None,
		label: Some("Treasury".into()),
		last_signature: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let rows = [
		("sig1", at(2026, 6, 10), Some((50000, 30000, 20000))),
		("sig2", at(2026, 7, 1), Some((10000, 15000, -5000))),
		("sig3", at(2026, 8, 1), None),
		("sig4", at(2025, 6, 1), Some((999999, 0, 999999))),
	];
	for (signature, occurred, values) in rows {
		NewWalletTransaction {
			wallet_id: wallet.id,
			network: "solanaMainnet".into(),
			signature: signature.into(),
			slot: 1,
			occurred_at: Some(occurred + chrono::Duration::hours(12)),
			description: "swap".into(),
			tx_type: "SWAP".into(),
			source: "test".into(),
			interpretation_confidence: None,
			programs_json: None,
			native_transfers_json: None,
			token_transfers_json: None,
			pnl_currency_code: Some("USD".into()),
			proceeds_minor: values.map(|v| v.0),
			cost_basis_minor: values.map(|v| v.1),
			realized_pnl_minor: values.map(|v| v.2),
			category: None,
			tags: None,
			memo: None,
			raw_json: None,
		}
		.insert(&book.state.db)
		.await
		.unwrap();
	}
	let view = summary(&book, &book.entity, Some(2026)).await.unwrap();
	let wallets = list(&view, "wallets");
	assert_eq!(wallets.len(), 1);
	let row = &wallets[0];
	assert_eq!(row["walletId"], json!(wallet.id.to_string()));
	assert_eq!(row["label"], "Treasury");
	assert_eq!(row["currencyCode"], "USD");
	assert_eq!(row["costBasisMethod"], "fifo");
	assert_eq!(row["transactionCount"], 2);
	assert_eq!(row["proceedsMinor"], 60000);
	assert_eq!(row["costBasisMinor"], 45000);
	assert_eq!(row["gainMinor"], 15000);
	let caveats = row["caveats"].as_array().unwrap();
	assert_eq!(caveats.len(), 2);
	assert!(caveats[0].as_str().unwrap().contains("FIFO"));
	assert!(
		caveats[1]
			.as_str()
			.unwrap()
			.contains("1 wallet transaction")
	);
	assert_eq!(view["totalIncomeMinor"], 0);
	assert_eq!(view["currencyCode"], "GBP");
}

#[tokio::test]
async fn another_users_entity_is_forbidden() {
	let book = sole_trader().await;
	let (_, theirs) = book.stranger(Spec::default()).await;
	assert_eq!(
		code(summary(&book, &theirs, Some(2026)).await),
		"ForbiddenException"
	);
}

#[tokio::test]
async fn an_unknown_entity_is_not_found() {
	let book = Book::new().await;
	let result = book
		.call(
			"getSummary",
			json!({"entityId": uuid::Uuid::new_v4().to_string()}),
		)
		.await;
	assert_eq!(code(result), "NotFoundException");
}

#[tokio::test]
async fn an_anonymous_session_is_rejected() {
	let book = Book::new().await;
	let status = super::anonymous(
		&book,
		"getSummary",
		json!({"entityId": book.entity.id.to_string()}),
	)
	.await;
	assert_eq!(status, "AuthenticationRequiredException");
}
