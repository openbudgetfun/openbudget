//! Joining a shared budget from an invite link: the invite read with the
//! person's own session, nothing joined until Join, and the server's
//! refusals said plainly.

use leptoskit_router::Routable;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Inbox;
use crate::routes::Join;
use crate::routes::Plan;
use crate::routes::join::OTHER_ACCOUNT;
use crate::routes::join::STALE;
use crate::test_api::*;

fn join(token: &str) -> Join {
	Join {
		invite: Some(token.to_owned()),
		id: None,
	}
}

fn preview(already: bool) -> Value {
	json!({
		"entityName": "Household",
		"entityKind": "individual",
		"role": "editor",
		"invitedBy": "Ada",
		"expiresAt": "2026-12-13T10:00:00.000Z",
		"alreadyMember": already,
	})
}

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "owner-1", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

#[tokio::test]
async fn joining_shows_the_budget_and_role_and_opens_it() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(api.session.clone(), join("obi_1"));
			api.expect(
				"member/previewInvite",
				Some("test-token"),
				json!({"token": "obi_1"}),
			)
			.await
			.reply(preview(false));
			wait_for(&mut tester, "Ada invited you to Household").await;
			wait_for(
				&mut tester,
				"You will join as editor. Can move money, add transactions and change envelopes.",
			)
			.await;
			guard(&mut tester, "join");
			api.quiet().await;

			press(&mut tester, &button("Join")).await;
			api.expect(
				"member/acceptInvite",
				Some("test-token"),
				json!({"token": "obi_1"}),
			)
			.await
			.reply(household());
			for _ in 0..50 {
				tester.pump();
				if navigation
					.current()
					.href()
					.as_str()
					.starts_with("/budgets/home")
				{
					break;
				}
				tokio::time::sleep(std::time::Duration::from_millis(20)).await;
			}
			assert!(
				navigation
					.current()
					.href()
					.as_str()
					.starts_with("/budgets/home")
			);
		})
		.await;
}

#[tokio::test]
async fn a_used_invite_and_another_account_are_said_plainly() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), join("obi_2"));
			api.next().await.fail(
				400,
				json!({"className": "NotFoundException", "data": {"message": "Not found"}}),
			);
			wait_for(&mut tester, STALE).await;

			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), join("obi_3"));
			api.next().await.reply(preview(false));
			wait_for(&mut tester, "Ada invited you to Household").await;
			press(&mut tester, &button("Join")).await;
			api.next().await.fail(
				400,
				json!({"className": "ForbiddenException", "data": {"message": "x"}}),
			);
			wait_for(&mut tester, OTHER_ACCOUNT).await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_link_without_an_invite_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				Join {
					invite: None,
					id: None,
				},
			);
			wait_for(&mut tester, STALE).await;
			api.quiet().await;
		})
		.await;
}

/// A notification opens an invitation by its id. The server gives every
/// refusal one answer, and so does the screen.
#[tokio::test]
async fn an_invitation_from_a_notification_opens_by_its_id() {
	LocalSet::new()
		.run_until(async {
			let by_id = || {
				Join {
					invite: None,
					id: Some("invite-1".into()),
				}
			};
			let body = || json!({"inviteId": "invite-1"});
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(api.session.clone(), Inbox::default());
			navigation.navigate(by_id());
			tester.pump();
			let first = api.next().await;
			let asked = if first.path == "notification/list" {
				api.next().await
			} else {
				first
			};
			assert_eq!(
				(asked.path.as_str(), &asked.body),
				("member/previewInvite", &body())
			);
			asked.reply(preview(false));
			wait_for(&mut tester, "Ada invited you to Household").await;
			press(&mut tester, &button("Not now")).await;
			assert_eq!(
				navigation.current(),
				Inbox::default().into(),
				"back where it was opened"
			);

			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(api.session.clone(), by_id());
			api.next().await.reply(preview(false));
			wait_for(&mut tester, "Ada invited you to Household").await;
			press(&mut tester, &button("Join")).await;
			api.expect("member/acceptInvite", Some("test-token"), body())
				.await
				.reply(household());
			for _ in 0..50 {
				tester.pump();
				if navigation.current() == Plan::new("home").into() {
					break;
				}
				tokio::time::sleep(std::time::Duration::from_millis(20)).await;
			}
			assert_eq!(navigation.current(), Plan::new("home").into());

			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), by_id());
			api.next().await.fail(
				404,
				json!({"className": "NotFoundException", "data": {"message": "Invite not found"}}),
			);
			wait_for(&mut tester, STALE).await;
		})
		.await;
}
