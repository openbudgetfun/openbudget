//! Taxes asking where a budget pays tax, through the page a person sees.

use leptoskit::native::Role;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::routes::TaxProfile;

/// The reported budget: a person's, made in the United States by a wrong
/// guess, in pounds, with nobody having said where it pays tax.
fn guessed() -> Value {
	let mut entity = studio();
	entity["kind"] = json!("individual");
	entity["countryCode"] = json!("US");
	entity["taxCountryCode"] = Value::Null;
	entity["accountingMode"] = json!("envelope");
	entity["fiscalYearEndMonth"] = json!(12);
	entity["fiscalYearEndDay"] = json!(31);
	entity
}

fn british() -> Value {
	let mut entity = guessed();
	entity["countryCode"] = json!("GB");
	entity["taxCountryCode"] = json!("GB");
	entity
}

fn id() -> Value {
	json!({"entityId": "studio"})
}

/// What `entity/saveTaxCountries` answers: `entity`, and the countries as
/// code and how tax is owed.
fn saved(entity: Value, countries: &[(&str, Value)]) -> Value {
	let rows: Vec<Value> = countries
		.iter()
		.enumerate()
		.map(|(index, (code, basis))| {
			json!({"id": code, "countryCode": code, "basis": basis, "startsOn": null,
				"endsOn": null, "isMain": index == 0})
		})
		.collect();
	json!({"entity": entity, "countries": rows})
}

async fn taxes(api: &mut Fixture, width: f32, entity: Value) -> (WidgetTester, Navigation) {
	crate::navigation::TEST_WIDTH.set(width);
	let (mut tester, navigation) = mount(
		api.session.clone(),
		Tax {
			entity_id: "studio".into(),
		},
	);
	resize(&mut tester, width, 4000.);
	api.taxes("entity/get", id()).await.reply(entity);
	(tester, navigation)
}

async fn find_country(tester: &mut WidgetTester, name: &str) {
	tester
		.enter_text(&Finder::aria_role(Role::TextBox, "Find a country"), name)
		.unwrap();
	tester.pump();
	press(tester, &button(name)).await;
	tester.pump();
}

/// The owner's exact case. Taxes asks, shows nothing American anywhere on
/// the page, and the answer goes on to the United Kingdom's own questions.
#[tokio::test]
async fn a_wrongly_guessed_budget_lands_on_the_question_and_shows_no_country() {
	for width in [390., 1440.] {
		LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let (mut tester, navigation) = taxes(&mut api, width, guessed()).await;
				wait_for(&mut tester, "Where do you pay tax?").await;
				let page = tester.describe();
				for word in page.split(|c: char| !c.is_alphanumeric()) {
					let named = [
						"US", "USD", "States", "United", "Kingdom", "GB", "IRS", "HMRC", "1040",
						"Germany", "Nigeria",
					];
					assert!(!named.contains(&word), "{word} in {page}");
				}
				for absent_label in [
					"Previous year",
					"Next year",
					"Set up taxes",
					"Upcoming",
					"Export tax summary",
				] {
					absent(&tester, &Finder::text(absent_label));
					absent(&tester, &button(absent_label));
				}
				// Nothing else is read: no report, dates, profile or reference.
				api.only_the_sidebar_reads().await;

				press(&mut tester, &button("Save and continue")).await;
				wait_for(&mut tester, "Choose a country first.").await;
				press(&mut tester, &button("Choose a country")).await;
				tester.pump();
				find_country(&mut tester, "United Kingdom").await;
				absent(&tester, &Finder::text("Choose a country first."));
				tester.find(&Finder::test_id("tax-country-GB")).unwrap();
				// One country is all it takes: how is not asked.
				absent(&tester, &Finder::text("Tax resident there"));

				press(&mut tester, &button("Save and continue")).await;
				api.taxes(
					"entity/saveTaxCountries",
					json!({"entityId": "studio", "countries": [{"countryCode": "GB"}]}),
				)
				.await
				.reply(saved(british(), &[("GB", Value::Null)]));
				tokio::time::timeout(std::time::Duration::from_secs(5), async {
					while navigation.current()
						!= Route::TaxProfile(TaxProfile {
							entity_id: "studio".into(),
						}) {
						tokio::task::yield_now().await;
						tester.pump();
					}
				})
				.await
				.expect("on to the profile");
			})
			.await;
	}
}

/// A country with no questions of its own stays on Taxes, with what the
/// universal layer has for it.
#[tokio::test]
async fn a_country_without_rules_goes_straight_to_its_summary() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = taxes(&mut api, 390., guessed()).await;
			wait_for(&mut tester, "Where do you pay tax?").await;
			press(&mut tester, &button("Choose a country")).await;
			tester.pump();
			find_country(&mut tester, "Kenya").await;
			press(&mut tester, &button("Save and continue")).await;
			let mut kenyan = guessed();
			kenyan["countryCode"] = json!("KE");
			kenyan["taxCountryCode"] = json!("KE");
			api.taxes(
				"entity/saveTaxCountries",
				json!({"entityId": "studio", "countries": [{"countryCode": "KE"}]}),
			)
			.await
			.reply(saved(kenyan.clone(), &[("KE", Value::Null)]));
			api.taxes("entity/get", id()).await.reply(kenyan);
			// The question goes as soon as the answer is saved, not once the
			// country's facts have loaded: this read is still unanswered.
			let reference = api.taxes("tax/getCountryReference", id()).await;
			wait_gone(&mut tester, &Finder::text("Where do you pay tax?")).await;
			tester.find(&Finder::text("Loading taxes…")).unwrap();
			drop(reference);
		})
		.await;
}

#[tokio::test]
async fn a_company_is_asked_about_the_company_and_a_member_is_told_who_can_answer() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut company = guessed();
			company["kind"] = json!("company");
			company["ownerId"] = json!("someone-else");
			let (mut tester, _) = taxes(&mut api, 390., company).await;
			wait_for(&mut tester, "Where does the company pay tax?").await;
			tester
				.find(&Finder::text(
					"The budget’s owner hasn’t said where it pays tax yet. Only the owner can answer this.",
				))
				.unwrap();
			for action in ["Save and continue", "Choose a country"] {
				absent(&tester, &button(action));
			}
			api.quiet().await;
		})
		.await;
}

/// Two countries: the report stays the main one's, says so in plain words
/// above the figure and beside it, and never as the whole tax.
#[tokio::test]
async fn several_countries_say_the_figures_are_for_the_main_one_only() {
	for width in [390., 1440.] {
		LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let (mut tester, _) = taxes(&mut api, width, studio()).await;
				api.taxes("tax/getProfile", id())
					.await
					.reply(json!({"entityId": "studio", "profileJson": "{}"}));
				let mut both = report(2026);
				both["otherTaxCountries"] = json!(["US", "KE"]);
				api.taxes("tax/getReport", json!({"entityId": "studio", "startYear": null}))
					.await
					.reply(both);
				wait_for(&mut tester, "Only United Kingdom is worked out here").await;
				tester
					.find(&Finder::text(
						"Also saved: United States and Kenya. OpenBudget can’t work out tax there yet, so this page is not all the tax that may be owed. A tax adviser who knows these countries can say how they fit together.",
					))
					.unwrap();
				tester.find(&Finder::text("BALANCE DUE, UNITED KINGDOM ONLY")).unwrap();
				absent(&tester, &Finder::text("BALANCE DUE"));
			})
			.await;
	}
}

/// Changing the answer: a second country is added, how tax is owed is then
/// asked for both, and the second can become the main one.
#[tokio::test]
async fn the_owner_adds_a_country_says_how_and_swaps_the_main_one() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api).await;
			resize(&mut tester, 390., 4000.);
			press(&mut tester, &button("Change where tax is paid")).await;
			api.countries(studio(), &[]).await;
			wait_for(&mut tester, "Where does the company pay tax?").await;
			// The year and its figures step aside while it is asked.
			absent(&tester, &Finder::text("2025/26"));
			press(&mut tester, &button("Add another country")).await;
			tester.pump();
			absent(&tester, &button("United Kingdom"));
			find_country(&mut tester, "Germany").await;
			tester.find(&Finder::label("United Kingdom, Main country")).unwrap();

			let radio = |label: &str| Finder::aria_role(Role::Radio, label);
			for unanswered in [
				"United Kingdom: Tax resident there",
				"Germany: Not resident, but owes tax there",
			] {
				tester.find(&radio(unanswered)).unwrap();
			}
			press(&mut tester, &radio("United Kingdom: Tax resident there")).await;
			tester.pump();
			press(&mut tester, &radio("Germany: Not resident, but owes tax there")).await;
			tester.pump();
			press(&mut tester, &button("Make Germany the main country")).await;
			tester.pump();
			tester.find(&Finder::label("Germany, Main country")).unwrap();

			press(&mut tester, &button("Save and continue")).await;
			let request = api
				.taxes(
					"entity/saveTaxCountries",
					json!({"entityId": "studio", "countries": [
						{"countryCode": "DE", "basis": "liable"},
						{"countryCode": "GB", "basis": "resident"},
					]}),
				)
				.await;
			// The books hold it in the United Kingdom: said here, and every
			// choice stays to change or save again.
			request.fail(
				400,
				json!({"code": "ValidationException", "message": "private", "reason": "countryBooks"}),
			);
			wait_for(
				&mut tester,
				"This budget’s books are set up for one country, so it stays United Kingdom. For another country, create a new budget.",
			)
			.await;
			tester.find(&Finder::label("Germany, Main country")).unwrap();
			press(&mut tester, &button("Make United Kingdom the main country")).await;
			tester.pump();
			press(&mut tester, &button("Save and continue")).await;
			api.taxes(
				"entity/saveTaxCountries",
				json!({"entityId": "studio", "countries": [
					{"countryCode": "GB", "basis": "resident"},
					{"countryCode": "DE", "basis": "liable"},
				]}),
			)
			.await
			.reply(saved(studio(), &[("GB", json!("resident")), ("DE", json!("liable"))]));
			// It already had an answer, so it comes back to the report.
			let mut both = report(2025);
			both["otherTaxCountries"] = json!(["DE"]);
			api.year(None, Some(both)).await;
			wait_for(&mut tester, "Only United Kingdom is worked out here").await;
		})
		.await;
}

#[tokio::test]
async fn cancelling_or_removing_a_country_is_the_owners_to_do() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api).await;
			resize(&mut tester, 390., 4000.);
			press(&mut tester, &button("Change where tax is paid")).await;
			api.countries(studio(), &["NG"]).await;
			wait_for(&mut tester, "Where does the company pay tax?").await;
			press(&mut tester, &button("Remove Nigeria")).await;
			tester.pump();
			absent(&tester, &Finder::test_id("tax-country-NG"));
			press(&mut tester, &button("Cancel")).await;
			wait_for(&mut tester, "2025/26").await;
			api.quiet().await;
		})
		.await;
}
