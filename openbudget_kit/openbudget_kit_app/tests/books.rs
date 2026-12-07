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
					rows: vec![
						TrialBalanceRow {
							ledger_account_id: "a".into(),
							account_code: "100".into(),
							account_name: "Cash".into(),
							account_type: "asset".into(),
							system_role: None,
							debit_minor: 12345,
							credit_minor: 0,
							net_minor: 12345,
						},
						TrialBalanceRow {
							ledger_account_id: "s".into(),
							account_code: "400".into(),
							account_name: "Sales".into(),
							account_type: "income".into(),
							system_role: None,
							debit_minor: 0,
							credit_minor: 12345,
							net_minor: -12345,
						},
					],
					total_debit_minor: 12345,
					total_credit_minor: 12345,
				},
			)
		},
		390.0,
		844.0,
	)?;
	// On a phone the code sits under the name, in the trial balance and
	// the chart, and each row still reads the code first.
	assert_eq!(tester.find_all(&Finder::text("Cash")).len(), 2);
	assert_eq!(tester.find_all(&Finder::text("100")).len(), 2);
	assert_eq!(
		tester
			.find_all(&Finder::label("100 Cash, debit £123.45"))
			.len(),
		1
	);
	tester.get_by_text("Foreign bank")?;
	tester.get_by_text("200")?;
	// The chart groups accounts by type, so the type is the group's heading
	// and a row names only a currency that is not the books' own.
	tester.get_by_text("Assets")?;
	tester.get_by_text("EUR")?;
	assert!(tester.query_by_text("GBP")?.is_none());
	tester.get_by_text("Totals")?;
	tester.get_by_text("Balanced")?;
	// Cash's debit, Sales' credit and both totals in the trial balance, then
	// Cash's balance and the Assets group's balance in the chart.
	assert_eq!(tester.find_all(&Finder::text("£123.45")).len(), 6);
	// An account nothing has touched reads as a quiet zero, not a gap.
	assert!(!tester.find_all(&Finder::text("£0.00")).is_empty());
	Ok(())
}

#[test]
fn books_deep_link_is_entity_scoped() {
	use leptoskit_router::Routable;
	use openbudget_kit_app::routes::Books;
	use openbudget_kit_app::routes::Route;
	assert_eq!(
		Route::parse("/budgets/entity-123/books").unwrap(),
		Route::Books(Books::new("entity-123"))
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
	for text in ["Credit", "Debit", "£12,345.67", "Director's loan account"] {
		assert!(
			!tester.find_all(&Finder::text(text)).is_empty(),
			"{text} is missing"
		);
		on_screen(text)?;
	}
	for name in tester.find_all(&Finder::text("Director's loan account")) {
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

fn ledger_account(id: &str, code: &str, name: &str, kind: &str) -> LedgerAccount {
	LedgerAccount {
		id: Some(id.into()),
		entity_id: "entity".into(),
		code: code.into(),
		name: name.into(),
		account_type: kind.into(),
		system_role: None,
		currency_code: Some("GBP".into()),
		archived_at: None,
	}
}

fn balance_row(
	id: &str,
	code: &str,
	name: &str,
	kind: &str,
	debit: i64,
	credit: i64,
) -> TrialBalanceRow {
	TrialBalanceRow {
		ledger_account_id: id.into(),
		account_code: code.into(),
		account_name: name.into(),
		account_type: kind.into(),
		system_role: None,
		debit_minor: debit,
		credit_minor: credit,
		net_minor: debit - credit,
	}
}

fn trial(rows: Vec<TrialBalanceRow>, totals: (i64, i64)) -> TrialBalance {
	TrialBalance {
		entity_id: "entity".into(),
		currency_code: "GBP".into(),
		as_of: "2026-11-30T00:00:00.000Z".into(),
		rows,
		total_debit_minor: totals.0,
		total_credit_minor: totals.1,
	}
}

/// The statement under the totals is worked out from the rows on screen:
/// "Balanced" only when the shown debits and credits agree, and otherwise
/// the difference as an error, never as a row that makes it up.
#[test]
fn the_balance_statement_agrees_with_the_totals_shown() -> Result<(), Box<dyn std::error::Error>> {
	let balanced = WidgetTester::new(
		|| {
			Overview(
				vec![],
				trial(
					vec![
						balance_row("a", "1000", "Bank", "asset", 50_000, 0),
						balance_row("b", "3000", "Capital", "equity", 0, 50_000),
					],
					(50_000, 50_000),
				),
			)
		},
		390.0,
		1600.0,
	)?;
	balanced.get_by_text("Balanced")?;
	assert_eq!(balanced.find_all(&Finder::text("£500.00")).len(), 4);
	assert!(balanced.query_by_text("Out by")?.is_none());

	let unbalanced = WidgetTester::new(
		|| {
			Overview(
				vec![],
				trial(
					vec![
						balance_row("a", "1000", "Bank", "asset", 50_000, 0),
						balance_row("b", "3000", "Capital", "equity", 0, 38_000),
					],
					// The server's own totals claim balance; the rows do not.
					(50_000, 50_000),
				),
			)
		},
		390.0,
		1600.0,
	)?;
	assert!(unbalanced.query_by_text("Balanced")?.is_none());
	unbalanced.get_by_text(
		"Out by £120.00. Debits and credits must be equal, so these figures cannot be relied on. Try again later.",
	)?;
	// The totals row shows what the rows add up to, so the statement and the
	// figures above it say the same thing.
	assert_eq!(unbalanced.find_all(&Finder::text("£380.00")).len(), 2);
	assert_eq!(unbalanced.find_all(&Finder::text("£500.00")).len(), 2);
	assert!(unbalanced.query_by_text("Difference")?.is_none());
	Ok(())
}

/// The chart reads in the order of a balance sheet and then a profit and
/// loss account, each group with its balance from the trial balance.
#[test]
fn the_chart_groups_accounts_by_type_with_group_balances() -> Result<(), Box<dyn std::error::Error>>
{
	let tester = WidgetTester::new(
		|| {
			Overview(
				vec![
					ledger_account("x", "5000", "Software", "expense"),
					ledger_account("s", "4000", "Sales", "income"),
					ledger_account("b", "1010", "Savings", "asset"),
					ledger_account("a", "1000", "Bank", "asset"),
					ledger_account("v", "2200", "VAT", "liability"),
					ledger_account("c", "3000", "Capital", "equity"),
				],
				trial(
					vec![
						balance_row("a", "1000", "Bank", "asset", 70_000, 0),
						balance_row("b", "1010", "Savings", "asset", 30_000, 0),
						balance_row("v", "2200", "VAT", "liability", 0, 5_000),
						balance_row("c", "3000", "Capital", "equity", 0, 80_000),
						balance_row("s", "4000", "Sales", "income", 0, 25_000),
						balance_row("x", "5000", "Software", "expense", 10_000, 0),
					],
					(110_000, 110_000),
				),
			)
		},
		390.0,
		2400.0,
	)?;
	let top = |text: &str| -> Result<f32, Box<dyn std::error::Error>> {
		Ok(tester
			.find_all(&Finder::text(text))
			.into_iter()
			.map(|found| found.frame.y)
			.fold(f32::MIN, f32::max))
	};
	let order = ["Assets", "Liabilities", "Equity", "Income", "Expenses"]
		.map(|heading| top(heading).unwrap());
	assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
	// Inside a group, accounts follow their codes.
	assert!(top("Bank")? < top("Savings")?);
	// Assets hold £700 + £300; each other group shows its own normal side.
	tester.get_by_text("£1,000.00")?;
	assert!(!tester.find_all(&Finder::text("£800.00")).is_empty());
	assert!(!tester.find_all(&Finder::text("£250.00")).is_empty());
	assert!(!tester.find_all(&Finder::text("£50.00")).is_empty());
	Ok(())
}
