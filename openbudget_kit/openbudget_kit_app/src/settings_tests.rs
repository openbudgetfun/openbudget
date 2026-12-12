//! Settings against a stub server: the budget's name, currency and archive
//! each sent once with an Undo, the server's refusals said beside the field,
//! how the app looks, the keyboard shortcuts and the account.

use leptoskit::appearance::Appearance;
use leptoskit::native::Role;
use leptoskit::native::Tristate;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Recurring;
use crate::test_api::*;

const PATH: &str = "/budgets/home/more";

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn with(mut entity: Value, field: &str, value: Value) -> Value {
	entity[field] = value;
	entity
}

fn currency(code: &str) -> Finder {
	let name = openbudget_money::currency_for_code(code)
		.unwrap()
		.display_name;
	button(&format!("{name} ({code})"))
}

impl Fixture {
	/// The next request to `entity/{method}`, which must carry this body.
	/// A wide window's sidebar lists the accounts as well; that read is
	/// answered with none.
	async fn entity(&mut self, method: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			if request.path == "account/list" {
				request.reply(json!([]));
				continue;
			}
			assert_eq!(request.path, format!("entity/{method}"));
			assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
			assert_eq!(request.body, body, "body of entity/{method}");
			return request;
		}
	}
}

/// Mounts Settings at this width and answers its read.
async fn ready(api: &mut Fixture, width: f32, entity: Value) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(
		api.session.clone(),
		More {
			entity_id: "home".into(),
		},
	);
	resize(&mut tester, width, 2000.0);
	api.entity("get", json!({"entityId": "home"}))
		.await
		.reply(entity);
	wait_for(&mut tester, "This budget").await;
	(tester, navigation)
}

fn pressed(tester: &WidgetTester, finder: &Finder) -> bool {
	tester.find(finder).unwrap().props.aria.unwrap().pressed == Some(Tristate::True)
}

#[tokio::test]
async fn settings_says_what_the_budget_is_and_saves_a_rename_once_with_undo() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, 1440.0, household()).await;
			assert_eq!(navigation.current().href().as_str(), PATH);
			tester
				.find(&Finder::aria_role(Role::Heading, "More"))
				.unwrap();
			// What cannot change here reads as one phrase each.
			tester.find(&Finder::label("Kind: Personal")).unwrap();
			tester
				.find(&Finder::label("Time zone: Europe/London"))
				.unwrap();
			tester.find(&Finder::text("British Pound (GBP)")).unwrap();
			absent(&tester, &currency("GBP"));
			// Nothing to save until the name changes.
			absent(&tester, &button("Save name"));

			tester
				.enter_text(&Finder::label("Name"), "Home and car")
				.unwrap();
			tester.tap(&button("Save name")).unwrap();
			let renamed = with(household(), "name", json!("Home and car"));
			api.entity(
				"update",
				json!({"entityId": "home", "name": "Home and car"}),
			)
			.await
			.reply(renamed);
			wait_for(&mut tester, "Renamed Household to Home and car.").await;
			absent(&tester, &button("Save name"));
			api.quiet().await;

			// Undo puts the old name back, and an undo has no undo of its own.
			press(&mut tester, &button("Undo")).await;
			api.entity("update", json!({"entityId": "home", "name": "Household"}))
				.await
				.reply(household());
			wait_for(&mut tester, "Renamed Home and car to Household.").await;
			absent(&tester, &button("Undo"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_blank_name_is_not_sent_and_says_what_to_type() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			tester.enter_text(&Finder::label("Name"), "   ").unwrap();
			tester.tap(&button("Save name")).unwrap();
			tester
				.find(&Finder::aria_role(
					Role::Alert,
					"Give it a name, such as Household.",
				))
				.unwrap();
			api.quiet().await;
			// What was typed stays, and typing again clears the error.
			tester.enter_text(&Finder::label("Name"), "Home").unwrap();
			absent(
				&tester,
				&Finder::aria_role(Role::Alert, "Give it a name, such as Household."),
			);
		})
		.await;
}

#[tokio::test]
async fn the_currency_changes_at_once_and_a_refusal_says_why_beside_it() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 1440.0, household()).await;

			// The currency reads as a fact until it is asked to change.
			absent(&tester, &currency("EUR"));
			tester.tap(&button("Change currency")).unwrap();
			tester.tap(&currency("EUR")).unwrap();
			api.entity(
				"update",
				json!({"entityId": "home", "baseCurrencyCode": "EUR"}),
			)
			.await
			.fail(
				400,
				json!({"className": "ValidationException", "data": {
					"message": "Base currency is fixed after the first transaction"
				}}),
			);
			let refused =
				"The currency is fixed once the budget has a transaction, so it stays GBP.";
			wait_for(&mut tester, refused).await;
			tester
				.find(&Finder::aria_role(Role::Alert, refused))
				.unwrap();
			assert!(pressed(&tester, &currency("GBP")));
			absent(&tester, &button("Undo"));
			api.quiet().await;

			// Before the first transaction it changes, and can go back.
			tester.tap(&currency("USD")).unwrap();
			api.entity(
				"update",
				json!({"entityId": "home", "baseCurrencyCode": "USD"}),
			)
			.await
			.reply(with(household(), "baseCurrencyCode", json!("USD")));
			wait_for(&mut tester, "Household now counts in US Dollar (USD).").await;
			assert!(pressed(&tester, &currency("USD")));
			absent(&tester, &Finder::aria_role(Role::Alert, refused));
			press(&mut tester, &button("Undo")).await;
			api.entity(
				"update",
				json!({"entityId": "home", "baseCurrencyCode": "GBP"}),
			)
			.await
			.reply(household());
			wait_for(&mut tester, "Household now counts in British Pound (GBP).").await;
			assert!(pressed(&tester, &currency("GBP")));
		})
		.await;
}

#[tokio::test]
async fn archiving_asks_first_and_can_be_brought_back() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;

			tester.tap(&button("Archive this budget")).unwrap();
			// Asking sends nothing, and keeping it closes the question.
			api.quiet().await;
			tester.tap(&button("Keep it")).unwrap();
			absent(&tester, &button("Archive budget"));

			tester.tap(&button("Archive this budget")).unwrap();
			tester.tap(&button("Archive budget")).unwrap();
			api.entity("archive", json!({"entityId": "home"}))
				.await
				.reply(with(household(), "archivedAt", json!("2026-12-03")));
			wait_for(
				&mut tester,
				"Archived Household. It is no longer in your list of budgets.",
			)
			.await;
			tester
				.get_by_text(
					"Archived. It is not in your list of budgets; nothing in it was deleted.",
				)
				.unwrap();

			press(&mut tester, &button("Bring it back")).await;
			api.entity("unarchive", json!({"entityId": "home"}))
				.await
				.reply(household());
			wait_for(&mut tester, "Brought back Household.").await;
			tester.find(&button("Archive this budget")).unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn an_unconfirmed_change_says_so_and_shows_the_budget_as_saved() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 1440.0, household()).await;
			tester.enter_text(&Finder::label("Name"), "Home").unwrap();
			tester.tap(&button("Save name")).unwrap();
			api.entity("update", json!({"entityId": "home", "name": "Home"}))
				.await
				.fail(500, json!({}));
			// It is read again, never sent again.
			api.entity("get", json!({"entityId": "home"}))
				.await
				.reply(with(household(), "name", json!("Home")));
			wait_for(
				&mut tester,
				"Could not confirm that change. This shows the budget as it is saved now.",
			)
			.await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_failed_read_offers_one_retry() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
			resize(&mut tester, 390.0, 2000.0);
			api.entity("get", json!({"entityId": "home"}))
				.await
				.fail(500, json!({}));
			wait_for_widget(&mut tester, &button("Retry")).await;
			// The rest of Settings still works while the budget is away.
			tester.find(&button("Dark")).unwrap();
			tester.tap(&button("Retry")).unwrap();
			api.entity("get", json!({"entityId": "home"}))
				.await
				.reply(household());
			wait_for(&mut tester, "This budget").await;
			absent(&tester, &button("Retry"));
		})
		.await;
}

#[tokio::test]
async fn appearance_follows_the_choice_and_says_what_it_means() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			assert!(pressed(&tester, &button("Match device")));
			tester
				.get_by_text("Light or dark, as this device is set.")
				.unwrap();

			tester.tap(&button("Dark")).unwrap();
			assert_eq!(leptoskit::appearance::get_untracked(), Appearance::Dark);
			tester.pump();
			assert!(pressed(&tester, &button("Dark")));
			assert!(!pressed(&tester, &button("Match device")));
			tester
				.get_by_text("Always dark, whatever this device is set to.")
				.unwrap();

			tester.tap(&button("Light")).unwrap();
			assert_eq!(leptoskit::appearance::get_untracked(), Appearance::Light);
			tester.tap(&button("Match device")).unwrap();
			assert_eq!(leptoskit::appearance::get_untracked(), Appearance::System);
			// Appearance is the device's, never the server's.
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_wide_window_lists_the_keyboard_shortcuts_and_a_phone_does_not() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 1440.0, household()).await;
			tester.tap(&button("Keyboard shortcuts")).unwrap();
			for (list, item) in [
				("Everywhere", "Add a transaction: N"),
				("Everywhere", "Jot: add, go or ask: Command+K, Ctrl+K or /"),
				("Plan", "Previous or next month: [ or ]"),
				("Accounts", "Add transaction: N"),
			] {
				tester.find(&Finder::aria_role(Role::List, list)).unwrap();
				assert!(
					!tester
						.find_all(&Finder::aria_role(Role::ListItem, item))
						.is_empty(),
					"{item} should be listed\n{}",
					tester.describe()
				);
			}
			tester.tap(&button("Close keyboard shortcuts")).unwrap();
			absent(&tester, &Finder::aria_role(Role::List, "Everywhere"));

			resize(&mut tester, 390.0, 2000.0);
			absent(&tester, &button("Keyboard shortcuts"));
		})
		.await;
}

#[tokio::test]
async fn a_phone_reaches_the_screens_its_tab_bar_has_no_room_for() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, 390.0, household()).await;
			for name in [
				"Documents",
				"Recurring",
				"Money Guide",
				"Taxes",
				"Switch budget",
			] {
				tester.find(&link(name)).unwrap();
			}
			// A personal budget keeps no books.
			absent(&tester, &link("Books"));
			// The list marks this budget and keeps this screen.
			tester.tap(&link("Switch budget")).unwrap();
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets?from=home&to=more"
			);

			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, 1440.0, household()).await;
			// Documents stays in More on wide screens. The sidebar has Recurring.
			tester.find(&link("Documents")).unwrap();
			tester.tap(&link("Recurring")).unwrap();
			assert_eq!(navigation.current(), Recurring::new("home").into());
		})
		.await;
}

#[tokio::test]
async fn more_keeps_the_same_shortcuts_as_the_window_widens() {
	LocalSet::new()
		.run_until(async {
			for company in [false, true] {
				let mut api = Fixture::new().await;
				let mut entity = household();
				if company {
					entity["kind"] = json!("company");
					entity["accountingMode"] = json!("ledger");
				}
				let (mut tester, _) = ready(&mut api, 320.0, entity).await;
				for width in [320.0, 700.0, 900.0, 1440.0] {
					resize(&mut tester, width, 2000.0);
					let goals = tester.get_by_role(Role::Link, "Goals").unwrap().frame;
					let imagine = tester.get_by_role(Role::Link, "Imagine").unwrap().frame;
					assert_eq!(goals.y == imagine.y, width >= 900.0, "{width}");
					if width >= 900.0 {
						// Both rows fill the available width, with or without Invoices.
						let last = tester
							.get_by_role(Role::Link, "What if I bought…")
							.unwrap()
							.frame;
						let docs = tester.get_by_role(Role::Link, "Documents").unwrap().frame;
						assert_eq!(last.y, goals.y);
						assert!(docs.y >= last.y + last.height);
						assert!((last.x + last.width - docs.x - docs.width).abs() < 1.0);
					}
					if width < 600.0 {
						for (name, caption) in [
							("Recurring", "Bills and paydays"),
							("Money Guide", "Your budget questions"),
							("Taxes", "Estimates and balance due"),
							("Books", "Trial balance and accounts"),
							("Switch budget", "New and existing budgets"),
						] {
							if name == "Books" && !company {
								assert!(tester.query_by_text(caption).unwrap().is_none());
								continue;
							}
							let row = tester.get_by_role(Role::Link, name).unwrap().frame;
							let hint = tester.get_by_text(caption).unwrap().frame;
							assert!(row.height >= 44.0, "{name}");
							assert!(
								hint.y > row.y && hint.y + hint.height <= row.y + row.height,
								"{name}"
							);
						}
					}
					tester.get_by_text("Preview before importing").unwrap();
					for (name, path) in [
						("Fines and fees", "fines"),
						("Bring your money from another app", "import"),
					] {
						let item = tester.get_by_role(Role::Link, name).unwrap();
						assert_eq!(item.props.href(), Some(format!("{PATH}/{path}").as_str()));
						assert!(item.frame.height >= 44.0);
					}
					tester.get_by_role(Role::Link, "Documents").unwrap();
					tester.get_by_text("Receipts and scans").unwrap();
					assert_eq!(
						tester.find_all(&link("Switch budget")).len(),
						usize::from(width < 600.0)
					);
					assert_eq!(tester.find_all(&link("Books")).len(), usize::from(company));
					assert_eq!(
						tester
							.query_by_text("Bills and what is owed")
							.unwrap()
							.is_some(),
						company
					);
					if company {
						let invoices = tester.find_all(&link("Invoices"));
						assert!(!invoices.is_empty());
						assert!(
							invoices.iter().all(
								|link| link.props.href() == Some("/budgets/home/more/invoices")
							)
						);
					} else {
						absent(&tester, &link("Invoices"));
					}
				}
			}
		})
		.await;
}

#[tokio::test]
async fn the_account_names_who_is_signed_in_once_it_is_known() {
	LocalSet::new()
		.run_until(async {
			// A phone signs out here; a wide window's sidebar foot already
			// has Sign out, so the page does not repeat it.
			let mut api = Fixture::new().await;
			let (tester, _) = ready(&mut api, 390.0, household()).await;
			absent(&tester, &Finder::label("Signed in as: sam@example.com"));
			tester.find(&button("Sign out")).unwrap();

			let mut api = Fixture::new().await;
			api.session.remember_email(" sam@example.com ");
			let (tester, _) = ready(&mut api, 1440.0, household()).await;
			tester
				.find(&Finder::label("Signed in as: sam@example.com"))
				.unwrap();
			assert_eq!(tester.find_all(&button("Sign out")).len(), 1);
		})
		.await;
}

/// Settings keeps one primary, fits and has touch-sized controls on phones,
/// at every width.
#[tokio::test]
async fn settings_keeps_one_primary_and_fits_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			guard(&mut tester, "Settings");
		})
		.await;
}

/// Connected AI apps are read only when their sheet opens, and each one
/// disconnects by itself.
#[tokio::test]
async fn connected_ai_apps_are_listed_and_disconnect_one_at_a_time() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			api.quiet().await;

			press(&mut tester, &button("Connected AI apps")).await;
			let read = api.next().await;
			assert_eq!(read.path, "agentOAuth/listConnections");
			assert_eq!(read.token.as_deref(), Some("Bearer test-token"));
			read.reply(json!([
				{
					"__className__": "AgentConnectionView", "id": "grant-1", "kind": "oauth",
					"name": "Claude", "accessLevel": "propose",
					"createdAt": "2026-12-04T10:00:00.000Z",
					"lastUsedAt": "2026-12-04T11:00:00.000Z"
				},
				{
					"id": "token-1", "kind": "token", "name": "Home server",
					"accessLevel": "read", "createdAt": "2026-12-01T10:00:00.000Z"
				},
				{
					"id": "grant-0", "kind": "oauth", "name": "Old app", "accessLevel": "write",
					"createdAt": "2026-11-01T10:00:00.000Z",
					"revokedAt": "2026-11-02T10:00:00.000Z"
				}
			]));
			wait_for(&mut tester, "Suggest changes, signed in").await;
			tester
				.find(&Finder::text("Read only, access token"))
				.unwrap();
			absent(&tester, &Finder::text("Old app"));

			press(&mut tester, &button("Disconnect Claude")).await;
			let gone = api.next().await;
			assert_eq!(gone.path, "agentOAuth/disconnect");
			assert_eq!(gone.body, json!({"kind": "oauth", "id": "grant-1"}));
			gone.reply(Value::Null);
			wait_gone(&mut tester, &button("Disconnect Claude")).await;
			tester.find(&button("Disconnect Home server")).unwrap();

			press(&mut tester, &button("Disconnect Home server")).await;
			api.next().await.fail(503, json!({}));
			wait_for(
				&mut tester,
				"Could not disconnect Home server. Check your connection and try again.",
			)
			.await;
			tester.find(&button("Disconnect Home server")).unwrap();
			api.quiet().await;
		})
		.await;
}

fn owner_and_viewer() -> Value {
	json!([
		{
			"__className__": "EntityMemberView", "userId": "test-user", "role": "owner",
			"label": "Ada", "isYou": true
		},
		{
			"userId": "user-2", "role": "viewer", "label": "Sam", "isYou": false,
			"joinedAt": "2026-12-05T10:00:00.000Z"
		}
	])
}

/// People are read only when their sheet opens; the owner invites with a
/// role and gets a link that works once.
#[tokio::test]
async fn the_owner_invites_someone_and_gets_a_link() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			api.quiet().await;

			press(&mut tester, &button("People and invites")).await;
			api.expect("member/list", Some("test-token"), json!({"entityId": "home"}))
				.await
				.reply(owner_and_viewer());
			api.expect(
				"member/listInvites",
				Some("test-token"),
				json!({"entityId": "home"}),
			)
			.await
			.reply(json!([]));
			wait_for(&mut tester, "Ada (you)").await;
			tester.find(&Finder::text("Sam")).unwrap();
			tester.find(&button("Remove Sam")).unwrap();
			absent(&tester, &button("Leave this budget"));

			tester
				.tap(&Finder::aria_role(Role::Radio, "Editor"))
				.unwrap();
			tester.pump();
			press(&mut tester, &button("Create invite")).await;
			api.expect(
				"member/invite",
				Some("test-token"),
				json!({"entityId": "home", "role": "editor", "email": null}),
			)
			.await
			.reply(json!({
				"invite": {
					"id": "invite-1", "entityId": "home", "role": "editor",
					"expiresAt": "2026-12-13T10:00:00.000Z",
					"createdAt": "2026-12-06T10:00:00.000Z"
				},
				"token": "obi_abc",
				"emailSent": false
			}));
			api.expect("member/list", Some("test-token"), json!({"entityId": "home"}))
				.await
				.reply(owner_and_viewer());
			api.expect(
				"member/listInvites",
				Some("test-token"),
				json!({"entityId": "home"}),
			)
			.await
			.reply(json!([{
				"id": "invite-1", "entityId": "home", "role": "editor",
				"expiresAt": "2026-12-13T10:00:00.000Z",
				"createdAt": "2026-12-06T10:00:00.000Z"
			}]));
			wait_for(&mut tester, "https://openbudget.test/join?invite=obi_abc").await;
			wait_for(&mut tester, "Editor, expires 13 Dec 2026").await;
			tester
				.find(&button("Cancel the invite for Anyone with the link"))
				.unwrap();
			api.quiet().await;
			// Wider windows add the sidebar, which reads the accounts.
			guard(&mut tester, "people");
		})
		.await;
}

/// Someone a budget was shared with sees who has access and can leave,
/// but cannot invite or remove anyone.
#[tokio::test]
async fn a_viewer_sees_people_and_can_leave() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, 390.0, household()).await;
			api.quiet().await;

			press(&mut tester, &button("People and invites")).await;
			api.expect("member/list", Some("test-token"), json!({"entityId": "home"}))
				.await
				.reply(json!([
					{"userId": "owner-1", "role": "owner", "label": "Ada", "isYou": false},
					{"userId": "test-user", "role": "viewer", "label": "Sam", "isYou": true}
				]));
			wait_for(&mut tester, "Sam (you)").await;
			absent(&tester, &button("Create invite"));
			absent(&tester, &button("Remove Ada"));

			press(&mut tester, &button("Leave this budget")).await;
			api.expect(
				"member/remove",
				Some("test-token"),
				json!({"entityId": "home", "userId": "test-user"}),
			)
			.await
			.reply(Value::Null);
			for _ in 0..50 {
				tester.pump();
				if navigation.current().href().as_str() == "/" {
					break;
				}
				tokio::time::sleep(std::time::Duration::from_millis(20)).await;
			}
			assert_eq!(navigation.current().href().as_str(), "/");
		})
		.await;
}

fn private_status(entitled: bool, enabled: bool) -> Value {
	json!({
		"__className__": "PrivateAiStatus",
		"available": true, "entitled": entitled, "enabled": enabled,
		"defaultModel": "deepseek-v4-1-flash", "models": ["deepseek-v4-1-flash"],
		"transcriptionModel": "whisper-large-v3-turbo", "maxOutputTokens": 8192,
		"relayPath": "/private-ai", "enclaveHost": "tinfoil.sh"
	})
}

/// Privacy mode is read only when its sheet opens. Turning it on checks the
/// enclave from this device first, then says what was verified.
#[tokio::test]
async fn privacy_mode_checks_the_enclave_before_it_turns_on() {
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			let bridge = TestBridge::default().install();
			*bridge.verify.borrow_mut() = Some(TestBridge::verified());
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			api.quiet().await;

			press(&mut tester, &button("Privacy mode")).await;
			api.expect("privateAi/status", Some("test-token"), json!({}))
				.await
				.reply(private_status(true, false));
			wait_for(&mut tester, "Privacy mode is off.").await;
			tester
				.find(&Finder::text("Your questions and the guide's answers."))
				.unwrap();
			tester
				.find(&Finder::text("Web search is off in privacy mode."))
				.unwrap();

			press(&mut tester, &button("Turn on privacy mode")).await;
			api.expect(
				"privateAi/setEnabled",
				Some("test-token"),
				json!({"enabled": true}),
			)
			.await
			.reply(private_status(true, true));
			wait_for(
				&mut tester,
				"Privacy mode is on. New Money Guide questions are sealed on this device.",
			)
			.await;
			tester
				.find(&Finder::text("Verified on this device: router.inf6.tinfoil.sh"))
				.unwrap();

			press(&mut tester, &button("Turn off privacy mode")).await;
			api.expect(
				"privateAi/setEnabled",
				Some("test-token"),
				json!({"enabled": false}),
			)
			.await
			.reply(private_status(true, false));
			wait_for(&mut tester, "Privacy mode is off.").await;
			api.quiet().await;
		})
		.await;
}

/// Without the plan there is nothing to turn on.
#[tokio::test]
async fn privacy_mode_needs_the_plan() {
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			TestBridge::default().install();
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			api.quiet().await;

			press(&mut tester, &button("Privacy mode")).await;
			api.expect("privateAi/status", Some("test-token"), json!({}))
				.await
				.reply(private_status(false, false));
			wait_for(&mut tester, "Privacy mode comes with the Private plan.").await;
			absent(&tester, &button("Turn on privacy mode"));
			api.quiet().await;
		})
		.await;
}

/// An enclave this device could not verify is never trusted: privacy mode
/// stays off and says why.
#[tokio::test]
async fn privacy_mode_stays_off_when_the_enclave_cannot_be_verified() {
	use crate::services::private_ai::BridgeError;
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			let bridge = TestBridge::default().install();
			*bridge.verify.borrow_mut() = Some(Err(BridgeError::Unverified));
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			api.quiet().await;

			press(&mut tester, &button("Privacy mode")).await;
			api.expect("privateAi/status", Some("test-token"), json!({}))
				.await
				.reply(private_status(true, false));
			wait_for(&mut tester, "Privacy mode is off.").await;
			press(&mut tester, &button("Turn on privacy mode")).await;
			wait_for(
				&mut tester,
				"Could not verify the private enclave, so nothing was sent. Try again in a moment.",
			)
			.await;
			tester.find(&Finder::text("Privacy mode is off.")).unwrap();
			api.quiet().await;
		})
		.await;
}
