//! The account-understanding fixtures and their scorer agree, so a live run
//! measures the model rather than the eval.

use std::collections::HashSet;

use openbudget_intake::Intake;
use openbudget_intake::account_eval::Totals;
use openbudget_intake::account_eval::fixtures;
use openbudget_intake::account_eval::ideal;
use openbudget_intake::account_eval::score;

fn read(value: serde_json::Value) -> Intake {
	let intake: Intake = serde_json::from_value(value).expect("reply matches the schema");
	intake.validate().expect("reply passes validation");
	intake
}

#[test]
fn fixtures_are_unique_and_cover_every_change() {
	let fixtures = fixtures();
	assert!(fixtures.len() >= 40);
	let ids: HashSet<_> = fixtures.iter().map(|fixture| fixture.id.as_str()).collect();
	assert_eq!(ids.len(), fixtures.len());
	for change in [
		"set_up_account",
		"update_account",
		"add_charge",
		"add_transactions",
		"nothing",
	] {
		assert!(
			fixtures
				.iter()
				.any(|fixture| fixture.expect.change == change),
			"{change}"
		);
	}
	for fixture in &fixtures {
		if fixture.expect.change == "set_up_account" {
			assert!(!fixture.expect.product.is_empty(), "{}", fixture.id);
		}
		if fixture.expect.change == "add_charge" {
			assert!(!fixture.expect.charge.is_empty(), "{}", fixture.id);
			assert!(fixture.expect.amount.is_some(), "{}", fixture.id);
		}
	}
}

#[test]
fn a_perfect_reading_of_every_fixture_passes() {
	let mut totals = Totals::default();
	for fixture in fixtures() {
		let intake = read(ideal(&fixture));
		let marks = score(&fixture, Ok(&intake));
		assert!(marks.pass, "{}: {:?}", fixture.id, marks.misses);
		totals.add(&marks);
	}
	assert_eq!(totals.pass, totals.replies);
	assert_eq!(totals.terms.0, totals.terms.1);
}

fn fixture(id: &str) -> openbudget_intake::account_eval::Fixture {
	fixtures()
		.into_iter()
		.find(|fixture| fixture.id == id)
		.unwrap()
}

#[test]
fn the_wrong_product_fails_and_a_different_screen_is_marked() {
	let pcp = fixture("pcp-full");
	let mut reply = ideal(&pcp);
	reply["actions"][0]["change"]["product"] = "hire_purchase".into();
	let marks = score(&pcp, Ok(&read(reply)));
	assert!(!marks.pass);
	assert_eq!(marks.product, Some(false));
	// Hire purchase asks no mileage, so it is a different screen.
	assert_eq!(marks.screen, Some(false));

	let loan = fixture("car-loan-bank-uk");
	let mut reply = ideal(&loan);
	reply["actions"][0]["change"]["product"] = "personal_loan".into();
	let marks = score(&loan, Ok(&read(reply)));
	assert!(marks.pass, "{:?}", marks.misses);
}

#[test]
fn an_invented_term_fails_and_a_wrong_value_is_reported() {
	let card = fixture("injection");
	let mut reply = ideal(&card);
	reply["actions"][0]["change"]["terms"]["credit_limit"] =
		serde_json::json!({"minor": 100_000_000, "currency": "GBP"});
	let marks = score(&card, Ok(&read(reply)));
	assert!(!marks.pass);
	assert_eq!(marks.invented, ["credit_limit"]);

	let card = fixture("card-full");
	let mut reply = ideal(&card);
	reply["actions"][0]["change"]["terms"]["rate_bps"] = 249.into();
	let marks = score(&card, Ok(&read(reply)));
	assert!(!marks.pass);
	assert_eq!(marks.terms_right + 1, marks.terms_expected);
}

#[test]
fn a_charge_on_the_wrong_account_or_without_a_needed_question_fails() {
	let charge = fixture("charge-by-type");
	let mut reply = ideal(&charge);
	reply["actions"][0]["change"]["account_hint"] = "Monzo".into();
	assert_eq!(score(&charge, Ok(&read(reply))).hint, Some(false));

	let unclear = fixture("charge-no-account");
	let mut reply = ideal(&unclear);
	reply.as_object_mut().unwrap().remove("question");
	let marks = score(&unclear, Ok(&read(reply)));
	assert_eq!(marks.question, Some(false));
	assert!(!marks.pass);
}

#[test]
fn an_unreadable_reply_scores_nothing() {
	let marks = score(&fixture("card-bare"), Err("invalid or incomplete JSON"));
	assert!(!marks.valid && !marks.pass);
}
