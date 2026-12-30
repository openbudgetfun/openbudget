//! Money Guide against a stub server: a suggestion changes nothing until
//! Apply or Not now, a money move can be undone, leaving mid-request is
//! safe, and the composer and its guidance line stay pinned at every width.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::widths::testing::nodes;
use crate::routes::Assistant;
use crate::routes::More;
use crate::routes::Navigation;
use crate::test_api::*;

pub(crate) const ANSWERING: &str =
	"The Money Guide is reading your budget and writing a reply. This can take up to a minute.";

const GUIDANCE: &str = "Guidance, not advice. The guide reads your budget to answer and can be wrong. Check before you act; it never moves money without your yes.";

fn studio() -> Value {
	json!({
		"id": "studio", "name": "Studio", "ownerId": "test-user", "kind": "company",
		"countryCode": "GB", "taxCountryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "ledger", "fiscalYearEndMonth": 3, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "US", "taxCountryCode": "US", "baseCurrencyCode": "USD", "timeZone": "America/New_York",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 1, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn chart_view(entity: &str, currency: &str) -> Value {
	json!({
		"version": 1,
		"dataset": "envelope_funding",
		"source": {"type": "budget_month", "entityId": entity},
		"period": {"month": 202611},
		"currencyCode": currency,
		"documentTrust": "model",
		"fields": ["assignedMinor"],
		"truncated": false,
		"textFallback": format!("Groceries: assigned 50.00 {currency}."),
		"document": format!(
			"<Chart type=\"bar\" title=\"Assigned ({currency} minor units)\" labels={{pluck(envelopes, \"name\")}} values={{pluck(envelopes, \"assignedMinorChart\")}} />"
		),
		"data": {"envelopes": [{
			"id": "groceries", "name": "Groceries",
			"assignedMinor": "5000", "assignedDisplay": format!("50.00 {currency}")
		}]}
	})
}

fn question_view(entity: &str) -> Value {
	json!({
		"version": 1,
		"dataset": "budget_question",
		"source": {"type": "budget_conversation", "entityId": entity},
		"question": "Which month should I chart?",
		"textFallback": "November 2026 or October 2026.",
		"documentTrust": "model",
		"document": "<Row><Button action=\"ask\" value=\"2026-11\">November 2026</Button><Button action=\"ask\" value=\"2026-10\">October 2026</Button></Row>"
	})
}

#[allow(dead_code)]
fn message(id: &str, conversation: &str, role: &str, content: &str, views: Option<Value>) -> Value {
	json!({
		"id": id, "conversationId": conversation, "role": role, "content": content,
		"viewsJson": views.map(|views| views.to_string()),
		"touchesTaxOrInvestment": false
	})
}

fn proposal(status: &str) -> Value {
	json!({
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

/// This period's usage, as the server reads it.
pub(crate) fn usage() -> Value {
	json!({
		"provider": "zen", "allowanceMicroUsd": 5_000_000, "usedMicroUsd": 1_250_000,
		"periodEnd": "2026-12-31T00:00:00Z", "conversationsLeft": 42
	})
}

/// A whole turn as `agent/chat` returns it: the tools, the reply, done.
pub(crate) fn turn(conversation: &str, tools: &[&str], text: &str, views: Option<Value>) -> Value {
	let mut events: Vec<Value> = tools
		.iter()
		.map(|tool| json!({"kind": "toolCall", "conversationId": conversation, "toolName": tool}))
		.collect();
	events.push(json!({"kind": "usage", "conversationId": conversation, "costMicroUsd": 1200}));
	events.push(json!({
		"kind": "textDelta", "conversationId": conversation, "text": text,
		"viewsJson": views.map(|views| views.to_string()), "citations": [],
		"touchesTaxOrInvestment": false
	}));
	events.push(json!({"kind": "done", "conversationId": conversation}));
	Value::Array(events)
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
	api.guide("agent/getUsage", json!({})).await.reply(usage());
	wait_for(&mut tester, "What’s overspent?").await;
	(tester, navigation)
}

/// A suggestion to remember an envelope says what becomes of the rule the
/// payee has now, before anyone presses the button.
#[tokio::test]
async fn a_suggested_envelope_says_which_rule_it_changes() {
	LocalSet::new()
		.run_until(async {
			for (rule, said) in [
				(
					json!({"replacesRuleFor": "Fun"}),
					"Later payments to TESCO go there too. This replaces your rule for Fun.",
				),
				(
					json!({"turnsRuleOn": true}),
					"Later payments to TESCO go there too. This turns your rule back on.",
				),
				(json!({}), "Later payments to TESCO go there too."),
			] {
				let mut payload = json!({
					"entityId": "studio", "payeeId": "tesco", "envelopeId": "groceries",
					"envelopeName": "Groceries", "name": "TESCO", "count": 14, "remember": true,
					"reason": "You buy food there."
				});
				payload
					.as_object_mut()
					.unwrap()
					.extend(rule.as_object().unwrap().clone());
				let mut waiting = proposal("pending");
				waiting["kind"] = json!("filePayments");
				waiting["payloadJson"] = json!(payload.to_string());
				waiting["summary"] = json!("Put 14 payments to TESCO in Groceries.");
				let mut api = Fixture::new().await;
				let (mut tester, _) = mount(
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
					.reply(json!([]));
				api.guide(
					"agent/listProposals",
					json!({"entityId": "studio", "pendingOnly": true}),
				)
				.await
				.reply(json!([waiting]));
				api.guide("agent/getUsage", json!({})).await.reply(usage());
				wait_for(&mut tester, said).await;
				tester.find(&button("File 14 payments")).unwrap();
			}
		})
		.await;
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
/// read the page's disposed state. Leaving mid-request is now quiet: the
/// reply waits, and nothing is read until the guide is open again.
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
					"agent/chat",
					json!({"entityId": "studio", "conversationId": null, "message": "What’s overspent?"}),
				)
				.await;
			wait_for(&mut tester, ANSWERING).await;
			tester.find(&Finder::test_id("nest-focus")).unwrap();
			navigation.navigate(More {
				entity_id: "studio".into(),
			});
			// The page is gone, and with its last build its state.
			wait_gone(&mut tester, &Finder::text(ANSWERING)).await;
			chat.reply(turn("c2", &[], "Nothing is overspent.", None));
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

/// The reported freeze: in the browser the message box runs again on its own
/// when the budget's details arrive, and what it kept from its first run had
/// been disposed. The panic stopped every later update, so the guide stayed
/// empty and the sidebar did nothing.
#[tokio::test]
async fn the_guide_opens_and_can_be_left_in_the_browser() {
	for width in [390.0, 1440.0] {
		crate::navigation::TEST_WIDTH.set(width);
		LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let guide = Assistant {
					entity_id: "studio".into(),
				};
				let (screen, navigation) = Browser::mount(api.session.clone(), guide.clone());
				api.guide("entity/list", json!({"includeArchived": null}))
					.await
					.reply(json!([studio()]));
				api.guide("agent/listConversations", json!({"entityId": "studio"}))
					.await
					.reply(json!([]));
				api.suggestions(false).await;
				api.guide("agent/getUsage", json!({})).await.reply(usage());
				screen.wait_for("What’s overspent?").await;
				screen.wait_for(GUIDANCE).await;

				navigation.navigate(More {
					entity_id: "studio".into(),
				});
				assert!(!screen.says(GUIDANCE), "the guide stayed on screen at {width}");
				navigation.navigate(guide);
				assert!(screen.says(GUIDANCE), "the guide did not come back at {width}");
			})
			.await;
	}
}

/// The message box is as tall as its text until it reaches the height where
/// it scrolls, and shrinks again when the text is deleted or sent.
///
/// The stand-in that measures text here never breaks inside a word, so a word
/// wider than the box has to be checked in a browser.
#[tokio::test]
async fn the_message_box_fits_its_text_until_it_scrolls() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, false).await;
			let field = Finder::label("Message Money Guide");
			let pasted = "Rent leaves on Friday and I keep fifty pounds back. ".repeat(12);
			for width in [1440.0, 390.0] {
				resize(&mut tester, width, 844.0);
				let heights: Vec<_> = [
					("one", "How much is left?"),
					("two", "How much is left?\nLeave out rent."),
					("three", "One\nTwo\nThree"),
					("six", "1\n2\n3\n4\n5\n6"),
					("pasted", &pasted),
					("deleted", ""),
				]
				.into_iter()
				.map(|(name, text)| {
					tester.enter_text(&field, text).unwrap();
					(name, tester.find(&field).unwrap().frame.height)
				})
				.collect();
				assert_eq!(
					heights,
					[
						("one", 44.0),
						("two", 64.0),
						("three", 84.0),
						("six", 112.0),
						("pasted", 112.0),
						("deleted", 44.0),
					],
					"{width}"
				);
			}
			tester.enter_text(&field, "One\nTwo\nThree").unwrap();
			tester.tap(&button("Send")).unwrap();
			assert_eq!(tester.find(&field).unwrap().frame.height, 44.0);
		})
		.await;
	// The layout above is LeptosKit's own. On the web the page's sheet sizes
	// the box.
	assert!(
		crate::theme::budget_chrome_css()
			.contains("[data-testid=guide-composer] textarea{field-sizing:content}")
	);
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

/// Answers the three reads a completed turn starts together: the refreshed
/// conversation list, the pending suggestions and the usage, in any order.
pub(crate) async fn settle(api: &mut Fixture, entity: &str, conversations: Value) {
	for _ in 0..3 {
		let request = api.next().await;
		match request.path.as_str() {
			"agent/listConversations" => {
				assert_eq!(request.body, json!({"entityId": entity}));
				request.reply(conversations.clone());
			}
			"agent/listProposals" => {
				assert_eq!(
					request.body,
					json!({"entityId": entity, "pendingOnly": true})
				);
				request.reply(json!([]));
			}
			"agent/getUsage" => request.reply(usage()),
			other => panic!("unexpected {other} after a reply"),
		}
	}
}

/// The whole chart journey: ask, get a question with buttons, answer by
/// pressing one, see the chart, and see the next budget's chart in its own
/// currency. A document with an action the app does not accept falls back
/// to text.
#[tokio::test]
async fn a_chart_asks_one_question_and_keeps_each_budget_currency() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, false).await;

			tester
				.enter_text(
					&Finder::label("Message Money Guide"),
					"Show me a chart of my budget",
				)
				.unwrap();
			tester.tap(&button("Send")).unwrap();
			let chat = api
				.guide(
					"agent/chat",
					json!({
						"entityId": "studio", "conversationId": null,
						"message": "Show me a chart of my budget"
					}),
				)
				.await;
			wait_for(&mut tester, ANSWERING).await;
			chat.reply(turn(
				"c2",
				&["get_budget_month"],
				"Which month should I chart?",
				Some(json!([question_view("studio")])),
			));
			settle(
				&mut api,
				"studio",
				json!([
					{"id": "c1", "entityId": "studio", "title": "Holiday money"},
					{"id": "c2", "entityId": "studio", "title": "A chart of my budget"}
				]),
			)
			.await;
			wait_for_widget(&mut tester, &button("November 2026")).await;
			// The question stays in the conversation, said once.
			assert_eq!(
				tester
					.find_all(&Finder::text("Show me a chart of my budget"))
					.len(),
				1
			);

			// One press answers; the composer is untouched and no other
			// action is offered.
			tester.tap(&button("November 2026")).unwrap();
			let chart = api
				.guide(
					"agent/chat",
					json!({
						"entityId": "studio", "conversationId": "c2",
						"message": "2026-11"
					}),
				)
				.await;
			chart.reply(turn(
				"c2",
				&["compose_view"],
				"Here is November.",
				Some(json!([
					chart_view("studio", "GBP"),
					{
						"version": 1,
						"dataset": "budget_question",
						"source": {"type": "budget_conversation", "entityId": "studio"},
						"question": "Which one?",
						"textFallback": "I can only ask, so type your answer.",
						"documentTrust": "model",
						"document": "<Button action=\"delete\" value=\"everything\">Delete everything</Button>"
					}
				])),
			));
			settle(
				&mut api,
				"studio",
				json!([
					{"id": "c1", "entityId": "studio", "title": "Holiday money"},
					{"id": "c2", "entityId": "studio", "title": "A chart of my budget"}
				]),
			)
			.await;
			resize(&mut tester, 390.0, 2000.0);
			wait_for(&mut tester, "Assigned (GBP minor units)").await;
			tester.find(&Finder::text("50.00 GBP")).unwrap();
			wait_for(&mut tester, "I can only ask, so type your answer.").await;
			absent(&tester, &button("Delete everything"));

			// Another budget uses its own currency, and none of the first
			// conversation leaks into it.
			navigation.navigate(Assistant {
				entity_id: "home".into(),
			});
			// A route change only rebuilds the screen on the next frame.
			tester.pump();
			api.guide("entity/list", json!({"includeArchived": null}))
				.await
				.reply(json!([studio(), household()]));
			api.guide("agent/listConversations", json!({"entityId": "home"}))
				.await
				.reply(json!([]));
			api.guide(
				"agent/listProposals",
				json!({"entityId": "home", "pendingOnly": true}),
			)
			.await
			.reply(json!([]));
			api.guide("agent/getUsage", json!({})).await.reply(usage());
			wait_for(&mut tester, "What’s overspent?").await;
			absent(&tester, &Finder::text("Assigned (GBP minor units)"));

			tester
				.enter_text(&Finder::label("Message Money Guide"), "Show me the chart")
				.unwrap();
			tester.tap(&button("Send")).unwrap();
			let chart = api
				.guide(
					"agent/chat",
					json!({
						"entityId": "home", "conversationId": null,
						"message": "Show me the chart"
					}),
				)
				.await;
			chart.reply(turn(
				"c3",
				&[],
				"Here is the chart.",
				Some(json!([chart_view("home", "USD")])),
			));
			settle(
				&mut api,
				"home",
				json!([
					{"id": "c3", "entityId": "home", "title": "A household chart"}
				]),
			)
			.await;
			wait_for(&mut tester, "Assigned (USD minor units)").await;
			tester.find(&Finder::text("50.00 USD")).unwrap();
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
						.find_all(&Finder::text("Changes to approve (1)"))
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

/// Opens Money Guide for someone with privacy mode on.
async fn ready_private(api: &mut Fixture) -> (WidgetTester, Navigation) {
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
	api.suggestions(false).await;
	api.guide("privateAi/status", json!({}))
		.await
		.reply(json!({
			"available": true, "entitled": true, "enabled": true,
			"defaultModel": "deepseek-v4-1-flash", "models": ["deepseek-v4-1-flash"],
			"transcriptionModel": "whisper-large-v3-turbo", "maxOutputTokens": 8192,
			"relayPath": "/private-ai", "enclaveHost": "tinfoil.sh"
		}));
	api.guide("agent/getUsage", json!({})).await.reply(usage());
	wait_for(&mut tester, "What’s overspent?").await;
	(tester, navigation)
}

fn private_guide() -> Value {
	json!({
		"systemMessagesJson": json!([{"role": "system", "content": "You are the Money Guide."}]).to_string(),
		"toolsJson": json!([{"type": "function", "function": {"name": "get_budget_month"}}]).to_string(),
		"canPropose": true,
		"model": "deepseek-v4-1-flash"
	})
}

/// In privacy mode the question goes to the sealed guide on this device:
/// OpenBudget runs the tool the guide asks for, but never receives the
/// question or the answer, and the conversation lives only in the page.
#[tokio::test]
async fn privacy_mode_asks_the_sealed_guide_and_keeps_the_conversation_here() {
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			let bridge = TestBridge::default().install();
			bridge.replies.borrow_mut().extend([
				TestBridge::calls("call-1", "get_budget_month", json!({"month": 202612})),
				TestBridge::says("Groceries has £20 left [^made-up]."),
			]);
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready_private(&mut api).await;
			resize(&mut tester, 390.0, 2000.0);
			tester
				.find(&Finder::text(
					"Privacy mode is on. Questions are sealed on this device, and this conversation is kept only in this page.",
				))
				.unwrap();

			tester.tap(&button("What’s overspent?")).unwrap();
			tester.pump();
			tester.tap(&button("Send")).unwrap();
			api.guide("privateAi/guide", json!({"entityId": "studio"}))
				.await
				.reply(private_guide());
			api.guide(
				"privateAi/runTool",
				json!({
					"entityId": "studio", "name": "get_budget_month",
					"argumentsJson": "{\"month\":202612}"
				}),
			)
			.await
			.reply(json!("{\"month\":202612,\"envelopes\":[]}"));
			wait_for(&mut tester, "Groceries has £20 left.").await;
			tester.find(&Finder::text("Private conversation")).unwrap();
			api.quiet().await;

			let sent = bridge.sent.borrow().clone();
			assert_eq!(sent.len(), 2);
			let (token, model, first) = &sent[0];
			assert_eq!(token, "test-token");
			assert_eq!(model, "deepseek-v4-1-flash");
			assert_eq!(first["stream"], false);
			assert_eq!(first["max_tokens"], 8192);
			assert_eq!(first["messages"][0]["role"], "system");
			assert_eq!(first["messages"][1]["content"], "What’s overspent?");
			let second = &sent[1].2["messages"];
			assert_eq!(second[2]["tool_calls"][0]["id"], "call-1");
			assert_eq!(second[3]["role"], "tool");
			assert_eq!(second[3]["tool_call_id"], "call-1");

			// The next question carries the conversation so far, without
			// asking OpenBudget for the guide again.
			bridge
				.replies
				.borrow_mut()
				.push_back(TestBridge::says("Nothing else is overspent."));
			tester
				.enter_text(&Finder::label("Message Money Guide"), "Anything else?")
				.unwrap();
			tester.tap(&button("Send")).unwrap();
			wait_for(&mut tester, "Nothing else is overspent.").await;
			let third = bridge.sent.borrow()[2].2["messages"].clone();
			assert_eq!(third[1]["content"], "What’s overspent?");
			assert_eq!(third[3]["role"], "tool");
			assert_eq!(third[4]["content"], "Groceries has £20 left.");
			assert_eq!(third[5]["content"], "Anything else?");
			api.quiet().await;

			// A new conversation forgets this one.
			tester.tap(&button("New conversation")).unwrap();
			tester.pump();
			absent(&tester, &Finder::text("Nothing else is overspent."));
			bridge
				.replies
				.borrow_mut()
				.push_back(TestBridge::says("Hello again."));
			tester
				.enter_text(&Finder::label("Message Money Guide"), "Hi")
				.unwrap();
			tester.tap(&button("Send")).unwrap();
			wait_for(&mut tester, "Hello again.").await;
			let fresh = bridge.sent.borrow()[3].2["messages"].clone();
			assert_eq!(fresh.as_array().unwrap().len(), 2);
			api.quiet().await;
		})
		.await;
}

/// A refused question hands the words back, says why, and sends nothing to
/// the usual guide.
#[tokio::test]
async fn a_refused_private_question_comes_back_to_ask_again() {
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			let bridge = TestBridge::default().install();
			bridge.replies.borrow_mut().push_back(Ok((
				429,
				json!({"error": "allowance_exhausted"}).to_string(),
			)));
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready_private(&mut api).await;
			resize(&mut tester, 390.0, 2000.0);
			tester
				.enter_text(&Finder::label("Message Money Guide"), "How much is left?")
				.unwrap();
			tester.tap(&button("Send")).unwrap();
			api.guide("privateAi/guide", json!({"entityId": "studio"}))
				.await
				.reply(private_guide());
			wait_for(&mut tester, "This month's AI allowance is used up.").await;
			assert_eq!(
				tester
					.find(&Finder::label("Message Money Guide"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("How much is left?")
			);
			api.quiet().await;
		})
		.await;
}

/// A server that turned privacy mode off after the page read its status
/// answers the sealed request with a refusal: the question comes back and
/// nothing goes to the usual guide.
#[tokio::test]
async fn a_server_without_privacy_mode_says_so_and_keeps_the_question() {
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			let bridge = TestBridge::default().install();
			bridge.replies.borrow_mut().push_back(Ok((
				503,
				json!({"error": "private_ai_unavailable"}).to_string(),
			)));
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready_private(&mut api).await;
			resize(&mut tester, 390.0, 2000.0);
			tester
				.enter_text(&Finder::label("Message Money Guide"), "How much is left?")
				.unwrap();
			tester.tap(&button("Send")).unwrap();
			api.guide("privateAi/guide", json!({"entityId": "studio"}))
				.await
				.reply(private_guide());
			wait_for(&mut tester, "Privacy mode is not available on this server or plan.").await;
			assert_eq!(
				tester
					.find(&Finder::label("Message Money Guide"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("How much is left?")
			);
			assert_eq!(bridge.sent.borrow().len(), 1);
			api.quiet().await;
		})
		.await;
}

/// When the server reports privacy mode unavailable, Money Guide continues to
/// use the standard guide unchanged.
#[tokio::test]
async fn unavailable_private_mode_status_keeps_standard_guide_working() {
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			let _bridge = TestBridge::default().install();
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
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
			api.suggestions(false).await;
			api.guide("privateAi/status", json!({}))
				.await
				.reply(json!({
					"available": false, "entitled": false, "enabled": false,
					"defaultModel": "deepseek-v4-1-flash", "models": ["deepseek-v4-1-flash"],
					"transcriptionModel": "whisper-large-v3-turbo", "maxOutputTokens": 8192,
					"relayPath": "/private-ai", "enclaveHost": "tinfoil.sh"
				}));
			api.guide("agent/getUsage", json!({})).await.reply(usage());
			wait_for(&mut tester, "What’s overspent?").await;
			resize(&mut tester, 390.0, 2000.0);
			absent(
				&tester,
				&Finder::text(
					"Privacy mode is on. Questions are sealed on this device, and this conversation is kept only in this page.",
				),
			);

			tester.tap(&button("What’s overspent?")).unwrap();
			tester.pump();
			tester.tap(&button("Send")).unwrap();
			let chat = api
				.guide(
					"agent/chat",
					json!({
						"entityId": "studio", "conversationId": null,
						"message": "What’s overspent?"
					}),
				)
				.await;
			chat.reply(turn("c2", &[], "Nothing is overspent.", None));
			settle(
				&mut api,
				"studio",
				json!([
					{"id": "c1", "entityId": "studio", "title": "Holiday money"},
					{"id": "c2", "entityId": "studio", "title": "What’s overspent?"}
				]),
			)
			.await;
			wait_for(&mut tester, "Nothing is overspent.").await;
			api.quiet().await;
		})
		.await;
}

fn widget_view(entity: &str) -> Value {
	use crate::widgets_tests::mover;
	use crate::widgets_tests::permissions;
	json!({
		"version": 1, "dataset": "widget", "source": {"type": "budget_widget", "entityId": entity},
		"spec": mover(), "permissions": permissions(), "textFallback": "Moves money to one envelope.",
		"documentTrust": "model",
	})
}

/// Asks for a widget and opens the reply that carries one.
async fn with_widget(api: &mut Fixture) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = ready(api, false).await;
	resize(&mut tester, 390.0, 2600.0);
	tester.tap(&button("What’s overspent?")).unwrap();
	tester.tap(&button("Send")).unwrap();
	api.next().await.reply(turn(
		"c2",
		&["make_widget"],
		"Here is a widget.",
		Some(json!([widget_view("studio")])),
	));
	// The reply brings its widget, which reads its own figures. The reads
	// that follow any turn come beside it, in either order.
	loop {
		crate::widgets_tests::settle(&mut tester).await;
		let request = api.next().await;
		match request.path.as_str() {
			"widget/getFigures" => {
				assert_eq!(request.body["entityId"], "studio");
				assert_eq!(request.body["spec"], json!(crate::widgets_tests::mover()));
				request.reply(crate::widgets_tests::figures(12.5));
				break;
			}
			"agent/getUsage" => request.reply(usage()),
			_ => request.reply(json!([])),
		}
	}
	wait_for(&mut tester, "£12.50").await;
	(tester, navigation)
}

/// The next request that is about widgets; the guide's own reads and the
/// sidebar's are answered on the way.
async fn next_widget(api: &mut Fixture, tester: &mut WidgetTester) -> Request {
	loop {
		crate::widgets_tests::settle(tester).await;
		let request = api.next().await;
		if request.path.starts_with("widget/") || request.path.starts_with("dashboard/") {
			return request;
		}
		match request.path.as_str() {
			"agent/getUsage" => request.reply(usage()),
			_ => request.reply(json!([])),
		}
	}
}

#[tokio::test]
async fn a_widget_in_a_reply_is_used_there_and_kept_from_there() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = with_widget(&mut api).await;
			tester.find(&Finder::text("Made a widget")).unwrap();
			assert_accessible(&tester, "a widget in a reply");

			// Its button asks first, as everywhere.
			press(&mut tester, &button("Move £20")).await;
			let preview = next_widget(&mut api, &mut tester).await;
			assert_eq!(preview.path, "widget/previewEdit");
			assert_eq!(preview.body["entityId"], "studio");
			assert_eq!(preview.body["action"], "move_money");
			preview.reply(json!({
				"id": "edit-1", "title": "Move £20.00 from Savings to Groceries",
				"changes": [{"label": "Groceries", "before": "£12.50", "after": "£32.50"}], "warnings": [],
			}));
			wait_for(&mut tester, "Move £20.00 from Savings to Groceries").await;
			press(&mut tester, &Finder::test_id("widget-confirm-yes")).await;
			let confirm = next_widget(&mut api, &mut tester).await;
			assert_eq!((confirm.path.as_str(), &confirm.body), ("widget/confirmEdit", &json!({"editId": "edit-1"})));
			confirm.reply(json!("Moved £20.00 from Savings to Groceries."));
			let again = next_widget(&mut api, &mut tester).await;
			assert_eq!(again.path, "widget/getFigures");
			again.reply(crate::widgets_tests::figures(32.5));
			wait_for(&mut tester, "£32.50").await;

			// Its question lands in this conversation's own message box.
			press(&mut tester, &button("Ask why")).await;
			tester.pump();
			assert!(tester.describe().contains("Why is it low?"));

			press(&mut tester, &Finder::test_id("guide-widget-keep")).await;
			let save = next_widget(&mut api, &mut tester).await;
			assert_eq!(save.path, "widget/save");
			assert!(save.body.get("widgetId").is_none());
			save.reply(crate::widgets_tests::saved("w-9", &crate::widgets_tests::mover()));
			let place = next_widget(&mut api, &mut tester).await;
			assert_eq!((place.path.as_str(), &place.body["widgetId"]), ("dashboard/place", &json!("w-9")));
			place.reply(json!({"id": "dash-1", "title": "Weekly look", "items": [{"widgetId": "w-9", "width": "half"}]}));
			wait_for(&mut tester, "Kept on Weekly look.").await;
			absent(&tester, &Finder::test_id("guide-widget-keep"));
		})
		.await;
}

/// A widget about one envelope, which the reply says to open on.
fn pot_view(settings: Value) -> Value {
	json!({
		"version": 1, "dataset": "widget", "source": {"type": "budget_widget", "entityId": "studio"},
		"spec": {
			"title": "One envelope", "summary": "What is in it.",
			"source": "<Stat label={settings.pot.name} value={pots[0].available} format=\"money\" />",
			"queries": {"pots": {"from": "envelopes", "envelope": "$pot"}},
			"settings": [{"name": "pot", "label": "Which envelope?", "kind": "envelope"}],
		},
		"settings": settings,
		"permissions": {"reads": ["envelopes"], "edits": [], "opens": false, "asks": false},
		"textFallback": "What is in it.", "documentTrust": "model",
	})
}

fn pot_figures(id: &str, name: &str, available: f64) -> Value {
	json!({
		"currencyCode": "GBP",
		"data": {
			"pots": [{"id": id, "name": name, "available": available}],
			"settings": {"pot": {"id": id, "name": name}},
		},
		"settings": {"pot": id},
		"options": {"envelope": [{"id": "env-1", "name": "Rent"}, {"id": "env-2", "name": "Groceries"}]},
		"canEdit": true,
	})
}

#[tokio::test]
async fn a_widget_in_a_reply_opens_on_the_envelope_asked_about_and_can_follow_another() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, false).await;
			resize(&mut tester, 390.0, 2600.0);
			tester.tap(&button("What’s overspent?")).unwrap();
			tester.tap(&button("Send")).unwrap();
			api.next().await.reply(turn(
				"c2",
				&["show_widget"],
				"Less than in most months.",
				Some(json!([pot_view(json!({"pot": "env-2"}))])),
			));
			let read = next_widget(&mut api, &mut tester).await;
			assert_eq!((read.path.as_str(), &read.body["settings"]), ("widget/getFigures", &json!({"pot": "env-2"})));
			read.reply(pot_figures("env-2", "Groceries", 41.0));
			wait_for(&mut tester, "£41").await;
			tester.find(&Finder::text("Showed a widget")).unwrap();

			press(&mut tester, &button("Settings")).await;
			assert_accessible(&tester, "the settings of a widget in a reply");
			press(&mut tester, &button("Which envelope?: Groceries")).await;
			press(&mut tester, &Finder::aria_role(Role::Radio, "Rent")).await;
			press(&mut tester, &button("Use these")).await;
			let read = next_widget(&mut api, &mut tester).await;
			assert_eq!((read.path.as_str(), &read.body["settings"]), ("widget/getFigures", &json!({"pot": "env-1"})));
			read.reply(pot_figures("env-1", "Rent", 95.0));
			wait_for(&mut tester, "£95").await;
			absent(&tester, &button("Use these"));

			// It is kept on the one they chose.
			press(&mut tester, &Finder::test_id("guide-widget-keep")).await;
			let save = next_widget(&mut api, &mut tester).await;
			assert_eq!((save.path.as_str(), &save.body["settings"]), ("widget/save", &json!({"pot": "env-1"})));
		})
		.await;
}

/// One that would add money to an envelope nobody named asks first, rather
/// than starting on whichever comes first.
#[tokio::test]
async fn a_widget_that_changes_the_budget_asks_which_envelope_first() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, false).await;
			resize(&mut tester, 390.0, 2600.0);
			tester.tap(&button("What’s overspent?")).unwrap();
			tester.tap(&button("Send")).unwrap();
			api.next()
				.await
				.reply(turn("c2", &["show_widget"], "Choose where it goes.", Some(json!([pot_view(json!({}))]))));
			let read = next_widget(&mut api, &mut tester).await;
			let mut unsure = pot_figures("env-1", "Rent", 95.0);
			unsure["settings"] = json!({});
			unsure["unanswered"] = json!(["pot"]);
			read.reply(unsure);
			// The list is open already, with nothing chosen for them.
			wait_for(&mut tester, "Which envelope?").await;
			absent(&tester, &Finder::text("£95"));
			absent(&tester, &button("Choose"));
			assert_accessible(&tester, "a widget that asks which envelope");
			press(&mut tester, &button("Not now")).await;
			press(&mut tester, &button("Choose")).await;
			press(&mut tester, &Finder::aria_role(Role::Radio, "Groceries")).await;
			press(&mut tester, &button("Use these")).await;
			let read = next_widget(&mut api, &mut tester).await;
			assert_eq!((read.path.as_str(), &read.body["settings"]), ("widget/getFigures", &json!({"pot": "env-2"})));
			read.reply(pot_figures("env-2", "Groceries", 41.0));
			wait_for(&mut tester, "£41").await;
		})
		.await;
}

#[tokio::test]
async fn screens_under_a_reply_open_in_this_budget() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, false).await;
			resize(&mut tester, 390.0, 2600.0);
			tester.tap(&button("What’s overspent?")).unwrap();
			tester.tap(&button("Send")).unwrap();
			let offer = json!({
				"version": 1, "dataset": "app_screens", "source": {"type": "app", "entityId": "studio"},
				"screens": ["fines", "goals"], "documentTrust": "model",
			});
			api.next().await.reply(turn(
				"c2",
				&["offer_screens"],
				"Parking notices have a screen of their own.",
				Some(json!([offer])),
			));
			wait_for(&mut tester, "Parking notices have a screen of their own.").await;
			assert_accessible(&tester, "screens under a reply");
			tester.find(&link("Goals")).unwrap();
			press(&mut tester, &link(En.notices_title())).await;
			assert_eq!(
				navigation.current(),
				crate::routes::Route::FinesAndFees(crate::routes::FinesAndFees { entity_id: "studio".into() })
			);
		})
		.await;
}

#[tokio::test]
async fn changing_a_widget_from_a_reply_opens_it_where_widgets_are_made() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = with_widget(&mut api).await;
			press(&mut tester, &button("Change this widget")).await;
			assert_eq!(
				navigation.current(),
				crate::routes::Route::Widget(crate::routes::Widget::describe("studio", None))
			);
			wait_for(&mut tester, "£12.50").await;
			tester
				.find(&Finder::test_id("widget-save"))
				.expect("it can be kept from there");
		})
		.await;
}

/// A reply from another budget, or one whose widget is not what the builder
/// makes, shows its words and no widget.
#[test]
fn a_widget_view_that_does_not_fit_is_dropped() {
	use crate::components::assistant_view::ViewContext;
	use crate::components::assistant_view::validate;
	let context = ViewContext {
		entity_id: "studio".into(),
		currency: "GBP".into(),
	};
	assert!(validate(&widget_view("studio"), &context).is_some());
	assert!(validate(&widget_view("elsewhere"), &context).is_none());
	for (at, value) in [
		("/documentTrust", json!("server")),
		("/source/type", json!("budget_month")),
		("/spec/title", json!("x".repeat(61))),
		("/spec/title", json!("  ")),
		("/spec/source", json!("x".repeat(17_000))),
		("/spec", json!("<Button>")),
		("/permissions", json!(null)),
		("/version", json!(2)),
	] {
		let mut view = widget_view("studio");
		*view.pointer_mut(at).unwrap() = value;
		assert!(validate(&view, &context).is_none(), "{at}");
	}
}
