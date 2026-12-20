//! Ported from the earlier server's knowledge_index_test: filters, ranking
//! on the shipped cards, accent folding and the suffix rule.

use std::collections::BTreeSet;

use chrono::NaiveDate;

use crate::api::guide::knowledge::*;

fn card(id: &str, country: &str, keywords: &[&str], kinds: &[&str], years: &[i32], body: &str) -> KnowledgeCard {
	KnowledgeCard {
		id: id.to_owned(),
		country_code: country.to_owned(),
		title: "A test card".to_owned(),
		topics: vec!["test".to_owned()],
		entity_kinds: kinds.iter().map(|k| (*k).to_owned()).collect(),
		tax_years: years.to_vec(),
		grade: Grade::Primary,
		verified_on: NaiveDate::from_ymd_opt(2026, 11, 13).unwrap(),
		recheck_by: NaiveDate::from_ymd_opt(2027, 4, 6).unwrap(),
		perimeter: KnowledgePerimeter::General,
		needs_evidence: false,
		announced: false,
		keywords: keywords.iter().map(|k| (*k).to_owned()).collect(),
		sources: vec![CardSource {
			title: "Test authority".to_owned(),
			url: "https://www.gov.uk/test".to_owned(),
			grade: Grade::Primary,
		}],
		skill: None,
		body: body.to_owned(),
	}
}

const BODY: &str = "A body about taxes.";

fn filter_index() -> KnowledgeIndex {
	KnowledgeIndex::new(vec![
		card("gb-individual", "GB", &["taxes", "trading"], &[], &[], BODY),
		card("us-company", "US", &["taxes", "payroll"], &["company"], &[], BODY),
		card("universal-scoped", UNIVERSAL_COUNTRY_CODE, &["taxes"], &[], &[2026, 2027], BODY),
		card("universal-older", UNIVERSAL_COUNTRY_CODE, &["taxes"], &[], &[2025], BODY),
		card("universal-timeless", UNIVERSAL_COUNTRY_CODE, &["taxes"], &[], &[], BODY),
	])
}

fn ids(hits: &[SearchHit<'_>]) -> BTreeSet<String> {
	hits.iter().map(|h| h.card.id.clone()).collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
	items.iter().map(|s| (*s).to_owned()).collect()
}

fn opts<'a>(country: Option<&'a str>, year: Option<i32>, kind: Option<&'a str>, limit: usize) -> SearchOptions<'a> {
	SearchOptions {
		country,
		tax_year: year,
		entity_kind: kind,
		limit,
		..SearchOptions::default()
	}
}

#[test]
fn the_country_filter_keeps_the_requested_country_and_universal() {
	let index = filter_index();
	let hits = ids(&index.search("taxes", &opts(Some("GB"), None, None, DEFAULT_SEARCH_LIMIT)));
	assert_eq!(hits, set(&["gb-individual", "universal-scoped", "universal-older", "universal-timeless"]));
	assert!(!hits.contains("us-company"));
}

#[test]
fn the_year_filter_keeps_cards_with_no_years_or_the_year() {
	let index = filter_index();
	assert_eq!(
		ids(&index.search("taxes", &opts(None, Some(2026), None, DEFAULT_SEARCH_LIMIT))),
		set(&["gb-individual", "us-company", "universal-scoped", "universal-timeless"])
	);
	assert_eq!(
		ids(&index.search("taxes", &opts(None, Some(2025), None, DEFAULT_SEARCH_LIMIT))),
		set(&["gb-individual", "us-company", "universal-older", "universal-timeless"])
	);
}

#[test]
fn the_kind_filter_keeps_cards_with_no_kinds_or_the_kind() {
	let index = filter_index();
	assert_eq!(
		ids(&index.search("taxes", &opts(None, None, Some("soleTrader"), 10))),
		set(&["gb-individual", "universal-scoped", "universal-older", "universal-timeless"])
	);
	assert_eq!(
		ids(&index.search("taxes", &opts(None, None, Some("company"), 10))),
		set(&["gb-individual", "us-company", "universal-scoped", "universal-older", "universal-timeless"])
	);
}

#[test]
fn the_filters_combine() {
	let index = filter_index();
	assert_eq!(
		ids(&index.search("taxes", &opts(Some("GB"), Some(2026), Some("individual"), 10))),
		set(&["gb-individual", "universal-scoped", "universal-timeless"])
	);
}

#[test]
fn results_are_capped_at_the_limit() {
	let index = filter_index();
	assert_eq!(index.search("taxes", &SearchOptions::default()).len(), DEFAULT_SEARCH_LIMIT);
	assert_eq!(index.search("taxes", &opts(None, None, None, 10)).len(), 5);
	assert_eq!(index.search("taxes", &opts(None, None, None, 1)).len(), 1);
}

fn first_id(query: &str) -> String {
	SHIPPED_INDEX.search(query, &SearchOptions::default())[0].card.id.clone()
}

#[test]
fn a_sinking_fund_query_ranks_the_sinking_funds_card_first() {
	assert_eq!(first_id("sinking fund annual bills spread the cost"), "universal-budgeting-sinking-funds");
}

#[test]
fn an_emergency_savings_query_ranks_the_emergency_fund_card_first() {
	assert_eq!(first_id("emergency savings buffer three months"), "universal-money-emergency-fund");
}

#[test]
fn an_aer_query_ranks_the_aer_card_first() {
	assert_eq!(first_id("AER annual equivalent rate compound interest"), "universal-money-what-aer-means");
}

#[test]
fn a_zero_based_query_ranks_the_envelopes_card_first() {
	assert_eq!(first_id("zero-based envelopes assign income"), "universal-budgeting-zero-based-envelopes");
}

#[test]
fn a_crypto_reporting_query_ranks_the_carf_card_first() {
	assert_eq!(first_id("crypto tax reporting OECD automatic exchange"), "universal-crypto-crypto-tax-reporting");
}

#[test]
fn results_come_back_best_first() {
	let scores: Vec<f64> = SHIPPED_INDEX
		.search("sinking fund annual bills", &SearchOptions::default())
		.iter()
		.map(|h| h.score)
		.collect();
	let mut sorted = scores.clone();
	sorted.sort_by(|a, b| b.total_cmp(a));
	assert_eq!(scores, sorted);
}

#[test]
fn the_year_filter_applies_to_the_shipped_corpus() {
	let query = "crypto tax reporting OECD automatic exchange";
	assert!(ids(&SHIPPED_INDEX.search(query, &opts(None, Some(2026), None, DEFAULT_SEARCH_LIMIT)))
		.contains("universal-crypto-crypto-tax-reporting"));
	assert!(!ids(&SHIPPED_INDEX.search(query, &opts(None, Some(2030), None, DEFAULT_SEARCH_LIMIT)))
		.contains("universal-crypto-crypto-tax-reporting"));
}

#[test]
fn a_query_nothing_in_the_corpus_matches_returns_no_results() {
	for query in ["quantum xylophone zzzblorpf", "   ", ""] {
		assert!(SHIPPED_INDEX.search(query, &SearchOptions::default()).is_empty(), "{query:?}");
	}
}

#[test]
fn a_folded_keyword_matches_an_accented_query() {
	let index = KnowledgeIndex::new(vec![card(
		"de-grundfreibetrag",
		"DE",
		&["Grundfreibetrag", "für Arbeiter"],
		&[],
		&[],
		"Der Grundfreibetrag bleibt gleich.",
	)]);
	assert_eq!(index.search("GRUNDFREIBETRAG", &SearchOptions::default()).len(), 1);
	assert_eq!(index.search("fûr", &SearchOptions::default()).len(), 1);
}

#[test]
fn a_plural_query_matches_a_singular_keyword() {
	let index = KnowledgeIndex::new(vec![
		card("gb-rates", "GB", &["interest rate"], &[], &[], BODY),
		card("universal-budget", UNIVERSAL_COUNTRY_CODE, &["budgeting"], &[], &[], BODY),
	]);
	assert_eq!(ids(&index.search("interest rates", &SearchOptions::default())), set(&["gb-rates"]));
	assert_eq!(ids(&index.search("budgets", &SearchOptions::default())), set(&["universal-budget"]));
}
