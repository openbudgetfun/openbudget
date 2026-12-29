//! Profile and provider cases driven through the native route.
use super::*;
use crate::routes::TaxProfile;

async fn open(api: &mut Fixture, country: &str, kind: &str, stored: Value) -> WidgetTester {
	crate::navigation::TEST_WIDTH.set(390.);
	let (mut t, _) = mount(
		api.session.clone(),
		TaxProfile {
			entity_id: "studio".into(),
		},
	);
	let mut entity = studio();
	entity["countryCode"] = json!(country);
	entity["taxCountryCode"] = json!(country);
	entity["kind"] = json!(kind);
	if country == "GB" && kind == "company" {
		entity["fiscalYearEndMonth"] = json!(5);
		entity["fiscalYearEndDay"] = json!(30);
	}
	let id = json!({"entityId":"studio"});
	api.taxes("entity/get", id.clone()).await.reply(entity);
	let profile = api.taxes("tax/getProfile", id).await;
	wait_for(&mut t, "Loading your tax profile").await;
	profile.reply(if stored.is_null() {
		Value::Null
	} else {
		json!({"entityId":"studio","profileJson":stored.to_string()})
	});
	wait_for(&mut t, "Tax resident of this country").await;
	resize(&mut t, 390., 5200.);
	t
}
fn answer(t: &mut WidgetTester, key: &str, value: Value) {
	let input = Finder::test_id(format!("tax-input-{key}"));
	if t.find(&input).is_ok() {
		let label = t.find(&input).unwrap().props.accessibility_label.clone().unwrap();
		type_into(t, &label, value.as_str().unwrap());
	} else {
		t.tap(&Finder::test_id(format!("tax-answer-{key}-{value}")))
			.unwrap_or_else(|e| panic!("{key} {value}: {e:?}"));
	}
}
fn value_of(t: &WidgetTester, key: &str) -> Option<String> {
	let input = t.find(&Finder::test_id(format!("tax-input-{key}"))).unwrap();
	number_in(t, input.props.accessibility_label.as_deref().unwrap())
}
async fn save(t: &mut WidgetTester, api: &mut Fixture) -> Value {
	t.tap(&button("Save")).unwrap();
	let request = loop {
		let req = api.next().await;
		if req.path == "account/list" {
			req.reply(json!([]));
		} else {
			break req;
		}
	};
	assert_eq!(request.path, "tax/saveProfile");
	assert_eq!(request.body["entityId"], "studio");
	let raw = request.body["profileJson"].as_str().unwrap().to_owned();
	let data: Value = serde_json::from_str(&raw).unwrap();
	assert_eq!(request.body["jurisdiction"], data["jurisdiction"]);
	assert_eq!(request.body["entityKind"], data["entityKind"]);
	request.reply(json!({"entityId":"studio","profileJson":raw}));
	wait_for(t, "Tax profile saved.").await;
	api.quiet().await;
	data
}

#[tokio::test]
async fn every_question_in_each_pack_round_trips_through_save() {
	LocalSet::new()
		.run_until(async {
			let cases: Vec<Value> = serde_json::from_str(include_str!("profiles.json")).unwrap();
			assert_eq!(cases.len(), 10);
			for case in cases {
				let mut api = Fixture::new().await;
				let expected = &case["expected"];
				let mut t = open(
					&mut api,
					expected["jurisdiction"].as_str().unwrap(),
					expected["entityKind"].as_str().unwrap(),
					Value::Null,
				)
				.await;
				for pair in case["answers"].as_array().unwrap() {
					answer(&mut t, pair[0].as_str().unwrap(), pair[1].clone());
				}
				let keys = nodes(&t, "tax-field-")
					.into_iter()
					.map(|(id, ..)| id)
					.collect::<std::collections::BTreeSet<_>>();
				assert_eq!(
					keys,
					case["answers"]
						.as_array()
						.unwrap()
						.iter()
						.map(|p| format!("tax-field-{}", p[0].as_str().unwrap()))
						.collect()
				);
				assert_eq!(&save(&mut t, &mut api).await, expected);
			}
		})
		.await
}

#[tokio::test]
async fn defaults_and_guardrail_answers_in_every_country_and_kind() {
	LocalSet::new().run_until(async{
 for country in ["GB","US","NG","DE"]{for kind in ["individual","soleTrader","company"]{
 let mut api=Fixture::new().await;
 let mut t=open(&mut api,country,kind,Value::Null).await;
 for label in ["Tax resident: Not sure, selected","US person: Not sure, selected"]{t.find(&Finder::label(label)).unwrap();}
 resize(&mut t,390.,844.);
 assert!(nodes(&t,"tax-field-usPerson").into_iter().any(|(_,field,_)|field.size.width>0. && field.x+field.size.width<=390.));
 resize(&mut t,1440.,900.);
 if country=="DE"{assert!(nodes(&t,"tax-field-jointAssessment").into_iter().any(|(_,field,_)|field.size.width>0. && field.size.width<=760.));}
 resize(&mut t,390.,5200.);
 if kind=="individual"{absent(&t,&Finder::text("Linked personal budget"));}
 if country=="GB"&&kind=="individual"{
 for name in ["United Kingdom","Scottish taxpayer","Student loan plan","Postgraduate loan"]{t.find(&Finder::text(name)).unwrap();}
 for name in ["Accounting period end","Associated companies"]{absent(&t,&Finder::text(name));}
 }
 if country=="DE"{for name in ["Spouse also earns wages","State (Land) of the church tax"]{absent(&t,&Finder::text(name));}}
 if country=="US"{absent(&t,&Finder::text("Scottish taxpayer"));t.find(&Finder::text("Filing status")).unwrap();}
 let saved=save(&mut t,&mut api).await;
 assert!(saved.get("taxResident").is_none()&&saved.get("usPerson").is_none());
 match country{
 "GB" if kind=="individual"=>assert_eq!(saved,json!({"jurisdiction":"GB","entityKind":"individual","salesTaxRegistered":false,"scottishTaxpayer":false})),
 "NG"=>{assert_eq!(saved["smallCompanyCeiling"],"ntaGazette");assert_eq!(saved["mneGroupMember"],false);}
 "DE"=>{assert_eq!(saved["jointAssessment"],false);assert_eq!(saved["churchTax"],false);assert!(saved.get("churchTaxState").is_none());assert_eq!(saved["smallBusinessExemption"],true);assert_eq!(saved["children"],0);assert_eq!(saved["einkunftsArt"],"gewerblich");}
 _=>{}
 }
 }}
 }).await
}

#[tokio::test]
async fn existing_answers_clear_and_false_stays_distinct_from_unanswered() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = open(
				&mut api,
				"GB",
				"individual",
				json!({"taxResident":false,"studentLoanPlan":"plan1"}),
			)
			.await;
			t.find(&Finder::label("Tax resident: No, selected"))
				.unwrap();
			t.find(&Finder::label("US person: Not sure, selected"))
				.unwrap();
			answer(&mut t, "studentLoanPlan", Value::Null);
			let v = save(&mut t, &mut api).await;
			assert_eq!(v["taxResident"], false);
			assert!(v.get("usPerson").is_none() && v.get("studentLoanPlan").is_none());
			answer(&mut t, "taxResident", Value::Null);
			answer(&mut t, "usPerson", json!(true));
			answer(&mut t, "studentLoanPlan", json!("plan2"));
			answer(&mut t, "postgraduateLoan", json!(true));
			let v = save(&mut t, &mut api).await;
			assert!(v.get("taxResident").is_none());
			assert_eq!(v["usPerson"], true);
			assert_eq!(v["studentLoanPlan"], "plan2");
			assert_eq!(v["postgraduateLoan"], true);
			let mut t = open(
				&mut api,
				"DE",
				"individual",
				json!({"churchTax":true,"churchTaxState":"hessen","children":2,"statutoryPensionMinor":480025}),
			)
			.await;
			for (key, value) in [("children", "2"), ("statutoryPensionMinor", "4800.25")] {
				assert_eq!(
					value_of(&t, key).as_deref(),
					Some(value)
				);
			}
			answer(&mut t, "churchTaxState", Value::Null);
			answer(&mut t, "children", json!(""));
			let v = save(&mut t, &mut api).await;
			assert!(v.get("churchTaxState").is_none());
			assert_eq!(v["children"], 0);
		})
		.await
}

#[tokio::test]
async fn joint_filers_dependents_and_surviving_spouse() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;
 let mut t=open(&mut api,"US","individual",Value::Null).await;
 for name in ["Your spouse has an SSN","Your spouse is 65 or older"]{absent(&t,&Finder::text(name));}
 answer(&mut t,"filingStatus",json!("marriedFilingJointly"));
 for name in ["Your spouse has an SSN","Your spouse is 65 or older"]{t.find(&Finder::text(name)).unwrap();}
 answer(&mut t,"salesTaxRegistered",json!(true));
 let v=save(&mut t,&mut api).await;
 assert_eq!(v["filingStatus"],"marriedFilingJointly");assert_eq!(v["salesTaxRegistered"],true);
 answer(&mut t,"filingStatus",json!("qualifyingSurvivingSpouse"));
 for (key,value) in [("dependentsUnder17","2"),("dependents17OrOlder","1"),("foreignEarnedIncomeExclusionMinor","5000")]{answer(&mut t,key,json!(value));}
 answer(&mut t,"taxpayer65OrOlder",json!(true));
 let v=save(&mut t,&mut api).await;
 assert_eq!(v["filingStatus"],"qualifyingSurvivingSpouse");assert_eq!(v["taxpayer65OrOlder"],true);assert_eq!(v["spouse65OrOlder"],false);assert_eq!(v["taxpayerHasSsn"],true);assert_eq!(v["foreignEarnedIncomeExclusionMinor"],500000);
 assert_eq!(v["dependents"],json!([{"underSeventeen":true,"hasValidSsn":false},{"underSeventeen":true,"hasValidSsn":false},{"underSeventeen":false,"hasValidSsn":false}]));
 let t=open(&mut api,"US","soleTrader",json!({"filingStatus":"headOfHousehold","salesTaxRegistered":true})).await;
 t.find(&Finder::label("Filing status: Head of household, selected")).unwrap();
 t.find(&Finder::label("Registered for sales tax or VAT: Yes, selected")).unwrap();
 }).await
}

#[tokio::test]
async fn counts_rent_and_pension_validate_and_recover() {
	LocalSet::new()
		.run_until(async {
			for (country, kind, key, bad) in [
				("NG", "individual", "annualRentMinor", "not a number"),
				("DE", "individual", "children", "two"),
				("GB", "company", "associatedCompanies", "two"),
				("DE", "individual", "commuteKmOneWay", "2.5"),
				("DE", "individual", "children", "-1"),
				("DE", "individual", "statutoryPensionMinor", "12.345"),
			] {
				let mut api = Fixture::new().await;
				let mut t = open(&mut api, country, kind, Value::Null).await;
				// A phone's keypad types only what the field takes.
				resize(&mut t, 1024., 5200.);
				answer(&mut t, key, json!(bad));
				t.tap(&button("Save")).unwrap();
				let error = if key.ends_with("Minor") {
					"Enter the amount as a number, such as 4800."
				} else {
					"Enter a whole number of 0 or more."
				};
				wait_for(&mut t, error).await;
				api.quiet().await;
				let (input, expected) = match key {
					"annualRentMinor" => ("1200000", 120000000),
					"statutoryPensionMinor" => ("1,200.5", 120050),
					_ => (" 3 ", 3),
				};
				answer(&mut t, key, json!(input));
				absent(&t, &Finder::text(error));
				assert_eq!(save(&mut t, &mut api).await[key], expected);
			}
		})
		.await
}

#[tokio::test]
async fn failed_or_invalid_profile_retries_and_a_viewer_reads_without_saving() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, _) = mount(
				api.session.clone(),
				TaxProfile {
					entity_id: "studio".into(),
				},
			);
			let id = json!({"entityId":"studio"});
			let mut entity = studio();
			entity["ownerId"] = json!("other");
			entity["linkedPersonalEntityId"] = json!("personal");
			for raw in [
				None,
				Some("not json"),
				Some("[]"),
				Some(r#"{"jurisdiction":"ZZ","entityKind":"individual"}"#),
			] {
				api.taxes("entity/get", id.clone())
					.await
					.reply(entity.clone());
				let req = api.taxes("tax/getProfile", id.clone()).await;
				if let Some(raw) = raw {
					req.reply(json!({"entityId":"studio","profileJson":raw}));
				} else {
					req.fail(500, json!({}));
				}
				wait_for(&mut t, "We couldn't load your tax profile.").await;
				t.tap(&button("Retry")).unwrap();
			}
			api.taxes("entity/get", id.clone()).await.reply(entity);
			api.taxes("tax/getProfile", id.clone())
				.await
				.reply(json!({"entityId":"studio","profileJson":"{\"taxResident\":true}"}));
			api.taxes("member/list", id)
				.await
				.reply(json!([{"userId":"test-user","role":"viewer"}]));
			api.taxes("entity/get", json!({"entityId":"personal"}))
				.await
				.fail(403, json!({}));
			wait_for(&mut t, "Linked personal budget unavailable.").await;
			t.find(&Finder::label("Tax resident: Yes, selected"))
				.unwrap();
			t.find(&Finder::text(
				"Only the owner, an admin or an accountant can edit tax records or export evidence.",
			))
			.unwrap();
			absent(&t, &button("Save"));
			api.quiet().await;
		})
		.await
}

#[tokio::test]
async fn stored_us_status_and_linked_personal_budget_are_visible() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;
 let mut t=open(&mut api,"US","individual",json!({"jurisdiction":"US","entityKind":"individual","salesTaxRegistered":true,"filingStatus":"headOfHousehold"})).await;
 let stored=save(&mut t,&mut api).await;
 assert_eq!(stored["filingStatus"],"headOfHousehold");assert_eq!(stored["salesTaxRegistered"],true);
 let mut api=Fixture::new().await;
 let (mut t,_)=mount(api.session.clone(),TaxProfile{entity_id:"studio".into()});
 let mut entity=studio();entity["linkedPersonalEntityId"]=json!("personal");
 let id=json!({"entityId":"studio"});
 api.taxes("entity/get",id.clone()).await.reply(entity);
 api.taxes("tax/getProfile",id).await.reply(Value::Null);
 let mut person=studio();person["name"]=json!("Home");person["id"]=json!("personal");person["kind"]=json!("individual");
 api.taxes("entity/get",json!({"entityId":"personal"})).await.reply(person);
 wait_for(&mut t,"Home").await;
 t.find(&Finder::text("Changing the linked personal budget is unavailable here.")).unwrap();
 }).await
}

#[tokio::test]
async fn editable_counts_and_amounts_have_empty_zero_and_clear_stored_values() {
	LocalSet::new()
		.run_until(async {
			for (stored, children, pension) in [
				(Value::Null, "", ""),
				(
					json!({"entityKind":"trust","children":2,"statutoryPensionMinor":480025,"churchTax":true}),
					"2",
					"4800.25",
				),
			] {
				let mut api = Fixture::new().await;
				let mut t = open(&mut api, "DE", "individual", stored).await;
				for (key, expected) in [("children", children), ("statutoryPensionMinor", pension)]
				{
					assert_eq!(
						value_of(&t, key).as_deref()
							.unwrap_or_default(),
						expected
					);
					answer(&mut t, key, json!(""));
				}
				answer(&mut t, "churchTax", json!(true));
				t.find(&Finder::label(
					"State (Land) of the church tax: Not specified, selected",
				))
				.unwrap();
				answer(&mut t, "churchTax", json!(false));
				let saved = save(&mut t, &mut api).await;
				assert_eq!(saved["entityKind"], "individual");
				assert_eq!(saved["children"], 0);
				assert_eq!(saved["statutoryPensionMinor"], 0);
				assert_eq!(saved["churchTax"], false);
			}
		})
		.await
}
