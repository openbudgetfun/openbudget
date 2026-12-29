//! Taxes against a stub server: the year stepped without losing the bar,
//! the report's own figures set out, and the three notes laid out in full
//! at every width.

use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::widths::testing::nodes;
use crate::routes::Tax;
use crate::test_api::*;

const PREVIEW: &str = "Preview: these figures have not yet been checked by a tax professional.";
const GUIDANCE: &str =
	"Guidance only, not tax advice. Check figures with a qualified adviser before filing.";
const NOT_FILED: &str = "OpenBudget prepares figures; it does not file a return.";

fn studio() -> Value {
	json!({
		"id": "studio", "name": "Studio", "ownerId": "test-user", "kind": "company",
		"countryCode": "GB", "taxCountryCode": "GB", "baseCurrencyCode": "GBP",
		"timeZone": "Europe/London", "accountingMode": "ledger", "fiscalYearEndMonth": 3, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn report(start: i32) -> Value {
	json!({
		"jurisdiction": "GB", "startYear": start,
		"yearLabel": format!("{start}/{}", (start + 1) % 100),
		"yearStart": format!("{start}-04-06T00:00:00.000Z"),
		"yearEnd": format!("{}-04-06T00:00:00.000Z", start + 1),
		"currencyCode": "GBP", "totalLiabilityMinor": 412_345, "alreadyPaidMinor": 100_000,
		"balanceDueMinor": 312_345, "maturity": "preview",
		"lines": [
			{"label": "Turnover", "amountMinor": 4_200_000, "reportReference": "CT600 box 145"},
			{"label": "Total profits before deductions and reliefs", "amountMinor": 1_650_000,
				"reportReference": "CT600 box 235"},
			{"label": "Director's loan balance", "amountMinor": 0, "reportReference": null}
		],
		"liabilities": [{"label": "Corporation Tax", "amountMinor": 412_345}],
		"caveats": [
			{"text": "Associated companies were taken from your profile.", "announced": false},
			{"text": "The capital allowance change from April 2027.", "announced": true}
		],
		"uncategorizedCount": 2
	})
}

impl Fixture {
	/// The next request that is not the wide sidebar's account read, which
	/// must be this one.
	async fn taxes(&mut self, path: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			if request.path == "account/list" {
				request.reply(json!([]));
				continue;
			}
			assert_eq!(request.path, path);
			assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
			assert_eq!(request.body, body, "body of {path}");
			return request;
		}
	}

	/// Asserts nothing is read but the wide sidebar's accounts.
	async fn only_the_sidebar_reads(&mut self) {
		while let Ok(request) =
			tokio::time::timeout(std::time::Duration::from_millis(150), self.next()).await
		{
			assert_eq!(request.path, "account/list", "unexpected request");
			request.reply(json!([]));
		}
	}

	/// Answers where the budget pays tax: `entity`, whose main country comes
	/// first, and then `others`.
	async fn countries(&mut self, entity: Value, others: &[&str]) {
		let main = entity["taxCountryCode"].as_str().unwrap().to_owned();
		let countries: Vec<Value> = std::iter::once(main.as_str())
			.chain(others.iter().copied())
			.map(|code| {
				json!({"id": code, "countryCode": code, "basis": null, "startsOn": null,
					"endsOn": null, "isMain": code == main})
			})
			.collect();
		self.taxes("entity/listTaxCountries", json!({"entityId": "studio"}))
			.await
			.reply(json!({"entity": entity, "countries": countries}));
	}

	/// Answers one read of the report: the entity, its profile, the year.
	async fn year(&mut self, start: Option<i32>, answer: Option<Value>) {
		let entity = json!({"entityId": "studio"});
		self.taxes("entity/get", entity.clone())
			.await
			.reply(studio());
		self.taxes("tax/getProfile", entity)
			.await
			.reply(json!({"entityId": "studio", "profileJson": "{}"}));
		let asked = self
			.taxes(
				"tax/getReport",
				json!({"entityId": "studio", "startYear": start}),
			)
			.await;
		match answer {
			Some(report) => asked.reply(report),
			None => asked.fail(500, json!({"message": "unavailable"})),
		}
	}
}

async fn ready(api: &mut Fixture) -> WidgetTester {
	let (mut tester, _) = mount(
		api.session.clone(),
		Tax {
			entity_id: "studio".into(),
		},
	);
	api.year(None, Some(report(2025))).await;
	wait_for(&mut tester, "6 April 2025 to 5 April 2026").await;
	api.taxes("tax/listDeadlines", json!({"entityId":"studio"}))
		.await
		.reply(json!([]));
	resize(&mut tester, 390., 2400.);
	wait_for(&mut tester, "No filing or payment dates in the next year.").await;
	resize(&mut tester, 390., 844.);
	tester
}

#[tokio::test]
async fn the_report_sets_out_its_own_figures_with_box_references() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api).await;
			// Tall enough to show the whole report at once.
			resize(&mut tester, 390.0, 2400.0);
			for text in [
				"2025/26",
				"Studio",
				"Turnover",
				"CT600 box 145",
				"Corporation Tax",
				"Total liability",
				"Already paid",
				"Uncategorised entries: 2",
				PREVIEW,
				GUIDANCE,
				NOT_FILED,
			] {
				tester.find(&Finder::text(text)).unwrap();
			}
			// The headline and the calculation's last line carry the same
			// figure, both from the server.
			tester.find(&Finder::text("BALANCE DUE")).unwrap();
			tester.find(&Finder::text("Balance due")).unwrap();
			assert_eq!(tester.find_all(&Finder::text("£3,123.45")).len(), 2);
			// The liability and the total liability, as the server sent them.
			assert_eq!(tester.find_all(&Finder::text("£4,123.45")).len(), 2);
			tester.find(&Finder::text("£1,000.00")).unwrap();
			// A line read aloud says its label, box and amount together.
			tester
				.find(&Finder::label("Turnover, CT600 box 145, £42,000.00"))
				.unwrap();
			// Caveats stay closed until asked for; "Announced" is kept.
			absent(
				&tester,
				&Finder::text("Associated companies were taken from your profile."),
			);
			tester.tap(&button("What we could not verify (2)")).unwrap();
			tester
				.find(&Finder::text(
					"Announced: The capital allowance change from April 2027.",
				))
				.unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn stepping_years_keeps_the_bar_and_steps_on_from_a_year_that_failed() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api).await;
			tester.tap(&button("Next year")).unwrap();
			// The year on screen stays, with its buttons, while the next loads.
			wait_for(&mut tester, "Loading taxes…").await;
			tester.find(&button("Next year")).unwrap();
			tester.find(&Finder::text("2025/26")).unwrap();
			api.year(Some(2026), None).await;
			wait_for(
				&mut tester,
				"Could not load taxes. Retry, or choose another year.",
			)
			.await;
			// Retry asks for the year that failed.
			tester.tap(&button("Retry")).unwrap();
			api.year(Some(2026), None).await;
			wait_for(
				&mut tester,
				"Could not load taxes. Retry, or choose another year.",
			)
			.await;
			// Next steps on from the year asked for, not the one on screen.
			tester.tap(&button("Next year")).unwrap();
			api.year(Some(2027), None).await;
			wait_for(
				&mut tester,
				"Could not load taxes. Retry, or choose another year.",
			)
			.await;
			tester.tap(&button("Previous year")).unwrap();
			api.year(Some(2026), Some(report(2026))).await;
			wait_for(&mut tester, "6 April 2026 to 5 April 2027").await;
			tester.find(&Finder::text("2026/27")).unwrap();
			tester.tap(&button("Previous year")).unwrap();
			api.year(Some(2025), Some(report(2025))).await;
			wait_for(&mut tester, "6 April 2025 to 5 April 2026").await;
			api.quiet().await;
		})
		.await;
}

/// The three lines are set in full at every width: each is a block the
/// width of its note, none is cut short by its frame, and all three are on
/// screen when the report opens, before any scrolling.
#[tokio::test]
async fn the_three_notes_are_laid_out_in_full_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api).await;
			for width in WIDTHS {
				let height = if width < 700.0 { 844.0 } else { 1100.0 };
				resize(&mut tester, width, height);
				let found = nodes(&tester, "tax-notice");
				let (_, note, _) = found
					.iter()
					.find(|(id, ..)| id == "tax-notices")
					.unwrap_or_else(|| panic!("{width}: no notes\n{}", tester.describe()));
				for (id, text) in [
					("tax-notice-preview", PREVIEW),
					("tax-notice-guidance", GUIDANCE),
					("tax-notice-filing", NOT_FILED),
				] {
					let (_, placed, texts) = found
						.iter()
						.find(|(found, ..)| found == id)
						.unwrap_or_else(|| panic!("{width}: {id} is missing"));
					let shown = &texts[0];
					let frame = tester.find(&Finder::text(text)).unwrap().frame;
					// Nothing clips it, and it holds whole lines.
					assert!(
						(shown.height - frame.height).abs() < 0.5,
						"{width}: {id} is cut to {shown:?} of {frame:?}"
					);
					let lines = frame.height / shown.line;
					assert!(
						lines >= 0.99 && (lines - lines.round()).abs() < 0.05,
						"{width}: {id} holds {lines} lines"
					);
					// A block across the note, inside the window.
					assert!(
						placed.size.width >= note.size.width - 40.0,
						"{width}: {id} is squeezed to {placed:?} in {note:?}"
					);
					assert!(
						placed.x >= 0.0 && placed.x + placed.size.width <= width + 0.5,
						"{width}: {id} runs off the window: {placed:?}"
					);
					assert!(
						placed.y + placed.size.height <= height,
						"{width}: {id} is below the fold: {placed:?}"
					);
				}
			}
			guard(&mut tester, "Taxes");
			assert_accessible(&tester, "Taxes");
		})
		.await;
}

/// The profile changes nothing until Save, sends exactly the answers, and
/// keeps the form on screen while saving and after.
#[tokio::test]
async fn the_profile_is_saved_only_when_asked_and_the_form_stays() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				crate::routes::TaxProfile {
					entity_id: "studio".into(),
				},
			);
			let entity = json!({"entityId": "studio"});
			api.taxes("entity/get", entity.clone())
				.await
				.reply(studio());
			api.taxes("tax/getProfile", entity)
				.await
				.reply(json!({"entityId": "studio", "profileJson": "{}"}));
			let resident = Finder::label("Tax resident: Yes");
			wait_for_widget(&mut tester, &resident).await;
			absent(&tester, &Finder::text("Changes not saved yet."));
			tester.tap(&resident).unwrap();
			wait_for(&mut tester, "Changes not saved yet.").await;
			api.quiet().await;

			tester.tap(&button("Save")).unwrap();
			let save = api
				.taxes(
					"tax/saveProfile",
					json!({
						"entityId": "studio", "jurisdiction": "GB", "entityKind": "company",
						"profileJson": json!({
							"jurisdiction": "GB", "entityKind": "company",
							"salesTaxRegistered": false, "taxResident": true,
							"scottishTaxpayer": false
						}).to_string(),
					}),
				)
				.await;
			wait_for(&mut tester, "Saving tax profile…").await;
			tester
				.find(&Finder::label("Tax resident: Yes, selected"))
				.unwrap();
			save.reply(json!({"entityId": "studio", "profileJson": "{}"}));
			wait_for(&mut tester, "Tax profile saved.").await;
			tester
				.find(&Finder::label("Tax resident: Yes, selected"))
				.unwrap();

			// A refusal keeps every answer and says so.
			tester.tap(&Finder::label("Tax resident: No")).unwrap();
			wait_for(&mut tester, "Changes not saved yet.").await;
			tester.tap(&button("Save")).unwrap();
			let save = api.next().await;
			assert_eq!(save.path, "tax/saveProfile");
			save.fail(500, json!({"message": "unavailable"}));
			wait_for(&mut tester, "Could not save the tax profile. Try again.").await;
			tester
				.find(&Finder::label("Tax resident: No, selected"))
				.unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_company_not_set_up_sees_its_profit_so_far() {
	crate::routes::budgets::entity_id::tax::index::READS_PROFIT.set(true);
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				Tax {
					entity_id: "studio".into(),
				},
			);
			let entity = json!({"entityId": "studio"});
			api.taxes("entity/get", entity.clone())
				.await
				.reply(studio());
			api.taxes("tax/getProfile", entity).await.reply(Value::Null);
			let today = crate::services::entity_today("Europe/London").unwrap();
			let end = {
				use chrono::Datelike;
				let this = chrono::NaiveDate::from_ymd_opt(today.year(), 3, 31).unwrap();
				if this < today {
					this
				} else {
					chrono::NaiveDate::from_ymd_opt(today.year() - 1, 3, 31).unwrap()
				}
			};
			let balance = |as_of: chrono::NaiveDate, sales: i64, costs: i64| {
				json!({
					"entityId":"studio", "currencyCode":"GBP",
					"asOf": crate::services::books::wire_date(as_of),
					"totalDebitMinor":0, "totalCreditMinor":0, "rows":[
						{"ledgerAccountId":"sales", "accountCode":"2", "accountName":"Sales", "accountType":"income", "debitMinor":0, "creditMinor":sales, "netMinor":-sales},
						{"ledgerAccountId":"rent", "accountCode":"3", "accountName":"Rent", "accountType":"expense", "debitMinor":costs, "creditMinor":0, "netMinor":costs},
					]
				})
			};
			api.taxes(
				"ledger/trialBalance",
				json!({"entityId":"studio", "asOf": crate::services::books::wire_date(today)}),
			)
			.await
			.reply(balance(today, 1_500_000, 500_000));
			api.taxes(
				"ledger/trialBalance",
				json!({"entityId":"studio", "asOf": crate::services::books::wire_date(end)}),
			)
			.await
			.reply(balance(end, 400_000, 100_000));
			api.countries(studio(), &[]).await;
 wait_for(&mut tester, "Profit so far this year").await;
 api.taxes("tax/listDeadlines",json!({"entityId":"studio"})).await.reply(json!([]));
 wait_for(&mut tester,"No filing or payment dates in the next year.").await;
			wait_for(&mut tester, "£7,000.00").await;
			api.quiet().await;
		})
		.await;
	crate::routes::budgets::entity_id::tax::index::READS_PROFIT.set(false);
}

mod coding;
mod countries;
mod profiles;
mod reports;
