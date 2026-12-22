//! Reporting preferences and combined balances on the real picker and settings routes.
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Budgets;
use crate::routes::More;
use crate::test_api::*;

fn home() -> Value {
	json!({"id":"home","name":"Household","ownerId":"test-user","kind":"individual","countryCode":"GB","timeZone":"UTC",
		"accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,"baseCurrencyCode":"GBP","includeInNetWorth":true})
}

async fn settings(api: &mut Fixture) -> WidgetTester {
	crate::navigation::TEST_WIDTH.set(390.);
	let (mut t, _) = mount(
		api.session.clone(),
		More {
			entity_id: "home".into(),
		},
	);
	api.expect("entity/get", Some("test-token"), json!({"entityId":"home"}))
		.await
		.reply(home());
	resize(&mut t, 390., 3200.);
	press(&mut t, &button(En.worth_options())).await;
	for _ in 0..2 {
		let request = api.next().await;
		match request.path.as_str() {
			"settings/get" => {
				assert_eq!(request.body, json!({}));
				request.reply(json!({"reportingCurrencyCode":"GBP"}))
			}
			"entity/get" => request.reply(home()),
			path => panic!("{path}"),
		}
	}
	wait_for(&mut t, "Reporting currency · GBP").await;
	wait_for(&mut t, En.worth_included()).await;
	t
}

#[tokio::test]
async fn reporting_currency_reads_the_stored_value_and_refreshes_after_save() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = settings(&mut api).await;
			t.enter_text(&Finder::label(En.worth_code()), "usd")
				.unwrap();
			press(&mut t, &button(En.worth_save())).await;
			api.expect(
				"settings/update",
				Some("test-token"),
				json!({"reportingCurrencyCode":"USD"}),
			)
			.await
			.reply(json!({"reportingCurrencyCode":"USD"}));
			wait_for(&mut t, En.worth_loading()).await;
			api.expect("settings/get", Some("test-token"), json!({}))
				.await
				.reply(json!({"reportingCurrencyCode":"USD"}));
			wait_for(&mut t, "Reporting currency · USD").await;
		})
		.await;
}

#[tokio::test]
async fn failed_save_keeps_the_stored_currency_and_an_ignored_inclusion_change_is_reported() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = settings(&mut api).await;
			t.enter_text(&Finder::label(En.worth_code()), "ZZZ")
				.unwrap();
			wait_for(&mut t, En.worth_invalid()).await;
			api.quiet().await;
			t.enter_text(&Finder::label(En.worth_code()), "USD")
				.unwrap();
			press(&mut t, &button(En.worth_save())).await;
			api.expect(
				"settings/update",
				Some("test-token"),
				json!({"reportingCurrencyCode":"USD"}),
			)
			.await
			.fail(400, json!({}));
			wait_for(&mut t, En.worth_failed()).await;
			wait_for(&mut t, "Reporting currency · GBP").await;
			press(&mut t, &button(En.worth_exclude())).await;
			api.expect(
				"entity/update",
				Some("test-token"),
				json!({"entityId":"home","includeInNetWorth":false}),
			)
			.await
			.reply(home());
			wait_for(&mut t, En.worth_unsupported()).await;
			wait_for(&mut t, En.worth_included()).await;
		})
		.await;
}

fn view() -> Value {
	json!({"currencyCode":"GBP","asOf":"2026-09-15","assetsMinor":150000,"liabilitiesMinor":-30000,"netWorthMinor":120000,
	"isComplete":true,"hasStaleRates":false,"missingCurrencyCodes":[],"currencies":[],"entities":[],"accounts":[]})
}

#[tokio::test]
async fn picker_shows_the_reporting_currency_assets_liabilities_and_incomplete_budget_badges() {
	LocalSet::new()
		.run_until(async {
			crate::navigation::TEST_WIDTH.set(390.);
			super::READS_WORTH.set(true);
			let mut api = Fixture::new().await;
			let (mut t, _) = mount(api.session.clone(), Budgets::new());
			let mut business = home();
			business["name"] = json!("Studio");
			business["id"] = json!("studio");
			business["baseCurrencyCode"] = json!("USD");
			business["includeInNetWorth"] = json!(false);
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":null}),
			)
			.await
			.reply(json!([home(), business]));
			wait_for(&mut t, "Household").await;
			wait_for(&mut t, "Studio").await;
			let mut requests = vec![];
			for _ in 0..3 {
				let req = api.next().await;
				assert_eq!(req.path, "report/netWorth");
				let mut data = view();
				if req.body["entityIds"].is_null() {
					assert_eq!(
						req.body,
						json!({"entityIds":null,"currencyCode":null,"asOf":null})
					);
					data["isComplete"] = json!(false);
					data["hasStaleRates"] = json!(true);
					data["missingCurrencyCodes"] = json!(["JPY"]);
				} else if req.body["entityIds"] == json!(["studio"]) {
					assert_eq!(req.body["currencyCode"], "USD");
					data["currencyCode"] = json!("USD");
					data["netWorthMinor"] = json!(1234);
				} else {
					assert_eq!(req.body["entityIds"], json!(["home"]));
					assert_eq!(req.body["currencyCode"], "GBP");
					data["isComplete"] = json!(false);
					data["missingCurrencyCodes"] = json!(["EUR"]);
				}
				requests.push(req.body["entityIds"].clone());
				req.reply(data);
			}
			assert!(
				requests.contains(&json!(["home"]))
					&& requests.contains(&json!(["studio"]))
					&& requests.contains(&Value::Null)
			);
			wait_for(&mut t, En.worth_combined()).await;
			wait_for(&mut t, "No rate available · JPY").await;
			wait_for(&mut t, "No rate available · EUR").await;
			wait_for(&mut t, En.worth_stale()).await;
			let text = t.describe();
			for part in ["£1,200.00", "GBP", "£1,500.00", "£300.00", "$12.34", "USD"] {
				assert!(text.contains(part), "{part} in {text}");
			}
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn net_worth_for_entities_forwards_the_ids_and_preserves_an_incomplete_view() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let session = api.session.clone();
			let result = tokio::task::spawn_local(async move {
				session
					.request(|client, token| async move {
						client
							.report_net_worth(
								&token,
								Some(&["home".to_string(), "studio".to_string()]),
								None,
								None,
							)
							.await
					})
					.await
					.unwrap()
			});
			let req = api
				.expect(
					"report/netWorth",
					Some("test-token"),
					json!({"entityIds":["home","studio"],"currencyCode":null,"asOf":null}),
				)
				.await;
			let mut data = view();
			data["isComplete"] = json!(false);
			data["missingCurrencyCodes"] = json!(["JPY"]);
			req.reply(data);
			let result = result.await.unwrap();
			assert_eq!(
				(
					result.assets_minor,
					result.liabilities_minor,
					result.net_worth_minor
				),
				(150000, -30000, 120000)
			);
			assert!(!result.is_complete);
			assert_eq!(result.missing_currency_codes, ["JPY"]);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn picker_loading_retry_and_empty_state_are_independent_of_optional_totals() {
	LocalSet::new()
		.run_until(async {
			crate::navigation::TEST_WIDTH.set(390.);
			super::READS_WORTH.set(true);
			let mut api = Fixture::new().await;
			let (mut t, _) = mount(api.session.clone(), Budgets::new());
			wait_for(&mut t, "Sketching your budgets while they arrive…").await;
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":null}),
			)
			.await
			.fail(400, json!({}));
			wait_for(&mut t, "Could not load your budgets.").await;
			press(&mut t, &button("Retry")).await;
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":null}),
			)
			.await
			.reply(json!([]));
			wait_for(
				&mut t,
				"No budgets yet. Start one and give your money a job.",
			)
			.await;
			t.find(&Finder::label("OpenBudget")).unwrap();
			t.find(&button("Sign out")).unwrap();
			absent(&t, &Finder::text(En.worth_combined()));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn inclusion_changes_only_after_the_budget_confirms_it() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = settings(&mut api).await;
			press(&mut t, &button(En.worth_exclude())).await;
			let mut saved = home();
			saved["includeInNetWorth"] = json!(false);
			api.expect(
				"entity/update",
				Some("test-token"),
				json!({"entityId":"home","includeInNetWorth":false}),
			)
			.await
			.reply(saved.clone());
			wait_for(&mut t, En.worth_loading()).await;
			api.expect("entity/get", Some("test-token"), json!({"entityId":"home"}))
				.await
				.reply(saved);
			wait_for(&mut t, En.worth_excluded()).await;
			wait_for_widget(&mut t, &button(En.worth_include())).await;
		})
		.await;
}

#[tokio::test]
async fn overspent_uncategorized_recurring_and_pending_counts_are_independent() {
	LocalSet::new().run_until(async{
        crate::navigation::TEST_WIDTH.set(390.);
        super::badges::ENABLED.set(true);
        let mut api=Fixture::new().await;
        let (mut t,_)=mount(api.session.clone(),Budgets::new());
        api.expect("entity/list",Some("test-token"),json!({"includeArchived":null})).await.reply(json!([home()]));
        wait_for(&mut t,"Household").await;
        // The summaries read fails first, so each count is read on its own.
        let (mut answered,mut waits)=(0,0);
        while answered<5{
            waits+=1;
            assert!(waits<100,"only {answered} reads arrived");
            t.pump();
            let Ok(request)=tokio::time::timeout(std::time::Duration::from_millis(50),api.next()).await else{continue};
            answered+=1;
            match request.path.as_str(){
                "entity/listSummaries"=>request.fail(500,json!({"error":"internal"})),
                "budget/getMonth"=>request.reply(json!({
                    "entityId":"home","month":202612,"currencyCode":"GBP",
                    "summary":{"month":202612,"incomeMinor":0,"uncategorizedMinor":0,"allocatedMinor":0,"activityMinor":0,"readyToAssignMinor":0,"availableMinor":-50},
                    "categories":[],"envelopes":[{"envelope":{"id":"food","entityId":"home","categoryId":"living","name":"Groceries","sortOrder":0,"isHidden":false},"carryoverMinor":0,"allocatedMinor":0,"activityMinor":-50,"availableMinor":-50,"goalUnderfundedMinor":0}]
                })),
                "recurringTransaction/list"=>{
                    let schedule=json!({"entityId":"home","accountId":"bank","description":"Rent","amountMinor":-100,"frequency":"monthly","nextDate":"2020-01-01","isActive":true});
                    request.reply(json!([schedule,schedule]));
                }
                "transaction/list"=>{
                    assert_eq!(request.body["query"]["uncategorizedOnly"],true);
                    let transaction=json!({"transaction":{"accountId":"bank","date":"2026-01-01","amountMinor":-100},"accountCurrencyCode":"GBP","accountName":"Bank","lines":[]});
                    request.reply(json!({"items":[transaction,transaction,transaction]}));
                }
                "agent/listProposals"=>{
                    assert_eq!(request.body["pendingOnly"],true);
                    request.reply(json!([{"userId":"test-user","entityId":"home","kind":"moveMoney","payloadJson":"{}","summary":"Move","status":"pending"}]));
                }
                path=>panic!("{path}"),
            }
        }
        for label in ["1 overspent","3 uncategorized","2 recurring due","1 proposals"]{
            wait_for(&mut t,label).await;
        }
        api.quiet().await;
    t.find(&Finder::test_id("overspent-warning")).unwrap();
    }).await;
}

/// One summaries read covers every card's overspent, due and pending counts,
/// so a budget list does not cost three reads per budget.
#[tokio::test]
async fn one_summaries_read_gives_every_card_its_counts() {
	LocalSet::new().run_until(async{
        crate::navigation::TEST_WIDTH.set(390.);
        super::badges::ENABLED.set(true);
        let mut api=Fixture::new().await;
        let (mut t,_)=mount(api.session.clone(),Budgets::new());
        let mut studio=home();
        studio["id"]=json!("studio");
        studio["name"]=json!("Studio");
        api.expect("entity/list",Some("test-token"),json!({"includeArchived":null})).await.reply(json!([home(),studio]));
        wait_for(&mut t,"Household").await;
        let mut uncategorized=0;
        for _ in 0..3{
            let request=api.next().await;
            match request.path.as_str(){
                "entity/listSummaries"=>request.reply(json!([
                    {"entity":home(),"month":202612,"overspentEnvelopeCount":2,"dueRecurringCount":1,"pendingProposalCount":3,"uncategorizedCount":9},
                    {"entity":studio.clone(),"month":202612,"overspentEnvelopeCount":0,"dueRecurringCount":4,"pendingProposalCount":0}
                ])),
                "transaction/list"=>{
                    uncategorized+=1;
                    let transaction=json!({"transaction":{"accountId":"bank","date":"2026-01-01","amountMinor":-100},"accountCurrencyCode":"GBP","accountName":"Bank","lines":[]});
                    request.reply(json!({"items":[transaction]}));
                }
                path=>panic!("{path}"),
            }
        }
        assert_eq!(uncategorized,2);
        for label in ["2 overspent","3 proposals","4 recurring due","1 uncategorized"]{
            wait_for(&mut t,label).await;
        }
        api.quiet().await;
    }).await;
}

#[tokio::test]
async fn family_card_and_combined_assets_and_liabilities() {
	LocalSet::new().run_until(async{
        crate::navigation::TEST_WIDTH.set(390.);
        super::READS_WORTH.set(true);
        super::PHONE_FIGURES.set(true);
        let mut api=Fixture::new().await;
        let (mut t,_)=mount(api.session.clone(),Budgets::new());
        let mut family=home();
        family["name"]=json!("Family Budget");
        family["baseCurrencyCode"]=json!("EUR");
        api.expect("entity/list",Some("test-token"),json!({"includeArchived":null})).await.reply(json!([family]));
        wait_for(&mut t,"Family Budget").await;
        t.find(&button("Sign out")).unwrap();
        t.find(&button("New budget")).unwrap();
        for _ in 0..3{
            let request=api.next().await;
            if request.path=="report/monthSummaries"{
                request.reply(json!([{"month":202612,"incomeMinor":0,"uncategorizedMinor":0,"allocatedMinor":0,"activityMinor":0,"readyToAssignMinor":200000,"availableMinor":0}]));
                continue;
            }
            assert_eq!(request.path,"report/netWorth");
            let mut data=view();
            if request.body["entityIds"].is_null(){
                data["currencyCode"]=json!("USD");
                data["assetsMinor"]=json!(1000000);
                data["liabilitiesMinor"]=json!(-250000);
                data["netWorthMinor"]=json!(750000);
            }else{
                data["currencyCode"]=json!("EUR");
                data["assetsMinor"]=json!(1250000);
                data["liabilitiesMinor"]=json!(0);
                data["netWorthMinor"]=json!(1250000);
            }
            request.reply(data);
        }
        wait_for(&mut t,En.worth_combined()).await;
        wait_for(&mut t,"TO ASSIGN").await;
        wait_for(&mut t,"Net worth · EUR €12,500.00").await;
        let rendered=t.describe();
        for expected in ["EUR","€2,000.00","Assets USD $10,000.00","Liabilities USD -$2,500.00"]{
            assert!(rendered.contains(expected),"{expected} in {rendered}");
        }
        assert!(!rendered.contains("overspent"));
        absent(&t,&Finder::test_id("overspent-warning"));
    }).await;
}

#[tokio::test]
async fn archived_budgets_can_reach_restore_after_the_undo_expires() {
	LocalSet::new()
		.run_until(async {
			crate::navigation::TEST_WIDTH.set(390.);
			let mut api = Fixture::new().await;
			let (mut t, _) = mount(api.session.clone(), Budgets::new());
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":null}),
			)
			.await
			.reply(json!([]));
			wait_for(
				&mut t,
				"No budgets yet. Start one and give your money a job.",
			)
			.await;
			resize(&mut t, 390., 2200.);
			press(&mut t, &button("Archived budgets")).await;
			let mut old = home();
			old["archivedAt"] = json!("2026-08-01");
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":true}),
			)
			.await
			.reply(json!([old]));
			wait_for(&mut t, "Household").await;
			t.find(&link("Household")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn personal_and_business_keep_their_currencies_when_reporting_in_euros() {
	LocalSet::new()
		.run_until(async {
			crate::navigation::TEST_WIDTH.set(390.);
			super::READS_WORTH.set(true);
			let mut api = Fixture::new().await;
			let (mut t, _) = mount(api.session.clone(), Budgets::new());
			let mut personal = home();
			personal["name"] = json!("Personal");
			personal["baseCurrencyCode"] = json!("USD");
			let mut company = home();
			company["id"] = json!("studio");
			company["name"] = json!("Business");
			company["kind"] = json!("company");
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":null}),
			)
			.await
			.reply(json!([personal, company]));
			wait_for(&mut t, "Personal").await;
			wait_for(&mut t, "Business").await;
			for _ in 0..3 {
				let request = api.next().await;
				assert_eq!(request.path, "report/netWorth");
				let mut data = view();
				data["currencyCode"] = if request.body["entityIds"].is_null() {
					json!("EUR")
				} else {
					request.body["currencyCode"].clone()
				};
				request.reply(data);
			}
			wait_for(&mut t, En.worth_combined()).await;
			let text = t.describe();
			for code in ["USD", "GBP", "EUR"] {
				assert!(text.contains(code), "{code} in {text}");
			}
		})
		.await;
}

#[tokio::test]
async fn combined_reporting_in_pounds_warns_about_missing_euros() {
	LocalSet::new()
		.run_until(async {
			crate::navigation::TEST_WIDTH.set(390.);
			super::READS_WORTH.set(true);
			let mut api = Fixture::new().await;
			let (mut t, _) = mount(api.session.clone(), Budgets::new());
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":null}),
			)
			.await
			.reply(json!([home()]));
			wait_for(&mut t, "Household").await;
			for _ in 0..2 {
				let request = api.next().await;
				assert_eq!(request.path, "report/netWorth");
				let mut data = view();
				data["isComplete"] = json!(false);
				if request.body["entityIds"].is_null() {
					data["assetsMinor"] = json!(100000);
					data["liabilitiesMinor"] = json!(0);
					data["netWorthMinor"] = json!(100000);
					data["missingCurrencyCodes"] = json!(["EUR"]);
				}
				request.reply(data);
			}
			wait_for(&mut t, "No rate available · EUR").await;
			wait_for_widget(&mut t, &Finder::test_id("incomplete-net-worth")).await;
			t.find(&Finder::label("Leaves out unconverted accounts"))
				.unwrap();
			assert!(t.describe().contains("GBP £1,000.00"));
			press(&mut t, &button("Hide amounts")).await;
			t.pump();
			let text = t.describe();
			for amount in ["1,000.00", "1,500.00", "1,200.00", "300.00"] {
				assert!(!text.contains(amount), "{amount} in {text}");
			}
			assert!(text.contains("••••"));
		})
		.await;
}
