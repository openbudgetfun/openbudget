use openbudget_core::project::purchase::{Link, compare};
use serde_json::{Value, json};
fn fixture() -> Value {
	serde_json::from_str(include_str!("fixtures/desk.json")).unwrap()
}

#[test]
fn exclusive_schedules_keep_provenance_and_unknown_charges() {
	let d = fixture();
	let comparison = compare(&d, "GBP", None, None).unwrap();
	assert_eq!(
		comparison.references["offer:winter"]["url"],
		d["offers"][0]["url"]
	);
	assert_eq!(comparison.references.len(), 3);
	let options = &comparison.report["options"];
	assert_eq!(options[0]["lowMinor"], 50000);
	assert_eq!(options[1]["lowMinor"], 48600);
	assert_eq!(options[1]["lowDate"], "2027-03-08");
	assert_eq!(options[1]["upfrontMinor"], 10000);
	assert_eq!(options[1]["overMinor"], 400);
	assert!(options[2]["totalMinor"].is_null());
	assert!(options[2]["flows"].is_null());
	assert_eq!(options[2]["verified"], false);
	let mut d = fixture();
	d["offers"][0]["expires"] = json!("2027-01-07");
	let expired = compare(&d, "GBP", None, None).unwrap();
	assert!(expired.report["options"][0]["flows"].is_null());
}

#[test]
fn bad_inputs_fail_without_fabricating_prices() {
	for (k, v) in [
		("currency", "EUR"),
		("seller", "<iframe>"),
		("capturedAt", "2027-02-30T00:00:00Z"),
		("url", "javascript:alert(1)"),
		("url", "https://user:pass@example.org/"),
		("size", ""),
	] {
		let mut d = fixture();
		d["offers"][0][k] = json!(v);
		assert!(compare(&d, "GBP", None, None).is_err(), "{k}");
	}
	let mut d = fixture();
	d["offers"][0]["shippingMinor"] = json!(1100);
	assert!(compare(&d, "GBP", None, None).is_err());
	assert!(compare(&fixture(), "EUR", None, None).is_err());
}

#[test]
fn owner_confirmation_applies_only_to_one_payment_in_one_schedule() {
	let mut decision = fixture();
	let mut project = json!({"title":"Studio","scenario":"Setup","flows":[],"currency":"GBP"});
	for field in ["start", "openingMinor", "bufferMinor"] {
		project[field] = decision.as_object_mut().unwrap().remove(field).unwrap();
	}
	decision["projectId"] = json!("project");
	decision["phase"] = json!("Furnish");
	let schedule = compare(&decision, "GBP", Some(&project), None).unwrap();
	let mut link = Link {
		plan_id: "Instalments".into(),
		offer_id: "winter".into(),
		included: Default::default(),
		flows: schedule.report["options"][1]["flows"]
			.as_array()
			.unwrap()
			.clone(),
	};
	let run = |day: &str, link: &Link| {
		let mut plan = project.clone();
		plan["start"] = json!(day);
		compare(&decision, "GBP", Some(&plan), Some(link))
			.unwrap()
			.report["options"]
			.clone()
	};
	for day in ["2027-01-08", "2027-01-09"] {
		let current = run(day, &link);
		assert_eq!(current[1]["outstandingMinor"], 51400);
		assert_eq!(current[1]["flows"][0]["date"], day);
		assert!(link.resolve(1, day, true).is_err());
		link.resolve(0, day, true).unwrap();
		let paid = run(day, &link);
		assert_eq!(paid[1]["totalMinor"], 51400);
		assert_eq!(paid[1]["outstandingMinor"], 41400);
		assert_eq!(paid[1]["nextDue"], "2027-02-08");
		assert_eq!(paid[0]["outstandingMinor"], 50000);
		link.resolve(0, day, false).unwrap();
	}
	link.resolve(0, "2027-01-09", true).unwrap();
	assert_eq!(run("2027-01-08", &link)[1]["outstandingMinor"], 51400);
	let overdue = run("2027-02-09", &link);
	assert_eq!(overdue[1]["outstandingMinor"], 41400);
	assert_eq!(overdue[1]["nextDue"], "2027-02-08");
	assert_eq!(overdue[1]["flows"][0]["date"], "2027-02-09");
	link.resolve(1, "2027-02-09", true).unwrap();
	link.resolve(2, "2027-03-08", true).unwrap();
	let paid = run("2027-03-08", &link);
	assert_eq!(paid[1]["outstandingMinor"], 0);
	assert!(paid[1]["nextDue"].is_null());
}
