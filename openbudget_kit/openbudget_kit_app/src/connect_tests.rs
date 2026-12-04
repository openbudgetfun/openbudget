//! Connecting an outside AI app: the request read with the person's own
//! session, the level they pick sent exactly, and the browser sent back to
//! the app whatever they answer.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Connect;
use crate::routes::connect::STALE;
use crate::test_api::*;

const CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";

fn connect(handle: &str) -> Connect {
	Connect {
		request: Some(handle.to_owned()),
	}
}

fn consent(name: &str, host: &str, loopback: bool) -> Value {
	json!({
		"__className__": "AgentOAuthConsentView",
		"clientName": name,
		"redirectHost": host,
		"loopbackOnly": loopback,
		"requestedLevel": "write",
		"suggestedLevel": "propose",
		"expiresAt": "2026-12-04T17:00:00.000Z",
	})
}

fn radio(label: &str) -> Finder {
	Finder::aria_role(Role::Radio, label)
}

/// Runs `body` with the links the screen opens captured, and returns them.
async fn opened_during(body: impl AsyncFnOnce()) -> Vec<String> {
	crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
	body().await;
	crate::receipt_entry::TEST_OPENED.take().unwrap()
}

#[tokio::test]
async fn connecting_sends_the_chosen_level_and_returns_to_the_app() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _navigation) = mount(api.session.clone(), connect("req-1"));
			api.expect(
				"agentOAuth/describeRequest",
				Some("test-token"),
				json!({"handle": "req-1"}),
			)
			.await
			.reply(consent("Claude", "claude.ai", false));
			wait_for(&mut tester, "Claude wants to connect").await;
			tester
				.find(&Finder::text("It returns to claude.ai."))
				.unwrap();
			// The app asked for full control; the screen starts at
			// suggestions so full control is always a deliberate choice.
			tester.find(&radio("Suggest changes, selected")).unwrap();
			tester.find(&radio("Read only")).unwrap();
			tester.find(&radio("Full control")).unwrap();
			guard(&mut tester, "connect");
			resize(&mut tester, 390.0, 1400.0);

			tester.tap(&radio("Full control")).unwrap();
			tester.pump();
			tester.find(&radio("Full control, selected")).unwrap();
			let opened = opened_during(async || {
				press(&mut tester, &button("Connect")).await;
				api.expect(
					"agentOAuth/approveRequest",
					Some("test-token"),
					json!({"handle": "req-1", "accessLevel": "write"}),
				)
				.await
				.reply(json!({
					"__className__": "AgentOAuthDecision",
					"redirectUrl": format!("{CALLBACK}?code=obc_1&state=s&iss=x"),
				}));
				wait_for(&mut tester, "Connected. Taking you back to Claude…").await;
			})
			.await;
			assert_eq!(opened, [format!("{CALLBACK}?code=obc_1&state=s&iss=x")]);
			absent(&tester, &button("Connect"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn not_connecting_still_returns_to_the_app() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _navigation) = mount(api.session.clone(), connect("req-2"));
			api.next()
				.await
				.reply(consent("Claude Code", "127.0.0.1", true));
			wait_for(&mut tester, "Claude Code wants to connect").await;
			tester
				.find(&Finder::text(
					"It returns to a program on this computer, such as Claude Code or Gemini CLI.",
				))
				.unwrap();
			let opened = opened_during(async || {
				press(&mut tester, &button("Don't connect")).await;
				api.expect(
					"agentOAuth/denyRequest",
					Some("test-token"),
					json!({"handle": "req-2"}),
				)
				.await
				.reply(json!({"redirectUrl": "http://127.0.0.1:4410/cb?error=access_denied"}));
				wait_for(
					&mut tester,
					"Not connected. Taking you back to Claude Code…",
				)
				.await;
			})
			.await;
			assert_eq!(opened, ["http://127.0.0.1:4410/cb?error=access_denied"]);
		})
		.await;
}

#[tokio::test]
async fn an_expired_or_missing_request_says_to_start_again() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _navigation) = mount(api.session.clone(), connect("old"));
			api.next().await.fail(
				400,
				json!({"className": "NotFoundException", "data": {"message": "expired"}}),
			);
			wait_for_widget(&mut tester, &Finder::aria_role(Role::Alert, STALE)).await;
			absent(&tester, &button("Connect"));

			let (mut tester, _navigation) = mount(api.session.clone(), Connect { request: None });
			tester.pump();
			tester.find(&Finder::aria_role(Role::Alert, STALE)).unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn an_unanswered_read_can_be_tried_again() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _navigation) = mount(api.session.clone(), connect("req-3"));
			api.next().await.fail(503, json!({}));
			wait_for(&mut tester, "Could not read the connection request.").await;
			press(&mut tester, &button("Retry")).await;
			api.expect(
				"agentOAuth/describeRequest",
				Some("test-token"),
				json!({"handle": "req-3"}),
			)
			.await
			.reply(consent("ChatGPT", "chatgpt.com", false));
			wait_for(&mut tester, "ChatGPT wants to connect").await;
		})
		.await;
}

#[tokio::test]
async fn signing_in_on_the_connect_link_keeps_the_request() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			let (mut tester, navigation) = mount(api.session.clone(), connect("req-4"));
			resize(&mut tester, 390.0, 1400.0);
			tester
				.enter_text(&Finder::label("Email"), "sam@example.com")
				.unwrap();
			tester
				.enter_text(&Finder::label("Password"), "correct horse")
				.unwrap();
			tester.tap(&button("Sign in")).unwrap();
			api.expect(
				"emailIdp/login",
				None,
				json!({"email": "sam@example.com", "password": "correct horse"}),
			)
			.await
			.reply(auth("fresh-token"));
			// Signing in shows the same link again, now reading the request.
			wait_for(&mut tester, "Reading the connection request…").await;
			api.expect(
				"agentOAuth/describeRequest",
				Some("fresh-token"),
				json!({"handle": "req-4"}),
			)
			.await
			.reply(consent(
				"Gemini",
				"oauth-redirect.googleusercontent.com",
				false,
			));
			wait_for(&mut tester, "Gemini wants to connect").await;
			assert_eq!(navigation.current(), connect("req-4").into());
		})
		.await;
}
