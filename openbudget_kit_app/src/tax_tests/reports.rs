use super::*;
use crate::receipt_entry::TEST_OPENED;
use crate::routes::Route;
use crate::routes::TaxProfile;

fn texts(t: &WidgetTester, labels: &[&str]) {
	for label in labels {
		assert!(
			!t.find_all(&Finder::text(*label)).is_empty(),
			"missing {label}"
		);
	}
}
fn missing(t: &WidgetTester, label: &str) {
	absent(t, &Finder::text(label));
}

fn example() -> Value {
	let mut r = report(2026);
	r["lines"] = json!([{"label":"Employment income","amountMinor":4200000,"code":"gb.ind.employment","reportReference":"SA100 box 1","entryCount":12}]);
	r["liabilities"] = json!([{"label":"Income tax","amountMinor":748000,"bands":[{"label":"Basic rate","baseMinor":3770000,"rateBasisPoints":2000,"taxMinor":754000}]}]);
	r["totalLiabilityMinor"] = json!(748000);
	r["balanceDueMinor"] = json!(748000);
	r["alreadyPaidMinor"] = json!(0);
	r["assumptions"] = json!(["No other income outside OpenBudget."]);
	r["sources"] = json!(["https://www.gov.uk/income-tax-rates"]);
	r["caveats"] = json!([]);
	r["uncategorizedCount"] = json!(3);
	r["opportunities"] = json!([{"title":"Pension annual allowance","explanation":"An illustration using the marginal rate.","estimatedSavingMinor":120000,"source":"https://www.gov.uk/tax-on-your-private-pension/annual-allowance","ruleYear":"2026/27","grade":"primary","announced":false,"signpostOnly":false,"needsEvidence":false,"assumptions":[]}]);
	r
}
fn deadline() -> Value {
	json!({"id":"gb.sa.online-return","title":"Self Assessment online return","kind":"filing","dueDate":"2027-01-31","daysLeft":81,"periodLabel":"2025/26","source":"https://www.gov.uk/self-assessment-tax-returns/deadlines","citation":"GOV.UK Self Assessment deadlines","grade":"primary","dependsOnProfile":false,"periodStart":"2025-04-06","periodEnd":"2026-04-06"})
}
fn dates() -> Value {
	let mut items = vec![deadline(); 5];
	for (i, title) in [
		"Self Assessment online return for tax-code collection",
		"Self Assessment online return",
		"Self Assessment balancing payment",
		"First payment on account",
		"Second payment on account",
	]
	.iter()
	.enumerate()
	{
		items[i]["title"] = json!(title);
		items[i]["id"] = json!(format!("gb.sa.{i}"));
		if i > 1 {
			items[i]["kind"] = json!("payment");
		}
		if i > 2 {
			items[i]["periodLabel"] = json!("2026/27");
		}
	}
	items[0]["dueDate"] = json!("2026-12-30");
	items[0]["daysLeft"] = json!(49);
	items[0]["note"] = json!(
		"Filing online by this day lets a balance under £3,000 be collected through the tax code."
	);
	items[4]["dueDate"] = json!("2027-07-31");
	items[4]["daysLeft"] = json!(262);
	Value::Array(items)
}
fn start(api: &Fixture) -> (WidgetTester, crate::routes::Navigation) {
	crate::navigation::TEST_WIDTH.set(390.);
	let (mut t, nav) = mount(
		api.session.clone(),
		Tax {
			entity_id: "studio".into(),
		},
	);
	resize(&mut t, 390., 8000.);
	(t, nav)
}
async fn open(api: &mut Fixture, r: Value) -> WidgetTester {
	let (mut t, _) = start(api);
	api.year(None, Some(r)).await;
	wait_for(&mut t, "Upcoming").await;
	t
}
async fn calendar(api: &mut Fixture) -> Request {
	api.taxes("tax/listDeadlines", json!({"entityId":"studio"}))
		.await
}
async fn open_link(t: &mut WidgetTester, label: &str, url: &str) {
	TEST_OPENED.with_borrow_mut(|slot| *slot = Some(vec![]));
	t.tap(&link(label)).unwrap();
	tokio::task::yield_now().await;
	t.pump();
	assert_eq!(TEST_OPENED.take(), Some(vec![url.to_owned()]));
}
#[tokio::test]
async fn report_bands_opportunities_workings_and_upcoming_expand_independently() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = open(&mut api, example()).await;
			texts(
				&t,
				&[
					"2026/27",
					"Balance due",
					"£7,480.00",
					"£42,000.00",
					"SA100 box 1",
					"Uncategorised entries: 3",
					GUIDANCE,
					PREVIEW,
					"Pension annual allowance",
					"Estimated saving £1,200.00",
					"Export tax summary",
				],
			);
			for label in [
				"Basic rate",
				"No other income outside OpenBudget.",
				"What we could not verify",
				"Your year so far",
				"VAT rates",
			] {
				missing(&t, label);
			}
			calendar(&mut api).await.reply(dates());
			wait_for(&mut t, "In 49 days").await;
			texts(
				&t,
				&[
					"Self Assessment online return for tax-code collection",
					"Filing online by this day lets a balance under £3,000 be collected through the tax code.",
					"For 2025/26",
					"Filing",
					"Payment",
					"Show all 5 dates",
				],
			);
			assert_eq!(t.find_all(&Finder::text("31 Jan 2027")).len(), 3);
			t.find(&Finder::text("30 Dec 2026")).unwrap();
			missing(&t, "Second payment on account");
			t.tap(&button("Show all 5 dates")).unwrap();
			texts(&t, &["Second payment on account", "Show fewer dates"]);
			t.tap(&button("Show fewer dates")).unwrap();
			missing(&t, "Second payment on account");
			t.tap(&button("Show how this was worked out")).unwrap();
			texts(&t, &["Basic rate", "20%", "£37,700.00", "£7,540.00"]);
			t.tap(&button("How this was worked out")).unwrap();
			texts(
				&t,
				&[
					"No other income outside OpenBudget.",
					"https://www.gov.uk/income-tax-rates",
				],
			);
			api.quiet().await;
		})
		.await
}

#[tokio::test]
async fn deadline_errors_retry_without_losing_report_and_dates_do_not_shift() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = open(&mut api, example()).await;
			texts(&t, &["Loading your tax report"]);
			calendar(&mut api).await.fail(500, json!({}));
			wait_for(&mut t, "We couldn't load your upcoming dates.").await;
			texts(&t, &["Balance due"]);
			t.tap(&button("Retry")).unwrap();
			let mut items = vec![deadline(); 3];
			for i in 0..3 {
				items[i]["daysLeft"] = json!([0, 1, 12][i]);
				items[i]["grade"] = json!(["primary", "secondary", "inferred"][i]);
				items[i]["id"] = json!(format!("test.{i}"));
			}
			items[0]["kind"] = json!("filingAndPayment");
			items[0]["dependsOnProfile"] = json!(true);
			items[1]["dueDate"] = json!("2027-03-01T00:00:00+00:00");
			items[2]["dueDate"] = json!("2027-08-02");
			items[2]["rolledFrom"] = json!("2027-07-31");
			calendar(&mut api).await.reply(json!(items));
			wait_for(&mut t, "Due today").await;
			texts(
				&t,
				&[
					"Self Assessment online return",
					"Due tomorrow",
					"In 12 days",
					"1 Mar 2027",
					"Filing and payment",
					"Depends on your answers",
					"Moved from 31 Jul 2027, a weekend or holiday",
					"From a secondary source",
					"Date not confirmed by the authority",
				],
			);
			missing(&t, "Show all 3 dates");
			missing(&t, "We couldn't load your upcoming dates.");
		})
		.await
}

#[tokio::test]
async fn deadline_citation_opens_only_on_request_and_shows_host_failure() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = open(&mut api, example()).await;
			let mut d = deadline();
			d["note"] = json!(
				"A long note that has to wrap across several lines without overflowing the card."
			);
			d["dependsOnProfile"] = json!(true);
			d["grade"] = json!("secondary");
			d["rolledFrom"] = json!("2027-01-30");
			calendar(&mut api).await.reply(json!([d]));
			let name = "Source: GOV.UK Self Assessment deadlines";
			wait_for(&mut t, name).await;
			resize(&mut t, 320., 5000.);
			open_link(
				&mut t,
				name,
				"https://www.gov.uk/self-assessment-tax-returns/deadlines",
			)
			.await;
			t.tap(&link(name)).unwrap();
			wait_for(&mut t, "We couldn't open that page. Try again in a moment.").await;
		})
		.await
}

#[tokio::test]
async fn reviewed_refund_zero_and_unavailable_year() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;
 let mut r=example();r["maturity"]=json!("reviewed");r["totalLiabilityMinor"]=json!(100000);r["alreadyPaidMinor"]=json!(250000);r["balanceDueMinor"]=json!(-150000);
 let mut t=open(&mut api,r).await;
 calendar(&mut api).await.reply(json!([]));wait_for(&mut t,"No filing or payment dates in the next year.").await;
 texts(&t,&["Refund due","£1,500.00"]);missing(&t,"Balance due");missing(&t,PREVIEW);
 t.tap(&button("Previous year")).unwrap();let mut zero=report(2025);zero["totalLiabilityMinor"]=json!(0);zero["balanceDueMinor"]=json!(0);zero["lines"]=json!([]);
 api.year(Some(2025),Some(zero)).await;
 wait_for(&mut t,"Nothing to pay").await;
 texts(&t,&["2025/26","No tax categories recorded for this year yet. Tag envelopes or transaction lines to include them."]);
 t.tap(&button("Previous year")).unwrap();
 api.taxes("entity/get",json!({"entityId":"studio"})).await.reply(studio());
 api.taxes("tax/getProfile",json!({"entityId":"studio"})).await.reply(json!({"entityId":"studio","profileJson":"{}"}));
 api.taxes("tax/getReport",json!({"entityId":"studio","startYear":2024})).await.fail(400,json!({"code":"TaxRulesUnavailableException","message":"No GB tax rates for 2024."}));
 wait_for(&mut t,"No rates for this year").await;
 texts(&t,&["OpenBudget doesn't have the tax rates for this year yet. Try another year."]);
 }).await
}

#[tokio::test]
async fn setup_and_profile_retry_navigate_to_the_native_editor() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, nav) = start(&api);
			let id = json!({"entityId":"studio"});
			api.taxes("entity/get", id.clone()).await.reply(studio());
			let profile = api.taxes("tax/getProfile", id.clone()).await;
			texts(&t, &["Loading taxes…"]);
			profile.fail(500, json!({}));
			wait_for(&mut t, "We couldn't load your tax profile.").await;
			t.tap(&button("Retry")).unwrap();
			api.taxes("entity/get", id.clone()).await.reply(studio());
			api.taxes("tax/getProfile", id).await.reply(Value::Null);
			api.countries(studio(), &[]).await;
			wait_for(&mut t, "Set up taxes").await;
			calendar(&mut api).await.reply(json!([]));
			missing(&t, "Export tax summary");
			t.tap(&button("Start setup")).unwrap();
			assert_eq!(
				nav.current(),
				Route::TaxProfile(TaxProfile {
					entity_id: "studio".into()
				})
			);
		})
		.await
}

#[tokio::test]
async fn secondary_figure_badge_and_announced_caveat() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;let mut r=example();
 r["lines"]=json!([{"label":"Consolidated relief allowance","amountMinor":20000000,"figureId":"consolidatedReliefAllowanceFloor","entryCount":0},{"label":"Total income","amountMinor":4200000,"figureId":"personalAllowance","entryCount":0}]);
 r["figures"]=json!([{"id":"consolidatedReliefAllowanceFloor","grade":"secondary","verifiedOn":"2026-04-06","source":"https://taxsummaries.pwc.com/nigeria/individual/significant-developments"},{"id":"personalAllowance","grade":"primary","verifiedOn":"2026-04-06","source":"https://www.gov.uk/income-tax-rates"}]);
 r["caveats"]=json!([{"id":"gb.hmrc-rounding-inferences","text":"HMRC does not publish its per-slice rounding, so the pack infers it from guidance.","announced":false},{"text":"Savings and property rates of 24, 44 and 49 per cent from April 2027 are announced but not yet law.","announced":true}]);
 let mut t=open(&mut api,r).await;calendar(&mut api).await.reply(json!([]));
 t.find(&Finder::text("From a secondary source")).unwrap();
 t.tap(&button("What we could not verify (2)")).unwrap();
 texts(&t,&["HMRC does not publish its per-slice rounding, so the pack infers it from guidance.","Announced: Savings and property rates of 24, 44 and 49 per cent from April 2027 are announced but not yet law."]);
 }).await
}

const DOWNLOAD: &str = "https://api.openbudget.test/tax/export?token=signed-token-for-tests";
fn summary(year: i32) -> Value {
	json!({"entityId":"studio","countryCode":"KE","currencyCode":"KES","entityKind":"individual","startYear":year,"yearLabel":year.to_string(),"yearStart":format!("{year}-01-01"),"yearEnd":format!("{}-01-01",year+1),"totalIncomeMinor":120000000,"totalExpenseMinor":45000000,"totalTaxPaidMinor":8000000,"totalReliefMinor":0,"salesTaxCollectedMinor":0,"salesTaxPaidMinor":0,"uncategorizedCount":0})
}
/// The server's answer for a budget's country: the research it holds,
/// read from the one dataset the server serves, or a typed `none`.
fn reference(country: &str) -> Value {
	static RESEARCH: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
		serde_json::from_str(include_str!(
			"../../../crates/openbudget-core/src/tax/reference.json"
		))
		.unwrap()
	});
	let found = RESEARCH[country].clone();
	let status = if found.is_null() { "none" } else { "found" };
	json!({"entityId":"studio","countryCode":country,"status":status,"reference":found})
}
async fn country(api: &mut Fixture, country: &str) {
	api.taxes("tax/getCountryReference", json!({"entityId":"studio"}))
		.await
		.reply(reference(country));
}
async fn universal(
	api: &mut Fixture,
	t: &mut WidgetTester,
	country: &str,
	year: Option<i32>,
) -> Request {
	let mut e = studio();
	e["countryCode"] = json!(country);
	e["taxCountryCode"] = json!(country);
	e["kind"] = json!("individual");
	e["baseCurrencyCode"] = json!(match country {
		"IN" => "INR",
		"CA" => "CAD",
		"AG" => "XCD",
		_ => "KES",
	});
	api.taxes("entity/get", json!({"entityId":"studio"}))
		.await
		.reply(e.clone());
	self::country(api, country).await;
	api.countries(e, &[]).await;
	wait_for(t, "Loading your tax report").await;
	api.taxes(
		"tax/getSummary",
		json!({"entityId":"studio","startYear":year}),
	)
	.await
}
async fn download(api: &mut Fixture, t: &mut WidgetTester, year: Option<i32>) -> Request {
	t.tap(&button("Export tax summary")).unwrap();
	wait_gone(t, &button("Export tax summary")).await;
	api.taxes(
		"tax/createExportLink",
		json!({"entityId":"studio","startYear":year}),
	)
	.await
}
#[tokio::test]
async fn kenya_year_rates_threshold_notes_and_authority() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, _) = start(&api);
			let req = universal(&mut api, &mut t, "KE", None).await;
			texts(&t, &["Finding your tax year", "16%", "Export tax summary"]);
			missing(&t, "Next year");
			req.reply(summary(2026));
			wait_for(&mut t, "Tax year 2026").await;
			texts(
				&t,
				&[
					"No full tax rules for Kenya yet",
					"1 Jan 2026 to 31 Dec 2026",
					"Kenya",
					"Individual",
					"Income this tax year",
					"Expenses",
					"Tax already paid",
					"VAT rates",
					"Standard",
					"16%",
					"Kenya Revenue Authority (KRA)",
					"Take it to your accountant",
					"Export tax summary",
					"Registration threshold",
					"a year in turnover",
					"What we could not verify",
					"Country facts checked on 13 Nov 2026",
					"Research notes",
					"The notes behind these figures, as our researchers wrote them.",
				],
			);
			for n in [120000000, 500000000] {
				texts(&t, &[&openbudget_money::format_minor_for_code(n, "KES")]);
			}
			for name in ["Source: afriref.dev", "From a secondary source"] {
				assert_eq!(t.find_all(&Finder::text(name)).len(), 2);
			}
			for name in [
				"Upcoming",
				"Set up taxes",
				"14%",
				"8%",
				"From the tax authority",
				"VAT collected",
				"Reliefs",
				"We couldn't load your tax report.",
			] {
				missing(&t, name);
			}
			TEST_OPENED.with_borrow_mut(|slot| *slot = Some(vec![]));
			t.tap(&Finder::test_id("tax-citation-160000")).unwrap();
			tokio::task::yield_now().await;
			assert_eq!(
				TEST_OPENED.take(),
				Some(vec!["https://afriref.dev/ke/vat".to_owned()])
			);
			let panel = t.describe();
			assert!(
				panel.contains("2 of the figures above come from secondary sources")
					&& panel.contains("defaults OpenBudget assumed for Kenya")
			);
			assert!(!panel.contains("individualTaxYear"));
			t.tap(&button("Research notes")).unwrap();
			assert!(
				t.describe()
					.contains("individualTaxYear is the calendar year")
			);
			assert!(t.describe().contains("from 1 July 2023"));
			open_link(
				&mut t,
				"Open the Kenya Revenue Authority (KRA) website",
				"https://www.kra.go.ke",
			)
			.await;
			t.tap(&link("Open the Kenya Revenue Authority (KRA) website"))
				.unwrap();
			wait_for(&mut t, "We couldn't open that page. Try again in a moment.").await;
			api.quiet().await;
		})
		.await
}

#[tokio::test]
async fn regional_rates_primary_rates_and_missing_or_absent_indirect_tax() {
	LocalSet::new()
		.run_until(async {
			for (country, currency) in [
				("IN", "INR"),
				("CA", "CAD"),
				("AQ", "KES"),
				("AX", "KES"),
				("AG", "XCD"),
			] {
				let mut api = Fixture::new().await;
				let (mut t, _) = start(&api);
				let mut data = summary(2026);
				data["countryCode"] = json!(country);
				data["currencyCode"] = json!(currency);
				universal(&mut api, &mut t, country, None).await.reply(data);
				wait_for(&mut t, "Your year so far").await;
				match country {
					"IN" => {
						texts(&t, &["GST rates", "From the tax authority"]);
						missing(&t, "From a secondary source");
						assert!(
							t.describe()
								.contains("defaults OpenBudget assumed for India")
						);
					}
					"CA" => {
						texts(&t, &["5%"]);
						t.tap(&button("Rates by region")).unwrap();
						let view = t.describe();
						assert!(view.contains("GST 5% · QST 9.975%"));
						assert!(!view.contains("9.98") && !view.contains("9.97%"));
					}
					"AQ" => {
						texts(&t, &["VAT or sales tax"]);
						assert!(t.describe().contains("doesn't charge VAT or sales tax"));
					}
					"AX" => texts(
						&t,
						&["We haven't looked up the VAT or sales tax rates for this country yet."],
					),
					"AG" => assert!(t.describe().contains("One of the figures above comes")),
					_ => unreachable!(),
				}
			}
			let mut api = Fixture::new().await;
			let (mut t, _) = start(&api);
			let mut e = studio();
			e["countryCode"] = json!("ZZ");
			e["taxCountryCode"] = json!("ZZ");
			api.taxes("entity/get", json!({"entityId":"studio"}))
				.await
				.reply(e.clone());
			country(&mut api, "ZZ").await;
			api.countries(e, &[]).await;
			wait_for(&mut t, "We couldn't load your tax report.").await;
			texts(&t, &["ZZ"]);
		})
		.await
}

#[tokio::test]
async fn sales_by_rate_quarter_and_wallet_keep_separate_currencies() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;let(mut t,_)=start(&api);
 let mut data=summary(2020);data["salesTaxCollectedMinor"]=json!(1600000);data["salesTaxPaidMinor"]=json!(480000);
 data["salesTaxByRate"]=json!([{"ratePerMillion":99750,"collectedMinor":100,"paidMinor":0},{"ratePerMillion":null,"collectedMinor":0,"paidMinor":45}]);
 data["salesTaxByQuarter"]=json!([{"label":"Q1","periodStart":"2020-01-01","periodEnd":"2020-04-01","collectedMinor":500,"paidMinor":123}]);
 data["wallets"]=json!([{"label":"Sample","currencyCode":"JPY","transactionCount":4,"costBasisMethod":"FIFO","proceedsMinor":12000,"costBasisMinor":16000,"gainMinor":-4000,"caveats":["Stored estimates only."]}]);
 data["uncategorizedCount"]=json!(4);
 universal(&mut api,&mut t,"KE",None).await.reply(data);wait_for(&mut t,"Your year so far").await;
 texts(&t,&["14%","Applies to temporary COVID-19 reduction","VAT collected","VAT paid","9.975%","Rate unknown","Q1 · 1 Jan 2020 to 31 Mar 2020","Sample · JPY · FIFO","Stored estimates only.","Uncategorised entries: 4",&openbudget_money::format_minor_for_code(1600000,"KES"),&openbudget_money::format_minor_for_code(-4000,"JPY")]);
 missing(&t,"16%");
 }).await
}

#[tokio::test]
async fn steps_both_ways_and_exports_the_displayed_year() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, _) = start(&api);
			universal(&mut api, &mut t, "KE", None)
				.await
				.reply(summary(2026));
			wait_for(&mut t, "Tax year 2026").await;
			for year in [2027, 2026, 2025] {
				t.tap(&button(if year == 2027 {
					"Next year"
				} else {
					"Previous year"
				}))
				.unwrap();
				universal(&mut api, &mut t, "KE", Some(year))
					.await
					.reply(summary(year));
				wait_for(&mut t, &format!("Tax year {year}")).await;
			}
			TEST_OPENED.with_borrow_mut(|s| *s = Some(vec![]));
			let req = download(&mut api, &mut t, Some(2025)).await;
			texts(&t, &["Preparing your download"]);
			assert!(t.tap(&button("Export tax summary")).is_err());
			api.quiet().await;
			req.reply(json!(DOWNLOAD));
			wait_for(&mut t, "Export tax summary").await;
			assert_eq!(TEST_OPENED.take(), Some(vec![DOWNLOAD.into()]));
		})
		.await
}
#[tokio::test]
async fn failed_summary_keeps_country_facts_export_and_retry() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, _) = start(&api);
			universal(&mut api, &mut t, "KE", None)
				.await
				.fail(500, json!({}));
			wait_for(&mut t, "We couldn't load your summary.").await;
			texts(&t, &["16%", "Export tax summary"]);
			TEST_OPENED.with_borrow_mut(|s| *s = Some(vec![]));
			download(&mut api, &mut t, None)
				.await
				.reply(json!(DOWNLOAD));
			wait_for(&mut t, "Export tax summary").await;
			assert_eq!(TEST_OPENED.take(), Some(vec![DOWNLOAD.into()]));
			t.tap(&button("Retry")).unwrap();
			api.taxes(
				"tax/getSummary",
				json!({"entityId":"studio","startYear":null}),
			)
			.await
			.reply(summary(2026));
			wait_for(&mut t, "Income this tax year").await;
			missing(&t, "We couldn't load your summary.");
		})
		.await
}

#[tokio::test]
async fn export_retries_and_never_launches_a_non_web_link() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = open(&mut api, example()).await;
			calendar(&mut api).await.reply(json!([]));
			wait_for(&mut t, "No filing or payment dates in the next year.").await;
			TEST_OPENED.with_borrow_mut(|s| *s = Some(vec![]));
			download(&mut api, &mut t, Some(2026))
				.await
				.fail(500, json!({}));
			let error = "We couldn't prepare your download. Check your connection and try again.";
			let refusal =
				"Your download is ready, but this device wouldn't open it. Try again in a moment.";
			wait_for(&mut t, error).await;
			for invalid in ["javascript:alert(1)", "file:///etc/passwd", "", "zip"] {
				download(&mut api, &mut t, Some(2026))
					.await
					.reply(json!(invalid));
				wait_for(&mut t, refusal).await;
				missing(&t, error);
			}
			assert_eq!(TEST_OPENED.take(), Some(vec![]));
			download(&mut api, &mut t, Some(2026))
				.await
				.reply(json!(DOWNLOAD));
			wait_for(&mut t, refusal).await;
			TEST_OPENED.with_borrow_mut(|s| *s = Some(vec![]));
			download(&mut api, &mut t, Some(2026))
				.await
				.reply(json!(DOWNLOAD));
			wait_for(&mut t, "Export tax summary").await;
			missing(&t, refusal);
			assert_eq!(TEST_OPENED.take(), Some(vec![DOWNLOAD.into()]));
		})
		.await
}

#[tokio::test]
async fn rate_accessibility_columns_and_fixed_disclaimer() {
	LocalSet::new().run_until(async{
 for width in [320.,390.,1440.]{
 crate::navigation::TEST_WIDTH.set(width);
 let mut api=Fixture::new().await;
 let (mut t,_)=mount(api.session.clone(),Tax{entity_id:"studio".into()});
 resize(&mut t,width,844.);
 universal(&mut api,&mut t,"KE",None).await.reply(summary(2026));
 wait_for(&mut t,"Your year so far").await;
 let frame=|name:&str|nodes(&t,name).into_iter().find(|(id,..)|id==name).unwrap().1;
 let hero=frame("tax-summary-hero");
 let facts=frame("tax-country-facts");
 let note=frame("tax-universal-disclaimer");
 assert!(note.size.height>0. && note.y+note.size.height<=845. && note.size.width<=width);
 if width>1000.{assert!(facts.x>hero.x+300.);}else{assert!((facts.x-hero.x).abs()<1. && facts.y>hero.y);}
 resize(&mut t,width,5400.);
 t.find(&Finder::label("16% Standard")).unwrap();
 let title="afriref: Kenya — VAT standard rate (KRA; 16% continuously since 1 January 2021; 8% petroleum band deleted 1 July 2023) and registration threshold (VAT Act 2013, s.34)";
 let links=t.find_all(&link(&format!("Open source: {title}")));
 assert_eq!(links.len(),2);
 t.find(&link("Open the Kenya Revenue Authority (KRA) website")).unwrap();
 texts(&t,&["Your year so far","Income this tax year"]);
 }
 }).await
}

#[tokio::test]
async fn a_supported_report_exports_its_year_and_loads_the_summary_only_on_request() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = open(&mut api, example()).await;
			calendar(&mut api).await.reply(json!([]));
			wait_for(&mut t, "No filing or payment dates in the next year.").await;
			api.quiet().await;
			TEST_OPENED.with_borrow_mut(|slot| *slot = Some(vec![]));
			download(&mut api, &mut t, Some(2026))
				.await
				.reply(json!(DOWNLOAD));
			wait_for(&mut t, "Export tax summary").await;
			assert_eq!(TEST_OPENED.take(), Some(vec![DOWNLOAD.to_owned()]));
			t.tap(&button("Yearly evidence summary")).unwrap();
			let mut data = summary(2026);
			data["countryCode"] = json!("GB");
			data["currencyCode"] = json!("GBP");
			api.taxes(
				"tax/getSummary",
				json!({"entityId":"studio","startYear":2026}),
			)
			.await
			.reply(data);
			wait_for(&mut t, "Your year so far").await;
			texts(
				&t,
				&[
					"Income tax",
					"Employment income",
					"Upcoming",
					"Export tax summary",
				],
			);
			api.quiet().await;
		})
		.await
}

#[tokio::test]
async fn uncategorised_entries_open_the_budget_register() {
	LocalSet::new()
		.run_until(async {
			for pack in [true, false] {
				let mut api = Fixture::new().await;
				let (mut t, nav) = start(&api);
				if pack {
					let mut r = example();
					r["uncategorizedCount"] = json!(1);
					api.year(None, Some(r)).await;
					wait_for(&mut t, "Upcoming").await;
					calendar(&mut api).await.reply(json!([]));
				} else {
					let mut v = summary(2026);
					v["uncategorizedCount"] = json!(1);
					universal(&mut api, &mut t, "KE", None).await.reply(v);
				}
				wait_for(&mut t, "Uncategorised entries: 1").await;
				t.tap(&link("Uncategorised entries: 1. Review")).unwrap();
				assert_eq!(
					nav.current(),
					Route::Accounts(crate::routes::Accounts::new("studio"))
				);
			}
		})
		.await
}

#[tokio::test]
async fn viewers_read_pack_reports_even_when_the_member_lookup_fails() {
	LocalSet::new()
		.run_until(async {
			for (country, currency) in [("US", "USD"), ("DE", "EUR"), ("NG", "NGN")] {
				let mut api = Fixture::new().await;
				let (mut t, _) = start(&api);
				let id = json!({"entityId":"studio"});
				let mut e = studio();
				e["countryCode"] = json!(country);
				e["taxCountryCode"] = json!(country);
				e["kind"] = json!("individual");
				e["baseCurrencyCode"] = json!(currency);
				e["ownerId"] = json!("other");
				api.taxes("entity/get", id.clone()).await.reply(e);
				api.taxes("tax/getProfile", id.clone())
					.await
					.reply(json!({"entityId":"studio","profileJson":"{}"}));
				let mut r = report(2026);
				r["jurisdiction"] = json!(country);
				r["currencyCode"] = json!(currency);
				r["yearLabel"] = json!("2026");
				r["yearStart"] = json!("2026-01-01T00:00:00Z");
				r["yearEnd"] = json!("2027-01-01T00:00:00Z");
				r["lines"] = json!([{"label":"Wages","amountMinor":4200000,"entryCount":2}]);
				r["liabilities"] = json!([{"label":"Income tax","amountMinor":412345}]);
				r["caveats"] = json!([]);
				api.taxes(
					"tax/getReport",
					json!({"entityId":"studio","startYear":null}),
				)
				.await
				.reply(r);
				let member = api.taxes("member/list", id).await;
				let reason = if country == "NG" {
					member.fail(500, json!({}));
					"We couldn't check your access to the books. Try again."
				} else {
					member.reply(json!([{"userId":"test-user","role":"viewer"}]));
					"Only the owner, an admin or an accountant can edit tax records or export evidence."
				};
				wait_for(&mut t, reason).await;
				calendar(&mut api).await.reply(json!([]));
				texts(
					&t,
					&[
						"2026",
						"Wages",
						"Income tax",
						&format!("Estimated tax · {currency}"),
						&openbudget_money::format_minor_for_code(4200000, currency),
						GUIDANCE,
					],
				);
				missing(&t, "Export tax summary");
				api.quiet().await;
			}
		})
		.await
}
