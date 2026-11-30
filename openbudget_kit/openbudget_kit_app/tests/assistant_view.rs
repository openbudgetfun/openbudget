use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::components::assistant_view::ViewContext;
use openbudget_kit_app::components::assistant_view::render;
use openbudget_kit_app::components::assistant_view::validate;
use serde_json::Value;
use serde_json::json;

fn context() -> ViewContext {
	ViewContext {
		entity_id: "entity-a".into(),
		currency: "GBP".into(),
	}
}
fn envelope() -> Value {
	json!({"version":1,"dataset":"envelope_funding","source":{"type":"budget_month","entityId":"entity-a"},"period":{"month":202611},"currencyCode":"GBP","documentTrust":"model","fields":["assignedMinor"],"truncated":false,"document":"# Model explanation\n", "data":{"envelopes":[{"id":"1","name":"Groceries","assignedMinor":"5000","assignedDisplay":"£50.00"}]}})
}
#[test]
fn trusted_rows_are_labeled_separately_from_model_document()
-> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| render(validate(&envelope(), &context()).unwrap(), "reply-1"),
		390.0,
		844.0,
	)?;
	tester.get_by_text("Budget data")?;
	tester.get_by_text("Groceries")?;
	tester.get_by_text("Assigned: £50.00")?;
	tester.get_by_text("Assistant view")?;
	tester.get_by_text("Model explanation")?;
	Ok(())
}
#[test]
fn malformed_and_cross_context_envelopes_are_rejected() {
	for (key, value) in [
		("version", json!(2)),
		("currencyCode", json!("USD")),
		("fields", json!(["unknown"])),
	] {
		let mut input = envelope();
		input[key] = value;
		assert!(validate(&input, &context()).is_none());
	}
	let mut input = envelope();
	input["source"]["entityId"] = json!("entity-b");
	assert!(validate(&input, &context()).is_none());
	let mut input = envelope();
	input["period"]["month"] = json!(202613);
	assert!(validate(&input, &context()).is_none());
	let mut input = envelope();
	input["data"]["envelopes"][0]["assignedMinor"] = json!("1.2");
	assert!(validate(&input, &context()).is_none());
}
#[test]
fn invalid_document_keeps_trusted_rows() -> Result<(), Box<dyn std::error::Error>> {
	let mut input = envelope();
	input["document"] = json!("<NotAWidget />\n");
	let tester = WidgetTester::new(
		move || render(validate(&input, &context()).unwrap(), "reply-1"),
		390.0,
		844.0,
	)?;
	tester.get_by_text("Assigned: £50.00")?;
	assert!(tester.query_by_text("Assistant view")?.is_none());
	Ok(())
}
