use std::sync::Arc;
use std::sync::Mutex;

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::components::assistant_view::Ask;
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
fn silent() -> Ask {
	Ask::new(|_| {})
}
fn envelope() -> Value {
	json!({"version":1,"dataset":"envelope_funding","source":{"type":"budget_month","entityId":"entity-a"},"period":{"month":202611},"currencyCode":"GBP","documentTrust":"model","fields":["assignedMinor"],"truncated":false,"textFallback":"Groceries: assigned £50.00.","document":"# Model explanation\n", "data":{"envelopes":[{"id":"1","name":"Groceries","assignedMinor":"5000","assignedDisplay":"£50.00"}]}})
}
fn question() -> Value {
	json!({"version":1,"dataset":"budget_question","source":{"type":"budget_conversation","entityId":"entity-a"},"question":"Which month should I chart?","textFallback":"November 2026 or October 2026.","documentTrust":"model","document":"<Row>\n  <Button action=\"ask\" value=\"2026-11\">November 2026</Button>\n  <Button action=\"ask\" value=\"2026-10\">October 2026</Button>\n</Row>\n"})
}

#[test]
fn trusted_rows_are_labeled_separately_from_model_document()
-> Result<(), Box<dyn std::error::Error>> {
	let ask = silent();
	let tester = WidgetTester::new(
		move || render(validate(&envelope(), &context()).unwrap(), "reply-1", &ask),
		390.0,
		844.0,
	)?;
	tester.get_by_text("Budget data")?;
	tester.get_by_text("Groceries")?;
	tester.get_by_text("£50.00")?;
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
	let ask = silent();
	let tester = WidgetTester::new(
		move || render(validate(&input, &context()).unwrap(), "reply-1", &ask),
		390.0,
		844.0,
	)?;
	tester.get_by_text("£50.00")?;
	assert!(tester.query_by_text("Assistant view")?.is_none());
	tester.get_by_text("Groceries: assigned £50.00.")?;
	Ok(())
}

#[test]
fn bounded_hypothetical_input_survives_server_data_refresh()
-> Result<(), Box<dyn std::error::Error>> {
	use leptoskit::native::remember::ScreenState;
	use leptoskit::reactive::owner::Owner;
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
		let ask = silent();
		let mut tester = WidgetTester::new(
			move || {
				screen.build(|| {
					render(
						validate(&source.lock().unwrap(), &context()).unwrap(),
						"reply-1",
						&ask,
					)
				})
			},
			390.0,
			844.0,
		)?;
		tester.get_by_text("£50.00")?;
		tester.tap(&Finder::label("Increase by 1"))?;
		tester.get_by_text("Hypothetical extra: 1")?;
		tester.get_by_text("£50.00")?;
		input.lock().unwrap()["data"]["envelopes"][0]["assignedDisplay"] = json!("£60.00");
		input.lock().unwrap()["data"]["envelopes"][0]["assignedMinor"] = json!("6000");
		tester.pump();
		tester.get_by_text("£60.00")?;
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
		"<Button action=\"apply\" value=\"x\">Apply</Button>\n",
		"<Button action=\"ask\">No value</Button>\n",
	] {
		let mut input = envelope();
		input["document"] = json!(document);
		let ask = silent();
		let tester = WidgetTester::new(
			move || render(validate(&input, &context()).unwrap(), "reply", &ask),
			390.0,
			844.0,
		)?;
		tester.get_by_text("Groceries: assigned £50.00.")?;
		assert!(tester.query_by_text("Assistant view")?.is_none());
	}
	Ok(())
}

#[test]
fn chart_names_its_currency_and_can_ask_a_follow_up()
-> Result<(), Box<dyn std::error::Error>> {
	let answers = Arc::new(Mutex::new(Vec::new()));
	let recorded = answers.clone();
	let ask = Ask::new(move |text| recorded.lock().unwrap().push(text));
	let mut input = envelope();
	input["document"] = json!(
		"<Chart type=\"bar\" title=\"Assigned (GBP minor units)\" labels={pluck(envelopes, \"name\")} values={pluck(envelopes, \"assignedMinorChart\")} />\n\n<Button action=\"ask\" value=\"Show the next month\">Show the next month</Button>\n"
	);
	let mut tester = WidgetTester::new(
		move || render(validate(&input, &context()).unwrap(), "reply-chart", &ask),
		390.0,
		844.0,
	)?;
	tester.get_by_text("Assigned (GBP minor units)")?;
	tester.tap(&Finder::aria_role(Role::Button, "Show the next month"))?;
	assert_eq!(answers.lock().unwrap().as_slice(), ["Show the next month"]);
	Ok(())
}

#[test]
fn question_choices_answer_through_the_document() -> Result<(), Box<dyn std::error::Error>> {
	let answers = Arc::new(Mutex::new(Vec::new()));
	let recorded = answers.clone();
	let ask = Ask::new(move |text| recorded.lock().unwrap().push(text));
	let mut tester = WidgetTester::new(
		move || render(validate(&question(), &context()).unwrap(), "reply-q", &ask),
		390.0,
		844.0,
	)?;
	tester.get_by_text("Choose an answer")?;
	tester.tap(&Finder::aria_role(Role::Button, "October 2026"))?;
	assert_eq!(answers.lock().unwrap().as_slice(), ["2026-10"]);
	Ok(())
}

#[test]
fn a_question_with_a_foreign_entity_or_unknown_action_uses_text()
-> Result<(), Box<dyn std::error::Error>> {
	let mut foreign = question();
	foreign["source"]["entityId"] = json!("entity-b");
	assert!(validate(&foreign, &context()).is_none());

	let mut unknown = question();
	unknown["document"] = json!(
		"<Button action=\"delete\" value=\"everything\">Delete</Button>\n"
	);
	let ask = silent();
	let tester = WidgetTester::new(
		move || render(validate(&unknown, &context()).unwrap(), "reply-q", &ask),
		390.0,
		844.0,
	)?;
	tester.get_by_text("One question")?;
	tester.get_by_text("Which month should I chart?")?;
	tester.get_by_text("November 2026 or October 2026.")?;
	assert!(tester.query_by_text("Choose an answer")?.is_none());
	Ok(())
}
