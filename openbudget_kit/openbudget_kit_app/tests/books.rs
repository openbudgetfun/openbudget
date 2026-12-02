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

/// Every length in the trial balance is in `rem`, so a 390-point phone with
/// its text at 200% lays out exactly like a 195-point one at 100%.
#[test]
fn trial_balance_keeps_the_credit_column_on_screen_at_double_text()
-> Result<(), Box<dyn std::error::Error>> {
	const DOUBLE_TEXT_WIDTH: f32 = 390.0 / 2.0;
	let account = |id: &str, code: &str, name: &str| {
		LedgerAccount {
			id: Some(id.into()),
			entity_id: "entity".into(),
			code: code.into(),
			name: name.into(),
			account_type: "asset".into(),
			system_role: None,
			currency_code: Some("GBP".into()),
			archived_at: None,
		}
	};
	let row = |id: &str, code: &str, name: &str, debit: i64, credit: i64| {
		TrialBalanceRow {
			ledger_account_id: id.into(),
			account_code: code.into(),
			account_name: name.into(),
			account_type: "asset".into(),
			system_role: None,
			debit_minor: debit,
			credit_minor: credit,
			net_minor: debit - credit,
		}
	};
	let tester = WidgetTester::new(
		move || {
			Overview(
				vec![
					account("a", "1000", "Bank current account"),
					account("b", "2100", "Director's loan account"),
				],
				TrialBalance {
					entity_id: "entity".into(),
					currency_code: "GBP".into(),
					as_of: "2026-11-30T00:00:00.000Z".into(),
					rows: vec![
						row("a", "1000", "Bank current account", 1_234_567, 0),
						row("b", "2100", "Director's loan account", 0, 1_234_567),
					],
					total_debit_minor: 1_234_567,
					total_credit_minor: 1_234_567,
				},
			)
		},
		DOUBLE_TEXT_WIDTH,
		1600.0,
	)?;
	let on_screen = |text: &str| -> Result<(), Box<dyn std::error::Error>> {
		for found in tester.find_all(&Finder::text(text)) {
			let frame = found.frame;
			assert!(
				frame.x >= 0.0 && frame.x + frame.width <= DOUBLE_TEXT_WIDTH + 0.5,
				"{text} runs off a {DOUBLE_TEXT_WIDTH}-point screen: {frame:?}"
			);
		}
		Ok(())
	};
	for text in [
		"Credit",
		"Debit",
		"£12,345.67",
		"2100 Director's loan account",
	] {
		assert!(
			!tester.find_all(&Finder::text(text)).is_empty(),
			"{text} is missing"
		);
		on_screen(text)?;
	}
	for name in tester.find_all(&Finder::text("2100 Director's loan account")) {
		assert!(
			name.frame.width >= DOUBLE_TEXT_WIDTH * 0.7,
			"the account name keeps a readable measure: {:?}",
			name.frame
		);
	}
	let credit = tester.find_all(&Finder::text("Credit"))[0].frame;
	let figure = tester
		.find_all(&Finder::text("£12,345.67"))
		.into_iter()
		.map(|found| found.frame)
		.max_by(|a, b| a.x.total_cmp(&b.x))
		.unwrap();
	assert!(
		(credit.x + credit.width - (figure.x + figure.width)).abs() < 1.0,
		"Credit figures stay right-aligned under their heading: {credit:?} {figure:?}"
	);
	Ok(())
}

/// The same trial balance inside the page: the `px-6` gutter is also in
/// `rem`, so at 200% text a 390-point phone leaves 390 / 2 - 2 × 24 = 147
/// points of 100% layout. The figure columns wrap rather than run off.
#[test]
fn trial_balance_figures_stay_on_screen_inside_the_page_gutter_at_double_text()
-> Result<(), Box<dyn std::error::Error>> {
	const COLUMN: f32 = 390.0 / 2.0 - 48.0;
	let tester = WidgetTester::new(
		move || {
			Overview(
				vec![],
				TrialBalance {
					entity_id: "entity".into(),
					currency_code: "GBP".into(),
					as_of: "2026-11-30T00:00:00.000Z".into(),
					rows: vec![TrialBalanceRow {
						ledger_account_id: "a".into(),
						account_code: "1000".into(),
						account_name: "Bank current account".into(),
						account_type: "asset".into(),
						system_role: None,
						debit_minor: 14_125,
						credit_minor: 0,
						net_minor: 14_125,
					}],
					total_debit_minor: 14_125,
					total_credit_minor: 14_125,
				},
			)
		},
		COLUMN,
		1600.0,
	)?;
	for text in ["Debit", "Credit", "£141.25"] {
		let found = tester.find_all(&Finder::text(text));
		assert!(!found.is_empty(), "{text} is missing");
		for frame in found.into_iter().map(|found| found.frame) {
			assert!(
				frame.x >= 0.0 && frame.x + frame.width <= COLUMN + 0.5,
				"{text} runs off a {COLUMN}-point column: {frame:?}"
			);
		}
	}
	Ok(())
}
