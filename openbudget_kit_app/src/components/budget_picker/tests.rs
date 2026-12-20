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
        for _ in 0..4{
            let request=api.next().await;
            match request.path.as_str(){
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
    }).await;
}
