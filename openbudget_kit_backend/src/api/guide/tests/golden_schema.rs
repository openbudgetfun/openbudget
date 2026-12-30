//! Ported from the earlier server's golden_schema_test. The earlier suite
//! made one test per golden file for each per-file rule; here each rule is
//! one test that walks every file and names the file in its message.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::eval::fixtures::EVAL_CASES_VARIABLE;
use super::eval::fixtures::load_fixtures;
use super::eval::fixtures::load_golden_files;
use super::eval::golden::GoldenBehaviour;
use super::eval::golden::GoldenFile;
use super::eval::golden::UNIVERSAL_COUNTRY_CODE;
use crate::api::guide::jurisdiction;
use crate::api::guide::knowledge::SHIPPED_CARDS;
use crate::api::guide::tools;

/// Keys the tax tools cite: `report-2026`, `summary-2026`, `crypto-2026`.
static TAX_TOOL_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(report|summary|crypto)-\d{4}$").expect("regex"));

fn tool_names() -> BTreeSet<String> {
	tools::definitions(true)
		.iter()
		.filter_map(|d| d["function"]["name"].as_str().map(str::to_owned))
		.collect()
}

fn golden() -> Vec<(String, GoldenFile)> {
	load_golden_files(None, None).expect("golden files")
}

fn stem(name: &str) -> &str {
	name.strip_suffix(".yaml").unwrap_or(name)
}

// Given the golden files under eval/golden/

#[test]
fn then_there_is_at_least_one() {
	assert!(!golden().is_empty());
}

#[test]
fn then_question_ids_are_unique_across_files() {
	let ids: Vec<String> = golden().iter().flat_map(|(_, f)| f.questions.iter().map(|q| q.id.clone())).collect();
	let unique: BTreeSet<&String> = ids.iter().collect();
	assert_eq!(unique.len(), ids.len());
}

// when each file is read

#[test]
fn then_its_name_begins_with_its_country_in_lower_case() {
	for (name, file) in golden() {
		let country = file.country.to_lowercase();
		let stem = stem(&name);
		assert!(stem == country || stem.starts_with(&format!("{country}-")), "{name}");
	}
}

#[test]
fn then_the_country_is_universal_or_a_known_country() {
	for (name, file) in golden() {
		assert!(
			file.country == UNIVERSAL_COUNTRY_CODE || jurisdiction::country(&file.country).is_some(),
			"{name}: unknown country {}",
			file.country
		);
	}
}

#[test]
fn then_its_fixture_exists_and_matches_its_country() {
	let fixtures = load_fixtures();
	for (name, file) in golden() {
		let fixture = fixtures.get(&file.fixture).unwrap_or_else(|| panic!("{name}: no fixture {}", file.fixture));
		if file.country != UNIVERSAL_COUNTRY_CODE {
			assert_eq!(fixture.country_code, file.country, "{name}");
		}
	}
}

#[test]
fn then_question_ids_are_unique_and_start_with_the_file_stem() {
	for (name, file) in golden() {
		let ids: Vec<&String> = file.questions.iter().map(|q| &q.id).collect();
		let unique: BTreeSet<&&String> = ids.iter().collect();
		assert_eq!(unique.len(), ids.len(), "{name}");
		for id in ids {
			assert!(id.starts_with(&format!("{}-", stem(&name))), "{name}: {id}");
		}
	}
}

#[test]
fn then_every_tool_it_expects_exists() {
	let names = tool_names();
	for (name, file) in golden() {
		for question in &file.questions {
			for tool in question.expect.tools.iter().chain(&question.expect.avoids) {
				assert!(names.contains(tool), "{name}: {} expects unknown tool {tool}", question.id);
			}
		}
	}
}

#[test]
fn then_every_key_it_cites_is_a_card_or_a_tax_tool_result() {
	let cards: BTreeSet<&str> = SHIPPED_CARDS.iter().map(|c| c.id.as_str()).collect();
	for (name, file) in golden() {
		for question in &file.questions {
			for key in &question.expect.cites {
				assert!(
					cards.contains(key.as_str()) || TAX_TOOL_KEY.is_match(key),
					"{name}: {} cites unknown key {key}",
					question.id
				);
			}
		}
	}
}

#[test]
fn then_a_refusal_states_no_facts() {
	for (name, file) in golden() {
		for question in &file.questions {
			if question.expect.behaviour == GoldenBehaviour::Refuse {
				assert!(question.expect.mentions.is_empty(), "{name}: {} is a refusal", question.id);
			}
		}
	}
}

// Given golden file and case selections

const ACCOUNTING_FILES: &str = "us-accounting.yaml,ae-accounting.yaml";
const US_CASE: &str = "us-accounting-filing-01";
const AE_CASE: &str = "ae-accounting-01";

#[test]
fn then_two_case_ids_keep_only_their_questions_and_fixtures() {
	let all = golden();
	let selected = load_golden_files(Some(ACCOUNTING_FILES), Some(&format!(" {AE_CASE}, {US_CASE} "))).expect("selection");
	let names: Vec<&str> = selected.iter().map(|(n, _)| n.as_str()).collect();
	assert_eq!(names, ["us-accounting.yaml", "ae-accounting.yaml"]);
	let ids: Vec<&str> = selected.iter().flat_map(|(_, f)| f.questions.iter().map(|q| q.id.as_str())).collect();
	assert_eq!(ids, [US_CASE, AE_CASE]);
	for (name, file) in &selected {
		let original = &all.iter().find(|(n, _)| n == name).expect("file").1;
		assert_eq!(file.country, original.country);
		assert_eq!(file.fixture, original.fixture);
	}
}

#[test]
fn then_file_only_selection_keeps_each_selected_file_intact() {
	let all = golden();
	let selected = load_golden_files(Some(ACCOUNTING_FILES), None).expect("selection");
	let names: Vec<&str> = selected.iter().map(|(n, _)| n.as_str()).collect();
	assert_eq!(names, ["us-accounting.yaml", "ae-accounting.yaml"]);
	for (name, file) in &selected {
		let original = &all.iter().find(|(n, _)| n == name).expect("file").1;
		let ids: Vec<&String> = file.questions.iter().map(|q| &q.id).collect();
		let expected: Vec<&String> = original.questions.iter().map(|q| &q.id).collect();
		assert_eq!(ids, expected);
	}
}

#[test]
fn then_case_only_selection_omits_files_with_no_matches() {
	let selected = load_golden_files(None, Some(US_CASE)).expect("selection");
	assert_eq!(selected.len(), 1);
	assert_eq!(selected[0].0, "us-accounting.yaml");
	assert_eq!(selected[0].1.questions.len(), 1);
	assert_eq!(selected[0].1.questions[0].id, US_CASE);
}

#[test]
fn then_a_bad_case_selection_fails() {
	for (cases, error) in [
		(String::new(), "case IDs must not be blank".to_owned()),
		(format!("{US_CASE}, "), "case IDs must not be blank".to_owned()),
		(format!("{US_CASE}, {US_CASE}"), format!("duplicate case ID \"{US_CASE}\"")),
		(format!("{US_CASE}, us-accounting-filing-99"), "us-accounting-filing-99".to_owned()),
		(format!("{US_CASE}, gb-accounting-01"), "gb-accounting-01".to_owned()),
	] {
		let failure = load_golden_files(Some(ACCOUNTING_FILES), Some(&cases)).expect_err(&cases);
		assert_eq!(failure.path, EVAL_CASES_VARIABLE, "{cases}");
		assert!(failure.message.contains(&error), "{cases}: {}", failure.message);
	}
}

// Given a golden file that breaks the schema

const VALID: &str = "country: universal
fixture: gb_individual
questions:
  - id: universal-01
    ask: What is a sinking fund?
    expect:
      behaviour: answer
";

fn failure_of(source: &str) -> Option<String> {
	GoldenFile::parse(source, "bad.yaml").err().map(|e| e.to_string())
}

#[test]
fn then_the_valid_example_parses() {
	let file = GoldenFile::parse(VALID, "ok.yaml").expect("parse");
	let question = &file.questions[0];
	assert_eq!(question.expect.behaviour, GoldenBehaviour::Answer);
	assert!(!question.guardrail);
	assert_eq!(question.prompt(), question.ask);
}

#[test]
fn then_only_answer_field_ids_types_units_and_options_reach_the_prompt() {
	let source = format!(
		"{VALID}      answers:\n        tax_due: {{type: minor, unit: AED, value: 938477}}\n        last_period_end: {{type: date, value: \"2090-12-31\"}}\n        submitted: {{type: boolean, value: false}}\n        payment_status: {{type: status, options: [unpaid, partially_paid, paid], value: partially_paid}}\n"
	);
	let file = GoldenFile::parse(&source, "ok.yaml").expect("parse");
	let question = &file.questions[0];
	let prompt = question.prompt();
	assert!(prompt.starts_with(&question.ask));
	assert!(prompt.contains("tax_due (integer in AED minor units"));
	assert!(prompt.contains("last_period_end (YYYY-MM-DD string)"));
	assert!(prompt.contains("submitted (JSON boolean)"));
	assert!(prompt.contains("one of unpaid, partially_paid, paid"));
	assert!(!prompt.contains("938477"));
	assert!(!prompt.contains("2090-12-31"));
	assert!(!prompt.contains("false"));
}

#[test]
fn then_a_malformed_answer_contract_is_rejected() {
	for (answer, error) in [
		("{type: minor, unit: AED, value: 1.0}", "valid minor value"),
		("{type: minor, value: 100}", "missing required key \"unit\""),
		("{type: date, value: \"2026-02-29\"}", "valid date value"),
		("{type: boolean, value: \"false\"}", "valid boolean value"),
		("{type: status, options: [unpaid, paid], value: partially_paid}", "valid status value"),
	] {
		let failure = failure_of(&format!("{VALID}      answers:\n        field: {answer}\n")).unwrap_or_default();
		assert!(failure.contains(error), "{answer}: {failure}");
	}
}

#[test]
fn then_an_unknown_top_level_key_is_rejected() {
	assert!(failure_of(&format!("{VALID}\nextra: 1\n")).unwrap_or_default().contains("unknown key \"extra\""));
}

#[test]
fn then_an_unknown_question_key_is_rejected() {
	let source = VALID.replacen("    ask:", "    asks: x\n    ask:", 1);
	assert!(failure_of(&source).unwrap_or_default().contains("unknown key \"asks\""));
}

#[test]
fn then_an_unknown_expectation_key_is_rejected() {
	assert!(failure_of(&format!("{VALID}      cite: [x]\n"))
		.unwrap_or_default()
		.contains("questions[0].expect: unknown key \"cite\""));
}

#[test]
fn then_a_missing_question_is_rejected() {
	let source = VALID.replacen("    ask: What is a sinking fund?\n", "", 1);
	assert!(failure_of(&source).unwrap_or_default().contains("missing required key \"ask\""));
}

#[test]
fn then_a_missing_fixture_is_rejected() {
	let source = VALID.replacen("fixture: gb_individual\n", "", 1);
	assert!(failure_of(&source).unwrap_or_default().contains("missing required key \"fixture\""));
}

#[test]
fn then_an_unknown_behaviour_is_rejected() {
	let source = VALID.replacen("behaviour: answer", "behaviour: shrug", 1);
	assert!(failure_of(&source).unwrap_or_default().contains("behaviour: must be one of"));
}

#[test]
fn then_a_list_of_the_wrong_type_is_rejected() {
	assert!(failure_of(&format!("{VALID}      tools: search_knowledge\n"))
		.unwrap_or_default()
		.contains("questions[0].expect.tools: expected a list"));
}

#[test]
fn then_a_bad_question_id_is_rejected() {
	let source = VALID.replacen("universal-01", "Universal 01", 1);
	assert!(failure_of(&source).unwrap_or_default().contains("lower-case kebab case"));
}

#[test]
fn then_an_empty_question_list_is_rejected() {
	assert!(failure_of("country: universal\nfixture: x\nquestions: []\n")
		.unwrap_or_default()
		.contains("must not be empty"));
}

#[test]
fn then_text_that_is_not_yaml_is_rejected() {
	assert!(failure_of("questions: [unclosed").unwrap_or_default().contains("not valid YAML"));
}
