//! Taxes for a budget that has not said where it pays tax, for one that says
//! the United Kingdom, and for one that says several countries.

use openbudget_core::tax::universal::is_universal_category_code;
use openbudget_db::TaxCountry;
use openbudget_db::TaxProfile as TaxProfileRow;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::at;
use super::code;
use super::date;
use super::mcp::tool;

/// Words that belong to a country's tax. None may show before someone has
/// said.
const COUNTRY_WORDS: [&str; 11] =
	["US", "States", "IRS", "1040", "USD", "GB", "Kingdom", "HMRC", "Assessment", "FinanzOnline", "Finanzamt"];

/// The reported budget: made in the United States by a wrong guess, in
/// pounds, with no tax profile and nobody having said where it pays tax.
async fn guessed() -> Book {
	let book = Book::with(Spec {
		country: "US",
		year_end: (12, 31),
		..Spec::default()
	})
	.await;
	let unsaid = book.edit(&book.entity, |e| e.tax_country_known = false).await;
	Book { entity: unsaid, ..book }
}

fn id(book: &Book) -> Value {
	json!({"entityId": book.entity.id.to_string()})
}

async fn say(book: &Book, countries: Value) {
	crate::api::budget::tax_countries::answer(&book.state, book.user, book.entity.id, countries).await;
}

/// The book with its entity as stored now.
async fn reread(book: Book) -> Book {
	let entity = book.edit(&book.entity, |_| {}).await;
	Book { entity, ..book }
}

#[track_caller]
fn names_no_country(answer: &Value) {
	let text = answer.to_string();
	for word in text.split(|c: char| !c.is_alphanumeric()) {
		assert!(!COUNTRY_WORDS.contains(&word), "{word} in {text}");
	}
}

/// Every tax read of the owner's budget before they have said: the universal
/// layer or nothing, and not one word of American tax.
#[tokio::test]
async fn until_someone_says_no_tax_read_names_a_country() {
	let book = guessed().await;
	assert_eq!(book.call("getProfile", id(&book)).await.unwrap(), Value::Null);
	assert_eq!(book.call("listDeadlines", id(&book)).await.unwrap(), json!([]));
	let error = book.call("getReport", id(&book)).await.unwrap_err();
	assert_eq!((error.code, error.reason), ("ValidationException", Some("taxCountryUnknown")));

	let categories = book.call("listCategories", id(&book)).await.unwrap();
	let listed = categories.as_array().unwrap();
	assert!(!listed.is_empty());
	assert!(listed.iter().all(|c| is_universal_category_code(c["code"].as_str().unwrap())));

	let summary = book.call("getSummary", id(&book)).await.unwrap();
	assert_eq!(summary["isUniversal"], true);
	assert_eq!(summary["countryCode"], "");
	assert_eq!(summary["currencyCode"], "GBP");
	assert_eq!(summary["rulesVersion"], Value::Null);
	assert_eq!(summary["rulesVerifiedOn"], Value::Null);
	// The budget's own year, not a country's tax year.
	assert_eq!(summary["yearLabel"], "2026");
	for answer in [&categories, &summary] {
		names_no_country(answer);
	}
}

#[tokio::test]
async fn until_someone_says_the_tools_say_to_ask() {
	let book = guessed().await;
	for name in ["get_tax_report", "get_tax_summary", "get_tax_calendar", "list_tax_categories"] {
		let answer = tool(&book, book.user, name, id(&book)).await.unwrap();
		let ask = answer["guidance"]["askFirst"].as_str().unwrap_or_else(|| panic!("{name}: {answer}"));
		assert!(ask.contains("Ask which country"), "{ask}");
		assert_eq!(answer["guidance"]["jurisdictionState"], "universal");
		names_no_country(&answer);
	}
	let listed = tool(&book, book.user, "list_entities", json!({})).await.unwrap();
	assert_eq!(listed["entities"][0]["countryCode"], Value::Null);
}

/// The owner's whole path: answer the United Kingdom, set up its profile,
/// and read the 2026/27 report in pounds with its own dates.
#[tokio::test]
async fn the_united_kingdom_from_the_answer_to_the_report() {
	let book = guessed().await;
	say(&book, json!([{"countryCode": "GB"}])).await;
	let book = reread(book).await;
	assert_eq!(book.entity.tax_country(), Some("GB"));
	assert_eq!(book.call("getProfile", id(&book)).await.unwrap(), Value::Null);

	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "GBP").await;
	book.coded_on(&account, date(2026, 6, 1), 4_000_000, "gb.ind.employment").await;
	let report = book.call("getReport", id(&book)).await.unwrap();
	assert_eq!((&report["jurisdiction"], &report["currencyCode"]), (&json!("GB"), &json!("GBP")));
	assert_eq!(report["yearLabel"], "2026/27");
	assert_eq!(report["yearStart"], at(2026, 4, 6).to_rfc3339());
	assert_eq!(report["yearEnd"], at(2027, 4, 6).to_rfc3339());
	assert_eq!(report["otherTaxCountries"], json!([]));
	assert!(report["totalLiabilityMinor"].as_i64().unwrap() > 0, "{report}");

	let deadlines = book.call("listDeadlines", id(&book)).await.unwrap();
	assert!(deadlines.to_string().contains("2027-01-31"), "{deadlines}");
	for answer in [&report, &deadlines] {
		assert!(!answer.to_string().contains("irs.gov"), "{answer}");
	}
}

/// A released app has no question to ask. Saving a country's tax details
/// still says the budget pays tax there, so its report keeps working.
#[tokio::test]
async fn a_released_app_answers_by_saving_the_profile() {
	let book = guessed().await;
	let book = Book {
		entity: book.edit(&book.entity, |e| e.country_code = "GB".into()).await,
		..book
	};
	book.save_profile(&book.entity).await.unwrap();
	let book = reread(book).await;
	assert_eq!(book.entity.tax_country(), Some("GB"));
	let rows = TaxCountry::query().all(&book.state.db).await.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!((&*rows[0].country_code, &rows[0].basis), ("GB", &None));
	assert_eq!(book.call("getReport", id(&book)).await.unwrap()["jurisdiction"], "GB");
}

/// Each country keeps its own tax details. Changing which is the main one
/// neither shows one country's answers as another's nor loses them.
#[tokio::test]
async fn a_profile_belongs_to_its_country() {
	let book = guessed().await;
	say(&book, json!([{"countryCode": "GB"}])).await;
	let book = reread(book).await;
	let scottish = r#"{"scottishTaxpayer":true}"#;
	book.save_profile_json(&book.entity, scottish).await.unwrap();

	say(&book, json!([{"countryCode": "US"}, {"countryCode": "GB"}])).await;
	let book = reread(book).await;
	assert_eq!(book.call("getProfile", id(&book)).await.unwrap(), Value::Null);
	assert_eq!(code(book.call("getReport", id(&book)).await), "NotFoundException");
	book.save_profile(&book.entity).await.unwrap();
	assert_eq!(TaxProfileRow::query().all(&book.state.db).await.unwrap().len(), 2);

	say(&book, json!([{"countryCode": "GB"}, {"countryCode": "US"}])).await;
	let book = reread(book).await;
	let profile = book.call("getProfile", id(&book)).await.unwrap();
	let answers: Value = serde_json::from_str(profile["profileJson"].as_str().unwrap()).unwrap();
	assert_eq!((&answers["jurisdiction"], &answers["scottishTaxpayer"]), (&json!("GB"), &json!(true)));
}

/// With several countries the figures are still the main one's alone, to the
/// penny, and every surface that carries them says so.
#[tokio::test]
async fn the_main_countrys_figures_are_never_passed_off_as_the_whole_tax() {
	for other in ["US", "NG", "DE", "KE"] {
		let book = Book::new().await;
		book.save_profile(&book.entity).await.unwrap();
		let account = book.account(&book.entity, "GBP").await;
		book.coded_on(&account, date(2026, 6, 1), 4_000_000, "gb.ind.employment").await;
		let alone = book.call("getReport", id(&book)).await.unwrap();

		say(&book, json!([{"countryCode": "GB", "basis": "resident"}, {"countryCode": other, "basis": "liable"}])).await;
		let report = book.call("getReport", id(&book)).await.unwrap();
		for figure in ["lines", "liabilities", "totalLiabilityMinor", "balanceDueMinor", "currencyCode"] {
			assert_eq!(report[figure], alone[figure], "{other}: {figure}");
		}
		assert_eq!(report["otherTaxCountries"], json!([other]));
		let caveat = report["caveats"][0]["text"].as_str().unwrap();
		let name = openbudget_core::tax::reference::country_name(other);
		assert!(caveat.contains("cover United Kingdom only. Not included: "), "{caveat}");
		assert!(caveat.contains(&name), "{caveat}");
		let summary = book.call("getSummary", id(&book)).await.unwrap();
		assert_eq!(summary["otherTaxCountries"], json!([other]));

		let told = tool(&book, book.user, "get_tax_report", id(&book)).await.unwrap();
		assert_eq!(told["otherTaxCountries"], json!([other]));
		assert_eq!(told["guidance"]["crossBorder"], true);
		assert!(told["guidance"].get("askFirst").is_none());
	}
}

/// The export of a budget that has not said names no country, and one that
/// says two names the one it leaves out.
#[tokio::test]
async fn the_tax_export_says_which_countries_it_covers() {
	let book = guessed().await;
	let text = super::export::archive_text(&book).await;
	assert!(text.contains("Country: not said yet"), "{text}");
	assert!(text.contains("names no country's rules"), "{text}");

	say(&book, json!([{"countryCode": "GB"}, {"countryCode": "DE"}])).await;
	let text = super::export::archive_text(&book).await;
	assert!(text.contains("Country: United Kingdom only. Not worked out here: Germany"), "{text}");
	assert!(text.contains("other tax countries, not worked out=Germany"), "{text}");
}

/// Taxes in the released apps, 1.0 to 1.2.1, for a budget nobody has
/// answered for. They decide what to ask from the budget's own country, so
/// each path has to end somewhere the person can act.
#[tokio::test]
async fn a_released_app_never_meets_a_dead_end() {
	// A rule-pack country: no profile, so it offers the form, and saving the
	// form is the answer (see the test above).
	let book = guessed().await;
	assert_eq!(book.call("getProfile", id(&book)).await.unwrap(), Value::Null);
	assert_eq!(book.call("listDeadlines", id(&book)).await.unwrap(), json!([]));

	// It lists categories for an envelope before any profile, and saves the
	// one picked.
	let envelope = book.envelope(&book.entity, "Giving").await;
	let listed = book.call("listCategories", id(&book)).await.unwrap();
	let picked = listed[0]["code"].clone();
	let saved = book
		.call("setEnvelopeTaxCategory", json!({"envelopeId": envelope.id.to_string(), "code": picked}))
		.await
		.unwrap();
	assert_eq!(saved["taxCategoryCode"], picked);

	// A country without a pack has no form. It reads the reference first and
	// takes none for a failure, so it still gets its country's, which says
	// that nobody confirmed it and where to.
	let book = Book::with(Spec::kenya()).await;
	let unsaid = book.edit(&book.entity, |e| e.tax_country_known = false).await;
	let book = Book { entity: unsaid, ..book };
	let reply = book.call("getCountryReference", id(&book)).await.unwrap();
	assert_eq!((&reply["status"], &reply["reference"]["name"]), (&json!("found"), &json!("Kenya")));
	let note = reply["reference"]["caveats"][0].as_str().unwrap();
	assert!(note.contains("Nobody has said where this budget pays tax"), "{note}");
	assert!(note.contains("open Taxes at http"), "{note}");
	assert_eq!(book.call("getSummary", id(&book)).await.unwrap()["isUniversal"], true);

	// An assistant asking the same is told to ask, and not that country.
	let told = tool(&book, book.user, "get_tax_summary", id(&book)).await.unwrap();
	assert!(told.get("countryReference").is_none(), "{told}");
	assert!(told["guidance"]["askFirst"].is_string());

	// Once someone has said, the note is gone.
	say(&book, json!([{"countryCode": "KE"}])).await;
	let book = reread(book).await;
	let reply = book.call("getCountryReference", id(&book)).await.unwrap();
	assert!(!reply.to_string().contains("Nobody has said"), "{reply}");
}
