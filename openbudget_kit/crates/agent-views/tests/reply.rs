use leptoskit_agent_ui::Value;
use leptoskit_agent_ui::Widgets;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_agent_views::Envelopes;
use openbudget_agent_views::ReplyView;
use serde_json::json;

fn rows() -> Envelopes {
	Envelopes::from_json(&json!([{ "id": "1", "name": "Groceries", "assignedMinor": "5000", "assignedDisplay": "50.00 GBP", "goalUnderfundedMinor": "1234", "goalUnderfundedDisplay": "12.34 GBP" }])).unwrap()
}

const DOCUMENT: &str = r#"# Funding

<DataTable rows={envelopes} columns={["name", "assignedDisplay"]} headers={["Envelope", "Assigned"]} />

<Chart type="bar" title="Assigned (GBP minor units)" labels={pluck(envelopes, "name")} values={pluck(envelopes, "assignedMinorChart")} />

<Var name="extra" value={0} />

<Stepper bind="extra" min={0} max={10} step={1} label="Extra minor units" />

Hypothetical extra: {extra}
"#;

#[test]
fn document_renders_and_inputs_stay_with_the_reply() {
	let owner = reactive_graph::owner::Owner::new();
	owner.with(|| {
		let reply = ReplyView::new(rows(), Widgets::WithoutControls);
		let rendered = reply.render(DOCUMENT);
		assert!(
			rendered.diagnostics.is_empty(),
			"{:?}",
			rendered.diagnostics
		);
		assert!(!rendered.partial);
		let mut tester = WidgetTester::new(move || rendered.element.clone(), 390.0, 900.0).unwrap();
		tester.get_by_text("50.00 GBP").unwrap();
		tester.get_by_text("Assigned (GBP minor units)").unwrap();
		tester.tap(&Finder::label("Increase by 1")).unwrap();
		assert_eq!(reply.value("extra"), Some(Value::Number(1.0)));
		for _ in 0..9 {
			tester.tap(&Finder::label("Increase by 1")).unwrap();
		}
		tester.tap(&Finder::label("Increase by 1")).unwrap();
		assert_eq!(reply.value("extra"), Some(Value::Number(10.0)));
		reply.set_envelopes(rows());
		assert!(
			reply
				.render(&format!("{DOCUMENT}\nMore text."))
				.diagnostics
				.is_empty()
		);
		assert_eq!(reply.value("extra"), Some(Value::Number(10.0)));
		let other = ReplyView::new(rows(), Widgets::All);
		other.render(DOCUMENT);
		assert_eq!(other.value("extra"), Some(Value::Number(0.0)));
	});
}

#[test]
fn input_validation_and_exact_large_amounts() {
	assert!(
		Envelopes::from_json(&json!([{ "id":"1", "name":"A", "assignedMinor":"1.2" }])).is_err()
	);
	assert!(Envelopes::from_json(&json!([{ "id":"1", "name":"A", "assignedMinor": 1 }])).is_err());
	assert!(Envelopes::from_json(&json!(vec![json!({"id":"1", "name":"A"}); 501])).is_err());
	let large = Envelopes::from_json(&json!([{ "id":"1", "name":"A", "assignedMinor":"9007199254740993", "assignedDisplay":"90071992547409.93 GBP" }])).unwrap();
	let reply = ReplyView::new(large, Widgets::All);
	let rendered = reply.render(
		"<DataTable rows={envelopes} columns={[\"assignedMinor\", \"assignedDisplay\"]} />\n",
	);
	assert!(rendered.diagnostics.is_empty());
	let owner = reactive_graph::owner::Owner::new();
	owner.with(|| {
		let tester = WidgetTester::new(move || rendered.element.clone(), 390.0, 400.0).unwrap();
		tester.get_by_text("9007199254740993").unwrap();
		tester.get_by_text("90071992547409.93 GBP").unwrap();
	});
	assert!(
		!reply
			.check("<Chart values={pluck(envelopes, \"assignedMinorChart\")} />\n")
			.is_empty()
	);
}

#[test]
fn reference_is_in_sync() {
	assert_eq!(
		openbudget_agent_views::reference(),
		include_str!("../../../../docs/agent-views/reference.md")
	);
}
