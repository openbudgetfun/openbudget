//! Your AI against a stub server: the letters, tearing one up, and the steps
//! for each app with the postmark that lands once it has been here.

use leptoskit::native::Role;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_terminal_setup::Place;
use openbudget_terminal_setup::System;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::terminal_command::host;
use crate::receipt_entry::TEST_OPENED;
use crate::routes::Navigation;
use crate::routes::YourAi;
use crate::test_api::*;

const LIST: &str = "agentOAuth/listConnections";
const ADDRESS: &str = "https://openbudget.test/mcp";
const APPS: [&str; 8] = [
	"claude",
	"chatgpt",
	"gemini",
	"claude-code",
	"codex",
	"opencode",
	"cursor",
	"another-app",
];

fn letters() -> Value {
	json!([
		{
			"id": "grant-1", "kind": "oauth", "name": "Claude", "accessLevel": "propose",
			"createdAt": "2026-12-04T10:00:00.000Z", "lastUsedAt": "2026-12-04T11:00:00.000Z"
		},
		{
			"id": "token-1", "kind": "token", "name": "Home server",
			"accessLevel": "read", "createdAt": "2026-12-01T10:00:00.000Z"
		},
		{
			"id": "grant-2", "kind": "oauth", "name": "Claude Code", "accessLevel": "write",
			"createdAt": "2026-11-20T10:00:00.000Z"
		},
		{
			"id": "grant-0", "kind": "oauth", "name": "Old app", "accessLevel": "write",
			"createdAt": "2026-11-01T10:00:00.000Z", "revokedAt": "2026-11-02T10:00:00.000Z"
		}
	])
}

/// Answers the shell's own reads until this page asks for the connections.
async fn asked(api: &mut Fixture) -> Request {
	loop {
		let request = api.next().await;
		match request.path.as_str() {
			LIST => {
				assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
				return request;
			}
			"account/list" => request.reply(json!([])),
			_ => request.fail(503, json!({})),
		}
	}
}

/// Tall enough to show a whole page: what is scrolled away can't be found.
const TALL: f32 = 2400.0;

/// Mounts the page at this width with these letters.
async fn ready(api: &mut Fixture, width: f32, letters: Value) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(api.session.clone(), YourAi::new("home"));
	resize(&mut tester, width, TALL);
	asked(api).await.reply(letters);
	wait_for(&mut tester, En.your_ai_who()).await;
	(tester, navigation)
}

fn writing(to: &str) -> YourAi {
	YourAi {
		to: Some(to.to_owned()),
		..YourAi::new("home")
	}
}

fn tear_up(name: &str) -> Finder {
	button(&En.your_ai_tear_up_name(name))
}

#[tokio::test]
async fn each_connected_app_is_a_letter_torn_up_by_itself() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, letters()).await;
			wait_for(&mut tester, "Dear Claude,").await;
			for says in [
				En.your_ai_may_propose(),
				En.your_ai_may_read(),
				En.your_ai_may_write(),
				"Last here on 4 Dec 2026",
				"4 DEC",
				// An app picks its own name, so the letter never vouches for it.
				"This app calls itself “Claude”. Connected on 4 Dec 2026.",
				"This app calls itself “Claude Code”. Connected on 20 Nov 2026.",
				"An access token you named “Home server”. Made on 1 Dec 2026.",
			] {
				tester.find(&Finder::text(says)).unwrap();
			}
			// Its postmark has one short line, well inside the 63-point ring.
			let postmark = tester.find(&Finder::text("4 DEC")).unwrap();
			assert!(postmark.frame.width < 56.0, "{:?}", postmark.frame);
			assert!(postmark.frame.height < 20.0, "{:?}", postmark.frame);
			// An app that is gone has no letter.
			absent(&tester, &Finder::text("Dear Old app,"));

			press(&mut tester, &tear_up("Claude")).await;
			let gone = api.next().await;
			assert_eq!(gone.path, "agentOAuth/disconnect");
			assert_eq!(gone.body, json!({"kind": "oauth", "id": "grant-1"}));
			gone.reply(Value::Null);
			wait_for(&mut tester, &En.your_ai_torn_up("Claude")).await;
			absent(&tester, &tear_up("Claude"));

			press(&mut tester, &tear_up("Home server")).await;
			let kept = api.next().await;
			assert_eq!(kept.body, json!({"kind": "token", "id": "token-1"}));
			kept.fail(503, json!({}));
			wait_for(&mut tester, &En.your_ai_tear_failed("Home server")).await;
			tester.find(&tear_up("Home server")).unwrap();
			absent(&tester, &Finder::text(&En.your_ai_torn_up("Claude")));
		})
		.await;
}

/// An app picks its own name, and it can be one long word. Widget tests don't
/// read the web's stylesheet, so this checks that it covers both pages.
#[tokio::test]
async fn a_name_that_is_one_long_word_breaks_on_the_web() {
	assert!(
		crate::theme::budget_chrome_css()
			.lines()
			.any(|rule| rule.contains("[data-testid=your-ai]") && rule.ends_with("{overflow-wrap:anywhere}"))
	);
	LocalSet::new()
		.run_until(async {
			for page in [YourAi::new("home"), writing("claude")] {
				let api = Fixture::new().await;
				let (mut tester, _) = mount(api.session.clone(), page);
				resize(&mut tester, 390.0, TALL);
				tester.find(&Finder::test_id("your-ai")).unwrap();
			}
		})
		.await;
}

#[tokio::test]
async fn letters_that_cannot_be_read_leave_the_blank_one_and_can_be_tried_again() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(api.session.clone(), YourAi::new("home"));
			asked(&mut api).await.fail(503, json!({}));
			wait_for(&mut tester, En.your_ai_read_failed()).await;
			tester.find(&link(&En.your_ai_write_to("Gemini"))).unwrap();
			press(&mut tester, &button("Retry")).await;
			asked(&mut api).await.reply(json!([]));
			wait_gone(&mut tester, &Finder::text(En.your_ai_read_failed())).await;

			press(&mut tester, &link(&En.your_ai_write_to("Claude Code"))).await;
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets/home/your-ai?to=claude-code"
			);
		})
		.await;
}

#[tokio::test]
async fn every_app_gets_our_address_and_a_place_to_sign() {
	LocalSet::new()
		.run_until(async {
			for app in APPS {
				let api = Fixture::new().await;
				let (mut tester, _) = mount(api.session.clone(), writing(app));
				resize(&mut tester, 390.0, TALL);
				let copied = tester
					.find_all(&Finder::test_id("your-ai-copyable"))
					.into_iter()
					.map(|node| node.props.text.clone().unwrap_or_default())
					.collect::<Vec<_>>();
				assert_eq!(copied.len(), 1, "{app}");
				assert!(copied[0].contains(ADDRESS), "{app}: {copied:?}");
				assert_eq!(tester.find_all(&button(En.your_ai_copy())).len(), 1, "{app}");
				// A page address nobody wrote still gets the steps that work anywhere.
				let offers_token = !tester
					.find_all(&button(En.access_token_open()))
					.is_empty();
				assert_eq!(offers_token, app == "another-app", "{app}");
			}
			let api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), writing("nobody"));
			resize(&mut tester, 390.0, TALL);
			tester.find(&button(En.access_token_open())).unwrap();
		})
		.await;
}

#[tokio::test]
async fn the_postmark_lands_once_the_app_has_been_here() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(api.session.clone(), writing("claude"));
			resize(&mut tester, 390.0, TALL);
			TEST_OPENED.with_borrow_mut(|slot| *slot = Some(vec![]));
			press(&mut tester, &link(En.your_ai_open_claude())).await;
			tokio::task::yield_now().await;
			assert_eq!(
				TEST_OPENED.take(),
				Some(vec!["https://claude.ai/customize/connectors".to_owned()])
			);
			press(&mut tester, &button(En.your_ai_copy())).await;
			wait_for(&mut tester, En.your_ai_copied()).await;

			asked(&mut api).await.reply(json!([]));
			// A look that fails changes nothing.
			asked(&mut api).await.fail(503, json!({}));
			asked(&mut api).await.reply(json!([]));
			wait_for(&mut tester, &En.your_ai_waiting("Claude")).await;
			// The ring stays empty until then.
			absent(&tester, &Finder::text(En.your_ai_stamp_hello()));

			let mut claude = letters()[0].clone();
			claude.as_object_mut().unwrap().remove("lastUsedAt");
			asked(&mut api).await.reply(json!([claude.clone()]));
			wait_for(&mut tester, &En.your_ai_signed("Claude")).await;
			tester
				.find(&Finder::text("This app calls itself “Claude”. Connected on 4 Dec 2026."))
				.unwrap();

			claude["lastUsedAt"] = json!("2026-12-29T11:00:00.000Z");
			asked(&mut api).await.reply(json!([claude]));
			wait_for(&mut tester, &En.your_ai_here("Claude")).await;
			tester.find(&Finder::text(En.your_ai_stamp_hello())).unwrap();
			// It is here, so nothing more is asked.
			api.quiet().await;

			press(&mut tester, &button(En.your_ai_see_letter())).await;
			assert_eq!(navigation.current(), YourAi::new("home").into());
		})
		.await;
}

/// A tool that cannot sign in gets a token with a chosen level. Its secret is
/// on screen once and is gone when the page is left.
#[tokio::test]
async fn an_access_token_is_created_once_and_shown_once() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(api.session.clone(), writing("another-app"));
			resize(&mut tester, 390.0, TALL);
			// Held, so only the token's own requests follow.
			let look = asked(&mut api).await;
			press(&mut tester, &button(En.access_token_open())).await;
			wait_for(&mut tester, En.access_token_name_missing()).await;
			tester
				.enter_text(&Finder::label(En.access_token_name()), " Home server ")
				.unwrap();
			let level = Finder::aria_role(Role::Radio, "Suggest changes");
			wait_for_widget(&mut tester, &level).await;
			press(&mut tester, &level).await;

			press(&mut tester, &button(En.access_token_create())).await;
			let refused = api.next().await;
			assert_eq!(refused.path, "agentToken/createAccessTokenWithLevel");
			assert_eq!(refused.body, json!({"name": "Home server", "accessLevel": "propose"}));
			refused.fail(400, json!({"code": "ValidationException", "message": "A user can have at most 10"}));
			wait_for(&mut tester, En.access_token_limit()).await;

			press(&mut tester, &button(En.access_token_create())).await;
			let made = api.next().await;
			assert_eq!(made.path, "agentToken/createAccessTokenWithLevel");
			made.reply(json!({
				"token": "obk_synthetic_secret",
				"view": {
					"id": "token-1", "name": "Home server", "tokenPrefix": "obk_synthetic", "canPropose": true,
					"canWrite": false, "createdAt": "2026-12-22T10:00:00.000Z"
				}
			}));
			wait_for(&mut tester, "obk_synthetic_secret").await;

			navigation.navigate(YourAi::new("home"));
			wait_gone(&mut tester, &Finder::text("obk_synthetic_secret")).await;
			navigation.navigate(writing("another-app"));
			wait_for_widget(&mut tester, &button(En.access_token_open())).await;
			absent(&tester, &Finder::text("obk_synthetic_secret"));
			drop(look);
		})
		.await;
}

/// Opens Your AI in a desktop app that keeps its command at `command`, or in
/// an app that came with none.
async fn ai_apps_with_command(api: &mut Fixture, command: Option<(System, &str)>) -> WidgetTester {
	host::PLACE.set(
		command.map(|(system, command)| (system, Place::new("/home/sam", command).unwrap())),
	);
	let (mut tester, _) = ready(api, 390.0, json!([])).await;
	// Where the command is comes back from the host after the first draw.
	tokio::task::yield_now().await;
	tester.pump();
	tester
}

/// A desktop app shows the line that sets its command up, copies exactly
/// that line, and says so when the clipboard refuses.
#[tokio::test]
async fn a_desktop_app_offers_the_line_for_its_command() {
	LocalSet::new()
		.run_until(async {
			let line = "mkdir -p ~/.local/bin && \
				ln -sf /opt/openbudget/bin/openbudget ~/.local/bin/openbudget";
			let mut api = Fixture::new().await;
			let command = (System::Linux, "/opt/openbudget/bin/openbudget");
			let mut tester = ai_apps_with_command(&mut api, Some(command)).await;
			wait_for(&mut tester, En.terminal_command_title()).await;
			tester.find(&Finder::text(line)).unwrap();
			tester
				.find(&Finder::text(En.terminal_command_paste_linux()))
				.unwrap();

			host::CLIPBOARD.set(None);
			press(&mut tester, &button(En.terminal_command_copy())).await;
			wait_for(&mut tester, En.terminal_command_copy_failed()).await;

			host::CLIPBOARD.set(Some(String::new()));
			press(&mut tester, &button(En.terminal_command_copy())).await;
			wait_for(&mut tester, En.terminal_command_copied()).await;
			assert_eq!(host::CLIPBOARD.take().as_deref(), Some(line));
			absent(&tester, &Finder::text(En.terminal_command_copy_failed()));
			api.quiet().await;
		})
		.await;
}

/// A Mac app outside Applications says to move it, and an app with no
/// command says nothing about one.
#[tokio::test]
async fn the_line_waits_for_a_place_that_lasts_and_needs_a_command() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let command = "/Volumes/OpenBudget/OpenBudget.app/Contents/Helpers/openbudget";
			let mut tester =
				ai_apps_with_command(&mut api, Some((System::MacOs, command))).await;
			wait_for(&mut tester, En.terminal_command_move()).await;
			absent(&tester, &button(En.terminal_command_copy()));

			let mut api = Fixture::new().await;
			let tester = ai_apps_with_command(&mut api, None).await;
			absent(&tester, &Finder::text(En.terminal_command_title()));
		})
		.await;
}

/// The letters and every app's steps fit, keep one primary and have
/// touch-sized controls at every width.
#[tokio::test]
async fn your_ai_fits_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut long = letters();
			long[1]["name"] = json!("The little server in the cupboard under the stairs");
			let (mut tester, _) = ready(&mut api, 390.0, long).await;
			wait_for(&mut tester, "Dear Claude,").await;
			assert_accessible(&tester, "Your AI");
			guard(&mut tester, "Your AI");
			assert_accessible(&tester, "Your AI on a desk");
			for app in APPS {
				let api = Fixture::new().await;
				let (mut tester, _) = mount(api.session.clone(), writing(app));
				guard(&mut tester, app);
				assert_accessible(&tester, app);
			}
		})
		.await;
}
