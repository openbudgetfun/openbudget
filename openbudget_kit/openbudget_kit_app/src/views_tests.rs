//! A view an AI app made, opened from its link: drawn for its owner with
//! their own sign-in, and a plain answer when it cannot be.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use serde_json::json;
use tokio::task::LocalSet;

use crate::receipt_entry::TEST_OPENED;
use crate::routes::Home;
use crate::routes::SavedView;
use crate::services::reader::TEST_ORIGIN;
use crate::test_api::*;

const OPEN: &str = "Open in browser";
const MISSING: &str =
	"This view is not yours, has expired or was deleted. Ask your AI app to make it again.";
const VIEW: &str = "60000000-0000-4000-a000-000000000001";

fn saved(id: &str) -> SavedView {
	SavedView {
		view_id: id.to_owned(),
	}
}

#[tokio::test]
async fn a_view_is_drawn_with_the_owners_sign_in() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			TEST_ORIGIN.set(Some(api.origin.clone()));
			TEST_OPENED.set(Some(Vec::new()));
			let (mut tester, navigation) = mount(api.session.clone(), saved(&VIEW.to_uppercase()));
			absent(&tester, &button(OPEN));
			api.expect(
				&format!("views/v1/{VIEW}/render"),
				Some("test-token"),
				json!({ "inputs": {} }),
			)
			.await
			.reply(json!({
				"title": "What if I got £1m?",
				"appName": "Claude",
				"url": "https://example.invalid/ignored",
				"createdAt": "2026-12-07T15:00:00.000Z",
				"result": { "content": [{ "type": "text", "text": "What if I got £1m?" }] },
			}));
			wait_for(&mut tester, "What if I got £1m?").await;
			tester
				.find(&Finder::text(
					"Made for you by Claude. It shows your numbers as they were when it was made. \
					 This is guidance, not financial advice.",
				))
				.unwrap();
			guard(&mut tester, "saved view");
			let title = Finder::aria_role(Role::Heading, "What if I got £1m?");
			let back = button("Back to Home");
			let open = button(OPEN);
			for (width, height) in [(320.0, 568.0), (1440.0, 900.0)] {
				resize(&mut tester, width, height);
				let heading = tester.find(&title).unwrap().frame;
				let action = tester.find(&open).unwrap().frame;
				assert!(tester.find(&back).unwrap().frame.height >= 44.0);
				assert!(action.height >= 44.0 && action.width >= 44.0);
				assert!(action.x >= 0.0 && action.x + action.width <= width);
				assert!(action.y >= 0.0 && action.y + action.height <= height);
				if width < 700.0 {
					assert!(action.y >= heading.y + heading.height);
				} else {
					assert!(action.x >= heading.x + heading.width);
				}
			}
			assert!(TEST_OPENED.with_borrow(|links| links.as_ref().unwrap().is_empty()));
			tester.tap(&open).unwrap();
			assert_eq!(tester.find(&open).unwrap().props.enabled, Some(false));
			tester
				.find(&Finder::aria_role(Role::Status, "Opening browser…"))
				.unwrap();
			wait_enabled(&mut tester, &open).await;
			assert_eq!(
				TEST_OPENED.take().unwrap(),
				[format!("{}views/{VIEW}", api.origin)]
			);
			assert_eq!(navigation.current(), saved(&VIEW.to_uppercase()).into());
			api.quiet().await;
			tester.tap(&back).unwrap();
			assert_eq!(navigation.current(), Home.into());
		})
		.await;
}

#[tokio::test]
async fn someone_elses_or_an_expired_view_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			TEST_ORIGIN.set(Some(api.origin.clone()));
			let (mut tester, _navigation) = mount(api.session.clone(), saved(VIEW));
			api.next()
				.await
				.fail(404, json!({ "error": "This view is not yours." }));
			wait_for(&mut tester, MISSING).await;
			tester
				.find(&Finder::aria_role(Role::Alert, MISSING))
				.unwrap();
			absent(&tester, &button(OPEN));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_malformed_link_asks_nothing_of_the_server() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			TEST_ORIGIN.set(Some(api.origin.clone()));
			let (mut tester, _navigation) = mount(
				api.session.clone(),
				saved(&format!("{VIEW}?redirect=elsewhere")),
			);
			wait_for(&mut tester, MISSING).await;
			tester
				.find(&Finder::aria_role(Role::Alert, MISSING))
				.unwrap();
			absent(&tester, &button(OPEN));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_browser_failure_can_be_retried_without_redrawing_the_view() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			TEST_ORIGIN.set(Some(api.origin.clone()));
			let (mut tester, navigation) = mount(api.session.clone(), saved(VIEW));
			api.next().await.reply(json!({"title": "Rent or buy?"}));
			let open = button(OPEN);
			// With no capture installed, the headless host cannot open a browser.
			TEST_OPENED.set(None);
			press(&mut tester, &open).await;
			let error = Finder::aria_role(Role::Alert, "Could not open your browser. Try again.");
			wait_for_widget(&mut tester, &error).await;
			assert_eq!(navigation.current(), saved(VIEW).into());
			guard(&mut tester, "saved view browser error");
			resize(&mut tester, 390.0, 844.0);
			TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &open).await;
			wait_enabled(&mut tester, &open).await;
			absent(&tester, &error);
			assert_eq!(
				TEST_OPENED.take().unwrap(),
				[format!("{}views/{VIEW}", api.origin)]
			);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn unavailable_or_failed_views_never_offer_a_browser_link() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			TEST_ORIGIN.set(None);
			let (mut tester, _) = mount(api.session.clone(), saved(VIEW));
			wait_for(
				&mut tester,
				"Views open in OpenBudget on the web. Open this link in your browser.",
			)
			.await;
			absent(&tester, &button(OPEN));
			api.quiet().await;

			TEST_ORIGIN.set(Some(api.origin.clone()));
			let (mut tester, _) = mount(api.session.clone(), saved(VIEW));
			api.next().await.fail(503, json!({}));
			wait_for(
				&mut tester,
				"The view could not be drawn. Check your connection and open the link again.",
			)
			.await;
			absent(&tester, &button(OPEN));
		})
		.await;
}

#[tokio::test]
async fn a_saved_view_waits_for_sign_in_in_place() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::signed_out().await;
			TEST_ORIGIN.set(Some(api.origin.clone()));
			let (mut tester, navigation) = mount(api.session.clone(), saved(VIEW));
			wait_for_widget(&mut tester, &Finder::aria_role(Role::Heading, "Sign in")).await;
			absent(&tester, &button(OPEN));
			assert_eq!(navigation.current(), saved(VIEW).into());
			api.quiet().await;
		})
		.await;
}
