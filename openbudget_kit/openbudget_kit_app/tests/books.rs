use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::routes::budgets::entity_id::books::index::Overview;
use openbudget_serverpod_client::ledger::LedgerAccount;
use openbudget_serverpod_client::ledger::TrialBalance;
use openbudget_serverpod_client::ledger::TrialBalanceRow;

#[test]
fn overview_displays_totals_and_only_foreign_account_currency()
-> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| {
			Overview(
				vec![
					LedgerAccount {
						id: Some("a".into()),
						entity_id: "entity".into(),
						code: "100".into(),
						name: "Cash".into(),
						account_type: "asset".into(),
						system_role: None,
						currency_code: Some("GBP".into()),
						archived_at: None,
					},
					LedgerAccount {
						id: Some("b".into()),
						entity_id: "entity".into(),
						code: "200".into(),
						name: "Foreign bank".into(),
						account_type: "asset".into(),
						system_role: None,
						currency_code: Some("EUR".into()),
						archived_at: None,
					},
				],
				TrialBalance {
					entity_id: "entity".into(),
					currency_code: "GBP".into(),
					as_of: "2026-11-30T00:00:00.000Z".into(),
					rows: vec![TrialBalanceRow {
						ledger_account_id: "a".into(),
						account_code: "100".into(),
						account_name: "Cash".into(),
						account_type: "asset".into(),
						system_role: None,
						debit_minor: 12345,
						credit_minor: 0,
						net_minor: 12345,
					}],
					total_debit_minor: 12345,
					total_credit_minor: 12345,
				},
			)
		},
		390.0,
		844.0,
	)?;
	assert_eq!(tester.find_all(&Finder::text("100 Cash")).len(), 2);
	tester.get_by_text("200 Foreign bank")?;
	tester.get_by_text("Asset · EUR")?;
	tester.get_by_text("Asset")?;
	assert!(tester.query_by_text("Asset · GBP")?.is_none());
	tester.get_by_text("Totals")?;
	assert_eq!(tester.find_all(&Finder::text("£123.45")).len(), 3);
	assert!(tester.query_by_text("£0.00")?.is_none());
	Ok(())
}

#[test]
fn books_deep_link_is_entity_scoped() {
	use leptoskit_router::Routable;
	use openbudget_kit_app::routes::Books;
	use openbudget_kit_app::routes::Route;
	assert_eq!(
		Route::parse("/budgets/entity-123/books").unwrap(),
		Route::Books(Books {
			entity_id: "entity-123".into()
		})
	);
}
