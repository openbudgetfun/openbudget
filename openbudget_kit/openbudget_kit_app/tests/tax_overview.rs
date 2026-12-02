use leptoskit::prelude::*;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::routes::Route;
use openbudget_kit_app::routes::budgets::entity_id::tax::profile::Fields;
use openbudget_kit_app::routes::budgets::entity_id::tax::profile::Form;

#[test]
fn tax_routes_accept_deep_links() {
	assert!(
		matches!(Route::parse("/budgets/example/tax").unwrap(), Route::Tax(ref tax) if tax.entity_id == "example")
	);
	assert!(
		matches!(Route::parse("/budgets/example/tax/profile").unwrap(), Route::TaxProfile(ref tax) if tax.entity_id == "example")
	);
}
#[test]
fn personal_form_renders_and_changes_answers() -> Result<(), Box<dyn std::error::Error>> {
	let owner = reactive_graph::owner::Owner::new();
	let form = owner.with(|| RwSignal::new(Form::from_json(false, 3, 31, None).unwrap()));
	let mut tester = WidgetTester::new(move || Fields(form), 390.0, 844.0)?;
	tester.get_by_text("Entity kind: Individual")?;
	tester.find(&Finder::label("Tax resident: Not answered"))?;
	tester.tap(&Finder::label("Tax resident: Not answered"))?;
	tester.find(&Finder::label("Tax resident: Yes"))?;
	tester.tap(&Finder::label("Student loan: No student loan"))?;
	tester.find(&Finder::label("Student loan: Plan 1"))?;
	assert!(tester.query_by_text("Associated companies")?.is_none());
	Ok(())
}
#[test]
fn company_form_displays_entity_period() -> Result<(), Box<dyn std::error::Error>> {
	let owner = reactive_graph::owner::Owner::new();
	let form = owner.with(|| {
		RwSignal::new(Form::from_json(true, 12, 31, Some(r#"{"associatedCompanies":2}"#)).unwrap())
	});
	let mut tester = WidgetTester::new(move || Fields(form), 390.0, 844.0)?;
	tester.get_by_text("Entity kind: Company")?;
	tester.get_by_text("Accounting period end: 31/12 (set on the entity)")?;
	tester.get_by_text("Associated companies")?;
	tester.enter_text(&Finder::label("Associated companies"), "4")?;
	assert_eq!(form.get().associated, "4");
	assert_eq!(
		serde_json::from_str::<serde_json::Value>(&form.get().payload("company").unwrap()).unwrap()
			["associatedCompanies"],
		4
	);

	Ok(())
}
#[test]
fn profile_payload_preserves_version_and_validates_count() {
	let mut form = Form::from_json(
		true,
		12,
		31,
		Some(r#"{"version":4,"taxResident":false,"associatedCompanies":2}"#),
	)
	.unwrap();
	let payload: serde_json::Value =
		serde_json::from_str(&form.payload("company").unwrap()).unwrap();
	assert_eq!(payload["version"], 4);
	assert_eq!(payload["taxResident"], false);
	assert_eq!(payload["accountingPeriodEndMonth"], 12);
	assert_eq!(payload["entityKind"], "company");
	form.associated = "-1".into();
	assert!(form.payload("company").is_err());
	form.associated = i64::MAX.to_string();
	assert!(form.payload("company").is_err());
	let legacy =
		Form::from_json(false, 3, 31, Some(r#"{"studentLoanPlan":"postgraduate"}"#)).unwrap();
	let payload: serde_json::Value =
		serde_json::from_str(&legacy.payload("individual").unwrap()).unwrap();
	assert_eq!(payload["postgraduateLoan"], true);
	assert!(payload.get("studentLoanPlan").is_none());
}

#[test]
fn profile_defaults_and_calendar_match_server_contract() {
	for company in [false, true] {
		let kind = if company { "company" } else { "individual" };
		let form = Form::from_json(company, 3, 31, None).unwrap();
		let payload: serde_json::Value =
			serde_json::from_str(&form.payload(kind).unwrap()).unwrap();
		assert!(payload.get("accountingPeriodEndMonth").is_none());
		assert!(payload.get("accountingPeriodEndDay").is_none());
		assert_eq!(payload["salesTaxRegistered"], false);
		assert_eq!(payload["scottishTaxpayer"], false);
	}
	assert!(Form::from_json(true, 2, 29, None).is_ok());
	assert!(Form::from_json(true, 2, 30, None).is_err());
	assert!(Form::from_json(true, 13, 1, None).is_err());
}
