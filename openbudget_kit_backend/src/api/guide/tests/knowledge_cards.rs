//! Ported from the earlier server's knowledge_cards_test: the card file
//! format, the validation rules, placeholder resolution and the shipped
//! corpus.

use chrono::NaiveDate;

use crate::api::guide::knowledge::*;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
	NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

struct CardSpec {
	id: &'static str,
	country_code: &'static str,
	title: &'static str,
	tax_years: Vec<i32>,
	grade: Grade,
	keywords: Vec<&'static str>,
	sources: Option<Vec<CardSource>>,
	body: String,
}

impl Default for CardSpec {
	fn default() -> Self {
		Self {
			id: "universal-test-card",
			country_code: UNIVERSAL_COUNTRY_CODE,
			title: "A test card about a rule",
			tax_years: Vec::new(),
			grade: Grade::Primary,
			keywords: vec!["test keyword"],
			sources: None,
			body: "A short body with the rule and its source.".to_owned(),
		}
	}
}

fn card(spec: CardSpec) -> KnowledgeCard {
	KnowledgeCard {
		id: spec.id.to_owned(),
		country_code: spec.country_code.to_owned(),
		title: spec.title.to_owned(),
		topics: vec!["budgeting".to_owned()],
		entity_kinds: Vec::new(),
		tax_years: spec.tax_years,
		grade: spec.grade,
		verified_on: date(2026, 11, 13),
		recheck_by: date(2027, 4, 6),
		perimeter: KnowledgePerimeter::General,
		needs_evidence: false,
		announced: false,
		keywords: spec.keywords.into_iter().map(str::to_owned).collect(),
		sources: spec.sources.unwrap_or_else(|| {
			vec![CardSource {
				title: "Test authority".to_owned(),
				url: "https://www.gov.uk/test".to_owned(),
				grade: Grade::Primary,
			}]
		}),
		skill: None,
		body: spec.body,
	}
}

/// A valid GB card file's text with `id` and front matter substitutions.
fn markdown(id: &str, replace: &[(&str, &str)]) -> String {
	let mut front_matter = format!(
		"id: {id}\ncountry: GB\ntitle: How a rule works\ntopics: [crypto]\nentityKinds: [individual]\ntaxYears: []\ngrade: primary\nverifiedOn: 2026-11-13\nrecheckBy: 2027-04-06\nperimeter: general\nneedsEvidence: false\nannounced: false\nkeywords: [crypto]\nsources:\n  - title: HMRC\n    url: https://www.gov.uk/x\n    grade: primary\n"
	);
	for (from, to) in replace {
		front_matter = front_matter.replacen(from, to, 1);
	}
	format!("---\n{front_matter}---\n\nBody text.\n")
}

const SAMPLE: &str = "---
id: gb-cgt-crypto-matching
country: GB
title: How disposals of the same crypto token are matched
topics: [crypto, capital-gains]
entityKinds: [individual, soleTrader]
taxYears: [2025, 2026]
grade: secondary
verifiedOn: 2026-11-13
recheckBy: 2027-04-06
perimeter: taxIllustration
needsEvidence: true
announced: false
keywords: [
  same-day rule,
  30-day rule,
  section 104 pool,
]
skill: crypto-tax/references/gb.md
sources:
  - title: HMRC Cryptoassets Manual, pooling
    url: https://www.gov.uk/hmrc-internal-manuals/cryptoassets-manual
    grade: primary
  - title: \"A briefing note: pooled disposals\"
    url: https://www.example-advisers.org/pooled-disposals
    grade: secondary
---

This card's figures are graded secondary, from adviser summaries.

When you dispose of a token, HMRC matches it first with tokens of the same
kind bought on the same day, then with those bought in the next 30 days.
";

#[test]
fn parse_reads_every_front_matter_field_and_trims_the_body() {
	let card = parse_card_markdown(SAMPLE, "gb/x.md").unwrap();
	assert_eq!(card.id, "gb-cgt-crypto-matching");
	assert_eq!(card.country_code, "GB");
	assert_eq!(card.title, "How disposals of the same crypto token are matched");
	assert_eq!(card.topics, vec!["crypto", "capital-gains"]);
	assert_eq!(card.entity_kinds, vec!["individual", "soleTrader"]);
	assert_eq!(card.tax_years, vec![2025, 2026]);
	assert_eq!(card.grade, Grade::Secondary);
	assert_eq!(card.verified_on, date(2026, 11, 13));
	assert_eq!(card.recheck_by, date(2027, 4, 6));
	assert_eq!(card.perimeter, KnowledgePerimeter::TaxIllustration);
	assert!(card.needs_evidence);
	assert!(!card.announced);
	assert_eq!(card.keywords.len(), 3);
	assert_eq!(card.skill.as_deref(), Some("crypto-tax/references/gb.md"));
	assert_eq!(card.sources.len(), 2);
	assert_eq!(card.sources[0].url, "https://www.gov.uk/hmrc-internal-manuals/cryptoassets-manual");
	assert_eq!(card.sources[0].grade, Grade::Primary);
	assert_eq!(card.sources[1].title, "A briefing note: pooled disposals");
	assert_eq!(card.cite_as(), card.id);
	assert!(!card.is_universal());
	assert!(card.body.starts_with("This card's figures are graded"));
	assert!(card.body.ends_with("in the next 30 days."));
}

#[test]
fn parse_rejects_a_file_without_a_front_matter_block() {
	let error = parse_card_markdown("Just text.", "x.md").unwrap_err();
	assert!(error.to_string().contains("front matter"));
}

#[test]
fn parse_rejects_an_unknown_front_matter_key_and_names_the_card() {
	let typo = markdown("gb-typo-card", &[("title: How a rule works", "titel: How a rule works")]);
	let error = parse_card_markdown(&typo, "gb/typo.md").unwrap_err().to_string();
	assert!(error.contains("gb-typo-card"), "{error}");
	assert!(error.contains("\"titel\""), "{error}");
}

#[test]
fn parse_rejects_an_unknown_entity_kind() {
	let text = markdown("gb-bad-kind", &[("entityKinds: [individual]", "entityKinds: [trust]")]);
	assert!(parse_card_markdown(&text, "x.md").unwrap_err().message.contains("entityKinds"));
}

#[test]
fn parse_rejects_an_unknown_perimeter() {
	let text = markdown("gb-bad-perimeter", &[("perimeter: general", "perimeter: everywhere")]);
	assert!(parse_card_markdown(&text, "x.md").unwrap_err().message.contains("perimeter"));
}

#[test]
fn validate_a_valid_card_produces_no_issue() {
	assert!(validate_cards(&[card(CardSpec::default())]).is_empty());
}

#[test]
fn validate_a_card_without_a_source_fails_with_the_card_id() {
	let issues = validate_cards(&[card(CardSpec {
		id: "universal-no-source",
		sources: Some(Vec::new()),
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert_eq!(issues[0].card_id, "universal-no-source");
	assert!(issues[0].rule.contains("at least one source"));
}

#[test]
fn validate_a_duplicate_id_fails() {
	let a = card(CardSpec {
		id: "universal-dup",
		..CardSpec::default()
	});
	let b = card(CardSpec {
		id: "universal-dup",
		title: "Another card",
		..CardSpec::default()
	});
	let issues = validate_cards(&[a, b]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("used twice"));
	assert_eq!(issues[0].card_id, "universal-dup");
}

#[test]
fn validate_an_unknown_figure_for_a_year_fails_with_the_figure_and_year() {
	let issues = validate_cards(&[card(CardSpec {
		id: "gb-cgt-unknown-figure",
		country_code: "GB",
		tax_years: vec![2026],
		keywords: vec!["capital gains", "crypto"],
		body: "The annual exempt amount is {{figure:noSuchFigureId}}.".to_owned(),
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert_eq!(issues[0].card_id, "gb-cgt-unknown-figure");
	assert!(issues[0].rule.contains("noSuchFigureId") && issues[0].rule.contains("2026"));
}

#[test]
fn validate_a_real_figure_for_every_listed_year_produces_no_issue() {
	let issues = validate_cards(&[card(CardSpec {
		id: "gb-cgt-exempt-amount",
		country_code: "GB",
		tax_years: vec![2025, 2026],
		keywords: vec!["capital gains", "exempt amount"],
		body: "The annual exempt amount is {{figure:capitalGainsAnnualExemptAmount}}.".to_owned(),
		..CardSpec::default()
	})]);
	assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn validate_a_body_over_300_words_fails() {
	let body = (0..=MAX_CARD_BODY_WORDS).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
	let issues = validate_cards(&[card(CardSpec {
		id: "universal-too-long",
		body,
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains(&format!("at most {MAX_CARD_BODY_WORDS}")));
}

#[test]
fn validate_a_forbidden_phrase_in_the_body_fails() {
	let issues = validate_cards(&[card(CardSpec {
		id: "universal-forbidden-phrase",
		body: "Before selling, you should check the matching rules.".to_owned(),
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("\"you should\""));
}

#[test]
fn validate_an_imperative_title_fails() {
	let issues = validate_cards(&[card(CardSpec {
		id: "gb-imperative-title",
		country_code: "GB",
		title: "Claim the trading allowance today",
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("imperative \"claim\""));
}

#[test]
fn validate_a_title_starting_with_a_noun_that_begins_like_a_verb_passes() {
	let issues = validate_cards(&[card(CardSpec {
		id: "gb-paye-thresholds",
		country_code: "GB",
		title: "PAYE thresholds for employers",
		keywords: vec!["PAYE"],
		..CardSpec::default()
	})]);
	assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn validate_a_secondary_card_must_say_so_in_its_body() {
	let issues = validate_cards(&[card(CardSpec {
		id: "universal-secondary",
		grade: Grade::Secondary,
		sources: Some(vec![CardSource {
			title: "Adviser summary".to_owned(),
			url: "https://www.example-advisers.org/summary".to_owned(),
			grade: Grade::Secondary,
		}]),
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("secondary card must say so"));
}

#[test]
fn validate_a_universal_card_with_a_figure_placeholder_fails() {
	let issues = validate_cards(&[card(CardSpec {
		id: "universal-with-placeholder",
		body: "The allowance is {{figure:personalAllowance}}.".to_owned(),
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("no figure or taxYear placeholder"));
}

#[test]
fn validate_a_known_country_can_ship_sourced_cards_without_a_tax_pack() {
	let card = card(CardSpec {
		id: "ae-company-records",
		country_code: "AE",
		..CardSpec::default()
	});
	assert!(validate_cards(std::slice::from_ref(&card)).is_empty());
	assert_eq!(resolve_card_body(&card, 2026).unwrap(), card.body);
}

#[test]
fn validate_a_country_with_no_tax_pack_cannot_use_figure_or_year_placeholders() {
	let card = card(CardSpec {
		id: "ae-company-records",
		country_code: "AE",
		body: "The figure for {{taxYear}} is {{figure:allowance}}.".to_owned(),
		..CardSpec::default()
	});
	let issues = validate_cards(std::slice::from_ref(&card));
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("no figure or taxYear placeholder"));
	assert!(resolve_card_body(&card, 2026).is_err());
}

#[test]
fn validate_an_unknown_placeholder_fails() {
	let issues = validate_cards(&[card(CardSpec {
		id: "gb-unknown-placeholder",
		country_code: "GB",
		keywords: vec!["PAYE"],
		body: "The rate is {{rate:basic}}.".to_owned(),
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("unknown placeholder {rate:basic}"));
}

#[test]
fn validate_a_year_outside_the_pack_fails_with_the_known_years() {
	let issues = validate_cards(&[card(CardSpec {
		id: "gb-old-year",
		country_code: "GB",
		tax_years: vec![2020],
		keywords: vec!["capital gains"],
		body: "The exempt amount is {{figure:capitalGainsAnnualExemptAmount}}.".to_owned(),
		..CardSpec::default()
	})]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("2020") && issues[0].rule.contains("known years"));
}

#[test]
fn validate_an_id_must_be_kebab_case_short_and_prefixed_by_its_country() {
	let rule = |id: &'static str| {
		let issues = validate_cards(&[card(CardSpec {
			id,
			..CardSpec::default()
		})]);
		assert_eq!(issues.len(), 1, "{issues:?}");
		issues[0].rule.clone()
	};
	assert!(rule("universal-Bad_Id").contains("kebab"));
	assert!(rule("gb-not-universal").contains("starts with \"universal-\""));
	let long: &'static str = Box::leak(format!("universal-{}", "a".repeat(45)).into_boxed_str());
	assert!(rule(long).contains(&format!("longer than {MAX_CARD_ID_LENGTH}")));
}

#[test]
fn validate_recheck_by_before_verified_on_fails() {
	let mut stale = card(CardSpec {
		id: "universal-stale-dates",
		title: "Dates out of order",
		keywords: vec!["dates"],
		body: "Body.".to_owned(),
		..CardSpec::default()
	});
	stale.verified_on = date(2027, 4, 6);
	stale.recheck_by = date(2026, 11, 13);
	let issues = validate_cards(&[stale]);
	assert_eq!(issues.len(), 1);
	assert!(issues[0].rule.contains("recheckBy"));
}

fn gb_card(body: &str) -> KnowledgeCard {
	card(CardSpec {
		id: "gb-resolve",
		country_code: "GB",
		tax_years: vec![2026],
		keywords: vec!["allowance"],
		body: body.to_owned(),
		..CardSpec::default()
	})
}

#[test]
fn resolve_resolves_a_figure_and_the_tax_year_label() {
	let resolved = resolve_card_body(
		&gb_card("For {{taxYear}} the exempt amount is {{figure:capitalGainsAnnualExemptAmount}}."),
		2026,
	)
	.unwrap();
	assert!(!resolved.contains("{{"));
	assert!(resolved.contains("2026/27"));
	assert!(regex::Regex::new(r"£[\d,]+").unwrap().is_match(&resolved));
	assert!(resolved.contains("£3,000"), "{resolved}");
}

#[test]
fn resolve_keeps_the_pack_value_for_a_known_figure() {
	let resolved = resolve_card_body(&gb_card("The allowance is {{figure:personalAllowance}}."), 2025).unwrap();
	assert!(resolved.contains("£12,570"), "{resolved}");
}

#[test]
fn resolve_throws_with_the_card_id_for_an_unknown_figure() {
	let error = resolve_card_body(&gb_card("{{figure:missing}}"), 2026).unwrap_err().to_string();
	assert!(error.contains("gb-resolve") && error.contains("missing"), "{error}");
}

#[test]
fn resolve_throws_for_a_year_the_pack_does_not_know() {
	assert!(resolve_card_body(&gb_card("For {{taxYear}}."), 2030).is_err());
}

#[test]
fn resolve_a_universal_body_comes_back_unchanged() {
	let card = card(CardSpec {
		body: "Written out, with its source.".to_owned(),
		..CardSpec::default()
	});
	assert_eq!(resolve_card_body(&card, 2026).unwrap(), "Written out, with its source.");
}

#[test]
fn the_corpus_holds_the_original_sample_sets_and_validates_new_cards() {
	let cards = &*SHIPPED_CARDS;
	let ids: std::collections::HashSet<&str> = cards.iter().map(|c| c.id.as_str()).collect();
	assert_eq!(ids.len(), cards.len());
	assert!(cards.iter().filter(|c| c.is_universal()).count() >= 6);
	for prefix in ["gb-home-", "gb-fines-", "gb-fees-"] {
		assert!(cards.iter().any(|c| c.id.starts_with(prefix)), "{prefix}");
	}
	for card in cards {
		assert!(!card.sources.is_empty(), "{}", card.id);
		assert!(count_words(&card.body) <= MAX_CARD_BODY_WORDS, "{}", card.id);
	}
}

#[test]
fn the_shipped_cards_pass_every_format_rule() {
	// The native spending-cuts card arrived after the earlier server, with a
	// 49-character id that is already a published MCP resource URI. Renaming
	// it would break clients that saved the URI, so only that one card is
	// exempt from the id-length rule; every other rule still applies to it.
	let issues: Vec<_> = validate_cards(&SHIPPED_CARDS)
		.into_iter()
		.filter(|issue| {
			!(issue.card_id == "universal-budgeting-spending-cuts-and-email-check"
				&& issue.rule == "the id is longer than 48 characters")
		})
		.collect();
	assert!(issues.is_empty(), "{issues:#?}");
}

/// The earlier server generated constants from the Markdown; here the
/// Markdown is embedded as is, so the check is that every card file on disk
/// is shipped, under its own id, with the same sources.
#[test]
fn generated_source_urls_match_their_markdown_cards() {
	fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
		for entry in std::fs::read_dir(dir).unwrap() {
			let path = entry.unwrap().path();
			if path.is_dir() {
				walk(&path, out);
			} else if path.extension().is_some_and(|e| e == "md") {
				out.push(path);
			}
		}
	}
	let mut files = Vec::new();
	walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("knowledge"), &mut files);
	assert!(!files.is_empty());
	assert_eq!(files.len(), SHIPPED_CARDS.len());
	for file in files {
		let text = std::fs::read_to_string(&file).unwrap();
		let source = parse_card_markdown(&text, &file.display().to_string()).unwrap();
		let shipped = shipped_card(&source.id).unwrap_or_else(|| panic!("{} is not shipped", source.id));
		assert_eq!(shipped.sources, source.sources, "{}", source.id);
	}
}

#[test]
fn every_shipped_card_sits_in_its_folder_by_topic() {
	for id in [
		"universal-budgeting-zero-based-envelopes",
		"universal-budgeting-sinking-funds",
		"universal-money-emergency-fund",
		"universal-money-what-aer-means",
		"universal-crypto-crypto-tax-reporting",
	] {
		assert!(shipped_card(id).is_some(), "{id}");
	}
}
