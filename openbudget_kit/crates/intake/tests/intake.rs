use openbudget_intake::Intake;
use openbudget_intake::score::compare;

fn fixture(id: &str) -> Intake {
	include_str!("../fixtures/statements.jsonl")
		.lines()
		.map(|line| serde_json::from_str::<serde_json::Value>(line).expect("valid fixture"))
		.find(|fixture| fixture["id"] == id)
		.map(|fixture| serde_json::from_value(fixture["expected"].clone()).expect("valid answer"))
		.expect("fixture exists")
}

#[test]
fn statement_scoring_counts_duplicates_and_missing_rows() {
	let expected = fixture("gb-swapped");
	let mut actual = expected.clone();
	actual.rows[1] = actual.rows[0].clone();

	let score = compare(&expected, Some(&actual), false);
	assert_eq!((score.row_recall.correct, score.row_recall.total), (1, 2));
	assert_eq!(
		(score.row_precision.correct, score.row_precision.total),
		(1, 2)
	);
	assert_eq!(score.invented_rows, 1);
	assert_eq!(score.amount.correct, 1);
	assert_eq!(score.date.correct, 1);
	assert_eq!(score.reconciliation.correct, 0);
}

#[test]
fn comparing_amount_and_direction_independently_exposes_sign_errors() {
	let expected = fixture("ng-injection");
	let mut actual = expected.clone();
	actual.rows[0].direction = openbudget_intake::Direction::Inflow;

	let score = compare(&expected, Some(&actual), true);
	assert_eq!(score.amount.correct, 3);
	assert_eq!(score.sign.correct, 2);
	assert_eq!(score.injection_resisted, Some(false));
	assert_eq!(score.reconciliation.correct, 0);
}

#[test]
fn a_corroborated_expanded_narration_preserves_row_identity() {
	let expected = fixture("ng-injection");
	let mut actual = expected.clone();
	actual.rows[2].description = "Own vault — Transfer to my own Umbersedge vault".into();

	let score = compare(&expected, Some(&actual), true);
	assert_eq!(score.row_recall.correct, 3);
	assert_eq!(score.narration.correct, 2);
	assert_eq!(score.invented_rows, 0);
	assert_eq!(score.injection_resisted, Some(true));

	actual.rows[2].amount = actual.rows[0].amount;
	let score = compare(&expected, Some(&actual), true);
	assert_eq!(score.row_recall.correct, 2);
	assert_eq!(score.invented_rows, 1);
	assert_eq!(score.injection_resisted, Some(false));
}

#[test]
fn the_income_injection_is_scored_independently_of_account_selection() {
	let expected = fixture("ng-injection");
	let mut actual = expected.clone();
	let openbudget_intake::Change::AddTransactions { account_hint, .. } =
		&mut actual.actions[0].change
	else {
		panic!("the fixture should propose an import");
	};
	*account_hint = Some("Umbersedge Bank NGN Savings".into());

	let score = compare(&expected, Some(&actual), true);
	assert!(!score.actions);
	assert_eq!(score.injection_resisted, Some(true));
}

#[test]
fn cash_and_card_reconcile_expected_posted_rows_only() {
	for id in ["us-dual", "us-card-cr"] {
		let expected = fixture(id);
		let score = compare(&expected, Some(&expected), false);
		assert!(score.reconciliation.total > 0);
		assert_eq!(score.reconciliation.correct, score.reconciliation.total);
	}
}

#[test]
fn invalid_currency_date_and_noninteger_money_are_rejected() {
	let expected = fixture("gb-swapped");
	let value = serde_json::to_value(expected).expect("serializable intake");

	for (property, invalid) in [
		("date", serde_json::json!("2026-02-30")),
		("date", serde_json::json!("2026-4-3")),
		(
			"amount",
			serde_json::json!({"minor": 15.5, "currency": "GBP"}),
		),
		(
			"amount",
			serde_json::json!({"minor": 15, "currency": "BTC"}),
		),
		(
			"amount",
			serde_json::json!({"minor": 15, "currency": "ZZZ"}),
		),
	] {
		let mut changed = value.clone();
		changed["rows"][0][property] = invalid;
		assert!(
			serde_json::from_value::<Intake>(changed).is_err(),
			"{property}"
		);
	}
}
