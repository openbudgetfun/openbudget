//! Port of `tax_report_test.dart`.

use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::profile::TaxProfile;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::at;
use super::code;
use super::date;
use super::day;
use super::fake_pack::FakeTaxPack;
use super::line;
use super::line_labelled;
use super::line_with;

async fn report(
	book: &Book,
	entity: &openbudget_db::Entity,
	start_year: Option<i32>,
) -> super::Result<Value> {
	let mut args = json!({"entityId": entity.id.to_string()});
	if let Some(year) = start_year {
		args["startYear"] = json!(year);
	}
	book.call("getReport", args).await
}

async fn profiled() -> Book {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	book
}

#[tokio::test]
async fn a_uk_individual_keeps_the_core_liability_band_and_refund_contract() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	book.coded_on(&account, date(2026, 6, 10), 5_000_000, "gb.ind.employment")
		.await;
	book.coded_on(&account, date(2026, 7, 10), 1_000_000, "gb.ind.tax_paid")
		.await;
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(report["jurisdiction"], "GB");
	assert_eq!(report["yearLabel"], "2026/27");
	assert_eq!(report["startYear"], 2026);
	assert_eq!(report["yearStart"], json!(day(2026, 4, 6)));
	assert_eq!(report["yearEnd"], json!(day(2027, 4, 6)));
	assert_eq!(report["entityKind"], "individual");
	assert_eq!(report["currencyCode"], "GBP");
	assert_eq!(report["uncategorizedCount"], 0);
	assert_eq!(report["convertedEntryCount"], 0);
	assert_eq!(report["totalLiabilityMinor"], 748600);
	assert_eq!(report["alreadyPaidMinor"], 1_000_000);
	assert_eq!(report["balanceDueMinor"], -251400);
	let employment = line_with(&report, "gb.ind.employment").unwrap();
	assert_eq!(employment["amountMinor"], 5_000_000);
	assert_eq!(employment["entryCount"], 1);
	let income_tax = report["liabilities"]
		.as_array()
		.unwrap()
		.iter()
		.find(|l| l["label"] == "Income Tax on non-savings income")
		.unwrap();
	assert_eq!(income_tax["amountMinor"], 748600);
	let bands = income_tax["bands"].as_array().unwrap();
	assert!(!bands.is_empty());
	assert_eq!(
		bands
			.iter()
			.map(|b| b["taxMinor"].as_i64().unwrap())
			.sum::<i64>(),
		748600
	);
	assert!(!report["opportunities"].as_array().unwrap().is_empty());
	assert!(
		!report["opportunities"][0]["id"]
			.as_str()
			.unwrap()
			.is_empty()
	);
	assert!(report["rulesVerifiedOn"].is_string());
	assert!(!report["sources"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn the_report_carries_the_caveats_it_touched_and_the_figures_it_quotes() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	book.coded_on(&account, date(2026, 6, 10), 5_000_000, "gb.ind.employment")
		.await;
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	let caveats = report["caveats"].as_array().unwrap();
	assert!(!caveats.is_empty());
	for caveat in caveats {
		assert!(caveat["id"].as_str().unwrap().starts_with("gb."));
		assert!(!caveat["text"].as_str().unwrap().is_empty());
		assert!(["primary", "secondary", "inferred"].contains(&caveat["grade"].as_str().unwrap()));
		assert!(
			caveat["sections"]
				.as_array()
				.unwrap()
				.contains(&json!("personalReturn"))
		);
		assert!(caveat["recheckBy"].is_string());
	}
	assert!(!caveats.iter().any(|c| {
		c["sections"]
			.as_array()
			.unwrap()
			.contains(&json!("payroll"))
	}));
	let allowance_line = report["lines"]
		.as_array()
		.unwrap()
		.iter()
		.find(|l| l["figureId"] == "personalAllowance")
		.unwrap();
	assert_eq!(allowance_line["amountMinor"], 1_257_000);
	let allowance = report["figures"]
		.as_array()
		.unwrap()
		.iter()
		.find(|f| f["id"] == "personalAllowance")
		.unwrap();
	assert_eq!(allowance["grade"], "primary");
	assert_eq!(allowance["unit"], "currencyMinor");
	assert!(!allowance["source"].as_str().unwrap().is_empty());
	assert_eq!(allowance["verifiedOn"], report["rulesVerifiedOn"]);
}

#[tokio::test]
async fn the_year_window_follows_the_jurisdiction_boundary() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	for on in [
		date(2025, 4, 5),
		date(2025, 4, 6),
		date(2026, 4, 5),
		date(2026, 4, 6),
	] {
		book.coded_on(&account, on, 10000, "gb.ind.employment")
			.await;
	}
	let report = report(&book, &book.entity, Some(2025)).await.unwrap();
	let employment = line_with(&report, "gb.ind.employment").unwrap();
	assert_eq!(employment["amountMinor"], 20000);
	assert_eq!(employment["entryCount"], 2);
	assert_eq!(report["uncategorizedCount"], 0);
}

#[tokio::test]
async fn a_us_entity_uses_its_calendar_year() {
	let book = profiled().await;
	let us = book.add_entity(Spec::us()).await;
	book.save_profile_json(
		&us,
		&TaxProfile::default_for(TaxJurisdiction::Us, EntityKind::Individual).to_json_string(),
	)
	.await
	.unwrap();
	let account = book.named_account(&us, "US checking", "USD").await;
	book.coded_on(&account, date(2026, 1, 15), 100000, "us.ind.wages")
		.await;
	let report = report(&book, &us, Some(2026)).await.unwrap();
	assert_eq!(report["jurisdiction"], "US");
	assert_eq!(report["yearLabel"], "2026");
	assert_eq!(report["startYear"], 2026);
	assert_eq!(
		line_with(&report, "us.ind.wages").unwrap()["amountMinor"],
		100000
	);
}

#[tokio::test]
async fn transfer_legs_never_enter_tax() {
	let book = profiled().await;
	let from = book.named_account(&book.entity, "From", "GBP").await;
	let to = book.named_account(&book.entity, "To", "GBP").await;
	for mut leg in book.transfer(&from, &to, date(2026, 6, 15), 5000).await {
		leg.tax_category_code = Some("gb.ind.employment".into());
		leg.save(&book.state.db).await.unwrap();
	}
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert!(line_with(&report, "gb.ind.employment").is_none());
	assert_eq!(report["uncategorizedCount"], 0);
}

#[tokio::test]
async fn the_line_category_overrides_its_envelope_default() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let envelope = book.envelope(&book.entity, "Salary").await;
	book.call(
		"setEnvelopeTaxCategory",
		json!({"envelopeId": envelope.id.to_string(), "code": "gb.ind.employment"}),
	)
	.await
	.unwrap();
	let on = date(2026, 6, 15);
	book.txn(
		&account,
		on,
		"Coded",
		7000,
		vec![
			line(7000)
				.code("gb.ind.self_employment")
				.envelope(&envelope),
		],
	)
	.await;
	book.txn(
		&account,
		on,
		"Default",
		3000,
		vec![line(3000).envelope(&envelope)],
	)
	.await;
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(
		line_with(&report, "gb.ind.employment").unwrap()["amountMinor"],
		3000
	);
	assert_eq!(
		line_with(&report, "gb.ind.self_employment").unwrap()["amountMinor"],
		7000
	);
	assert_eq!(report["uncategorizedCount"], 0);
}

#[tokio::test]
async fn clearing_the_envelope_default_makes_the_line_uncategorised() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let envelope = book.envelope(&book.entity, "Salary").await;
	let id = envelope.id.to_string();
	book.call(
		"setEnvelopeTaxCategory",
		json!({"envelopeId": id, "code": "gb.ind.employment"}),
	)
	.await
	.unwrap();
	book.txn(
		&account,
		date(2026, 6, 15),
		"Default",
		3000,
		vec![line(3000).envelope(&envelope)],
	)
	.await;
	book.call("setEnvelopeTaxCategory", json!({"envelopeId": id}))
		.await
		.unwrap();
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert!(line_with(&report, "gb.ind.employment").is_none());
	assert_eq!(report["uncategorizedCount"], 1);
}

#[tokio::test]
async fn each_line_converts_once_with_iso_exponents() {
	let book = profiled().await;
	let rated = date(2026, 6, 14);
	for (currency, rate) in [
		("USD", "1"),
		("GBP", "0.8"),
		("JPY", "150"),
		("KWD", "0.307"),
	] {
		book.rate(rated, currency, rate).await;
	}
	let on = date(2026, 6, 15);
	for (currency, amount) in [
		("GBP", 10000),
		("USD", 12500),
		("JPY", 15000),
		("KWD", 10000),
	] {
		let account = book.account(&book.entity, currency).await;
		book.coded_on(&account, on, amount, "gb.ind.employment")
			.await;
	}
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(
		line_with(&report, "gb.ind.employment").unwrap()["amountMinor"],
		30606
	);
	assert_eq!(report["convertedEntryCount"], 3);
	assert!(report["assumptions"].as_array().unwrap().contains(&json!(
		"Amounts in other currencies were converted at the exchange rate on each transaction date."
	)));
}

#[tokio::test]
async fn a_six_day_old_row_is_used_and_an_eight_day_old_one_is_not() {
	let book = profiled().await;
	book.rate(date(2026, 6, 9), "USD", "1").await;
	book.rate(date(2026, 6, 9), "GBP", "0.8").await;
	book.rate(date(2026, 6, 7), "GBP", "0.5").await;
	let usd = book.account(&book.entity, "USD").await;
	book.coded(&usd, 12500, "gb.ind.employment").await;
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(
		line_with(&report, "gb.ind.employment").unwrap()["amountMinor"],
		10000
	);
}

#[tokio::test]
async fn a_missing_rate_fails_and_asks_for_one_backfill_per_date() {
	let book = profiled().await;
	let usd = book.account(&book.entity, "USD").await;
	book.coded(&usd, 12500, "gb.ind.employment").await;
	book.coded(&usd, 6250, "gb.ind.employment").await;
	let error = report(&book, &book.entity, Some(2026)).await.unwrap_err();
	assert_eq!(error.code, "FxRateUnavailableException");
	assert_eq!(
		error.message,
		"No exchange rate is available to convert USD to GBP on 2026-06-15T00:00:00.000Z."
	);
	let cache = book.state.fx_cache.read().unwrap();
	let days = cache
		.keys()
		.filter(|(kind, _)| kind == "backfill")
		.map(|(_, day)| day.clone())
		.collect::<Vec<_>>();
	assert_eq!(days, vec!["2026-06-15".to_owned()]);
}

#[tokio::test]
async fn a_future_only_rate_is_never_used() {
	let book = profiled().await;
	book.rate(date(2026, 6, 16), "USD", "1").await;
	book.rate(date(2026, 6, 16), "GBP", "0.8").await;
	let usd = book.account(&book.entity, "USD").await;
	book.coded(&usd, 12500, "gb.ind.employment").await;
	assert_eq!(
		code(report(&book, &book.entity, Some(2026)).await),
		"FxRateUnavailableException"
	);
}

#[tokio::test]
async fn one_missing_side_never_becomes_a_one_to_one_conversion() {
	let book = profiled().await;
	book.rate(date(2026, 6, 14), "GBP", "0.8").await;
	let usd = book.account(&book.entity, "USD").await;
	book.coded(&usd, 12500, "gb.ind.employment").await;
	assert_eq!(
		code(report(&book, &book.entity, Some(2026)).await),
		"FxRateUnavailableException"
	);
}

#[tokio::test]
async fn an_individual_report_includes_owned_sole_traders_once() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack::default());
	let business = book
		.add_entity(Spec {
			name: "Business",
			linked: Some(book.entity.id),
			..Spec::kind(EntityKind::SoleTrader)
		})
		.await;
	book.save_profile(&business).await.unwrap();
	let personal = book.named_account(&book.entity, "Personal", "GBP").await;
	let trading = book.named_account(&business, "Business", "GBP").await;
	book.coded(&personal, 10000, "gb.ind.employment").await;
	book.coded(&trading, 20000, "gb.se.turnover").await;
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(line_labelled(&report, "Entries")["amountMinor"], 1);
	assert_eq!(line_labelled(&report, "Linked books")["amountMinor"], 1);
	assert_eq!(line_labelled(&report, "Linked entries")["amountMinor"], 1);
}

#[tokio::test]
async fn another_owner_cannot_feed_the_report_through_a_forged_link() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack::default());
	let (_, forged) = book
		.stranger(Spec {
			name: "Forged business",
			linked: Some(book.entity.id),
			..Spec::kind(EntityKind::SoleTrader)
		})
		.await;
	let account = book.named_account(&forged, "Forged account", "GBP").await;
	book.coded(&account, 20000, "gb.se.turnover").await;
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(line_labelled(&report, "Linked books")["amountMinor"], 0);
	assert_eq!(line_labelled(&report, "Linked entries")["amountMinor"], 0);
}

#[tokio::test]
async fn a_linked_sole_trader_without_a_profile_is_not_counted() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack::default());
	let business = book
		.add_entity(Spec {
			name: "Unprofiled business",
			linked: Some(book.entity.id),
			..Spec::kind(EntityKind::SoleTrader)
		})
		.await;
	let account = book.named_account(&business, "Business", "GBP").await;
	book.coded(&account, 20000, "gb.se.turnover").await;
	let report = report(&book, &book.entity, Some(2026)).await.unwrap();
	assert_eq!(line_labelled(&report, "Linked books")["amountMinor"], 0);
}

#[tokio::test]
async fn a_company_links_only_its_directors_personal_books() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack::default());
	let company = book
		.add_entity(Spec {
			name: "Company",
			linked: Some(book.entity.id),
			..Spec::kind(EntityKind::Company)
		})
		.await;
	book.save_profile(&company).await.unwrap();
	let personal = book.named_account(&book.entity, "Personal", "GBP").await;
	book.coded(&personal, 10000, "gb.ind.employment").await;
	let report = report(&book, &company, Some(2026)).await.unwrap();
	assert_eq!(line_labelled(&report, "Entries")["amountMinor"], 0);
	assert_eq!(line_labelled(&report, "Linked books")["amountMinor"], 1);
	assert_eq!(line_labelled(&report, "Linked entries")["amountMinor"], 1);
}

#[tokio::test]
async fn a_company_cannot_link_another_owners_personal_books() {
	let book = profiled().await;
	let (_, theirs) = book.stranger(Spec::default()).await;
	let company = book
		.add_entity(Spec {
			name: "Company",
			..Spec::kind(EntityKind::Company)
		})
		.await;
	book.save_profile(&company).await.unwrap();
	let company = book
		.edit(&company, |e| e.linked_personal_entity_id = Some(theirs.id))
		.await;
	assert_eq!(
		code(report(&book, &company, Some(2026)).await),
		"ValidationException"
	);
}

#[tokio::test]
async fn the_entitys_local_date_picks_the_default_year() {
	let book = Book::with(Spec {
		time_zone: "America/Los_Angeles",
		..Spec::default()
	})
	.await;
	book.save_profile(&book.entity).await.unwrap();
	book.set_clock(at(2027, 4, 6) + chrono::Duration::hours(2));
	let report = report(&book, &book.entity, None).await.unwrap();
	assert_eq!(report["startYear"], 2026);
	assert_eq!(report["yearLabel"], "2026/27");
}

#[tokio::test]
async fn an_unsupported_year_declines_with_the_rules_exception() {
	let book = profiled().await;
	assert_eq!(
		code(report(&book, &book.entity, Some(2019)).await),
		"TaxRulesUnavailableException"
	);
}

#[tokio::test]
async fn an_accountant_reads_and_codes_but_a_viewer_only_reads() {
	let book = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;
	let (accountant, _) = book.stranger(Spec::default()).await;
	let (viewer, _) = book.stranger(Spec::default()).await;
	for (user, role) in [(accountant, "accountant"), (viewer, "viewer")] {
		openbudget_db::NewEntityMember {
			entity_id: book.entity.id,
			user_id: user,
			role: role.into(),
			invited_by_id: Some(book.user),
		}
		.insert(&book.state.db)
		.await
		.unwrap();
	}
	let id = json!(book.entity.id.to_string());
	let code_it =
		json!({"transactionLineId": target.id.to_string(), "taxCategoryCode": "gb.ind.employment"});
	assert!(
		book.call_as(
			viewer,
			"getReport",
			json!({"entityId": id, "startYear": 2026})
		)
		.await
		.is_ok()
	);
	assert_eq!(
		code(book.call_as(viewer, "setLineTax", code_it.clone()).await),
		"ForbiddenException"
	);
	assert_eq!(
		code(
			book.call_as(viewer, "createExportLink", json!({"entityId": id}))
				.await
		),
		"ForbiddenException"
	);
	assert!(
		book.call_as(accountant, "setLineTax", code_it)
			.await
			.is_ok()
	);
	assert!(
		book.call_as(
			accountant,
			"getReport",
			json!({"entityId": id, "startYear": 2026})
		)
		.await
		.is_ok()
	);
}
