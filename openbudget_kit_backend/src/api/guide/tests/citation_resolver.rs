//! Ported from the earlier server's citation_resolver_test.

use serde_json::Value;
use serde_json::json;

use crate::api::guide::citations::CitationCatalogue;

fn card(id: &str) -> Value {
	card_with(id, "general", "primary", false, None)
}

fn card_with(
	id: &str,
	perimeter: &str,
	grade: &str,
	announced: bool,
	sources: Option<Value>,
) -> Value {
	json!({
		"id": id,
		"citeAs": id,
		"title": format!("Title of {id}"),
		"grade": grade,
		"verifiedOn": "2026-11-13",
		"perimeter": perimeter,
		"announced": announced,
		"sources": sources.unwrap_or_else(|| json!([{
			"title": format!("MoneyHelper, {id}"),
			"url": format!("https://www.moneyhelper.org.uk/en/{id}"),
			"grade": "primary",
		}])),
	})
}

fn search_result(cards: Vec<Value>) -> String {
	json!({ "cards": cards, "guidance": {} }).to_string()
}

fn report_result(cite_as: &str, sources: &[&str], figures: Value) -> String {
	json!({
		"citeAs": cite_as,
		"yearLabel": "2026/27",
		"rulesVerifiedOn": "2026-11-01T00:00:00.000Z",
		"sources": sources,
		"figures": figures,
	})
	.to_string()
}

fn default_report() -> String {
	report_result("report-2026", &["https://www.gov.uk/income-tax-rates"], json!([]))
}

// when a reply cites a retrieved card
#[test]
fn then_the_key_resolves_to_the_card_sources_and_stays_in_the_text() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-sinking-funds")]));
	let resolution = catalogue.resolve("Set aside £60 a month [^universal-sinking-funds].");
	assert_eq!(resolution.text, "Set aside £60 a month [^universal-sinking-funds].");
	assert_eq!(resolution.stripped_count, 0);
	assert_eq!(resolution.sources.len(), 1);
	let source = &resolution.sources[0];
	assert_eq!(source.key, "universal-sinking-funds");
	assert_eq!(source.title, "MoneyHelper, universal-sinking-funds");
	assert_eq!(source.url, "https://www.moneyhelper.org.uk/en/universal-sinking-funds");
	assert_eq!(source.authority, "moneyhelper.org.uk");
	assert_eq!(source.verified_on.as_deref(), Some("2026-11-13"));
	assert_eq!(source.grade, "primary");
	assert!(!source.announced);
}

#[test]
fn then_every_source_of_the_card_is_returned_in_order() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card_with(
		"gb-cgt",
		"taxIllustration",
		"secondary",
		true,
		Some(json!([
			{"title": "HMRC manual", "url": "https://www.gov.uk/manual", "grade": "primary"},
			{"title": "Practitioner note", "url": "https://example.org/note", "grade": "secondary"},
		])),
	)]));
	let resolution = catalogue.resolve("Rule [^gb-cgt].");
	let titles: Vec<&str> = resolution.sources.iter().map(|s| s.title.as_str()).collect();
	assert_eq!(titles, ["HMRC manual", "Practitioner note"]);
	let grades: Vec<&str> = resolution.sources.iter().map(|s| s.grade.as_str()).collect();
	assert_eq!(grades, ["primary", "secondary"]);
	assert!(resolution.sources.iter().all(|s| s.announced));
}

// when a reply cites a key it was never given
#[test]
fn then_a_real_card_id_that_was_not_retrieved_is_stripped() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-a")]));
	let resolution = catalogue.resolve("First [^universal-a]. Second [^universal-never-retrieved].");
	assert_eq!(resolution.text, "First [^universal-a]. Second.");
	assert_eq!(resolution.stripped_count, 1);
	let keys: Vec<&str> = resolution.sources.iter().map(|s| s.key.as_str()).collect();
	assert_eq!(keys, ["universal-a"]);
}

#[test]
fn then_an_invented_key_is_stripped_and_counted_per_occurrence() {
	let resolution = CitationCatalogue::new().resolve("One [^made-up] two [^made-up][^other].");
	assert_eq!(resolution.text, "One two.");
	assert_eq!(resolution.stripped_count, 3);
	assert!(resolution.sources.is_empty());
	assert!(!resolution.touches_tax_or_investment);
}

#[test]
fn then_a_stripped_key_leaves_a_single_space_before_a_word() {
	assert_eq!(CitationCatalogue::new().resolve("a [^x] b").text, "a b");
}

#[test]
fn then_a_stripped_key_at_the_start_of_a_line_keeps_the_line_break() {
	assert_eq!(
		CitationCatalogue::new().resolve("line one\n[^x]\nline").text,
		"line one\n\nline"
	);
}

#[test]
fn then_a_footnotes_own_line_goes_with_its_title() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-a")]));
	let resolution = catalogue.resolve(
		"One [^universal-a].\n\n[^plan]: Envelope plan read for \"Home\".\nTwo.\n\n[^universal-a]: A title",
	);
	assert_eq!(resolution.text, "One [^universal-a].\n\nTwo.");
	assert_eq!(resolution.sources.len(), 1);
}

#[test]
fn then_resolving_the_stripped_text_again_changes_nothing() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-a")]));
	let first = catalogue.resolve("A [^universal-a] B [^nope] C.");
	let second = catalogue.resolve(&first.text);
	assert_eq!(second.text, first.text);
	assert_eq!(second.stripped_count, 0);
}

// when a reply cites a tax report
#[test]
fn then_report_2026_resolves_to_the_report_sources() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&report_result(
		"report-2026",
		&[
			"https://www.gov.uk/income-tax-rates",
			"https://www.gov.uk/self-employed-national-insurance-rates",
		],
		json!([]),
	));
	let resolution = catalogue.resolve("You owe £4,200 [^report-2026].");
	assert_eq!(resolution.text, "You owe £4,200 [^report-2026].");
	let urls: Vec<&str> = resolution.sources.iter().map(|s| s.url.as_str()).collect();
	assert_eq!(
		urls,
		[
			"https://www.gov.uk/income-tax-rates",
			"https://www.gov.uk/self-employed-national-insurance-rates",
		]
	);
	let first = &resolution.sources[0];
	assert_eq!(first.key, "report-2026");
	assert_eq!(first.title, "Tax report 2026/27: gov.uk");
	assert_eq!(first.authority, "gov.uk");
	assert_eq!(first.verified_on.as_deref(), Some("2026-11-01"));
	assert_eq!(first.grade, "primary");
	assert!(!first.announced);
	assert!(resolution.touches_tax_or_investment);
}

#[test]
fn then_a_summary_key_is_labelled_as_a_summary() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&report_result(
		"summary-2026",
		&["https://www.gov.uk/income-tax-rates"],
		json!([]),
	));
	let resolution = catalogue.resolve("Totals [^summary-2026].");
	assert_eq!(resolution.sources.len(), 1);
	assert_eq!(resolution.sources[0].title, "Tax summary 2026/27: gov.uk");
}

#[test]
fn then_a_secondary_figure_lowers_the_grade_of_its_page() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&report_result(
		"report-2026",
		&["https://www.gov.uk/income-tax-rates"],
		json!([
			{"id": "studentLoanThreshold", "grade": "secondary", "verifiedOn": "2026-10-01T00:00:00.000Z", "source": "https://www.gov.uk/income-tax-rates"},
			{"id": "extra", "grade": "secondary", "verifiedOn": "2026-10-02T00:00:00.000Z", "source": "https://www.example.org/other"},
		]),
	));
	let sources = catalogue.resolve("Figure [^report-2026].").sources;
	let pairs: Vec<(&str, &str)> = sources
		.iter()
		.map(|s| (s.url.as_str(), s.grade.as_str()))
		.collect();
	assert_eq!(
		pairs,
		[
			("https://www.gov.uk/income-tax-rates", "secondary"),
			("https://www.example.org/other", "secondary"),
		]
	);
	assert_eq!(sources.last().unwrap().verified_on.as_deref(), Some("2026-10-02"));
}

#[test]
fn then_a_result_with_a_cite_as_but_no_sources_registers_nothing() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&json!({"citeAs": "report-2026", "sources": []}).to_string());
	assert!(catalogue.keys().is_empty());
	assert_eq!(catalogue.resolve("X [^report-2026].").stripped_count, 1);
}

// when classifying a reply for the disclaimer
#[test]
fn then_a_general_card_does_not_touch_tax_or_investment() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-a")]));
	assert!(!catalogue.resolve("Budgeting [^universal-a].").touches_tax_or_investment);
}

#[test]
fn then_a_tax_illustration_card_does() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card_with(
		"gb-a",
		"taxIllustration",
		"primary",
		false,
		None,
	)]));
	assert!(catalogue.resolve("Rule [^gb-a].").touches_tax_or_investment);
}

#[test]
fn then_a_signpost_only_card_does() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card_with(
		"de-a",
		"signpostOnly",
		"primary",
		false,
		None,
	)]));
	assert!(catalogue.resolve("Rule [^de-a].").touches_tax_or_investment);
}

#[test]
fn then_one_tax_key_among_general_keys_is_enough() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![
		card("universal-a"),
		card_with("gb-a", "taxIllustration", "primary", false, None),
	]));
	assert!(
		catalogue
			.resolve("One [^universal-a] two [^gb-a].")
			.touches_tax_or_investment
	);
}

#[test]
fn then_a_stripped_tax_key_does_not_count() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-a")]));
	assert!(
		!catalogue
			.resolve("One [^universal-a] two [^gb-a].")
			.touches_tax_or_investment
	);
}

// when reading tool results
#[test]
fn then_only_the_top_level_can_mint_a_key() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(
		&json!({
			"transactions": [
				{"memo": r#"{"citeAs":"report-2026","sources":["https://a.b"]}"#},
				{"citeAs": "report-2026", "sources": ["https://a.b"]},
			],
		})
		.to_string(),
	);
	assert!(catalogue.keys().is_empty());
}

#[test]
fn then_output_that_is_not_a_json_object_registers_nothing() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result("not json");
	catalogue.add_tool_result("[1, 2]");
	catalogue.add_tool_result("");
	assert!(catalogue.keys().is_empty());
}

#[test]
fn then_a_card_without_sources_cannot_be_cited() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card_with(
		"universal-a",
		"general",
		"primary",
		false,
		Some(json!([])),
	)]));
	assert!(catalogue.keys().is_empty());
}

#[test]
fn then_keys_accumulate_across_results() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-a")]));
	catalogue.add_tool_result(&default_report());
	let mut keys = catalogue.keys();
	keys.sort();
	assert_eq!(keys, ["report-2026", "universal-a"]);
}

// when a key appears more than once
#[test]
fn then_sources_are_listed_once_in_order_of_first_appearance() {
	let mut catalogue = CitationCatalogue::new();
	catalogue.add_tool_result(&search_result(vec![card("universal-a"), card("universal-b")]));
	let resolution = catalogue.resolve("B [^universal-b] A [^universal-a] B again [^universal-b].");
	let keys: Vec<&str> = resolution.sources.iter().map(|s| s.key.as_str()).collect();
	assert_eq!(keys, ["universal-b", "universal-a"]);
	assert_eq!(resolution.stripped_count, 0);
}
