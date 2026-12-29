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
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_terminal_setup::Place;
use openbudget_terminal_setup::System;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::terminal_command::host;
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

	/// Asserts nothing is sent but the wide sidebar's account read.
	async fn idle(&mut self) {
		while let Ok(request) =
			tokio::time::timeout(std::time::Duration::from_millis(150), self.next()).await
		{
			assert_eq!(request.path, "account/list", "unexpected request");
			request.reply(json!([]));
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
	resize(&mut tester, width, 2800.0);
	api.entity("get", json!({"entityId": "home"}))
		.await
		.reply(entity);
	wait_for(&mut tester, "This budget").await;
	(tester, navigation)
}

fn pressed(tester: &WidgetTester, finder: &Finder) -> bool {
	tester.find(finder).unwrap().props.aria.as_ref().unwrap().pressed == Some(Tristate::True)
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

/// While the budget is on its way Settings sketches its rows, offers no
/// budget action yet, and keeps the device choices usable.
#[tokio::test]
async fn settings_sketches_the_budget_while_it_loads() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
			resize(&mut tester, 390.0, 2800.0);
			let read = api.entity("get", json!({"entityId": "home"})).await;
			wait_for(&mut tester, "Sketching your settings while they arrive…").await;
			absent(&tester, &Finder::label("Name"));
			absent(&tester, &button("Delete this budget"));
			tester.find(&button("Dark")).unwrap();
			read.reply(household());
			wait_for(&mut tester, "This budget").await;
			absent(&tester, &Finder::text("Sketching your settings while they arrive…"));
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
					"id": "grant-1", "kind": "oauth",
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

/// A tool that cannot sign in gets a token with a chosen level. Its secret is
/// on screen once and is gone when the sheet closes.
#[tokio::test]
async fn an_access_token_is_created_once_and_shown_once() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			press(&mut tester, &button("Connected AI apps")).await;
			let read = api.next().await;
			assert_eq!(read.path, "agentOAuth/listConnections");
			read.reply(json!([]));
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
			let again = api.next().await;
			assert_eq!(again.path, "agentOAuth/listConnections");
			again.reply(json!([{
				"id": "token-1", "kind": "token", "name": "Home server",
				"accessLevel": "propose", "createdAt": "2026-12-22T10:00:00.000Z"
			}]));
			wait_for(&mut tester, "Suggest changes, access token").await;

			press(&mut tester, &button("Close connected AI apps")).await;
			wait_gone(&mut tester, &Finder::text("obk_synthetic_secret")).await;
			press(&mut tester, &button("Connected AI apps")).await;
			let read = api.next().await;
			assert_eq!(read.path, "agentOAuth/listConnections");
			read.reply(json!([]));
			wait_for_widget(&mut tester, &button(En.access_token_open())).await;
			absent(&tester, &Finder::text("obk_synthetic_secret"));
			api.quiet().await;
		})
		.await;
}

/// Opens Connected AI apps in a desktop app that keeps its command at
/// `command`, or in an app that came with none.
async fn ai_apps_with_command(api: &mut Fixture, command: Option<(System, &str)>) -> WidgetTester {
	host::PLACE.set(
		command.map(|(system, command)| (system, Place::new("/home/sam", command).unwrap())),
	);
	let (mut tester, _) = ready(api, 390.0, household()).await;
	press(&mut tester, &button("Connected AI apps")).await;
	let read = api.next().await;
	assert_eq!(read.path, "agentOAuth/listConnections");
	read.reply(json!([]));
	wait_for_widget(&mut tester, &button(En.access_token_open())).await;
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

fn owner_and_viewer() -> Value {
	json!([
		{
			"userId": "test-user", "role": "owner",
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

/// Without the plan there is nothing to turn on, and the sheet leads to
/// the plans.
#[tokio::test]
async fn privacy_mode_needs_the_plan() {
	use crate::services::private_ai::TestBridge;
	LocalSet::new()
		.run_until(async {
			TestBridge::default().install();
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, 390.0, household()).await;
			api.quiet().await;

			press(&mut tester, &button("Privacy mode")).await;
			api.expect("privateAi/status", Some("test-token"), json!({}))
				.await
				.reply(private_status(false, false));
			wait_for(&mut tester, "Privacy mode comes with the Private plan.").await;
			absent(&tester, &button("Turn on privacy mode"));
			tester.tap(&button("See plans")).unwrap();
			assert_eq!(navigation.current(), crate::routes::Plans::new("home").into());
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

fn company() -> Value {
	let mut entity = with(household(), "kind", json!("company"));
	entity["name"] = json!("Studio");
	entity["fiscalYearEndMonth"] = json!(3);
	entity["fiscalYearEndDay"] = json!(31);
	entity
}

/// The owner picks the time zone from the budget's country, once, with an
/// Undo; at phone and desktop widths.
#[tokio::test]
async fn the_owner_changes_the_time_zone_from_the_country_list_with_undo() {
	for width in [390.0, 1440.0] {
		LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let (mut tester, _) = ready(&mut api, width, household()).await;
				tester.find(&Finder::label("Time zone: Europe/London")).unwrap();
				press(&mut tester, &button("Change time zone")).await;
				api.idle().await;
				// The country's zone, and UTC.
				tester.find(&Finder::aria_role(Role::Radio, "Europe/London, selected")).unwrap();
				press(&mut tester, &Finder::aria_role(Role::Radio, "UTC")).await;
				api.entity("update", json!({"entityId": "home", "timeZone": "UTC"}))
					.await
					.reply(with(household(), "timeZone", json!("UTC")));
				wait_for(&mut tester, "Household now keeps time in UTC.").await;
				tester.find(&Finder::label("Time zone: UTC")).unwrap();
				press(&mut tester, &button("Undo")).await;
				api.entity("update", json!({"entityId": "home", "timeZone": "Europe/London"}))
					.await
					.reply(household());
				wait_for(&mut tester, "Household now keeps time in Europe/London.").await;
				api.idle().await;
			})
			.await;
	}
}

/// Where the budget pays tax is a fact here, never the country it was made
/// in before anyone has said, and its owner goes to Taxes to answer.
#[tokio::test]
async fn the_owner_goes_to_taxes_to_say_where_tax_is_paid() {
	for (country, fact, action) in [
		(json!("GB"), "Where tax is paid: United Kingdom", "Change in Taxes"),
		(Value::Null, "Where tax is paid: Not said yet", "Answer in Taxes"),
	] {
		LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let entity = with(household(), "taxCountryCode", country);
				let (mut tester, navigation) = ready(&mut api, 390.0, entity).await;
				tester.find(&Finder::label(fact)).unwrap();
				press(&mut tester, &button(action)).await;
				assert_eq!(navigation.current().href().as_str(), "/budgets/home/tax");
			})
			.await;
	}
}

/// A company's fiscal year end is typed as MM-DD and checked before it is
/// sent; a personal budget's follows its country and is not editable.
#[tokio::test]
async fn a_company_fiscal_year_end_is_checked_then_saved_once() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, company()).await;
			absent(&tester, &button("Save year end"));
			tester.enter_text(&Finder::label("Fiscal year end"), "02-30").unwrap();
			press(&mut tester, &button("Save year end")).await;
			wait_for(&mut tester, "Enter a valid month and day.").await;
			api.idle().await;

			tester.enter_text(&Finder::label("Fiscal year end"), "02-29").unwrap();
			press(&mut tester, &button("Save year end")).await;
			api.entity(
				"update",
				json!({"entityId": "home", "fiscalYearEndMonth": 2, "fiscalYearEndDay": 29}),
			)
			.await
			.reply({
				let mut saved = company();
				saved["fiscalYearEndMonth"] = json!(2);
				saved["fiscalYearEndDay"] = json!(29);
				saved
			});
			wait_for(&mut tester, "Studio’s fiscal year now ends on 29 February.").await;
			tester.find(&Finder::label("Fiscal year starts: 01 March")).unwrap();
			api.idle().await;
		})
		.await;

	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (tester, _) = ready(&mut api, 390.0, household()).await;
			tester.find(&Finder::label("Fiscal year end: 12-31")).unwrap();
			tester
				.find(&Finder::text("A personal budget follows its country’s tax year."))
				.unwrap();
			assert!(tester.query(&Finder::label("Fiscal year end")).unwrap().is_none());
		})
		.await;
}

/// Deleting says what goes, waits for the exact name, sends it once and
/// leaves for the list of budgets; a refusal is said beside the question.
#[tokio::test]
async fn deleting_a_budget_needs_its_name_typed_and_says_what_goes() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = ready(&mut api, 390.0, household()).await;
			press(&mut tester, &button("Delete this budget")).await;
			api.idle().await;
			tester
				.find(&Finder::text(
					"Deleting Household removes the budget and all its data for everyone it is shared with: accounts, transactions, the plan, goals, recurring schedules, documents and books. This cannot be undone. Archiving keeps everything instead.",
				))
				.unwrap();
			let delete = button("Delete budget for good");
			assert_eq!(tester.find(&delete).unwrap().props.enabled, Some(false));
			// Close is not enough: the name must match exactly.
			tester.enter_text(&Finder::label("Type Household to confirm"), "household").unwrap();
			tester.pump();
			assert_eq!(tester.find(&delete).unwrap().props.enabled, Some(false));
			tester.tap(&delete).ok();
			api.idle().await;
			crate::components::calm::assert_disabled_controls_say_why(&tester);

			tester.enter_text(&Finder::label("Type Household to confirm"), "Household").unwrap();
			press(&mut tester, &delete).await;
			api.entity("delete", json!({"entityId": "home", "confirmName": "Household"}))
				.await
				.fail(
					400,
					json!({"code":"ValidationException","message":"Type the exact entity name to confirm deletion"}),
				);
			wait_for(&mut tester, "The name does not match. Type it exactly as shown.").await;
			assert_eq!(navigation.current().href().as_str(), PATH);

			press(&mut tester, &delete).await;
			api.entity("delete", json!({"entityId": "home", "confirmName": "Household"}))
				.await
				.reply(Value::Null);
			tokio::time::timeout(WAIT, async {
				while navigation.current().href().as_str() == PATH {
					tokio::time::sleep(std::time::Duration::from_millis(5)).await;
					tester.pump();
				}
			})
			.await
			.unwrap();
			assert_eq!(navigation.current().href().as_str(), "/budgets");
		})
		.await;
}

/// Keeping the budget closes the question and sends nothing; a budget
/// shared with the signed-in person offers neither delete nor edits.
#[tokio::test]
async fn keeping_a_budget_or_viewing_a_shared_one_sends_nothing() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 1440.0, household()).await;
			press(&mut tester, &button("Delete this budget")).await;
			press(&mut tester, &button("Keep it")).await;
			absent(&tester, &button("Delete budget for good"));
			api.idle().await;
		})
		.await;
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let shared = with(household(), "ownerId", json!("someone-else"));
			let (tester, _) = ready(&mut api, 1440.0, shared).await;
			absent(&tester, &button("Delete this budget"));
			absent(&tester, &button("Change time zone"));
			tester.find(&Finder::label("Time zone: Europe/London")).unwrap();
			absent(&tester, &button("Answer in Taxes"));
			tester.find(&Finder::label("Where tax is paid: Not said yet")).unwrap();
		})
		.await;
}

async fn confirm_deletion(api: &mut Fixture, tester: &mut WidgetTester) -> Request {
	tester.tap(&button("Request account deletion")).unwrap();
	tester.tap(&button("Send deletion request")).unwrap();
	let request = api
		.expect(
			"auth/requestAccountDeletion",
			Some("test-token"),
			json!({"confirm":true}),
		)
		.await;
	absent(tester, &button("Send deletion request"));
	request
}

#[tokio::test]
async fn account_deletion_requires_confirmation_and_receipt_and_never_replays() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = ready(&mut api, 390.0, household()).await;
			let open = button("Request account deletion");
			tester.tap(&open).unwrap();
			tester.tap(&button("Cancel deletion request")).unwrap();
			api.idle().await;

			let uncertain = "We couldn’t confirm delivery. Check your connection and sign-in, or email support@kickjump.co.";
			confirm_deletion(&mut api, &mut tester).await.hang_up();
			wait_for(&mut tester, uncertain).await;
			api.idle().await;

			confirm_deletion(&mut api, &mut tester).await.fail(500, json!({}));
			wait_for(
				&mut tester,
				"Support mail is unavailable. Please try later or email support@kickjump.co.",
			)
			.await;
			api.idle().await;
			confirm_deletion(&mut api, &mut tester).await.reply(json!({"submitted":false}));
			wait_for(&mut tester, uncertain).await;
			api.idle().await;

			confirm_deletion(&mut api, &mut tester).await.reply(json!({"submitted":true}));
			wait_for(
				&mut tester,
				"Request sent to support. Watch your email for verification. Your account is still active.",
			)
			.await;
			absent(&tester, &open);
			assert!(api.session.is_signed_in());
			api.idle().await;
		})
		.await;
}
