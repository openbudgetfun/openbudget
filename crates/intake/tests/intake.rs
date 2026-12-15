use openbudget_intake::Intake;
#[cfg(feature = "live-eval")]
use openbudget_intake::score::compare;

fn fixture(id: &str) -> Intake {
	include_str!("../fixtures/statements.jsonl")
		.lines()
		.chain(include_str!("../fixtures/receipts.jsonl").lines())
		.map(|line| serde_json::from_str::<serde_json::Value>(line).expect("valid fixture"))
		.find(|fixture| fixture["id"] == id)
		.map(|fixture| serde_json::from_value(fixture["expected"].clone()).expect("valid answer"))
		.expect("fixture exists")
}

#[cfg(feature = "live-eval")]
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

#[cfg(feature = "live-eval")]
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

#[cfg(feature = "live-eval")]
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

#[cfg(feature = "live-eval")]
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

#[cfg(feature = "live-eval")]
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

#[test]
fn result_validation_bounds_review_collections() {
	let row = serde_json::json!({"description":"Coffee","direction":"outflow","status":"posted"});
	let action = serde_json::json!({"summary":"Review","change":{"type":"add_account_or_wallet","label":"Current","account_kind":"bank"}});
	let party = serde_json::json!({"role":"merchant","name":"Cafe"});
	let balance = serde_json::json!({"basis":"funds"});
	let line = serde_json::json!({"description":"Coffee"});
	for (field, value, limit) in [
		("rows", row, 1000),
		("actions", action, 16),
		("parties", party, 32),
		("balances", balance, 32),
		("line_items", line, 200),
	] {
		for count in [limit, limit + 1] {
			let mut intake = serde_json::json!({"kind":"receipt","confidence":"high","actions":[{"summary":"Review","change":{"type":"nothing"}}]});
			if field == "line_items" {
				intake["receipt"] =
					serde_json::json!({"merchant":"Cafe","line_items":vec![value.clone();count]});
			} else {
				intake[field] = serde_json::json!(vec![value.clone(); count]);
			}
			let result: Intake = serde_json::from_value(intake).unwrap();
			assert_eq!(result.validate().is_ok(), count == limit, "{field}");
		}
	}
}

#[test]
fn review_fields_reject_oversized_blank_and_invisible_control_text() {
	let mut intake = fixture("gb-refund");
	for text in [
		" ".into(),
		"a".repeat(513),
		"Receipt\0".into(),
		"Amount\u{202e} 42".into(),
		"Shop\u{2067} Name".into(),
	] {
		intake.actions[0].summary = text;
		assert!(intake.validate().is_err());
	}
}

#[test]
fn proposal_evidence_and_amounts_must_support_the_action() {
	let mut intake = fixture("gb-refund");
	assert!(intake.validate().is_ok());
	let total = intake.total.take().unwrap();
	assert!(intake.validate().is_err());
	intake.total = Some(openbudget_intake::Money { minor: -5, ..total });
	assert!(intake.validate().is_err());
	intake.total = Some(total);
	let parsed = serde_json::json!({"summary":"Review","change":{"type":"create_recurring_bill","payee":"Cafe","amount":{"minor":0,"currency":"GBP"},"cadence":"monthly"}});
	intake.actions = vec![serde_json::from_value(parsed).unwrap()];
	assert!(intake.validate().is_err());
	let mut statement = fixture("gb-swapped");
	assert!(statement.validate().is_ok());
	statement.rows.clear();
	assert!(statement.validate().is_err());
}

fn notice_fixture(id: &str) -> Intake {
	include_str!("../fixtures/notices.jsonl")
		.lines()
		.map(|line| serde_json::from_str::<serde_json::Value>(line).expect("valid fixture"))
		.find(|fixture| fixture["id"] == id)
		.map(|fixture| serde_json::from_value(fixture["expected"].clone()).expect("valid answer"))
		.expect("fixture exists")
}

#[test]
fn every_notice_fixture_is_valid() {
	for id in [
		"gb-pcn-front-back",
		"gb-nip-s172",
		"gb-private-parking-dated",
		"gb-pcn-no-date",
	] {
		notice_fixture(id).validate().expect(id);
	}
}

#[test]
fn tracking_needs_the_notice_date_and_the_amount() {
	let mut undated = notice_fixture("gb-pcn-front-back");
	undated.notice.as_mut().unwrap().issued_on = None;
	assert!(undated.validate().is_err());

	let mut unpriced = notice_fixture("gb-pcn-front-back");
	unpriced.notice.as_mut().unwrap().full_amount = None;
	assert!(unpriced.validate().is_err());

	// A speeding notice asks only for the driver, so it has no amount.
	notice_fixture("gb-nip-s172").validate().unwrap();
}

#[test]
fn notice_facts_are_checked() {
	let mut wrong_kind = notice_fixture("gb-pcn-front-back");
	wrong_kind.kind = openbudget_intake::Kind::Bill;
	assert!(wrong_kind.validate().is_err());

	let mut mixed = notice_fixture("gb-private-parking-dated");
	mixed.notice.as_mut().unwrap().stages[0].amount.currency =
		serde_json::from_value(serde_json::json!("EUR")).unwrap();
	assert!(mixed.validate().is_err());

	let mut dearer = notice_fixture("gb-pcn-front-back");
	dearer.notice.as_mut().unwrap().reduced_amount.as_mut().unwrap().minor = 20000;
	assert!(dearer.validate().is_err());

	let mut control = notice_fixture("gb-pcn-front-back");
	control.notice.as_mut().unwrap().steps[0].text = "Pay \u{202e}now".into();
	assert!(control.validate().is_err());
}

#[cfg(feature = "live-eval")]
#[test]
fn notice_scoring_reads_the_kind_amounts_and_dates() {
	let expected = notice_fixture("gb-private-parking-dated");
	let score = compare(&expected, Some(&expected), false);
	assert!(score.kind && score.actions);
	assert_eq!((score.amount.correct, score.amount.total), (2, 2));
	assert_eq!((score.date.correct, score.date.total), (3, 3));

	let mut council = expected.clone();
	council.notice.as_mut().unwrap().notice_kind = openbudget_intake::NoticeKind::CouncilPcn;
	assert!(!compare(&expected, Some(&council), false).kind);
}
