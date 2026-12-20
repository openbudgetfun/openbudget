use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::routes::Journals;
use openbudget_kit_app::routes::Navigation;
use openbudget_kit_app::routes::Route;
use openbudget_kit_app::routes::budgets::entity_id::books::journals::index::JournalList;
use openbudget_kit_app::routes::budgets::entity_id::books::journals::index::JournalStatus;
use openbudget_kit_app::routes::budgets::entity_id::books::journals::journal_id::index::Detail;
use openbudget_kit_app::routes::budgets::entity_id::books::journals::journal_id::index::DetailData;
use openbudget_api::ledger::Journal;
use openbudget_api::ledger::JournalLine;
use openbudget_api::ledger::LedgerAccount;
use openbudget_api::ledger::LedgerPeriodLock;

fn journal() -> Journal {
	serde_json::from_value(serde_json::json!({"id":"j", "entityId":"e", "date":"2026-11-30T00:00:00.000Z", "reference":"J1", "narration":"Transfer", "status":"posted", "source":"manual"})).unwrap()
}
fn line(account: &str, debit: i64, credit: i64) -> JournalLine {
	serde_json::from_value(serde_json::json!({"journalId":"j", "ledgerAccountId":account, "lineNumber":0, "debitMinor":debit, "creditMinor":credit, "currencyCode":"GBP", "baseDebitMinor":debit, "baseCreditMinor":credit, "fxRate":"1", "fxRateDate":"2026-11-30T00:00:00.000Z", "fxRateSource":"identity"})).unwrap()
}
fn account(id: &str, name: &str) -> LedgerAccount {
	serde_json::from_value(
		serde_json::json!({"id":id, "entityId":"e", "code":id, "name":name, "type":"asset"}),
	)
	.unwrap()
}
#[test]
fn balanced_entry_renders_sides_and_lock() -> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| {
			Detail(DetailData {
				journal: journal(),
				lines: vec![line("100", 12345, 0), line("200", 0, 12345)],
				accounts: vec![account("100", "Cash"), account("200", "Bank")],
				lock: Some(LedgerPeriodLock {
					entity_id: "e".into(),
					lock_date: "2026-11-30T00:00:00.000Z".into(),
				}),
				base_currency: "GBP".into(),
			})
		},
		390.0,
		844.0,
	)?;
	tester.get_by_text("30 Nov 2026")?;
	// The status pill sits in the page header, so the details do not repeat it.
	assert!(tester.find_all(&leptoskit_testing::Finder::text("Status")).is_empty());
	tester.get_by_text("Period locked through 30 Nov 2026 · This entry date is locked")?;
	// The name, with its code under it; the row reads the code first.
	tester.get_by_text("Cash")?;
	tester.get_by_text("100")?;
	tester.get_by_text("Bank")?;
	tester.get_by_text("200")?;
	assert_eq!(
		tester
			.find_all(&leptoskit_testing::Finder::label("100 Cash, debit £123.45"))
			.len(),
		1
	);
	tester.get_by_text("Totals")?;
	assert_eq!(
		tester
			.find_all(&leptoskit_testing::Finder::text("£123.45"))
			.len(),
		4
	);
	Ok(())
}

#[test]
fn foreign_currency_line_displays_transaction_and_base_amounts()
-> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| {
			let mut foreign = line("100", 123, 0);
			foreign.currency_code = "JPY".into();
			foreign.base_debit_minor = 80;
			foreign.fx_rate = "0.65".into();
			Detail(DetailData {
				journal: journal(),
				lines: vec![foreign],
				accounts: vec![account("100", "Cash")],
				lock: None,
				base_currency: "GBP".into(),
			})
		},
		390.0,
		844.0,
	)?;
	tester.get_by_text("Cash")?;
	tester.get_by_text("100")?;
	// The transaction and its yen total are separate from the base total.
	tester.get_by_text("JPY")?;
	assert_eq!(
		tester
			.find_all(&leptoskit_testing::Finder::text("¥123"))
			.len(),
		2
	);
	tester.get_by_text("Base GBP")?;
	assert_eq!(
		tester
			.find_all(&leptoskit_testing::Finder::text("£0.80"))
			.len(),
		2
	);
	tester.get_by_text("0.65")?;
	Ok(())
}
#[test]
fn list_empty_and_error_are_visible() -> Result<(), Box<dyn std::error::Error>> {
	let empty = WidgetTester::new(
		|| {
			JournalList(
				vec![],
				Navigation::new(Route::Journals(Journals {
					entity_id: "e".into(),
				})),
				"e".into(),
			)
		},
		390.0,
		844.0,
	)?;
	empty.get_by_text("No book entries yet.")?;
	let error = WidgetTester::new(
		|| JournalStatus("Could not load book entries. Try again.".into()),
		390.0,
		844.0,
	)?;
	error.get_by_text("Could not load book entries. Try again.")?;
	Ok(())
}

#[test]
fn list_opens_entity_scoped_detail() -> Result<(), Box<dyn std::error::Error>> {
	use leptoskit_testing::Finder;
	use openbudget_kit_app::routes::JournalDetail;
	let nav = Navigation::new(Route::Journals(Journals {
		entity_id: "e".into(),
	}));
	let test_nav = nav.clone();
	let mut tester = WidgetTester::new(
		move || JournalList(vec![journal()], test_nav.clone(), "e".into()),
		390.0,
		844.0,
	)?;
	tester.tap(&Finder::text("Transfer"))?;
	assert_eq!(
		nav.current(),
		Route::JournalDetail(JournalDetail {
			entity_id: "e".into(),
			journal_id: "j".into()
		})
	);
	Ok(())
}

#[test]
fn entry_without_optional_details_has_a_title_and_date() -> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| {
			let mut entry = journal();
			entry.reference = String::new();
			entry.narration = None;
			let nav = Navigation::new(Route::Journals(Journals {
				entity_id: "e".into(),
			}));
			leptoskit::prelude::View()
				.child(JournalList(vec![entry.clone()], nav, "e".into()))
				.child(Detail(DetailData {
					journal: entry,
					lines: vec![],
					accounts: vec![],
					lock: None,
					base_currency: "GBP".into(),
				}))
		},
		390.0,
		844.0,
	)?;
	assert_eq!(
		tester
			.find_all(&leptoskit_testing::Finder::text("No note"))
			.len(),
		2
	);
	tester.get_by_text("30 Nov 2026 · Posted")?;
	tester.get_by_text("30 Nov 2026")?;
	assert!(tester.query_by_text("Reference: ")?.is_none());
	assert!(tester.query_by_text("Note: ")?.is_none());
	Ok(())
}
