//! The Money guide's instructions.
//!
//! A model call starts with two system messages: [`STATIC_RULES`], identical
//! for every user and entity so the provider's prompt cache is shared, and
//! then the [`brief`], generated per entity. Nothing here identifies the
//! user: the brief carries no entity name, no account and no identifier,
//! and only the conversation and tool results leave the server besides it.

use chrono::DateTime;
use chrono::Utc;
use openbudget_db::Entity;
use openbudget_db::TaxCountry;
use serde_json::Value;
use serde_json::json;

use super::guidance;
use super::jurisdiction::Coverage;
use super::jurisdiction::EntityShape;
use super::jurisdiction::Jurisdiction;
use super::jurisdiction::Period;
use super::jurisdiction::TaxSection;
use super::jurisdiction::{self};
use super::knowledge::KnowledgeCard;
use super::knowledge::KnowledgeIndex;
use super::knowledge::SHIPPED_INDEX;
use crate::api::codec::ApiError;

/// The rules every guide turn starts with, byte for byte as the earlier
/// server sent them. The guardrails come from the `tax-planning-guardrails`
/// skill: wording, the never-suggest list, the perimeter, signpost triggers
/// and user approval. The brief carries everything that varies.
pub const STATIC_RULES: &str = include_str!("data/static_rules.txt");

/// What the brief needs besides the entity: the tax profile's two answers
/// (`None` reads "not recorded", so the model asks).
#[derive(Clone, Copy, Debug, Default)]
pub struct ProfileAnswers {
	pub tax_resident: Option<bool>,
	pub us_person: Option<bool>,
}

/// The entity brief at `now`: country, kind, currency and tax year, the
/// jurisdiction state per section, the perimeter and professional, and the
/// knowledge cards the model may read by id.
///
/// # Errors
///
/// `TaxRulesUnavailableException` when the entity's pack has no rules for
/// the year `now` falls in.
pub fn brief(
	entity: &EntityShape<'_>,
	base_currency: &str,
	now: DateTime<Utc>,
	profile: ProfileAnswers,
	index: Option<&KnowledgeIndex>,
) -> Result<String, ApiError> {
	let country = entity.country_code.to_uppercase();
	let pack = Jurisdiction::from_country_code(&country);
	let period = jurisdiction::current_period(entity, now)?;
	let rules_version = guidance::rules_version_for(&country, period.start_year);
	let block = guidance::block(&country, rules_version.as_deref(), None, false);
	let index = index.unwrap_or(&SHIPPED_INDEX);
	let cards = index.cards_for(Some(&country), Some(period.start_year), Some(entity.kind));
	let country_cards: Vec<&KnowledgeCard> = cards.iter().copied().filter(|c| c.country_code == country).collect();
	let universal_cards: Vec<&KnowledgeCard> = cards.iter().copied().filter(|c| c.is_universal()).collect();
	let reserved = pack.map(|p| {
		p.perimeter()
			.signpost_only_topics()
			.map(|t| t.title)
			.collect::<Vec<_>>()
			.join("; ")
	});
	if country.is_empty() {
		return Ok(brief_without_country(entity, base_currency, &period, &universal_cards));
	}
	let mut lines = vec![
		format!(
			"Entity: {} in {country}, base currency {base_currency}, time zone {}.",
			kind_label(entity.kind),
			entity.time_zone
		),
		tax_year_line(&period),
		jurisdiction_line(&block, &country),
		sections_line(pack),
		format!(
			"Profile: tax resident of {country} {}; US person {}.",
			recorded(profile.tax_resident),
			recorded(profile.us_person)
		),
		match reserved {
			None => format!(
				"Perimeter: general guidance only. Any published tax rule for {country} needs a primary source in a retrieved card or this brief."
			),
			Some(reserved) => {
				format!("Perimeter: tax illustration. Reserved, so explain in general and signpost: {reserved}.")
			}
		},
		format!(
			"Signpost to: {}.",
			block["professional"].as_str().unwrap_or("a qualified local tax professional")
		),
		format!("Disclaimer key: {}.", block["disclaimerKey"].as_str().unwrap_or("none")),
	];
	lines.extend(indirect_tax_lines(&country, now));
	lines.extend(card_lines(&format!("Cards for {country}"), &country_cards));
	lines.extend(card_lines("Universal cards", &universal_cards));
	Ok(lines.join("\n"))
}

/// The brief while nobody has said where the budget pays tax. It names no
/// country, not even the one the budget was set up in: that may be a guess.
fn brief_without_country(
	entity: &EntityShape<'_>,
	base_currency: &str,
	period: &Period,
	universal_cards: &[&KnowledgeCard],
) -> String {
	let mut lines = vec![
		format!(
			"Entity: {}, base currency {base_currency}, time zone {}.",
			kind_label(entity.kind),
			entity.time_zone
		),
		format!("Tax country: not said yet. {}", guidance::ASK_TAX_COUNTRY),
		format!(
			"Financial year now: {}, {} to {}. It is the budget's own year, not a tax year.",
			period.label,
			period.start.format("%Y-%m-%d"),
			period.last_day.format("%Y-%m-%d")
		),
		"Jurisdiction: universal, no country.".to_owned(),
		sections_line(None),
		"Profile: tax residence not recorded; US person not recorded.".to_owned(),
		"Perimeter: general guidance only. Explain no country's tax rules until the tax country is known.".to_owned(),
		"Signpost to: a qualified local tax professional.".to_owned(),
		"Disclaimer key: none.".to_owned(),
	];
	lines.extend(card_lines("Universal cards", universal_cards));
	lines.join("\n")
}

/// The brief's line for the other countries the budget pays tax in, or
/// `None` when there are none.
#[must_use]
pub fn other_countries_line(entity: &Entity, others: &[TaxCountry]) -> Option<String> {
	if others.is_empty() {
		return None;
	}
	let named = others
		.iter()
		.map(|row| {
			let basis = match row.basis.as_deref() {
				Some("resident") => " (resident)",
				Some("liable") => " (liable without being resident)",
				_ => "",
			};
			format!("{}{basis}", row.country_code)
		})
		.collect::<Vec<_>>()
		.join(", ");
	Some(format!(
		"Also pays tax in: {named}. The app works out {} only. Never present its figures as the person's whole tax, never add figures from two countries, and signpost to a professional for how the countries treat the same income.",
		entity.country_code
	))
}

/// The system messages that open every model call: the static rules, then
/// the brief, so the longest prefix is shared and cached.
#[must_use]
pub fn system_messages(brief: &str) -> Vec<Value> {
	vec![
		json!({"role": "system", "content": STATIC_RULES}),
		json!({"role": "system", "content": brief}),
	]
}

fn kind_label(kind: &str) -> &'static str {
	match kind {
		"sole_trader" | "soleTrader" => "sole trader",
		"company" => "company",
		_ => "individual",
	}
}

fn recorded(answer: Option<bool>) -> &'static str {
	match answer {
		Some(true) => "yes",
		Some(false) => "no",
		None => "not recorded",
	}
}

fn tax_year_line(period: &Period) -> String {
	format!(
		"Tax year now: {}, {} to {}.",
		period.label,
		period.start.format("%Y-%m-%d"),
		period.last_day.format("%Y-%m-%d")
	)
}

fn jurisdiction_line(block: &Value, country: &str) -> String {
	let state = block["jurisdictionState"].as_str().unwrap_or("universal");
	if state == "universal" {
		return format!("Jurisdiction: universal, no rule pack for {country}.");
	}
	match block.get("rulesVersion").and_then(Value::as_str) {
		Some(rules) => format!("Jurisdiction: {state}, rules {rules}."),
		None => format!("Jurisdiction: {state}."),
	}
}

/// `full` only for a reviewed pack's full section, `preview` for a preview
/// pack or a partial section, `universal` when the pack does not compute
/// the section.
fn sections_line(pack: Option<Jurisdiction>) -> String {
	let Some(pack) = pack else {
		return "Sections: every section universal.".to_owned();
	};
	let states: Vec<String> = TaxSection::ALL
		.iter()
		.map(|section| {
			let state = match pack.coverage(*section) {
				Coverage::Full if pack.maturity() == "reviewed" => "full",
				Coverage::Full | Coverage::Partial => "preview",
				Coverage::SignpostOnly | Coverage::NotBuilt => "universal",
				Coverage::NotApplicable => "not applicable",
			};
			format!("{} {state}", section.label())
		})
		.collect();
	format!("Sections: {}.", states.join("; "))
}

/// For a country without a pack: the tax authority and the indirect-tax
/// rates in force on the UTC date of `now`, each with its source grade.
fn indirect_tax_lines(country: &str, now: DateTime<Utc>) -> Vec<String> {
	if Jurisdiction::from_country_code(country).is_some() {
		return Vec::new();
	}
	let Some(info) = jurisdiction::country(country) else {
		return Vec::new();
	};
	let today = now.date_naive();
	let mut lines = Vec::new();
	if let Some(authority) = &info.authority {
		lines.push(format!("Tax authority: {authority}."));
	}
	if let Some(tax) = &info.indirect_tax {
		let rates: Vec<String> = tax
			.rates
			.iter()
			.filter(|(_, _, from, to, _)| *from <= today && to.is_none_or(|to| to > today))
			.map(|(label, per_million, _, _, grade)| format!("{label} {} (grade {grade})", percent(*per_million)))
			.collect();
		if !rates.is_empty() {
			let name = tax.local_name.as_deref().unwrap_or(&tax.kind);
			lines.push(format!("Indirect tax now: {name} {}.", rates.join(", ")));
		}
	}
	lines
}

/// A per-million rate as a percentage without trailing zeros: 160000 is
/// `16%`.
fn percent(per_million: i64) -> String {
	let whole = per_million / 10_000;
	let fraction = format!("{:04}", per_million % 10_000);
	let trimmed = fraction.trim_end_matches('0');
	if trimmed.is_empty() {
		format!("{whole}%")
	} else {
		format!("{whole}.{trimmed}%")
	}
}

fn card_lines(heading: &str, cards: &[&KnowledgeCard]) -> Vec<String> {
	if cards.is_empty() {
		return vec![format!("{heading}: none.")];
	}
	let mut lines = vec![format!("{heading} (id: title):")];
	lines.extend(cards.iter().map(|c| format!("- {}: {}", c.id, c.title)));
	lines
}
