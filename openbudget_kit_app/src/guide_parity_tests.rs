//! The earlier app's Money Guide behaviour, against a stub server: what
//! each refusal says and offers, a retry that never asks twice, the
//! person's own provider with a write-only key, deleting a conversation,
//! cited replies and their sources, hidden amounts, and a reply that waits
//! while the person is elsewhere.

use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::guide_tests::ANSWERING;
use crate::guide_tests::settle;
use crate::guide_tests::turn;
use crate::guide_tests::usage;
use crate::routes::Assistant;
use crate::routes::More;
use crate::routes::Navigation;
use crate::test_api::*;

fn studio() -> Value {
	json!({
		"id": "studio", "name": "Studio", "ownerId": "test-user", "kind": "company",
		"countryCode": "GB", "taxCountryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "ledger", "fiscalYearEndMonth": 3, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn holiday() -> Value {
	json!([{"id": "c1", "entityId": "studio", "title": "Holiday money"}])
}

/// The next request, skipping the sidebar's account read.
async fn next(api: &mut Fixture) -> Request {
	loop {
		let request = api.next().await;
		if request.path == "account/list" {
			request.reply(json!([]));
			continue;
		}
		return request;
	}
}

/// The next request, which must be `path` with `body`.
async fn expect(api: &mut Fixture, path: &str, body: Value) -> Request {
	let request = next(api).await;
	assert_eq!(request.path, path, "{}", request.body);
	assert_eq!(request.body, body, "body of {path}");
	request
}

/// Answers each of `replies` once, in whatever order they are asked.
async fn answer_all(api: &mut Fixture, mut replies: Vec<(&str, Value)>) {
	while !replies.is_empty() {
		let request = next(api).await;
		let at = replies
			.iter()
			.position(|(path, _)| *path == request.path)
			.unwrap_or_else(|| panic!("unexpected {} {}", request.path, request.body));
		let (_, body) = replies.remove(at);
		request.reply(body);
	}
}

/// Opens the guide on a phone and answers its first reads.
async fn ready(api: &mut Fixture) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(
		api.session.clone(),
		Assistant {
			entity_id: "studio".into(),
		},
	);
	resize(&mut tester, 390.0, 2400.0);
	reads(api, holiday()).await;
	wait_for(&mut tester, "What’s overspent?").await;
	(tester, navigation)
}

/// The reads the guide makes each time it opens.
async fn reads(api: &mut Fixture, conversations: Value) {
	expect(api, "entity/list", json!({"includeArchived": null}))
		.await
		.reply(json!([studio()]));
	expect(api, "agent/listConversations", json!({"entityId": "studio"}))
		.await
		.reply(conversations);
	expect(
		api,
		"agent/listProposals",
		json!({"entityId": "studio", "pendingOnly": true}),
	)
	.await
	.reply(json!([]));
	expect(api, "agent/getUsage", json!({})).await.reply(usage());
}

/// Types a question and sends it, returning the turn's request.
async fn ask(tester: &mut WidgetTester, api: &mut Fixture, text: &str, conversation: Option<&str>) -> Request {
	tester
		.enter_text(&Finder::label("Message Money Guide"), text)
		.unwrap();
	tester.tap(&button("Send")).unwrap();
	expect(
		api,
		"agent/chat",
		json!({"entityId": "studio", "conversationId": conversation, "message": text}),
	)
	.await
}

fn refusal(code: &str, message: &str) -> Value {
	json!({"code": code, "message": message})
}

/// Ported from the earlier screen's failure panels: each refusal says what
/// happened in the app's words and offers the step that helps.
#[tokio::test]
async fn each_refusal_says_what_happened_and_offers_its_step() {
	let cases: [(u16, Value, &str, &[&str]); 5] = [
		(
			403,
			refusal("EntitlementRequiredException", "OpenBudget Plus is required."),
			En.guide_error_entitlement_title(),
			&[En.guide_see_plans(), En.guide_use_own_provider()],
		),
		(
			402,
			refusal("AgentAllowanceExhaustedException", "Allowance used."),
			En.guide_error_allowance_title(),
			&[En.guide_use_own_provider()],
		),
		(
			503,
			refusal("AgentProviderUnavailableException", "The built-in agent provider is not configured."),
			En.guide_error_provider_title(),
			&[En.guide_try_again(), En.guide_use_own_provider()],
		),
		(
			503,
			refusal("AgentProviderUnavailableException", "The agent provider host is not a public address."),
			En.guide_error_own_provider_title(),
			&[En.guide_open_provider_settings(), En.guide_try_again()],
		),
		(
			502,
			refusal("AgentProviderException", "upstream 500"),
			En.guide_error_provider_failed_title(),
			&[En.guide_try_again()],
		),
	];
	for (status, body, title, steps) in cases {
		LocalSet::new()
			.run_until(async {
				crate::components::guide::turns::reset();
				let mut api = Fixture::new().await;
				let (mut tester, _) = ready(&mut api).await;
				ask(&mut tester, &mut api, "Can I afford it?", None)
					.await
					.fail(status, body.clone());
				wait_for(&mut tester, title).await;
				for step in steps {
					tester.find(&button(step)).unwrap();
				}
				// The question is still on screen, and no server message is.
				tester.find(&Finder::text("Can I afford it?")).unwrap();
				assert!(!tester.describe().contains("upstream 500"));
				// Usage-related refusals read the usage again; others read
				// nothing, or only the list a stored question may be in.
				while let Ok(Ok(Some(request))) = tokio::time::timeout(
					std::time::Duration::from_millis(80),
					async { Ok::<_, ()>(api.requests.recv().await) },
				)
				.await
				{
					match request.path.as_str() {
						"agent/getUsage" => request.reply(usage()),
						"agent/listConversations" => request.reply(holiday()),
						"account/list" => request.reply(json!([])),
						other => panic!("{title}: unexpected {other}"),
					}
				}
			})
			.await;
	}
}

/// A refusal for want of a plan leads to the plan page, where the server
/// says what can be bought.
#[tokio::test]
async fn the_no_plan_panel_opens_the_plan_page() {
	LocalSet::new()
		.run_until(async {
			crate::components::guide::turns::reset();
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api).await;
			ask(&mut tester, &mut api, "Can I afford it?", None)
				.await
				.fail(403, refusal("EntitlementRequiredException", "OpenBudget Plus is required."));
			wait_for(&mut tester, En.guide_error_entitlement_title()).await;
			tester.tap(&button(En.guide_see_plans())).unwrap();
			assert_eq!(navigation.current(), crate::routes::Plans::new("studio").into());
		})
		.await;
}

/// A lost reply is checked before anything is sent again: the reply the
/// server kept is shown, and the question is not asked twice.
#[tokio::test]
async fn a_lost_reply_is_found_instead_of_asking_twice() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			ask(&mut tester, &mut api, "Where did my money go?", None)
				.await
				.hang_up();
			wait_for(&mut tester, En.guide_error_network_title()).await;
			tester.tap(&button(En.guide_try_again())).unwrap();
			expect(&mut api, "agent/listConversations", json!({"entityId": "studio"}))
				.await
				.reply(json!([
					{"id": "c1", "entityId": "studio", "title": "Holiday money"},
					{"id": "c9", "entityId": "studio", "title": "Where did my money go?"}
				]));
			expect(&mut api, "agent/getMessages", json!({"conversationId": "c9"}))
				.await
				.reply(json!([
					{"id": "m1", "conversationId": "c9", "role": "user", "content": "Where did my money go?"},
					{"id": "m2", "conversationId": "c9", "role": "assistant", "content": "Mostly on groceries."}
				]));
			wait_for(&mut tester, "Mostly on groceries.").await;
			answer_all(
				&mut api,
				vec![
					("agent/listConversations", holiday()),
					("agent/listProposals", json!([])),
					("agent/getUsage", usage()),
				],
			)
			.await;
			absent(&tester, &Finder::text(En.guide_error_network_title()));
			// No second `agent/chat`.
			api.quiet().await;
		})
		.await;
}

/// A question the server kept without a reply is said so; asking again is
/// the person's choice, and goes into the same conversation.
#[tokio::test]
async fn a_question_kept_without_a_reply_is_asked_again_only_on_request() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			ask(&mut tester, &mut api, "What's due?", None)
				.await
				.fail(500, json!({"message": "boom"}));
			wait_for(&mut tester, En.guide_error_unknown_title()).await;
			tester.tap(&button(En.guide_try_again())).unwrap();
			expect(&mut api, "agent/listConversations", json!({"entityId": "studio"}))
				.await
				.reply(json!([
					{"id": "c1", "entityId": "studio", "title": "Holiday money"},
					{"id": "c7", "entityId": "studio", "title": "What's due?"}
				]));
			expect(&mut api, "agent/getMessages", json!({"conversationId": "c7"}))
				.await
				.reply(json!([
					{"id": "m1", "conversationId": "c7", "role": "user", "content": "What's due?"}
				]));
			wait_for(&mut tester, En.guide_stored_title()).await;
			expect(&mut api, "agent/listConversations", json!({"entityId": "studio"}))
				.await
				.reply(json!([
					{"id": "c1", "entityId": "studio", "title": "Holiday money"},
					{"id": "c7", "entityId": "studio", "title": "What's due?"}
				]));
			api.quiet().await;
			tester.tap(&button(En.guide_ask_again())).unwrap();
			expect(
				&mut api,
				"agent/chat",
				json!({"entityId": "studio", "conversationId": "c7", "message": "What's due?"}),
			)
			.await
			.reply(turn("c7", &[], "Rent on the first.", None));
			// Not the conversation on screen, so it is read whole.
			answer_all(
				&mut api,
				vec![
					(
						"agent/getMessages",
						json!([
							{"id": "m1", "conversationId": "c7", "role": "user", "content": "What's due?"},
							{"id": "m2", "conversationId": "c7", "role": "user", "content": "What's due?"},
							{"id": "m3", "conversationId": "c7", "role": "assistant", "content": "Rent on the first."}
						]),
					),
					("agent/listConversations", holiday()),
					("agent/listProposals", json!([])),
					("agent/getUsage", usage()),
				],
			)
			.await;
			wait_for(&mut tester, "Rent on the first.").await;
		})
		.await;
}

/// Ported from "keeps the answer when the person leaves": the turn keeps
/// running, and the reply is there when the guide opens again.
#[tokio::test]
async fn a_reply_waits_for_the_person_to_come_back() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api).await;
			let chat = ask(&mut tester, &mut api, "Can I afford a holiday?", None).await;
			wait_for(&mut tester, ANSWERING).await;
			tester.find(&Finder::text(En.guide_answering_away())).unwrap();
			navigation.navigate(More {
				entity_id: "studio".into(),
			});
			wait_gone(&mut tester, &Finder::text(ANSWERING)).await;
			chat.reply(turn("c2", &["list_envelopes"], "Yes, with room to spare.", None));
			// Whatever More reads is not the guide's business.
			while let Ok(Ok(Some(request))) = tokio::time::timeout(
				std::time::Duration::from_millis(80),
				async { Ok::<_, ()>(api.requests.recv().await) },
			)
			.await
			{
				assert!(!request.path.starts_with("agent/"), "{}", request.path);
				request.reply(json!([]));
			}
			navigation.navigate(Assistant {
				entity_id: "studio".into(),
			});
			tester.pump();
			let listed = json!([
				{"id": "c1", "entityId": "studio", "title": "Holiday money"},
				{"id": "c2", "entityId": "studio", "title": "Can I afford a holiday?"}
			]);
			reads(&mut api, listed.clone()).await;
			answer_all(
				&mut api,
				vec![
					(
						"agent/getMessages",
						json!([
							{"id": "m1", "conversationId": "c2", "role": "user", "content": "Can I afford a holiday?"},
							{"id": "m2", "conversationId": "c2", "role": "assistant", "content": "Yes, with room to spare."}
						]),
					),
					("agent/listConversations", listed),
					("agent/listProposals", json!([])),
					("agent/getUsage", usage()),
				],
			)
			.await;
			wait_for(&mut tester, "Yes, with room to spare.").await;
			// Once as the conversation's title and once as the message: the
			// question waiting for its reply is not shown again.
			assert_eq!(tester.find_all(&Finder::text("Can I afford a holiday?")).len(), 2);
			absent(&tester, &Finder::text(ANSWERING));
			api.quiet().await;
		})
		.await;
}

/// Ported from the reply bubble's tests: the tools the guide ran show as
/// chips, a cited reply carries its numbers, and the sources open in a
/// sheet whose links open through the app.
#[tokio::test]
async fn a_cited_reply_lists_its_sources_and_opens_them() {
	LocalSet::new()
		.run_until(async {
			crate::receipt_entry::TEST_OPENED.with_borrow_mut(|opened| *opened = Some(Vec::new()));
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			let chat = ask(&mut tester, &mut api, "What's the personal allowance?", None).await;
			chat.reply(json!([
				{"kind": "toolCall", "conversationId": "c3", "toolName": "search_knowledge"},
				{"kind": "textDelta", "conversationId": "c3",
					"text": "The personal allowance is set each year [^gov.allowance].",
					"citations": [{"key": "gov.allowance", "title": "Income Tax rates and Personal Allowances",
						"url": "https://www.gov.uk/income-tax-rates", "authority": "HMRC", "verifiedOn": "2026-04-06"}],
					"touchesTaxOrInvestment": true},
				{"kind": "done", "conversationId": "c3"}
			]));
			settle(&mut api, "studio", holiday()).await;
			wait_for(&mut tester, "The personal allowance is set each year [1].").await;
			tester.find(&Finder::text(En.guide_tool_search_knowledge())).unwrap();
			tester.find(&Finder::text(En.guide_reply_disclaimer_gb())).unwrap();
			tester
				.tap(&button(&En.guide_sources_button(1)))
				.unwrap();
			wait_for(&mut tester, En.guide_sources_title()).await;
			tester
				.tap(&link(&En.guide_source_open_label("Income Tax rates and Personal Allowances")))
				.unwrap();
			for _ in 0..10 {
				tokio::task::yield_now().await;
				tester.pump();
			}
			let opened = crate::receipt_entry::TEST_OPENED.with_borrow_mut(Option::take).unwrap_or_default();
			assert_eq!(opened, ["https://www.gov.uk/income-tax-rates"]);
			assert_accessible(&tester, "Money Guide sources");
			api.quiet().await;
		})
		.await;
}

/// The guide stays open with amounts hidden: figures in replies, their
/// spoken names and copied text are masked instead.
#[tokio::test]
async fn hidden_amounts_mask_replies_their_names_and_copies() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			let chat = ask(&mut tester, &mut api, "How much is left?", None).await;
			chat.reply(turn("c4", &[], "You have £60.00 left in Groceries.", None));
			settle(&mut api, "studio", holiday()).await;
			wait_for(&mut tester, "You have £60.00 left in Groceries.").await;
			press(&mut tester, &button("Hide amounts")).await;
			wait_for(&mut tester, "You have •••• left in Groceries.").await;
			assert!(!tester.describe().contains("£60.00"), "{}", tester.describe());
			tester.tap(&button(En.guide_copy_reply())).unwrap();
			wait_for(&mut tester, En.guide_copied_hidden()).await;
			let copied = crate::routes::budgets::entity_id::assistant::COPIED.with_borrow(Clone::clone);
			assert_eq!(copied.as_deref(), Some("You have •••• left in Groceries."));
		})
		.await;
}

/// Ported from the conversation list: deleting asks first, and the
/// suggestions it made stay.
#[tokio::test]
async fn deleting_a_conversation_asks_first() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			tester.tap(&button("Conversations (1)")).unwrap();
			tester
				.tap(&button(&En.guide_conversation_delete("Holiday money")))
				.unwrap();
			wait_for(&mut tester, En.guide_conversation_delete_title()).await;
			// Asking sends nothing; keeping it closes the question.
			api.quiet().await;
			tester.tap(&button(En.guide_conversation_keep())).unwrap();
			wait_gone(&mut tester, &Finder::text(En.guide_conversation_delete_title())).await;
			tester.find(&button("Holiday money")).unwrap();

			tester
				.tap(&button(&En.guide_conversation_delete("Holiday money")))
				.unwrap();
			tester
				.tap(&button(En.guide_conversation_delete_confirm()))
				.unwrap();
			expect(&mut api, "agent/deleteConversation", json!({"conversationId": "c1"}))
				.await
				.reply(Value::Null);
			wait_for(&mut tester, En.guide_conversation_deleted()).await;
			absent(&tester, &button("Holiday money"));
			api.quiet().await;
		})
		.await;
}

/// The usage meter reads the period's allowance, and says when the
/// person's own provider answers instead.
#[tokio::test]
async fn the_usage_meter_says_what_is_left() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			tester.tap(&button("Conversations (1)")).unwrap();
			wait_for(&mut tester, "25% of this period's AI allowance used").await;
			tester.find(&Finder::text(En.guide_conversations_left(42))).unwrap();
			api.quiet().await;
		})
		.await;
}

/// Opens the provider sheet from a refusal and reads the saved provider.
async fn provider_sheet(tester: &mut WidgetTester, api: &mut Fixture, saved: Value) {
	ask(tester, api, "Hello?", None)
		.await
		.fail(402, refusal("AgentAllowanceExhaustedException", "used"));
	wait_for(tester, En.guide_error_allowance_title()).await;
	expect(api, "agent/getUsage", json!({})).await.reply(usage());
	tester.tap(&button(En.guide_use_own_provider())).unwrap();
	expect(api, "agent/getProviderSettings", json!({}))
		.await
		.reply(saved);
	wait_gone(tester, &Finder::text(En.guide_provider_loading())).await;
}

/// Ported from the provider screen: the key field hides what is typed, a
/// URL that is not HTTPS is refused before anything is sent, and a saved
/// key is never shown again, only its last four characters.
#[tokio::test]
async fn the_own_provider_key_is_write_only() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			provider_sheet(&mut tester, &mut api, Value::Null).await;
			tester
				.enter_text(&Finder::label(En.guide_provider_base_url()), "http://api.example.com/v1")
				.unwrap();
			tester
				.enter_text(&Finder::label(En.guide_provider_model()), "model-a")
				.unwrap();
			tester
				.enter_text(&Finder::label(En.guide_provider_api_key()), "sk-test-abcd")
				.unwrap();
			tester.tap(&button(En.guide_provider_save())).unwrap();
			wait_for(&mut tester, En.guide_provider_url_invalid()).await;
			api.quiet().await;

			tester
				.enter_text(&Finder::label(En.guide_provider_base_url()), "https://api.example.com/v1")
				.unwrap();
			tester.tap(&button(En.guide_provider_save())).unwrap();
			expect(
				&mut api,
				"agent/saveProviderSettings",
				json!({"baseUrl": "https://api.example.com/v1", "model": "model-a", "apiKey": "sk-test-abcd"}),
			)
			.await
			.reply(json!({"baseUrl": "https://api.example.com/v1", "model": "model-a", "keyHint": "abcd"}));
			wait_for(&mut tester, En.guide_provider_saved_title()).await;
			expect(&mut api, "agent/getUsage", json!({}))
				.await
				.reply(json!({"provider": "byo", "allowanceMicroUsd": 0, "usedMicroUsd": 0,
					"periodEnd": null, "conversationsLeft": null}));
			tester.find(&Finder::text("••••abcd")).unwrap();
			assert!(!tester.describe().contains("sk-test-abcd"), "{}", tester.describe());
			// Changing it starts with an empty key field.
			tester.tap(&button(En.guide_provider_replace())).unwrap();
			tester.pump();
			let key = tester.find(&Finder::label(En.guide_provider_api_key())).unwrap();
			assert_eq!(key.props.value.as_deref().unwrap_or_default(), "");
			api.quiet().await;
		})
		.await;
}

/// Ported from "shows the server validation message": a refused save is
/// said beside the field it is about.
#[tokio::test]
async fn a_refused_provider_is_said_beside_its_field_and_can_be_removed() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api).await;
			provider_sheet(
				&mut tester,
				&mut api,
				json!({"baseUrl": "https://api.example.com/v1", "model": "model-a", "keyHint": "abcd"}),
			)
			.await;
			tester.tap(&button(En.guide_provider_replace())).unwrap();
			tester.pump();
			tester
				.enter_text(&Finder::label(En.guide_provider_base_url()), "https://10.0.0.1/v1")
				.unwrap();
			tester
				.enter_text(&Finder::label(En.guide_provider_api_key()), "sk-new-wxyz")
				.unwrap();
			tester.tap(&button(En.guide_provider_save())).unwrap();
			expect(
				&mut api,
				"agent/saveProviderSettings",
				json!({"baseUrl": "https://10.0.0.1/v1", "model": "model-a", "apiKey": "sk-new-wxyz"}),
			)
			.await
			.fail(400, refusal("ValidationException", "baseUrl must point at a public host."));
			wait_for(&mut tester, En.guide_provider_url_not_public()).await;
			assert!(!tester.describe().contains("baseUrl must"), "{}", tester.describe());

			tester.tap(&button(En.guide_provider_cancel())).unwrap();
			tester.tap(&button(En.guide_provider_remove())).unwrap();
			wait_for(&mut tester, En.guide_provider_remove_title()).await;
			api.quiet().await;
			tester.tap(&button(En.guide_provider_remove())).unwrap();
			expect(&mut api, "agent/clearProviderSettings", json!({}))
				.await
				.reply(Value::Null);
			wait_for(&mut tester, En.guide_provider_removed()).await;
			expect(&mut api, "agent/getUsage", json!({})).await.reply(usage());
			api.quiet().await;
		})
		.await;
}
