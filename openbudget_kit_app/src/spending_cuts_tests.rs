//! Screen and route tests for Cut spending ("Saved from spending").

use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::budget_picker;
use crate::navigation;
use crate::routes::CutSpending;
use crate::routes::FinesAndFees;
use crate::routes::Route;
use crate::test_api::*;

fn sample_review(with_target: bool, pref: &str) -> Value {
	let target = if with_target {
		json!({
			"monthlyTargetMinor": 20_000,
			"currencyCode": "GBP",
			"baselineMonthlySpendMinor": 150_000,
			"baselineWindowDays": 90,
			"baselineSetAt": "2026-11-01T00:00:00Z",
			"note": "Trim recurring bills"
		})
	} else {
		Value::Null
	};
	json!({
		"entityId": "home",
		"entityName": "Household",
		"currencyCode": "GBP",
		"asOfDate": "2026-12-11",
		"lookbackDays": 90,
		"progress": {
			"target": target,
			"baselineMonthlySpendMinor": 150_000,
			"recentMonthlySpendMinor": 135_000,
			"savedPerMonthMinor": 15_000,
			"changeVsBaselineMinor": -15_000,
			"remainingGapMinor": 5_000,
			"targetMet": false,
			"potentialMonthlyCutsMinor": 12_500
		},
		"alreadyReducedEnvelopes": [{
			"name": "Takeaways",
			"id": "env-1",
			"priorMonthlyMinor": 18_000,
			"recentMonthlyMinor": 11_000,
			"savedPerMonthMinor": 7_000
		}],
		"alreadyReducedMerchants": [{
			"name": "Deliveroo",
			"id": null,
			"priorMonthlyMinor": 14_000,
			"recentMonthlyMinor": 9_000,
			"savedPerMonthMinor": 5_000
		}],
		"recurringCharges": [{
			"merchantKey": "netflix",
			"merchantName": "Netflix",
			"cadence": "monthly",
			"source": "detected",
			"latestAmountMinor": 1_799,
			"estimatedMonthlyMinor": 1_799,
			"chargeCount": 3,
			"lastChargedOn": "2026-12-02",
			"priceIncreased": true,
			"priceIncreaseMinor": 200,
			"accountNames": ["Current"],
			"envelopeName": "Streaming",
			"emailSearchTerms": ["Netflix"],
			"note": "Price rose by £2.00 compared with earlier charges."
		}],
		"possibleDuplicates": [{
			"kind": "overlapping_category",
			"title": "Video streaming subscriptions",
			"merchants": ["Netflix", "Disney+"],
			"accounts": ["Current"],
			"dates": ["2026-12-02", "2026-12-05"],
			"amountMinor": 1_099,
			"estimatedMonthlySavingMinor": 1_099,
			"emailSearchTerms": ["Netflix", "Disney+"],
			"explanation": "Two active video streaming subscriptions appeared in the last 90 days."
		}],
		"risingCategories": [{
			"envelopeId": "env-2",
			"envelopeName": "Utilities",
			"priorMonthlyMinor": 12_000,
			"recentMonthlyMinor": 16_000,
			"increaseMonthlyMinor": 4_000,
			"increaseBps": 3_333,
			"explanation": "Monthly spend rose by 33% over the prior period."
		}],
		"frequentSpend": [{
			"merchantKey": "pret",
			"merchantName": "Pret A Manger",
			"visitCount": 18,
			"averageVisitMinor": 450,
			"monthlySpendMinor": 2_700,
			"trimQuarterMonthlyMinor": 675,
			"envelopeName": "Coffee",
			"explanation": "18 visits across the lookback window."
		}],
		"envelopeTrims": [{
			"envelopeId": "env-3",
			"envelopeName": "Dining out",
			"categoryName": "Lifestyle",
			"monthlySpendMinor": 24_000,
			"suggestedTrimMonthlyMinor": 4_800,
			"preference": pref,
			"explanation": "A 20% trim equals £48.00/month."
		}],
		"avoidableFees": {
			"currencyCode": "GBP",
			"totalSpentMinor": 12_000,
			"couldHaveSavedUpToMinor": 6_000,
			"monthlyUpToMinor": 500,
			"hasSavedMinor": 3_000,
			"explanation": "Tracked notices and late fees over the last 12 months."
		},
		"suggestedEmailQueries": [{
			"label": "Netflix price change",
			"queryHint": "from:netflix OR \"Netflix\" plan",
			"reason": "Check whether the subscription tier changed."
		}],
		"assumptions": ["Figures use outgoing transactions in GBP."],
		"disclaimer": "Guidance, not advice. Check charges directly before cancelling.",
		"emailPrivacyNote": "OpenBudget never connects to your email or reads your inbox."
	})
}

#[test]
fn cut_spending_route_round_trips_and_maps_to_more_section() {
	let parsed = Route::parse("/budgets/home/more/cut-spending").unwrap();
	assert_eq!(parsed, Route::CutSpending(CutSpending::new("home")));
	assert_eq!(parsed.href().as_str(), "/budgets/home/more/cut-spending");
	assert_eq!(navigation::entity_id(&parsed).as_deref(), Some("home"));
	assert_eq!(budget_picker::section_of(&parsed), Some("more"));
}

#[tokio::test]
async fn cut_spending_renders_review_updates_target_saves_enjoy_pref_and_links_fines() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, nav) = mount(api.session.clone(), CutSpending::new("home"));
			resize(&mut tester, 390.0, 4000.0);

			api.expect(
				"spendingCut/review",
				Some("test-token"),
				json!({"entityId": "home", "lookbackDays": 90}),
			)
			.await
			.reply(sample_review(true, "cutFirst"));

			wait_for(&mut tester, "Saved from spending").await;
			let tree = tester.describe();
			assert!(tree.contains("Saved from spending"), "{tree}");
			assert!(tree.contains("All figures in GBP"), "{tree}");
			// The saving leads, measured against the target, over the
			// before and recent spending on one scale.
			assert!(tree.contains("75% of the £200.00 target"), "{tree}");
			assert!(tree.contains("Before: £1,500.00/mo"), "{tree}");
			assert!(tree.contains("Recently: £1,350.00/mo"), "{tree}");
			assert!(tree.contains("£125.00 a month more found below"), "{tree}");
			// The range chips sit under the introduction on a phone, not beside it.
			let intro = tester.get_by_text(En.spending_cuts_intro()).unwrap();
			assert!(intro.frame.width > 300.0, "{:?}", intro.frame);
			assert!(tree.contains("Takeaways"), "{tree}");
			assert!(tree.contains("Deliveroo"), "{tree}");
			assert!(tree.contains("Video streaming subscriptions"), "{tree}");
			assert!(tree.contains("Netflix"), "{tree}");
			assert!(tree.contains("Price up £2.00"), "{tree}");
			assert!(tree.contains("Utilities"), "{tree}");
			assert!(tree.contains("Pret A Manger"), "{tree}");
			assert!(tree.contains("Dining out"), "{tree}");
			assert!(
				tree.contains("OpenBudget never connects to your email or reads your inbox."),
				"{tree}"
			);
			assert!(tree.contains("cut_spending"), "{tree}");

			// Inline "Do you enjoy this?" preference action saves and refreshes the review.
			press(&mut tester, &Finder::label("Enjoy for Dining out")).await;
			api.expect(
				"purchase/savePreference",
				Some("test-token"),
				json!({
					"entityId": "home",
					"topic": "enjoyment",
					"statement": "I enjoy spending on Dining out",
					"importance": 5,
					"questionKey": "enjoy_envelope:env-3"
				}),
			)
			.await
			.reply(json!({
				"id": "pref-1",
				"entityId": "home",
				"topic": "enjoyment",
				"statement": "I enjoy spending on Dining out",
				"importance": 5,
				"questionKey": "enjoy_envelope:env-3"
			}));
			api.expect(
				"spendingCut/review",
				Some("test-token"),
				json!({"entityId": "home", "lookbackDays": 90}),
			)
			.await
			.reply(sample_review(true, "enjoy"));

			// Wait for preference save to finish before testing target actions.
			wait_enabled(&mut tester, &Finder::label("Reset baseline")).await;

			// Reset baseline posts resetBaseline = true.
			press(&mut tester, &Finder::label("Reset baseline")).await;
			api.expect(
				"spendingCut/setTarget",
				Some("test-token"),
				json!({
					"entityId": "home",
					"monthlyTargetMinor": 20_000,
					"baselineWindowDays": 90,
					"resetBaseline": true,
					"note": "Trim recurring bills"
				}),
			)
			.await
			.reply(sample_review(true, "enjoy"));

			wait_enabled(&mut tester, &Finder::label("Clear target")).await;

			// Clear target posts spendingCut/clearTarget.
			press(&mut tester, &Finder::label("Clear target")).await;
			api.expect(
				"spendingCut/clearTarget",
				Some("test-token"),
				json!({"entityId": "home"}),
			)
			.await
			.reply(sample_review(false, "enjoy"));

			wait_for(&mut tester, "Save target").await;

			// Avoidable fees card navigates to Fines and fees.
			press(&mut tester, &Finder::label("Open fines and fees")).await;
			assert_eq!(
				nav.current(),
				Route::FinesAndFees(FinesAndFees {
					entity_id: "home".into(),
				})
			);
		})
		.await;
}

#[test]
fn cut_spending_copy_respects_guidance_wording_guardrails() {
	let forbidden = [
		"you should",
		"you must",
		"we recommend",
		"optimal",
		"guaranteed",
		"loophole",
	];
	let messages = [
		En.spending_cuts_title().to_owned(),
		En.spending_cuts_tile_description().to_owned(),
		En.spending_cuts_intro().to_owned(),
		En.spending_cuts_saved_heading().to_owned(),
		En.spending_cuts_target_heading().to_owned(),
		En.spending_cuts_target_invalid().to_owned(),
		En.spending_cuts_mcp_heading().to_owned(),
		En.spending_cuts_mcp_privacy().to_owned(),
		En.spending_cuts_guidance().to_owned(),
	];
	for text in &messages {
		let lower = text.to_lowercase();
		for phrase in forbidden {
			assert!(
				!lower.contains(phrase),
				"forbidden wording `{phrase}` in `{text}`"
			);
		}
	}
}

#[tokio::test]
async fn money_guide_displays_set_spending_cut_target_proposal() {
	use crate::routes::Assistant;

	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Assistant {
				entity_id: "home".into(),
			});

			api.expect("entity/list", Some("test-token"), json!({"includeArchived": null}))
				.await
				.reply(json!([{
					"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
					"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
					"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
					"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
					"updatedAt": "2026-01-01"
				}]));
			api.expect("agent/listConversations", Some("test-token"), json!({"entityId": "home"}))
				.await
				.reply(json!([]));
			api.expect(
				"agent/listProposals",
				Some("test-token"),
				json!({"entityId": "home", "pendingOnly": true}),
			)
			.await
			.reply(json!([{
				"id": "prop-cut-1",
				"userId": "test-user",
				"entityId": "home",
				"conversationId": null,
				"kind": "setSpendingCutTarget",
				"payloadJson": json!({
					"monthlyTargetMinor": 25_000,
					"baselineWindowDays": 90,
					"resetBaseline": true,
					"note": "Trim subscriptions"
				}).to_string(),
				"summary": "Set monthly spending-cut target to £250.00",
				"status": "pending",
				"rulesVersion": null,
				"createdAt": "2026-12-11T09:00:00.000Z"
			}]));

			wait_for(&mut tester, "Set spending-cut target").await;
			let tree = tester.describe();
			assert!(tree.contains("Monthly spending-cut target"), "{tree}");
			assert!(tree.contains("£250.00/month"), "{tree}");
			assert!(tree.contains("90-day baseline"), "{tree}");
		})
		.await;
}

#[tokio::test]
async fn hidden_amounts_remove_copy_actions_and_their_source_text_until_revealed() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), CutSpending::new("home"));
			resize(&mut tester, 390., 8000.);
			api.expect(
				"spendingCut/review",
				Some("test-token"),
				json!({"entityId": "home", "lookbackDays": 90}),
			)
			.await
			.reply(sample_review(true, "cutFirst"));
			wait_for_widget(&mut tester, &button("Copy prompt")).await;
			tester.find(&button("Copy")).unwrap();
			assert!(tester.describe().contains("from:netflix"));
			press(&mut tester, &button("Hide amounts")).await;
			wait_for(&mut tester, En.prefs_export()).await;
			absent(&tester, &button("Copy prompt"));
			absent(&tester, &button("Copy"));
			let hidden = tester.describe();
			for sensitive in ["from:netflix", "cut_spending", "£2.00"] {
				assert!(!hidden.contains(sensitive), "{sensitive} in {hidden}");
			}
			press(&mut tester, &button("Show amounts")).await;
			wait_for_widget(&mut tester, &button("Copy prompt")).await;
			assert!(tester.describe().contains("from:netflix"));
		})
		.await;
}
