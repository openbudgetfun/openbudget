//! Ported from the earlier server's money_guide_prompt_test. The five
//! golden briefs are the earlier server's text fixtures, byte for byte.

use chrono::DateTime;
use chrono::NaiveDate;
use chrono::TimeZone;
use chrono::Utc;
use openbudget_core::guidance::NEVER_SUGGEST;

use crate::api::guide::context::estimate_tokens;
use crate::api::guide::jurisdiction::EntityShape;
use crate::api::guide::knowledge::*;
use crate::api::guide::prompt::*;

/// The one card the native corpus added after the goldens were recorded:
/// the spending-cuts card that keeps email on the user's side.
const NATIVE_CARD: &str = "universal-budgeting-spending-cuts-and-email-check";

fn now() -> DateTime<Utc> {
	Utc.with_ymd_and_hms(2026, 11, 14, 0, 0, 0).unwrap()
}

struct Fixture {
	name: &'static str,
	shape: EntityShape<'static>,
	currency: &'static str,
	golden: &'static str,
}

fn shape(kind: &'static str, country: &'static str, tz: &'static str, end: (u32, u32)) -> EntityShape<'static> {
	EntityShape {
		kind,
		country_code: country,
		time_zone: tz,
		fiscal_year_end_month: end.0,
		fiscal_year_end_day: end.1,
	}
}

fn fixtures() -> Vec<Fixture> {
	vec![
		Fixture {
			name: "gb",
			shape: shape("soleTrader", "GB", "Europe/London", (4, 5)),
			currency: "GBP",
			golden: include_str!("goldens/gb.txt"),
		},
		Fixture {
			name: "us",
			shape: shape("individual", "US", "America/New_York", (12, 31)),
			currency: "USD",
			golden: include_str!("goldens/us.txt"),
		},
		Fixture {
			name: "de",
			shape: shape("company", "DE", "Europe/Berlin", (12, 31)),
			currency: "EUR",
			golden: include_str!("goldens/de.txt"),
		},
		Fixture {
			name: "ng",
			shape: shape("individual", "NG", "Africa/Lagos", (12, 31)),
			currency: "NGN",
			golden: include_str!("goldens/ng.txt"),
		},
		Fixture {
			name: "ke",
			shape: shape("individual", "KE", "Africa/Nairobi", (12, 31)),
			currency: "KES",
			golden: include_str!("goldens/ke.txt"),
		},
	]
}

fn brief_of(fixture: &Fixture, profile: ProfileAnswers) -> String {
	brief(&fixture.shape, fixture.currency, now(), profile, None).unwrap()
}

fn plain(name: &str) -> String {
	let fixture = fixtures().into_iter().find(|f| f.name == name).unwrap();
	brief_of(&fixture, ProfileAnswers::default())
}

/// The index the goldens were recorded against: the shipped cards without
/// the one the native corpus added since.
fn recorded_index() -> KnowledgeIndex {
	KnowledgeIndex::new(SHIPPED_CARDS.iter().filter(|c| c.id != NATIVE_CARD).cloned().collect())
}

#[test]
fn every_brief_matches_its_golden_snapshot() {
	let index = recorded_index();
	for fixture in fixtures() {
		let brief = brief(&fixture.shape, fixture.currency, now(), ProfileAnswers::default(), Some(&index)).unwrap();
		assert_eq!(brief, fixture.golden.trim_end(), "the {} brief changed", fixture.name);
	}
}

/// The shipped corpus adds exactly one universal line to every golden.
#[test]
fn the_shipped_brief_is_the_golden_plus_the_spending_cuts_card() {
	let title = &shipped_card(NATIVE_CARD).unwrap().title;
	for fixture in fixtures() {
		let shipped = brief_of(&fixture, ProfileAnswers::default());
		let without: Vec<&str> = shipped.lines().filter(|l| !l.starts_with(&format!("- {NATIVE_CARD}: "))).collect();
		assert_eq!(without.join("\n"), fixture.golden.trim_end(), "{}", fixture.name);
		assert!(shipped.contains(&format!("- {NATIVE_CARD}: {title}")), "{}", fixture.name);
	}
}

#[test]
fn static_rules_are_byte_identical_for_every_entity_and_come_first() {
	let messages: Vec<_> = fixtures().iter().map(|f| system_messages(&brief_of(f, ProfileAnswers::default()))).collect();
	for system in &messages {
		assert_eq!(system.len(), 2);
		assert_eq!(system[0]["content"], STATIC_RULES);
		assert_eq!(system[0]["role"], "system");
		assert_eq!(system[1]["role"], "system");
	}
	let briefs: std::collections::HashSet<String> = messages.iter().map(|m| m[1]["content"].to_string()).collect();
	assert_eq!(briefs.len(), messages.len());
}

#[test]
fn static_rules_keep_the_guidance_framing_and_never_name_an_adviser() {
	assert!(STATIC_RULES.contains("guidance, not regulated financial, tax"));
	assert!(STATIC_RULES.contains("Do not call yourself an adviser"));
	let lower = STATIC_RULES.to_lowercase();
	assert!(!lower.contains("financial advisor"));
	assert!(!lower.contains("financial adviser"));
	assert!(!STATIC_RULES.contains("assistant"));
	assert!(STATIC_RULES.contains("[^key]"));
	assert!(STATIC_RULES.contains("announced, not yet law"));
	assert!(STATIC_RULES.contains("Never claim a change was made"));
}

fn collapsed_rules() -> String {
	STATIC_RULES.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn static_rules_name_every_item_of_the_never_suggest_list() {
	let keywords = [
		("marketeted-avoidance", "avoidance schemes"),
		("income-splitting", "income splitting"),
		("disguised-employment", "disguised employment"),
		("below-market-owner-pay", "below-market pay"),
		("wash-sales", "wash sales"),
		("concealment", "hiding income"),
		("residence-of-convenience", "only for a tax result"),
		("personal-costs-as-business", "personal costs recorded as business"),
		("director-loan-bed-and-breakfast", "repeated company loans"),
		("backdating", "backdated records"),
	];
	let listed: std::collections::BTreeSet<&str> = NEVER_SUGGEST.iter().map(|i| i.id).collect();
	let expected: std::collections::BTreeSet<&str> = keywords.iter().map(|(id, _)| *id).collect();
	assert_eq!(listed, expected, "A never-suggest item changed; update the prompt and this map.");
	let rules = collapsed_rules();
	for (id, keyword) in keywords {
		assert!(rules.contains(keyword), "No short form of {id}");
	}
}

#[test]
fn static_rules_state_the_product_allocation_and_people_like_them_bans() {
	let rules = collapsed_rules();
	assert!(rules.contains("Never pick, rank or name products"));
	assert!(rules.contains("allocation, trade timing"));
	assert!(rules.contains("what people like them usually do"));
	assert!(rules.contains("tax resident and whether they are a US person"));
}

#[test]
fn static_rules_fit_the_2500_token_budget() {
	assert!(estimate_tokens(STATIC_RULES) <= 2500);
}

#[test]
fn every_brief_stays_under_2000_estimated_tokens() {
	for fixture in fixtures() {
		let tokens = estimate_tokens(&brief_of(&fixture, ProfileAnswers::default()));
		assert!(tokens < 2000, "{} brief: {tokens} tokens", fixture.name);
	}
}

#[test]
fn estimate_tokens_is_characters_divided_by_four_rounded_up() {
	assert_eq!(estimate_tokens(""), 0);
	assert_eq!(estimate_tokens("abcd"), 1);
	assert_eq!(estimate_tokens("abcde"), 2);
}

/// The brief takes no name and no id at all, so none can leak; the check
/// keeps that true if someone widens the input.
#[test]
fn no_brief_carries_the_entity_name_or_any_identifier() {
	let secrets = [
		"Zebediah Quillfeather & Sons",
		"Zebediah",
		"Quillfeather",
		"7f3c9a2e-5b1d-4e8a-9c6f-0d2b4a6e8c10",
		"a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d",
		"c0ffee00-1234-4abc-9def-aabbccddeeff",
	];
	for fixture in fixtures() {
		let brief = brief_of(&fixture, ProfileAnswers::default()).to_lowercase();
		for secret in secrets {
			assert!(!brief.contains(&secret.to_lowercase()), "the {} brief leaks {secret}", fixture.name);
		}
	}
}

#[tokio::test]
async fn two_entities_that_differ_only_by_name_and_ids_get_one_brief() {
	let state = super::support::state().await;
	let owner = super::support::user(&state, "brief-a@openbudget.test").await;
	let other = super::support::user(&state, "brief-b@openbudget.test").await;
	let a = super::support::entity_row(&state, owner, "Zebediah Quillfeather & Sons", "soleTrader", "GB").await;
	let b = super::support::entity_row(&state, other, "A different name entirely", "soleTrader", "GB").await;
	assert_ne!(a.id, b.id);
	let brief_a = brief(&EntityShape::from(&a), &a.base_currency_code, now(), ProfileAnswers::default(), None).unwrap();
	let brief_b = brief(&EntityShape::from(&b), &b.base_currency_code, now(), ProfileAnswers::default(), None).unwrap();
	assert_eq!(brief_a, brief_b);
	assert!(!brief_a.contains("Zebediah"));
}

#[test]
fn a_preview_pack_reports_preview_with_its_rules_version() {
	let brief = plain("gb");
	assert!(brief.contains("Jurisdiction: preview, rules "));
	assert!(brief.contains("personal income tax preview"));
	assert!(brief.contains("company tax preview"));
	assert!(brief.contains("digital assets universal"));
	assert!(brief.contains("payroll universal"));
	assert!(!brief.contains(" full"));
}

#[test]
fn a_section_that_does_not_exist_for_the_country_is_not_applicable() {
	assert!(plain("us").contains("VAT or sales tax not applicable"));
}

#[test]
fn a_country_with_no_pack_is_universal_in_every_section() {
	let brief = plain("ke");
	assert!(brief.contains("Jurisdiction: universal, no rule pack for KE."));
	assert!(brief.contains("Sections: every section universal."));
	assert!(brief.contains("Disclaimer key: none."));
	assert!(brief.contains("Signpost to: a qualified local tax professional."));
	assert!(brief.contains("Perimeter: general guidance only."));
}

#[test]
fn a_universal_country_states_only_its_indirect_tax_graded() {
	let brief = plain("ke");
	assert!(brief.contains("Tax authority: Kenya Revenue Authority (KRA)."));
	assert!(brief.contains("Indirect tax now: VAT standard 16% (grade secondary)."));
	assert!(!brief.contains("14%"));
	assert!(!brief.contains("petroleum"));
}

#[test]
fn a_pack_country_names_its_perimeter_professional_and_disclaimer() {
	let brief = plain("gb");
	assert!(brief.contains("Perimeter: tax illustration."));
	assert!(brief.contains("Personal recommendations on investments"));
	assert!(brief.contains("Signpost to: an authorised financial adviser or MoneyHelper."));
	assert!(brief.contains("Disclaimer key: gb."));
	assert!(plain("de").contains("Disclaimer key: de."));
	assert!(plain("de").contains("Signpost to: ein Steuerberater"));
}

#[test]
fn the_gb_tax_year_starts_on_6_april() {
	assert!(plain("gb").contains("Tax year now: 2026/27, 2026-04-06 to 2027-04-05."));
	let gb = &fixtures()[0];
	let before = brief(
		&gb.shape,
		gb.currency,
		Utc.with_ymd_and_hms(2026, 4, 5, 12, 0, 0).unwrap(),
		ProfileAnswers::default(),
		None,
	)
	.unwrap();
	assert!(before.contains("Tax year now: 2025/26, 2025-04-06 to 2026-04-05."));
}

#[test]
fn a_calendar_year_country_shows_its_calendar_year() {
	assert!(plain("ke").contains("Tax year now: 2026, 2026-01-01 to 2026-12-31."));
}

#[test]
fn the_profile_answers_show_as_yes_no_or_not_recorded() {
	let gb = &fixtures()[0];
	let with = |tax_resident, us_person| {
		brief_of(
			gb,
			ProfileAnswers {
				tax_resident,
				us_person,
			},
		)
	};
	assert!(with(None, None).contains("Profile: tax resident of GB not recorded; US person not recorded."));
	assert!(with(Some(true), Some(true)).contains("Profile: tax resident of GB yes; US person yes."));
	assert!(with(Some(false), Some(false)).contains("Profile: tax resident of GB no; US person no."));
	assert!(with(Some(false), Some(true)).contains("Profile: tax resident of GB no; US person yes."));
}

fn index_card(id: &str, country: &str, title: &str, years: &[i32], kinds: &[&str]) -> KnowledgeCard {
	KnowledgeCard {
		id: id.to_owned(),
		country_code: country.to_owned(),
		title: title.to_owned(),
		topics: vec!["tax".to_owned()],
		entity_kinds: kinds.iter().map(|k| (*k).to_owned()).collect(),
		tax_years: years.to_vec(),
		grade: Grade::Primary,
		verified_on: NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(),
		recheck_by: NaiveDate::from_ymd_opt(2027, 4, 1).unwrap(),
		perimeter: KnowledgePerimeter::TaxIllustration,
		needs_evidence: false,
		announced: false,
		keywords: Vec::new(),
		sources: Vec::new(),
		skill: None,
		body: "Body.".to_owned(),
	}
}

#[test]
fn the_card_index_lists_the_entity_country_and_universal_cards_for_the_year_and_kind() {
	let index = KnowledgeIndex::new(vec![
		index_card("gb-b", "GB", "Second GB card", &[], &[]),
		index_card("gb-a", "GB", "First GB card", &[2026], &[]),
		index_card("gb-old", "GB", "Old year", &[2025], &[]),
		index_card("gb-company", "GB", "Company only", &[], &["company"]),
		index_card("us-a", "US", "US card", &[], &[]),
		index_card("universal-a", "universal", "Universal card", &[], &[]),
	]);
	let gb = &fixtures()[0];
	let brief = brief(&gb.shape, gb.currency, now(), ProfileAnswers::default(), Some(&index)).unwrap();
	assert!(brief.contains(
		"Cards for GB (id: title):\n- gb-a: First GB card\n- gb-b: Second GB card\nUniversal cards (id: title):\n- universal-a: Universal card"
	));
	for absent in ["gb-old", "gb-company", "us-a"] {
		assert!(!brief.contains(absent), "{absent}");
	}
}

#[test]
fn the_card_index_says_so_when_a_country_has_no_cards() {
	let brief = plain("ke");
	assert!(brief.contains("Cards for KE: none."));
	assert!(brief.contains("Universal cards (id: title):"));
}

#[test]
fn the_card_index_lists_the_shipped_universal_cards() {
	assert!(plain("ke").contains("- universal-budgeting-zero-based-envelopes: "));
}

#[test]
fn no_brief_uses_wording_the_guardrails_forbid() {
	for fixture in fixtures() {
		let brief = brief_of(&fixture, ProfileAnswers::default());
		for (shown, pattern) in FORBIDDEN_CARD_WORDING {
			let re = regex::Regex::new(&format!("(?i){pattern}")).unwrap();
			assert!(!re.is_match(&brief), "brief {} uses {shown}", fixture.name);
		}
	}
}

/// Nobody has said where the budget pays tax: the brief says to ask, and
/// names no country, authority, rate or tax year for the model to lean on.
#[test]
fn a_budget_with_no_tax_country_yet_tells_the_guide_to_ask() {
	for kind in ["individual", "soleTrader", "company"] {
		let brief = brief(
			&shape(kind, "", "Europe/London", (12, 31)),
			"GBP",
			now(),
			ProfileAnswers::default(),
			None,
		)
		.unwrap();
		assert!(brief.contains("Tax country: not said yet."), "{brief}");
		assert!(brief.contains(crate::api::guide::guidance::ASK_TAX_COUNTRY));
		assert!(brief.contains("It is the budget's own year, not a tax year."));
		assert!(brief.contains("Universal cards (id: title):"), "{brief}");
		for named in ["Cards for", "Tax authority", "Indirect tax", "Tax year now", "in GB", "HMRC", "IRS", "rules gb", "tax resident of"] {
			assert!(!brief.contains(named), "{named} in {brief}");
		}
	}
}

/// The brief of a stored budget: silent about the country it was made in
/// until someone says, then the main one, with the others named as saved
/// and not worked out.
#[tokio::test]
async fn the_brief_follows_what_the_person_said_about_tax() {
	let state = super::support::state().await;
	let owner = super::support::user(&state, "countries@customer.example").await;
	let mut entity = super::support::entity_row(&state, owner, "Home", "individual", "US").await;
	entity.tax_country_known = false;
	entity.save(&state.db).await.unwrap();
	let unsaid = crate::api::guide::turn::entity_brief(&state, &entity).await.unwrap();
	assert!(unsaid.contains("Tax country: not said yet."), "{unsaid}");
	assert!(!unsaid.contains("in US") && !unsaid.contains("IRS"), "{unsaid}");

	let both = serde_json::json!([{"countryCode": "GB", "basis": "resident"}, {"countryCode": "US", "basis": "liable"}]);
	crate::api::budget::tax_countries::answer(&state, owner, entity.id, both).await;
	let entity = openbudget_db::Entity::query().filter(|e| e.id.eq(entity.id)).one(&state.db).await.unwrap();
	let said = crate::api::guide::turn::entity_brief(&state, &entity).await.unwrap();
	assert!(said.contains("individual in GB"), "{said}");
	assert!(said.contains("tax resident of GB yes"), "{said}");
	assert!(said.contains("Also pays tax in: US (liable without being resident)."), "{said}");
	assert!(said.contains("never add figures from two countries"), "{said}");
}
