//! "What if I bought this" against a stub server: the figures typed are
//! sent in minor units, the plan's checks and charts read as sentences, the
//! guidance and free help are always shown, and a preference is kept only
//! when the person presses Keep.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::More;
use crate::routes::WhatIf;
use crate::routes::budgets::entity_id::more::what_if::GUIDANCE;
use crate::test_api::*;

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 4, "fiscalYearEndDay": 5,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn months(without: i64, with: i64) -> Value {
	Value::Array(
		(0..=60)
			.map(|month| {
				json!({
					"month": month,
					"baselineCashMinor": without + month * 10_000,
					"scenarioCashMinor": with + month * 5_000,
					"baselineNetWorthMinor": without + month * 10_000,
					"scenarioNetWorthMinor": with + month * 12_000,
					"assetMinor": 0, "liabilityMinor": 0
				})
			})
			.collect(),
	)
}

fn equity(growth: i32, step: i64) -> Value {
	json!({
		"id": match growth { 0 => "low", 300 => "high", _ => "expected" },
		"annualGrowthBps": growth,
		"years": (0..=25).map(|year| json!({
			"year": year,
			"valueMinor": 25_000_000 + year * step,
			"balanceMinor": 22_500_000 - year * 900_000,
			"equityMinor": 2_500_000 + year * (step + 900_000),
		})).collect::<Vec<_>>(),
		"firstNegativeEquityYear": null,
		"rentBuyBreakEvenYear": if growth == 0 { Value::Null } else { json!(9) },
	})
}

fn source(id: &str, title: &str, url: &str) -> Value {
	json!({"id": id, "title": title, "url": url})
}

fn home_plan() -> Value {
	json!({
		"currencyCode": "GBP",
		"loanMinor": 22_500_000, "ltvBps": 9_000, "ltvBandBps": 9_000,
		"depositForLowerBandMinor": 1_250_000,
		"initialRateBps": 450, "rateIsTypical": false, "reversionRateBps": 600,
		"initialPaymentMinor": 125_062, "reversionPaymentMinor": 141_000,
		"interestOnlyPaymentMinor": 84_375, "totalInterestMinor": 15_000_000,
		"balanceAtEndMinor": 0, "monthsToOwn": 300,
		"propertyTaxMinor": 0, "buyingCostsMinor": 300_000,
		"upfrontCashMinor": 2_800_000, "monthlyOwningMinor": 145_895,
		"stressedPaymentMinor": 162_000, "loanToIncomeHundredths": 375,
		"checks": [
			{"id": "cash-for-upfront", "status": "met", "actual": 3_000_000, "target": 2_800_000, "gapMinor": null},
			{"id": "payment-share", "status": "notMet", "actual": 4_200, "target": 3_500, "gapMinor": null},
			{"id": "stressed-surplus", "status": "notMet", "actual": -12_000, "target": 0, "gapMinor": 12_000},
		],
		"monthsUntilCashReady": null,
		"growthCases": [equity(0, 0), equity(200, 500_000), equity(300, 750_000)],
		"rentVsBuy": (1..=25).map(|year| json!({
			"year": year, "buyWealthMinor": year * 1_000_000, "rentWealthMinor": year * 800_000,
		})).collect::<Vec<_>>(),
		"marketTrend": null,
		"whatIf": {
			"months": months(3_000_000, 200_000),
			"surplusNowMinor": 80_000, "surplusAfterMinor": -20_000, "shortfallMinor": 20_000,
			"cuts": [{"name": "Eating out", "envelopeId": "e1", "monthlyMinor": 15_000, "cutMinor": 15_000}],
			"cutsCoverShortfall": false, "incomeNeededMinor": 5_000,
			"firstMonthCashBelowZero": null, "baselineNotes": [],
		},
		"assumptions": ["Prices grow 2% a year in the middle case."],
		"sources": [source("ukhpi", "UK House Price Index", "https://www.gov.uk/government/collections/uk-house-price-index-reports")],
		"signposts": [source("moneyhelper-mortgage-advice", "MoneyHelper: choosing a mortgage adviser", "https://www.moneyhelper.org.uk/en/homes/buying-a-home/choosing-a-mortgage-adviser")],
		"disclaimerKey": "gb",
	})
}

fn preference(id: &str, statement: &str) -> Value {
	json!({
		"id": id, "entityId": "home", "topic": "family", "statement": statement,
		"importance": 4, "createdAt": "2026-12-06T09:00:00.000Z",
		"updatedAt": "2026-12-06T09:00:00.000Z"
	})
}

impl Fixture {
	/// The next request that is not the budget's own reads, which must be
	/// this one exactly.
	async fn plan(&mut self, path: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			match request.path.as_str() {
				"entity/list" => {
					request.reply(json!([household()]));
					continue;
				}
				"account/list" => {
					request.reply(json!([]));
					continue;
				}
				_ => {}
			}
			assert_eq!(request.path, path, "{}", request.body);
			assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
			assert_eq!(request.body, body, "body of {path}");
			return request;
		}
	}
}

/// Answers the screen's first read, of what matters to the person, and
/// the budget's own reads if they come first.
async fn opened(api: &mut Fixture, preferences: Value) {
	let mut listed = false;
	while !listed {
		let request = api.next().await;
		match request.path.as_str() {
			"entity/list" => request.reply(json!([household()])),
			"account/list" => request.reply(json!([])),
			"purchase/listPreferences" => {
				assert_eq!(request.body, json!({"entityId": "home"}));
				listed = true;
				request.reply(preferences.clone());
			}
			other => panic!("unexpected request to {other}"),
		}
	}
}

#[tokio::test]
async fn a_home_plan_sends_the_typed_figures_and_reads_back_as_sentences() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				WhatIf {
					entity_id: "home".into(),
					kind: None,
				},
			);
			opened(&mut api, json!([])).await;
			resize(&mut tester, 390.0, 6000.0);
			wait_for(&mut tester, "What if I bought…").await;
			// Nothing is worked out until asked.
			api.quiet().await;

			// A missing price is explained, and nothing is sent.
			press(&mut tester, &button("Show what it would do")).await;
			wait_for(&mut tester, "Enter the price.").await;
			api.quiet().await;

			tester
				.enter_text(&Finder::label("Price"), "250,000")
				.unwrap();
			tester.enter_text(&Finder::label("Deposit"), "25000").unwrap();
			tester
				.enter_text(&Finder::label("Interest rate %"), "4.5")
				.unwrap();
			tester
				.tap(&Finder::aria_role(Role::Radio, "House prices: England"))
				.unwrap();
			press(&mut tester, &button("Show what it would do")).await;
			let request = api
				.plan(
					"purchase/planHome",
					json!({
						"entityId": "home",
						"request": {
							"priceMinor": 25_000_000, "depositMinor": 2_500_000,
							"termMonths": 300, "initialRateBps": 450, "initialMonths": 24,
							"repayment": "repayment", "buyerType": "firstTime",
							"taxRegion": "GB-ENG-NI", "marketRegion": "england",
						},
					}),
				)
				.await;
			wait_for(&mut tester, "Working it out…").await;
			request.reply(home_plan());
			wait_for(&mut tester, "You’d own it outright after 25 years.").await;
			tester.find(&Finder::text("£1,250.62")).unwrap();
			tester
				.find(&Finder::label(
					"Payment compared with take-home pay: Not yet. 42% of take-home pay; above 35% is often stretched.",
				))
				.unwrap();
			tester
				.find(&Finder::label(
					"Money left if rates rose 3 points: Not yet. £120.00 short each month.",
				))
				.unwrap();
			wait_for(
				&mut tester,
				"That leaves £200.00 a month to find. Even after the cuts below, it needs about £50.00 more take-home pay a month.",
			)
			.await;
			// Each chart is an image named by the sentence beneath it.
			tester
				.find(&Finder::label(
					"What you own minus what you owe, over 5 years: £36,000.00 without the home, £9,200.00 with it.",
				))
				.unwrap();
			tester
				.find(&Finder::test_id("what-if-equity"))
				.unwrap();
			tester
				.find(&Finder::label("After 25 years, buying leaves you with £250,000.00 and renting while investing the difference leaves £200,000.00. Buying comes out ahead from year 9."))
				.unwrap();
			tester.find(&Finder::text(GUIDANCE)).unwrap();

			// An answer says when the form has moved on from it, and stops
			// saying so once the form is as it was.
			let earlier = Finder::test_id("what-if-earlier");
			assert!(tester.find(&earlier).is_err());
			let place = |tester: &WidgetTester, label: &str| {
				let label = tester.find(&Finder::text(label)).unwrap().frame;
				let price = tester.find(&Finder::label("Price")).unwrap().frame;
				(label.y, label.height, price.y)
			};
			let before = place(&tester, "You'd pay");
			tester
				.enter_text(&Finder::label("Price"), "300,000")
				.unwrap();
			tester.pump();
			tester.find(&earlier).unwrap();
			// The figure above the form stays and nothing moves, so a phone
			// keeps its keyboard and the box its place.
			assert_eq!(place(&tester, "Before your change"), before);
			tester.find(&Finder::text("£1,250.62")).unwrap();
			tester
				.enter_text(&Finder::label("Price"), "250,000")
				.unwrap();
			tester.pump();
			assert!(tester.find(&earlier).is_err());

			// Cash that is gone from the start has no "month 0".
			press(&mut tester, &button("Show what it would do")).await;
			let request = api.next().await;
			assert_eq!(request.path, "purchase/planHome");
			let mut plan = home_plan();
			plan["whatIf"]["firstMonthCashBelowZero"] = json!(0);
			request.reply(plan);
			wait_for(
				&mut tester,
				"The cash to pay at the start is more than the cash you have.",
			)
			.await;

			// Free help opens the page it names.
			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(
				&mut tester,
				&Finder::aria_role(Role::Link, "MoneyHelper: choosing a mortgage adviser"),
			)
			.await;
			tokio::time::timeout(WAIT, async {
				while crate::receipt_entry::TEST_OPENED
					.with_borrow(|opened| opened.as_ref().is_none_or(Vec::is_empty))
				{
					tester.pump();
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				}
			})
			.await
			.expect("the link should open");
			assert_eq!(
				crate::receipt_entry::TEST_OPENED.take().unwrap(),
				["https://www.moneyhelper.org.uk/en/homes/buying-a-home/choosing-a-mortgage-adviser"]
			);
			api.quiet().await;
			guard(&mut tester, "What if");
		})
		.await;
}

#[tokio::test]
async fn a_preference_is_kept_only_when_asked_and_can_be_forgotten() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				WhatIf {
					entity_id: "home".into(),
					kind: Some("car".into()),
				},
			);
			opened(&mut api, json!([preference("p1", "Time with my kids")])).await;
			resize(&mut tester, 390.0, 6000.0);
			wait_for(&mut tester, "Time with my kids").await;
			// The car form opens from the link that asked for it.
			tester
				.find(&Finder::aria_role(Role::Radio, "Plan for A car, selected"))
				.unwrap();

			tester
				.enter_text(
					&Finder::label("Something that matters"),
					"Driving to the coast",
				)
				.unwrap();
			tester
				.tap(&Finder::aria_role(Role::Radio, "About: Enjoyment"))
				.unwrap();
			tester
				.tap(&Finder::aria_role(Role::Radio, "Matters: 5 of 5"))
				.unwrap();
			api.quiet().await;
			press(&mut tester, &button("Keep this")).await;
			api.plan(
				"purchase/savePreference",
				json!({
					"entityId": "home", "topic": "enjoyment",
					"statement": "Driving to the coast", "importance": 5, "id": null,
				}),
			)
			.await
			.reply(json!({
				"id": "p2", "entityId": "home", "topic": "enjoyment",
				"statement": "Driving to the coast", "importance": 5,
				"createdAt": "2026-12-06T10:00:00.000Z", "updatedAt": "2026-12-06T10:00:00.000Z"
			}));
			wait_for(&mut tester, "Enjoyment · 5 of 5").await;

			press(&mut tester, &button("Forget Time with my kids")).await;
			api.plan(
				"purchase/deletePreference",
				json!({"entityId": "home", "id": "p1"}),
			)
			.await
			.reply(Value::Null);
			wait_gone(&mut tester, &Finder::text("Time with my kids")).await;
			tester.find(&Finder::text("Driving to the coast")).unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn more_leads_to_what_if_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
			// More reads the budget and its accounts; answer whatever it asks.
			let mut requests =
				std::mem::replace(&mut api.requests, tokio::sync::mpsc::unbounded_channel().1);
			tokio::task::spawn_local(async move {
				while let Some(request) = requests.recv().await {
					match request.path.as_str() {
						"entity/list" => request.reply(json!([household()])),
						_ => request.reply(json!([])),
					}
				}
			});
			let row = Finder::aria_role(Role::Link, "What if I bought…");
			wait_for_widget(&mut tester, &row).await;
			let project = Finder::aria_role(Role::Link, "Project forecast");
			resize(&mut tester, 390.0, 1100.0);
			tester.find(&project).unwrap();
			resize(&mut tester, 1440.0, 1100.0);
			tester.find(&project).unwrap();
			tester.find(&row).unwrap();
			tester.tap(&row).unwrap();
			assert!(matches!(
				navigation.current(),
				crate::routes::Route::WhatIf(WhatIf { ref entity_id, kind: None }) if entity_id == "home"
			));
		})
		.await;
}

#[tokio::test]
async fn project_draft_switches_cash_paths_locally() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				WhatIf {
					entity_id: "home".into(),
					kind: Some("project".into()),
				},
			);
			opened(&mut api, json!([])).await;
			resize(&mut tester, 390.0, 6000.0);
			wait_for(&mut tester, "Project forecast").await;
			press(&mut tester, &button("Open saved drafts")).await;
			api.plan("project/forecast", json!({"entityId":"home","operation":"baseline","request":"{}"}))
				.await
				.reply(json!(json!({"projects":[{"projectId":"draft","revision":1,"title":"Move"}]}).to_string()));
			wait_for(&mut tester, "Open Move · v1").await;
			press(&mut tester, &button("Open Move · v1")).await;
			let request = api
				.plan(
					"project/forecast",
					json!({
						"entityId":"home","operation":"open","request":json!({"projectId":"draft"}).to_string()
					}),
				)
				.await;
			let draft = json!({
				"projectId":"draft","revision":1,
				"plan":{"title":"Move","currency":"GBP","scenario":"Overlap","start":"2027-01-01",
					"openingMinor":47000,"bufferMinor":0,"flows":[{"label":"Old rent","phase":"Move","date":"2027-01-12","amountMinor":60000,"kind":"cost","months":1,"optional":true}]},
				"report":{
					"baseline":{"lowMinor":47000,"gapMinor":0,"lowDate":"2027-01-01","endMinor":47000,"rows":[]},
					"staged":{"lowMinor":-13000,"gapMinor":13000,"lowDate":"2027-01-12","firstBreach":"2027-01-12",
						"endMinor":-13000,"rows":[{"phase":"Move","label":"Old rent","date":"2027-01-12","deltaMinor":-60000,"cashMinor":-13000}]}
				}
			});
			request.reply(json!(draft.to_string()));
			wait_for(&mut tester, "Low · 2027-01-12").await;
			tester.find(&Finder::text("£130.00")).unwrap();
			press(&mut tester, &Finder::aria_role(Role::Radio, "Baseline")).await;
			wait_for(&mut tester, "Low · 2027-01-01").await;
			press(&mut tester, &Finder::aria_role(Role::Radio, "Overlap")).await;
			wait_for(&mut tester, "Low · 2027-01-12").await;
			api.quiet().await;
		})
		.await;
}
