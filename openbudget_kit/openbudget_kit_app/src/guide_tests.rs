//! Money Guide against a stub server: a suggestion changes nothing until
//! Apply or Not now, a money move can be undone, leaving mid-request is
//! safe, and the composer and its guidance line stay pinned at every width.

use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::widths::testing::nodes;
use crate::routes::Assistant;
use crate::routes::More;
use crate::routes::Navigation;
use crate::test_api::*;

const GUIDANCE: &str = "Guidance, not advice. The guide reads your budget to answer and can be wrong. Check before you act; it never moves money without your yes.";

fn studio() -> Value {
	json!({
		"id": "studio", "name": "Studio", "ownerId": "test-user", "kind": "company",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "ledger", "fiscalYearEndMonth": 3, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn proposal(status: &str) -> Value {
	json!({
		"__className__": "AgentProposal",
		"id": "p1", "userId": "test-user", "entityId": "studio", "conversationId": "c1",
		"kind": "moveMoney",
		"payloadJson": json!({
			"entityId": "studio", "fromEnvelopeId": "groceries", "toEnvelopeId": "holidays",
			"amountMinor": 5000, "month": 202612, "reason": "Holidays is short this month."
		}).to_string(),
		"summary": "Move £50.00 from Groceries to Holidays",
		"status": status, "rulesVersion": null, "createdAt": "2026-12-03T09:00:00.000Z"
	})
}

fn envelope(id: &str, name: &str, available: i64) -> Value {
	json!({
		"envelope": {
			"id": id, "name": name, "entityId": "studio", "categoryId": "daily",
			"sortOrder": 0, "isHidden": false, "createdAt": "now", "updatedAt": "now"
		},
		"carryoverMinor": 0, "allocatedMinor": available, "activityMinor": 0,
		"availableMinor": available, "goalUnderfundedMinor": 0
	})
}

fn december(groceries: i64, holidays: i64) -> Value {
	json!({
		"entityId": "studio", "month": 202612, "currencyCode": "GBP",
		"summary": {
			"month": 202612, "incomeMinor": 0, "uncategorizedMinor": 0, "fxDifferenceMinor": 0,
			"allocatedMinor": 0, "activityMinor": 0, "overspentLastMonthMinor": 0,
			"assignedInFutureMinor": 0, "readyToAssignMinor": 0, "availableMinor": 0
		},
		"categories": [],
		"envelopes": [envelope("groceries", "Groceries", groceries), envelope("holidays", "Holidays", holidays)],
	})
}

impl Fixture {
	/// The next request that is not the wide sidebar's account read, which
	/// must be this one exactly.
	async fn guide(&mut self, path: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			if request.path == "account/list" {
				request.reply(json!([]));
				continue;
			}
			assert_eq!(request.path, path, "{}", request.body);
			assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
			assert_eq!(request.body, body, "body of {path}");
			return request;
		}
	}

	/// Answers the read of the suggestions, and of December when one waits.
	async fn suggestions(&mut self, waiting: bool) {
		self.guide(
			"agent/listProposals",
			json!({"entityId": "studio", "pendingOnly": true}),
		)
		.await
		.reply(if waiting {
			json!([proposal("pending")])
		} else {
			json!([])
		});
		if waiting {
			self.guide(
				"budget/getMonth",
				json!({"entityId": "studio", "month": 202612}),
			)
			.await
			.reply(december(12_000, 1_000));
		}
	}
}

/// Opens Money Guide and answers its first reads.
async fn ready(api: &mut Fixture, waiting: bool) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(
		api.session.clone(),
		Assistant {
			entity_id: "studio".into(),
		},
	);
	api.guide("entity/list", json!({"includeArchived": null}))
		.await
		.reply(json!([studio()]));
	api.guide("agent/listConversations", json!({"entityId": "studio"}))
		.await
		.reply(json!([{"id": "c1", "entityId": "studio", "title": "Holiday money"}]));
	api.suggestions(waiting).await;
	wait_for(&mut tester, "What’s overspent?").await;
	(tester, navigation)
}

#[tokio::test]
async fn a_suggestion_changes_nothing_until_apply_and_its_move_can_be_undone() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, true).await;
			resize(&mut tester, 390.0, 2000.0);
			tester
				.find(&Finder::text("Move £50.00 from Groceries to Holidays"))
				.unwrap();
			tester
				.find(&Finder::text("Available in December 2026"))
				.unwrap();
			// Now → After, read from the month the server sent.
			tester
				.find(&Finder::label("Groceries: now £120.00, after £70.00"))
				.unwrap();
			tester
				.find(&Finder::label("Holidays: now £10.00, after £60.00"))
				.unwrap();
			tester
				.find(&Finder::text("Holidays is short this month."))
				.unwrap();
			// Reading the card sends nothing.
			api.quiet().await;

			tester.tap(&button("Move £50.00")).unwrap();
			let apply = api
				.guide("agent/applyProposal", json!({"proposalId": "p1"}))
				.await;
			wait_for(&mut tester, "Applying the change…").await;
			apply.reply(proposal("applied"));
			wait_for(
				&mut tester,
				"Moved £50.00 from Groceries to Holidays in December 2026.",
			)
			.await;
			api.suggestions(false).await;
			absent(
				&tester,
				&Finder::text("Move £50.00 from Groceries to Holidays"),
			);

			tester.tap(&button("Undo the move")).unwrap();
			api.guide(
				"budget/moveMoney",
				json!({
					"entityId": "studio", "month": 202612, "fromEnvelopeId": "holidays",
					"toEnvelopeId": "groceries", "amountMinor": 5000
				}),
			)
			.await
			.reply(december(12_000, 1_000));
			wait_for(&mut tester, "Undone. £50.00 is back in Groceries.").await;
			api.suggestions(false).await;
			absent(&tester, &button("Undo the move"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn not_now_dismisses_exactly_and_a_refused_apply_says_nothing_changed() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, true).await;
			resize(&mut tester, 390.0, 2000.0);
			tester.tap(&button("Move £50.00")).unwrap();
			api.guide("agent/applyProposal", json!({"proposalId": "p1"}))
				.await
				.fail(400, json!({"message": "resolved"}));
			wait_for(
				&mut tester,
				"This change could not be applied, so nothing changed.",
			)
			.await;
			api.suggestions(true).await;

			tester
				.tap(&button("Not now: Move £50.00 from Groceries to Holidays"))
				.unwrap();
			api.guide("agent/dismissProposal", json!({"proposalId": "p1"}))
				.await
				.reply(proposal("dismissed"));
			wait_for(
				&mut tester,
				"Not now: Move £50.00 from Groceries to Holidays. Nothing was changed.",
			)
			.await;
			api.suggestions(false).await;
			absent(&tester, &button("Move £50.00"));
			api.quiet().await;
		})
		.await;
}

/// The reported panic: a reply that lands after the page has gone used to
/// read the page's disposed state. Leaving mid-request is now quiet.
#[tokio::test]
async fn leaving_mid_request_drops_the_reply_without_a_panic() {
	// Replies run in spawned tasks, whose panics the runtime catches; a hook
	// records any panic on this test's thread so the test can fail on it.
	static PANICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
	let previous = std::panic::take_hook();
	std::panic::set_hook(Box::new(move |info| {
		if std::thread::current()
			.name()
			.is_some_and(|name| name.contains("leaving_mid_request"))
		{
			PANICKED.store(true, std::sync::atomic::Ordering::SeqCst);
		}
		previous(info);
	}));
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, false).await;
			tester.tap(&button("What’s overspent?")).unwrap();
			// A suggested question fills the composer and sends nothing.
			api.quiet().await;
			tester.tap(&button("Send")).unwrap();
			let chat = api
				.guide(
					"agent/chatComplete",
					json!({"entityId": "studio", "conversationId": null, "message": "What’s overspent?"}),
				)
				.await;
			wait_for(&mut tester, "Money Guide is responding…").await;
			navigation.navigate(More {
				entity_id: "studio".into(),
			});
			// The page is gone, and with its last build its state.
			wait_gone(&mut tester, &Finder::text("Money Guide is responding…")).await;
			chat.reply(json!("c2"));
			for _ in 0..20 {
				tokio::time::sleep(std::time::Duration::from_millis(5)).await;
				tester.pump();
			}
			// Nothing follows the dropped reply: no reopening, no reads.
			let mut others = Vec::new();
			while let Ok(Ok(Some(request))) =
				tokio::time::timeout(std::time::Duration::from_millis(80), async {
					Ok::<_, ()>(api.requests.recv().await)
				})
				.await
			{
				others.push(request.path.clone());
				request.reply(json!([]));
			}
			assert!(
				others.iter().all(|path| !path.starts_with("agent/")),
				"{others:?}"
			);
			assert!(
				!PANICKED.load(std::sync::atomic::Ordering::SeqCst),
				"a reply reached the page after it had gone"
			);
		})
		.await;
}

#[tokio::test]
async fn phones_keep_the_conversations_behind_a_control() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, false).await;
			absent(&tester, &button("Holiday money"));
			tester.tap(&button("Conversations (1)")).unwrap();
			tester.tap(&button("Holiday money")).unwrap();
			api.guide("agent/getMessages", json!({"conversationId": "c1"}))
				.await
				.reply(json!([
					{"id": "m1", "conversationId": "c1", "role": "user", "content": "Can I afford it?"},
					{"id": "m2", "conversationId": "c1", "role": "assistant", "content": "Yes, with £60.00 to spare.",
						"touchesTaxOrInvestment": true}
				]));
			api.guide("agent/listConversations", json!({"entityId": "studio"}))
				.await
				.reply(json!([{"id": "c1", "entityId": "studio", "title": "Holiday money"}]));
			wait_for(&mut tester, "Yes, with £60.00 to spare.").await;
			tester.find(&Finder::text("Can I afford it?")).unwrap();
			// The reply's information-only line, unchanged and in full.
			tester
				.find(&Finder::text("Information only, not tax, legal or investment advice, and it doesn't recommend any investment, pension or ISA product. Rules change, so check with a qualified professional."))
				.unwrap();
			api.quiet().await;
		})
		.await;
}

/// The composer sits on the bottom edge of the page, with its guidance
/// line in full under it, at every width; and the page passes the route
/// guard with a suggestion waiting.
#[tokio::test]
async fn the_composer_and_its_guidance_stay_pinned_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, true).await;
			for width in WIDTHS {
				let height = if width < 700.0 { 844.0 } else { 1100.0 };
				resize(&mut tester, width, height);
				let found = nodes(&tester, "guide-");
				let (_, composer, _) = found
					.iter()
					.find(|(id, ..)| id == "guide-composer")
					.unwrap_or_else(|| panic!("{width}: no composer\n{}", tester.describe()));
				let (_, line, texts) = found
					.iter()
					.find(|(id, ..)| id == "guide-guidance")
					.unwrap();
				assert_eq!(texts[0].text, GUIDANCE);
				let frame = tester.find(&Finder::text(GUIDANCE)).unwrap().frame;
				assert!(
					(texts[0].height - frame.height).abs() < 0.5,
					"{width}: the guidance is cut"
				);
				assert!(line.y + line.size.height <= composer.y + composer.size.height + 0.5);
				// Pinned: the composer's bottom is the page's, above the tab
				// bar on a phone, never pushed off by the conversation.
				assert!(
					composer.y + composer.size.height <= height + 0.5,
					"{width}: composer below the window: {composer:?}"
				);
				assert!(
					composer.y > height / 2.0,
					"{width}: composer not on the bottom: {composer:?}"
				);
				// Wide windows list conversations beside it; the widest also
				// set the suggestions in their own column.
				assert_eq!(
					!tester.find_all(&Finder::text("Earlier")).is_empty(),
					width >= 900.0,
					"{width}"
				);
				assert_eq!(
					!tester
						.find_all(&Finder::text("Waiting for your yes (1)"))
						.is_empty(),
					width >= 1260.0,
					"{width}"
				);
			}
			guard(&mut tester, "Money Guide");
			assert_accessible(&tester, "Money Guide");
			resize(&mut tester, 390.0, 844.0);
			assert_accessible(&tester, "Money Guide on a phone");
		})
		.await;
}

/// A question can be asked out loud: the recording is written down in the
/// composer, with amounts as figures, and nothing is sent until Send.
#[tokio::test]
async fn a_question_asked_out_loud_waits_in_the_composer_for_send() {
	use crate::services::voice::test as recorder;

	LocalSet::new()
		.run_until(async {
			recorder::set_can_listen(true);
			crate::services::reader::TEST_SPEECH_CONSENT.with(|consent| consent.set(false));
			crate::services::reader::TEST_TRANSCRIPTS.with(|answers| {
				answers
					.borrow_mut()
					.push_back(Ok("Can I afford a holiday for three hundred pounds?".into()));
			});
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, false).await;
			tester.tap(&button("Ask out loud")).unwrap();
			// The first time, it asks before anything is recorded.
			wait_for(
				&mut tester,
				"To write down what you say, OpenBudget sends the recording to an AI model.",
			)
			.await;
			assert!(!recorder::listening());
			tester.tap(&button("Record")).unwrap();
			wait_for(
				&mut tester,
				"Listening… Ask the way you'd type it, then tap stop.",
			)
			.await;
			tester.tap(&button("Stop listening")).unwrap();
			tokio::time::timeout(std::time::Duration::from_secs(3), async {
				loop {
					tester.pump();
					let value = tester
						.find(&Finder::label("Message Money Guide"))
						.ok()
						.and_then(|field| field.props.value.clone());
					if value.as_deref() == Some("Can I afford a holiday for £300?") {
						break;
					}
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				}
			})
			.await
			.expect("the question is written in the composer");
			absent(
				&tester,
				&Finder::text("Listening… Ask the way you'd type it, then tap stop."),
			);
			absent(&tester, &Finder::text("Writing it down…"));
			// Nothing was sent.
			api.quiet().await;
		})
		.await;
}
