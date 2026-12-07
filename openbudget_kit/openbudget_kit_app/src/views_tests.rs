//! A view an AI app made, opened from its link: drawn for its owner with
//! their own sign-in, and a plain answer when it cannot be.

use leptoskit_testing::Finder;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::SavedView;
use crate::test_api::*;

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
			crate::services::reader::TEST_ORIGIN.with(|origin| {
				*origin.borrow_mut() = Some(api.origin.clone());
			});
			let (mut tester, _navigation) = mount(api.session.clone(), saved(VIEW));
			api.expect(
				&format!("views/v1/{VIEW}/render"),
				Some("test-token"),
				json!({ "inputs": {} }),
			)
			.await
			.reply(json!({
				"title": "What if I got £1m?",
				"appName": "Claude",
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
		})
		.await;
}

#[tokio::test]
async fn someone_elses_or_an_expired_view_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			crate::services::reader::TEST_ORIGIN.with(|origin| {
				*origin.borrow_mut() = Some(api.origin.clone());
			});
			let (mut tester, _navigation) = mount(api.session.clone(), saved(VIEW));
			api.next()
				.await
				.fail(404, json!({ "error": "This view is not yours." }));
			wait_for(&mut tester, MISSING).await;
		})
		.await;
}

#[tokio::test]
async fn a_malformed_link_asks_nothing_of_the_server() {
	LocalSet::new()
		.run_until(async {
			let api = Fixture::new().await;
			let (mut tester, _navigation) = mount(api.session.clone(), saved("not-a-view"));
			wait_for(&mut tester, MISSING).await;
		})
		.await;
}
