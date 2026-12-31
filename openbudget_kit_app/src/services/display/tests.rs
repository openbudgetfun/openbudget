use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use tokio::task::LocalSet;

use super::*;
use crate::routes::Create;
use crate::routes::More;
use crate::routes::Plan;
use crate::routes::Route;
use crate::test_api::*;

const SOURCE: &str = include_str!("2.4.0.json");

async fn settings() -> (Fixture, WidgetTester) {
	let mut api = Fixture::new().await;
	let (mut t, _) = mount(
		api.session.clone(),
		More {
			entity_id: "home".into(),
		},
	);
	resize(&mut t, 390., 5500.);
	api.expect("entity/get", Some("test-token"), json!({"entityId":"home"}))
		.await
		.reply(json!({
			"id":"home", "name":"Sam's Plan", "ownerId":"test-user", "kind":"individual",
			"countryCode":"GB", "timeZone":"Europe/London", "accountingMode":"envelope",
			"fiscalYearEndMonth":4, "fiscalYearEndDay":5, "baseCurrencyCode":"GBP",
			"includeInNetWorth":true
		}));
	wait_for(&mut t, "This budget").await;
	(api, t)
}

fn stored() -> Value {
	TEST_STORE.with(|s| s.borrow().clone().unwrap_or_default())
}

async fn install(source: Option<&'static str>) {
	TEST_NOTES.set(Some(("2.4.0", source)));
	assert!(save(&json!({"seen":"0.1.0"})).await);
	restore().await;
}

#[tokio::test]
async fn theme_balance_style_privacy_and_progress_choices() {
	LocalSet::new()
		.run_until(async {
			let (_api, t) = settings().await;
			for label in [
				"Display options",
				"Light",
				"Balance style",
				"Default",
				"Differentiate without colour",
				"Privacy",
				"Hide amounts",
				"Hide progress bars",
				"Currency placement",
				"Number format",
				"Date format",
				"Fiscal year end",
				"04-05",
			] {
				assert!(!t.find_all(&Finder::text(label)).is_empty(), "{label}");
			}
		})
		.await;
}

#[tokio::test]
async fn changing_choices_updates_display_and_survives_restore() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut t) = settings().await;
			press(&mut t, &button("Dark")).await;
			for label in [
				"Differentiate without colour",
				"1.234,56",
				"After the amount",
				"DD/MM/YYYY",
			] {
				press(&mut t, &Finder::aria_role(Role::Radio, label)).await;
			}
			assert_eq!(
				leptoskit::appearance::get_untracked(),
				leptoskit::appearance::Appearance::Dark
			);
			assert!(get().contrast);
			assert_eq!(
				openbudget_money::format_minor_for_code(-123456, "GBP"),
				"-1.234,56 £"
			);
			assert_eq!(
				crate::components::calm_forms::display_date("2026-12-03"),
				"03/12/2026"
			);
			for label in ["Hide amounts", "Hide progress bars"] {
				press(&mut t, &Finder::aria_role(Role::Checkbox, label)).await;
			}
			tokio::task::yield_now().await;
			assert!(get().money.hidden && get().bars);
			assert_eq!(
				openbudget_money::format_minor_for_code(-123456, "GBP"),
				"••••"
			);
			let before = get();
			apply(Preferences::default());
			restore().await;
			assert_eq!(before, get());
		})
		.await;
}

#[tokio::test]
async fn persisted_toggles_hydrate_then_write_false() {
	LocalSet::new()
		.run_until(async {
			save(&json!({"hidden":true,"bars":true})).await;
			restore().await;
			assert!(get().money.hidden && get().bars);
			let (_api, mut t) = settings().await;
			for label in ["Hide amounts", "Hide progress bars"] {
				press(&mut t, &Finder::aria_role(Role::Checkbox, label)).await;
			}
			tokio::task::yield_now().await;
			assert_eq!(stored()["hidden"], false);
			assert_eq!(stored()["bars"], false);
		})
		.await;
}

#[tokio::test]
async fn first_launch_records_version_without_prompt() {
	LocalSet::new()
		.run_until(async {
			TEST_NOTES.set(Some(("2.4.0", Some(SOURCE))));
			restore().await;
			assert_eq!(stored()["seen"], "2.4.0");
			restore().await;
			let (_api, t) = settings().await;
			t.find(&button("What's new")).unwrap();
			absent(&t, &Finder::test_id("release-notes"));
		})
		.await;
}

#[tokio::test]
async fn update_leaves_entry_and_deep_link_destinations_in_place() {
	LocalSet::new()
		.run_until(async {
			install(Some(SOURCE)).await;
			let api = Fixture::signed_out().await;
			for (route, expected) in [
				(Route::Login, Finder::label("Password")),
				(Route::ResetPassword, button("Send a code")),
				(Plan::new("home").into(), Finder::label("Password")),
			] {
				let (t, navigation) = mount(api.session.clone(), route.clone());
				t.find(&expected).unwrap();
				absent(&t, &Finder::test_id("release-notes"));
				assert_eq!(navigation.current(), route);
			}
			let signed_in = Fixture::new().await;
			let (t, _) = mount(signed_in.session.clone(), Create::new());
			t.find(&Finder::test_id("setup-step")).unwrap();
			absent(&t, &Finder::test_id("release-notes"));
			assert_eq!(stored()["seen"], "0.1.0");
		})
		.await;
}

#[tokio::test]
async fn update_marks_only_the_settings_action_until_opened_and_notes_reopen() {
	LocalSet::new()
		.run_until(async {
			install(Some(SOURCE)).await;
			assert_eq!(stored()["seen"], "0.1.0");
			let (_api, mut t) = settings().await;
			absent(&t, &Finder::test_id("release-notes"));
			let unread = button("What's new in 2.4.0");
			t.find(&unread).unwrap();
			press(&mut t, &Finder::aria_role(Role::Checkbox, "Hide amounts")).await;
			tokio::task::yield_now().await;
			restore().await;
			press(&mut t, &unread).await;
			tokio::task::yield_now().await;
			assert_eq!(stored()["seen"], "2.4.0");
			assert_eq!(stored()["hidden"], true);
			// `find` takes exactly one match, so each section appears once.
			for text in [
				"What's new in 2.4.0",
				"New",
				"See what changed after each update",
				"Improved",
				"Envelope notes read better",
			] {
				t.find(&Finder::text(text)).unwrap();
			}
			// A bold opening stays in its sentence, as one paragraph.
			let item = t
				.find(&Finder::text(
					"Every update. Read what changed without leaving the app.",
				))
				.unwrap();
			let opening = &item.props.spans.as_deref().unwrap()[0];
			assert_eq!(opening.text, "Every update.");
			assert_eq!(
				opening.font_weight,
				Some(leptoskit::native::FontWeight::Bold)
			);
			// The file's title is a link and its summary is for the release page.
			for text in [
				"Grouped release for `openbudget`.",
				"A small release with two things worth opening.",
				"[2.4.0](https://github.com/openbudgetfun/openbudget/releases/tag/v2.4.0) (2026-11-05)",
			] {
				absent(&t, &Finder::text(text));
			}
			press(&mut t, &button("Got it")).await;
			t.pump();
			restore().await;
			t.pump();
			absent(&t, &Finder::test_id("release-notes"));
			absent(&t, &unread);
			press(&mut t, &button("What's new")).await;
			wait_for(&mut t, "See what changed after each update").await;
			t.find(&Finder::text("What's new in 2.4.0")).unwrap();
			resize(&mut t, 320., 480.);
			t.find(&button("Got it")).unwrap();
			press(&mut t, &button("Close release notes")).await;
			t.pump();
			absent(&t, &Finder::test_id("notes-sheet"));
			assert!(get().money.hidden);
		})
		.await;
}

async fn unavailable(source: Option<&'static str>) {
	install(source).await;
	assert_eq!(stored()["seen"], "2.4.0");
	let (_api, mut t) = settings().await;
	absent(&t, &Finder::test_id("release-notes"));
	press(&mut t, &button("What's new")).await;
	wait_for(&mut t, "Nothing new to read").await;
	press(&mut t, &button("Got it")).await;
	t.pump();
	absent(&t, &Finder::test_id("release-notes"));
}

#[tokio::test]
async fn missing_notes_skip_prompt_and_show_empty_state() {
	LocalSet::new()
		.run_until(unavailable(None))
		.await;
}
#[tokio::test]
async fn malformed_notes_skip_prompt_and_show_empty_state() {
	LocalSet::new()
		.run_until(unavailable(Some("{not json")))
		.await;
}
#[tokio::test]
async fn settings_displays_installed_version() {
	LocalSet::new()
		.run_until(async {
			TEST_NOTES.set(Some(("1.4.2", None)));
			let (_api, t) = settings().await;
			t.find(&Finder::text("App version 1.4.2")).unwrap();
		})
		.await;
}
/// The version monochange bumps: the root package's.
fn root_version() -> String {
	let manifest: toml::Table = include_str!("../../../../Cargo.toml").parse().unwrap();
	manifest["package"]["version"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn settings_shows_the_root_version() {
	LocalSet::new()
		.run_until(async {
			let (_api, t) = settings().await;
			t.find(&Finder::text(format!("App version {}", root_version())))
				.unwrap();
		})
		.await;
}

#[test]
fn current_notes_load_from_version() {
	TEST_NOTES.set(Some(("2.4.0", Some(SOURCE))));
	assert_eq!(release(), "2.4.0");
	assert_eq!(notes::current().unwrap().as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn appearance_hydrates_the_saved_theme_and_keeps_updates() {
	LocalSet::new()
		.run_until(async {
			save(&json!({"appearance":"dark"})).await;
			restore().await;
			let (_api, mut t) = settings().await;
			assert_eq!(
				leptoskit::appearance::get_untracked(),
				leptoskit::appearance::Appearance::Dark
			);
			press(&mut t, &button("Light")).await;
			tokio::task::yield_now().await;
			assert_eq!(stored()["appearance"], "light");
		})
		.await;
}

#[test]
fn embedded_server_amounts_do_not_reach_text_or_accessibility_labels() {
	// Only the amount is masked, so the rest of a sentence stays readable.
	for (sentence, masked) in [
		("10 trips at £800.00 each.", "10 trips at •••• each."),
		("USD -123.45", "••••"),
		("1.234,56 €", "••••"),
		("Rent £1,200.00 and bills USD 85.50 due 2026-01-02.", "Rent •••• and bills •••• due 2026-01-02."),
		("Groceries: 1 234,56 € this month", "Groceries: •••• this month"),
	] {
		let mut row = Text(sentence).aria_label(sentence);
		mask_amounts(&mut row);
		assert_eq!(row.props.text.as_deref(), Some(masked), "{sentence}");
		assert_eq!(row.props.accessibility_label.as_deref(), Some(masked), "{sentence}");
		for digit in ["800", "123", "234", "1,200", "85"] {
			assert!(!masked.contains(digit), "{sentence}");
		}
	}
	assert!(!contains_money("3 uncategorized"));
	assert!(!contains_money("2026-01-02"));
	assert_eq!(mask_money("3 uncategorized"), None);
}
