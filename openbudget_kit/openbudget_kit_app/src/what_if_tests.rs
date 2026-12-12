//! "What if I bought this" against a stub server: the figures typed are
//! sent in minor units, the plan's checks and charts read as sentences, the
//! guidance and free help are always shown, and a preference is kept only
//! when the person presses Keep.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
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
			let price = tester.find(&Finder::label("Price")).unwrap();
			assert_eq!(price.props.aria().description.as_deref(), Some("GBP"));
			let rate = tester.find(&Finder::label("Interest rate %")).unwrap();
			assert!(rate.props.aria().description.is_none());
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
			let heading = Finder::aria_role(Role::Heading, "Home results");
			let first = tester.find(&heading).unwrap();
			assert!(first.props.focus_request.is_some());
			assert_eq!(
				first.props.reveal.unwrap().align,
				leptoskit::native::ScrollAlign::Start
			);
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
			tester.enter_text(&Finder::label("Price"), "260000").unwrap();
			wait_for(&mut tester, "Previous results").await;
			absent(&tester, &heading);
			api.quiet().await;
			tester.enter_text(&Finder::label("Price"), "250,000").unwrap();
			wait_for_widget(&mut tester, &heading).await;
			guard(&mut tester, "What if");
			resize(&mut tester, 1440.0, 8000.0);
			tester.enter_text(&Finder::label("Price"), "260000").unwrap();
			wait_for(&mut tester, "Previous results").await;
			press(&mut tester, &Finder::aria_role(Role::Radio, "Plan for A car")).await;
			wait_gone(&mut tester, &Finder::text("Previous results")).await;
			absent(&tester, &Finder::test_id("home-results"));
		})
		.await;
}

#[tokio::test]
async fn the_car_currency_follows_the_budget_and_the_chosen_payment_fields() {
	LocalSet::new()
		.run_until(async {
			let api = Fixture::new().await;
			let mut entity = household();
			entity["baseCurrencyCode"] = json!("JPY");
			api.session
				.remember_entities([serde_json::from_value(entity).unwrap()]);
			let (mut tester, _) = mount(
				api.session.clone(),
				WhatIf {
					entity_id: "home".into(),
					kind: Some("car".into()),
				},
			);
			resize(&mut tester, 390.0, 6000.0);
			assert!(!tester.find_all(&Finder::text("JPY")).is_empty());
			for (choice, label) in [
				("PCP", "Final payment to keep it"),
				("Lease", "Monthly rental"),
			] {
				press(
					&mut tester,
					&Finder::aria_role(Role::Radio, format!("Option 1: {choice}")),
				)
				.await;
				wait_for_widget(&mut tester, &Finder::label(label)).await;
				let field = tester.find(&Finder::label(label)).unwrap();
				assert_eq!(field.props.aria().description.as_deref(), Some("JPY"));
				assert!(field.frame.x + field.frame.width <= 390.0);
				let months = tester.find(&Finder::label("Months")).unwrap();
				assert!(months.props.aria().description.is_none());
			}
			absent(&tester, &Finder::label("Final payment to keep it"));
			absent(&tester, &Finder::label("APR %"));
		})
		.await;
}

#[tokio::test]
async fn editing_a_car_while_it_is_being_planned_keeps_the_field_and_does_not_move_focus() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), WhatIf {
				entity_id: "home".into(),
				kind: Some("car".into()),
			});
			opened(&mut api, json!([])).await;
			resize(&mut tester, 1440.0, 8000.0);
			let price = Finder::label("Car price");
			wait_for_widget(&mut tester, &price).await;
			let frame = tester.find(&price).unwrap().frame;
			assert!(frame.width > 0.0 && frame.width <= 768.0, "{frame:?}");
			tester.enter_text(&price, "12000").unwrap();
			press(&mut tester, &button("Show what it would do")).await;
			let request = api.plan("purchase/planCar", json!({
				"entityId": "home",
				"request": {
					"options": [{"label": "Option 1", "type": "hirePurchase", "priceMinor": 1_200_000, "termMonths": 48}],
					"used": false, "horizonMonths": 48,
				},
			})).await;
			tester.enter_text(&price, "14000").unwrap();
			request.reply(json!({
				"currencyCode": "GBP", "horizonMonths": 48,
				"options": [{
					"label": "Option 1", "type": "hirePurchase", "owns": true,
					"monthlyPaymentMinor": 25000, "upfrontMinor": 0, "paymentsMinor": 1200000,
					"finalPaymentMinor": 0, "interestMinor": 0, "runningMinor": 0, "valueAtEndMinor": 0,
					"balanceAtEndMinor": 0, "netCostMinor": 1200000, "netMonthlyCostMinor": 25000,
					"valueByYear": [],
				}],
				"reasons": [], "statedMonthlyValueMinor": 0, "whatIfLabel": "Option 1",
				"whatIf": home_plan()["whatIf"].clone(), "assumptions": [], "sources": [],
				"signposts": [], "disclaimerKey": "gb",
			}));
			wait_for_widget(&mut tester, &Finder::test_id("car-results")).await;
			let old = tester.find(&Finder::aria_role(Role::Heading, "Previous results")).unwrap();
			assert!(old.props.focus_request.is_none());
			assert!(old.props.reveal.is_none());
			assert_eq!(tester.find(&price).unwrap().props.value.as_deref(), Some("14000"));

			// Undoing the edit restores the matching result without a new request.
			tester.enter_text(&price, "12000").unwrap();
			let heading = Finder::aria_role(Role::Heading, "Car results");
			wait_for_widget(&mut tester, &heading).await;
			let restored = tester.find(&heading).unwrap();
			assert!(restored.props.focus_request.is_none());
			assert!(restored.props.reveal.is_none());
			api.quiet().await;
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
			resize(&mut tester, 1440.0, 1100.0);
			tester.find(&row).unwrap();
			tester.tap(&row).unwrap();
			assert!(matches!(
				navigation.current(),
				crate::routes::Route::WhatIf(WhatIf { ref entity_id, kind: None }) if entity_id == "home"
			));
		})
		.await;
}
