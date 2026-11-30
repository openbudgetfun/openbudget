use leptoskit_testing::Finder;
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
	json!({"version":1,"dataset":"envelope_funding","source":{"type":"budget_month","entityId":"entity-a"},"period":{"month":202611},"currencyCode":"GBP","documentTrust":"model","fields":["assignedMinor"],"truncated":false,"textFallback":"Groceries: assigned £50.00.","document":"# Model explanation\n", "data":{"envelopes":[{"id":"1","name":"Groceries","assignedMinor":"5000","assignedDisplay":"£50.00"}]}})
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
	tester.get_by_text("Groceries: assigned £50.00.")?;
	Ok(())
}

#[test]
fn bounded_hypothetical_input_survives_server_data_refresh()
-> Result<(), Box<dyn std::error::Error>> {
	use std::sync::Arc;
	use std::sync::Mutex;

	use leptoskit::native::remember::ScreenState;
	use reactive_graph::owner::Owner;
	let mut input = envelope();
	input["document"] = json!(
		"<Var name=\"extra\" value={0} />\n\n<Stepper bind=\"extra\" min={0} max={2} step={1} label=\"Extra\" />\n\nHypothetical extra: {extra}\n"
	);
	let input = Arc::new(Mutex::new(input));
	let source = input.clone();
	let owner = Owner::new();
	owner.with(|| -> Result<(), Box<dyn std::error::Error>> {
		let screen = ScreenState::new();
		screen.provide();
		let mut tester = WidgetTester::new(
			move || {
				screen.build(|| {
					render(
						validate(&source.lock().unwrap(), &context()).unwrap(),
						"reply-1",
					)
				})
			},
			390.0,
			844.0,
		)?;
		tester.get_by_text("Assigned: £50.00")?;
		tester.tap(&Finder::label("Increase by 1"))?;
		tester.get_by_text("Hypothetical extra: 1")?;
		tester.get_by_text("Assigned: £50.00")?;
		input.lock().unwrap()["data"]["envelopes"][0]["assignedDisplay"] = json!("£60.00");
		input.lock().unwrap()["data"]["envelopes"][0]["assignedMinor"] = json!("6000");
		tester.pump();
		tester.get_by_text("Assigned: £60.00")?;
		tester.get_by_text("Hypothetical extra: 1")?;
		Ok(())
	})
}

#[test]
fn unsupported_unbounded_input_and_links_use_server_fallback()
-> Result<(), Box<dyn std::error::Error>> {
	for document in [
		"<Var name=\"x\" value={0} />\n\n<Stepper bind=\"x\" step={1} />\n",
		"[external](https://example.test)\n",
	] {
		let mut input = envelope();
		input["document"] = json!(document);
		let tester = WidgetTester::new(
			move || render(validate(&input, &context()).unwrap(), "reply"),
			390.0,
			844.0,
		)?;
		tester.get_by_text("Groceries: assigned £50.00.")?;
		assert!(tester.query_by_text("Assistant view")?.is_none());
	}
	Ok(())
}
