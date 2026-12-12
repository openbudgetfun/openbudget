//! Imagine against a stub server: an idea's answers are sent in minor
//! units, the future reads as sentences with its tax, the whole month and
//! the dream's cost, a future is kept only when asked, a hand-built change
//! is sent as it was typed, and a dream can become a goal.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Imagine;
use crate::routes::More;
use crate::routes::budgets::entity_id::more::imagine::GUIDANCE;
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

fn field(id: &str, label: &str, kind: &str, default: i64, choices: Value) -> Value {
	json!({
		"id": id, "label": label, "kind": kind, "defaultValue": default,
		"choices": choices, "hint": null,
	})
}

fn start() -> Value {
	json!({
		"currencyCode": "GBP", "countryCode": "GB", "taxSupported": true,
		"monthlyIncomeMinor": 300_000, "monthlySpendingMinor": 200_000,
		"cashMinor": 4_800_000, "disclaimerKey": "gb",
		"sources": [],
		"ideas": [
			{
				"id": "million", "title": "Earn a million",
				"question": "What if I earned a million a year?",
				"inputs": [
					field("salary", "Pay a year, before tax", "money", 100_000_000, json!([])),
					field("work", "Paid as", "choice", 0, json!([
						{"id": "employed", "label": "An employee", "amountMinor": null,
						 "referenceMinor": null, "referenceCurrencyCode": null, "sourceId": null},
						{"id": "selfEmployed", "label": "Self-employed", "amountMinor": null,
						 "referenceMinor": null, "referenceCurrencyCode": null, "sourceId": null},
					])),
				],
				"sourceIds": [], "caution": null,
			},
			{
				"id": "footballer", "title": "Play professional football",
				"question": "What if I was a professional footballer?",
				"inputs": [field("level", "Where you play", "choice", 0, json!([
					{"id": "leagueTwo", "label": "League Two (average)", "amountMinor": 10_400_000,
					 "referenceMinor": 10_400_000, "referenceCurrencyCode": "GBP",
					 "sourceId": "football-efl-2026"},
					{"id": "mlsMinimum", "label": "MLS (senior minimum)", "amountMinor": 8_320_000,
					 "referenceMinor": 10_400_000, "referenceCurrencyCode": "USD",
					 "sourceId": "mls-2025"},
				]))],
				"sourceIds": ["football-efl-2026", "mls-2025"],
				"caution": "Football pay is reported by the press, not published by the clubs.",
			},
		],
	})
}

fn pay(gross: i64, tax: i64, ni: i64) -> Value {
	json!({
		"countryCode": "GB", "work": "employed", "taxYearLabel": "2026/27",
		"grossAnnualMinor": gross,
		"lines": [
			{"label": "Income tax", "kind": "tax", "annualMinor": tax},
			{"label": "National Insurance (Class 1)", "kind": "contribution", "annualMinor": ni},
		],
		"taxMinor": tax, "contributionsMinor": ni,
		"netAnnualMinor": gross - tax - ni, "netMonthlyMinor": (gross - tax - ni) / 12,
		"effectiveRateBps": if gross == 0 { 0 } else { (tax + ni) * 10_000 / gross },
		"marginalRateBps": 4_700, "supported": true,
		"notes": ["Uses 2026/27 rates."], "sourceUrls": [],
	})
}

fn line(section: &str, label: &str, today: i64, imagined: i64) -> Value {
	json!({"section": section, "label": label, "todayMinor": today, "imaginedMinor": imagined})
}

fn future(title: &str, changes: Value, big_costs: Value) -> Value {
	json!({
		"title": title, "ideaId": "million", "currencyCode": "GBP", "countryCode": "GB",
		"changes": changes,
		"todayGrossAnnualMinor": 4_511_200, "grossEstimated": true,
		"takeHomeToday": pay(4_511_200, 650_840, 260_336),
		"takeHomeImagined": pay(100_000_000, 43_620_300, 2_201_060),
		"budgetMonth": 1,
		"budget": [
			line("pay", "Pay before tax", 375_933, 8_333_333),
			line("deduction", "Income tax", 54_236, 3_635_025),
			line("takeHome", "Money in after tax", 300_000, 4_514_886),
			line("needs", "Rent", 110_000, 110_000),
			line("wants", "Eating out", 30_000, 30_000),
			line("leftOver", "Left over", 100_000, 4_374_886),
		],
		"years": [
			{"year": 0, "todayCashMinor": 4_800_000, "imaginedCashMinor": 4_800_000,
			 "todayNetWorthMinor": 4_800_000, "imaginedNetWorthMinor": 4_800_000},
			{"year": 1, "todayCashMinor": 6_000_000, "imaginedCashMinor": 57_298_632,
			 "todayNetWorthMinor": 6_000_000, "imaginedNetWorthMinor": 57_298_632},
		],
		"bigCosts": big_costs,
		"bufferMinor": 450_000, "firstMonthCashBelowZero": null,
		"notes": ["Savings are kept flat: no growth or inflation."],
		"sources": [{
			"id": "homebuilding-2026", "title": "Homebuilding & Renovating: build costs",
			"url": "https://www.homebuilding.co.uk/advice/how-much-does-it-cost-to-build-a-house",
			"grade": "secondary",
		}],
		"disclaimerKey": "gb",
	})
}

fn kept(id: &str, title: &str, request: Value) -> Value {
	json!({
		"id": id, "entityId": "home", "title": title, "ideaId": "million",
		"requestJson": request.to_string(),
		"takeHomeMonthlyMinor": 4_514_886, "leftOverMonthlyMinor": 4_374_886,
		"currencyCode": "GBP",
	})
}

impl Fixture {
	/// The next request that is not the budget's own reads, which must be
	/// this one exactly.
	async fn imagine(&mut self, path: &str, body: Value) -> Request {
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

	async fn imagine_opened(&mut self, kept: Value) {
		let home = json!({"entityId": "home"});
		self.imagine("imagine/start", home.clone())
			.await
			.reply(start());
		self.imagine("imagine/list", home).await.reply(kept);
	}
}

fn million_request() -> Value {
	json!({"ideaId": "million", "answers": {"salary": 100_000_000, "work": 0}, "changes": []})
}

#[tokio::test]
async fn a_million_shows_its_tax_and_month_and_is_kept_when_asked() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Imagine::new("home"));
			api.imagine_opened(json!([])).await;
			resize(&mut tester, 390.0, 12000.0);
			wait_for(
				&mut tester,
				"Today: about £3,000.00 a month comes in and £2,000.00 goes out, with £48,000.00 in the bank.",
			)
			.await;
			api.quiet().await;

			tester
				.tap(&Finder::aria_role(Role::Radio, "What if I earned a million a year?"))
				.unwrap();
			wait_for_widget(&mut tester, &Finder::label("Pay a year, before tax")).await;
			let salary = tester.find(&Finder::label("Pay a year, before tax")).unwrap();
			assert_eq!(salary.props.aria().description.as_deref(), Some("GBP"));
			assert_eq!(salary.props.value.as_deref(), Some("1000000"));
			let first = tester.find(&Finder::test_id("idea-million")).unwrap().frame;
			let next = tester.find(&Finder::test_id("idea-footballer")).unwrap().frame;
			assert!(first.y + first.height < next.y);
			assert!(first.x >= 0.0 && first.x + first.width <= 390.0);
			press(&mut tester, &button("Imagine it")).await;
			let request = api
				.imagine(
					"imagine/future",
					json!({"entityId": "home", "request": million_request()}),
				)
				.await;
			wait_for(&mut tester, "Imagining…").await;
			request.reply(future(
				"What if I earned a million a year?",
				json!([{
					"kind": "salary", "label": "Pay of a million a year",
					"amountMinor": 100_000_000, "bps": 0, "startMonth": 0, "months": null,
					"work": "employed", "essential": false, "keepsValue": false,
				}]),
				json!([]),
			));
			wait_for(&mut tester, "£45,148.86").await;
			let heading = Finder::aria_role(Role::Heading, "Your imagined future");
			let first = tester.find(&heading).unwrap();
			assert!(first.props.focus_request.is_some());
			assert_eq!(
				first.props.reveal.unwrap().align,
				leptoskit::native::ScrollAlign::Start
			);
			tester
				.find(&Finder::text("£42,148.86 more than today’s £3,000.00."))
				.unwrap();
			tester
				.find(&Finder::text(
					"On £1,000,000.00 a year before tax, about £436,203.00 goes in tax and £22,010.60 in contributions: 45.8% of it. Of each extra £100.00 earned, about £53.00 would be yours to keep.",
				))
				.unwrap();
			tester.find(&Finder::test_id("imagined-budget")).unwrap();
			assert_eq!(tester.find_all(&Finder::text("Left over")).len(), 1);
			tester.find(&Finder::test_id("imagine-net-worth")).unwrap();
			tester.find(&Finder::text(GUIDANCE)).unwrap();
			api.quiet().await;

			press(&mut tester, &button("Keep this future")).await;
			let body = json!({"entityId": "home", "request": million_request(), "id": null});
			api.imagine("imagine/save", body)
				.await
				.reply(kept("k-1", "What if I earned a million a year?", million_request()));
			wait_for(
				&mut tester,
				"Kept “What if I earned a million a year?”. It’s at the top of this page to come back to.",
			)
			.await;
			tester.find(&Finder::test_id("kept-futures")).unwrap();
			api.quiet().await;

			// A different choice leaves the last calculation clearly labelled.
			press(&mut tester, &Finder::aria_role(Role::Radio, "Self-employed")).await;
			wait_for(&mut tester, "Choose “Imagine it again” to include your changes.").await;
			absent(&tester, &heading);
			tester.find(&Finder::test_id("imagined-future")).unwrap();
			tester.find(&Finder::text("Keeping this future won’t include your latest edits.")).unwrap();
			api.quiet().await;

			press(&mut tester, &button("Imagine it again")).await;
			let mut revised = million_request();
			revised["answers"]["work"] = json!(1);
			api.imagine("imagine/future", json!({"entityId": "home", "request": revised}))
				.await
				.reply(future("A million", json!([]), json!([])));
			wait_for_widget(&mut tester, &heading).await;
			absent(&tester, &Finder::text("Previous results"));
			let again = tester.find(&heading).unwrap();
			assert!(again.props.focus_request > first.props.focus_request);
			assert!(again.props.reveal.unwrap().serial > first.props.reveal.unwrap().serial);
			guard(&mut tester, "Imagine");
			let form = tester.find(&Finder::test_id("imagine-form")).unwrap().frame;
			assert!(form.width > 0.0 && form.width <= 768.0, "{form:?}");
		})
		.await;
}

#[tokio::test]
async fn a_hand_built_dream_is_sent_as_typed_and_becomes_a_goal() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Imagine::new("home"));
			api.imagine_opened(json!([])).await;
			resize(&mut tester, 390.0, 12000.0);
			wait_for_widget(&mut tester, &Finder::test_id("idea-own")).await;
			api.quiet().await;

			tester
				.tap(&Finder::aria_role(Role::Radio, "What if… something else?"))
				.unwrap();
			press(&mut tester, &button("Imagine it")).await;
			wait_for(&mut tester, "Add at least one change to imagine.").await;

			tester
				.tap(&Finder::aria_role(Role::Radio, "A big dream to pay for"))
				.unwrap();
			wait_for_widget(&mut tester, &Finder::label("What it costs")).await;
			let cost = tester.find(&Finder::label("What it costs")).unwrap();
			assert_eq!(cost.props.aria().description.as_deref(), Some("GBP"));
			let years = tester.find(&Finder::label("Within how many years")).unwrap();
			assert!(years.props.aria().description.is_none());
			tester
				.enter_text(&Finder::label("Name it (optional)"), "a cabin by the sea")
				.unwrap();
			tester
				.enter_text(&Finder::label("What it costs"), "150000")
				.unwrap();
			tester
				.enter_text(&Finder::label("Within how many years"), "8")
				.unwrap();
			press(&mut tester, &button("Add this change")).await;
			wait_for(&mut tester, "A cabin by the sea: £150,000.00 within 8 years").await;
			api.quiet().await;

			press(&mut tester, &button("Imagine it")).await;
			let change = json!({
				"kind": "bigCost", "label": "a cabin by the sea", "amountMinor": 15_000_000,
				"bps": 0, "startMonth": 0, "months": 96, "work": "employed",
				"essential": false, "keepsValue": false,
			});
			api.imagine(
				"imagine/future",
				json!({"entityId": "home", "request": {"answers": {}, "changes": [change.clone()]}}),
			)
			.await
			.reply(future(
				"A cabin by the sea",
				json!([change]),
				json!([{
					"label": "a cabin by the sea", "amountMinor": 15_000_000, "targetMonths": 96,
					"monthOnTodaysPath": 102, "monthOnImaginedPath": null,
					"monthlySavingNeededMinor": 111_459, "grossAnnualNeededMinor": 6_420_000,
				}]),
			));
			wait_for(&mut tester, "A cabin by the sea costs £150,000.00.").await;
			tester
				.find(&Finder::text(
					"With today’s money it would be paid for in about 9 years. In this future, not within 100 years.",
				))
				.unwrap();
			tester
				.find(&Finder::text(
					"Having it within 8 years takes about £1,114.59 a month put aside, and pay of about £64,200.00 a year before tax.",
				))
				.unwrap();
			tester
				.find(&Finder::aria_role(
					Role::Link,
					"Homebuilding & Renovating: build costs (reported, not official)",
				))
				.unwrap();
			api.quiet().await;

			press(&mut tester, &button("Make a cabin by the sea a goal")).await;
			api.imagine(
				"goal/save",
				json!({
					"entityId": "home", "id": null,
					"request": {
						"kind": "custom", "title": "A cabin by the sea", "answers": {},
						"targetMinor": 15_000_000, "months": 96,
					},
				}),
			)
			.await
			.reply(json!({
				"goal": {
					"id": "g-1", "entityId": "home", "envelopeId": "e-1", "kind": "custom",
					"title": "A cabin by the sea", "targetMinor": 15_000_000,
					"currencyCode": "GBP", "targetDate": "2034-12-31", "answersJson": "{}",
					"growthBps": 0,
				},
				"envelopeName": "A cabin by the sea", "savedMinor": 0,
				"monthlyNeededMinor": 156_250, "monthsLeft": 96, "pace": "needsIncome",
			}));
			wait_for(
				&mut tester,
				"“A cabin by the sea” is now a goal with its own envelope under Goals on your plan.",
			)
			.await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_kept_future_opens_again_and_can_be_forgotten() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Imagine::new("home"));
			let request = json!({
				"title": "Playing in League Two", "ideaId": "footballer",
				"answers": {"level": 0}, "changes": [],
			});
			api.imagine_opened(json!([kept(
				"k-1",
				"Playing in League Two",
				request.clone()
			)]))
			.await;
			resize(&mut tester, 390.0, 12000.0);
			wait_for(
				&mut tester,
				"£45,148.86 a month in after tax, £43,748.86 left over.",
			)
			.await;
			api.quiet().await;

			press(&mut tester, &button("Open Playing in League Two")).await;
			api.imagine(
				"imagine/future",
				json!({"entityId": "home", "request": request}),
			)
			.await
			.reply(future("Playing in League Two", json!([]), json!([])));
			wait_for_widget(&mut tester, &Finder::test_id("imagined-future")).await;
			// The idea's choice is the one kept.
			tester
				.find(&Finder::aria_role(
					Role::Radio,
					"League Two (average), selected",
				))
				.unwrap();
			tester
				.find(&Finder::text(
					"Football pay is reported by the press, not published by the clubs.",
				))
				.unwrap();
			tester.find(&button("Keep the changes")).unwrap();
			api.quiet().await;

			press(&mut tester, &button("Forget Playing in League Two")).await;
			api.imagine("imagine/delete", json!({"entityId": "home", "id": "k-1"}))
				.await
				.reply(Value::Null);
			wait_for(&mut tester, "Forgotten.").await;
			absent(&tester, &Finder::test_id("kept-futures"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn more_leads_to_imagine() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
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
			let row = Finder::aria_role(Role::Link, "Imagine");
			wait_for_widget(&mut tester, &row).await;
			tester.tap(&row).unwrap();
			assert!(matches!(
				navigation.current(),
				crate::routes::Route::Imagine(Imagine { ref entity_id, idea: None }) if entity_id == "home"
			));
		})
		.await;
}
