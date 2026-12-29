//! The `guidance` block that travels with every tax, knowledge and summary
//! tool result.
//!
//! The block carries the regulatory perimeter, the disclaimer key, the
//! signpost targets and the jurisdiction state, so MCP clients and
//! bring-your-own providers receive the guardrails even without the system
//! prompt.

use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::jurisdiction::Jurisdiction;

/// What a reader does first while nobody has said where a budget pays tax.
pub const ASK_TAX_COUNTRY: &str = "Nobody has said where this budget pays tax. Ask which country or countries before naming any country's tax rule, rate, date, form or authority. The budget's owner answers it under Taxes in the app.";

/// What a reader is told when a budget has no tax category codes yet.
pub const NO_TAX_PROFILE: &str = "This budget has no tax profile yet, so it has no tax category codes. A tax profile is set up in OpenBudget, under Taxes. Until then no code can be used.";

/// The guidance block for an entity whose main tax country is
/// `country_code`, empty while nobody has said: the block then says to ask.
///
/// `maturity` overrides the pack's own maturity (`reviewed` reads `full`);
/// `rules_version` is added only when given.
#[must_use]
pub fn block(country_code: &str, rules_version: Option<&str>, maturity: Option<&str>, cross_border: bool) -> Value {
	let pack = Jurisdiction::from_country_code(country_code);
	let perimeter = pack.map(Jurisdiction::perimeter);
	let pack_maturity = maturity.or_else(|| pack.map(Jurisdiction::maturity));
	let state = match pack {
		None => "universal",
		Some(_) if pack_maturity == Some("reviewed") => "full",
		Some(_) => "preview",
	};
	let mut signposts = Vec::new();
	let mut reserved = Vec::new();
	if let Some(perimeter) = perimeter {
		signposts.push(perimeter.professional.to_owned());
		signposts.extend(perimeter.signpost_only_topics().map(|t| t.title.to_owned()));
		reserved.extend(perimeter.reserved_topics.iter().map(|t| t.id.to_owned()));
	}
	let mut out = Map::new();
	out.insert("disclaimerKey".into(), json!(perimeter.map(|p| p.disclaimer_key)));
	out.insert("scopeStatement".into(), json!(perimeter.map(|p| p.scope_statement)));
	out.insert("professional".into(), json!(perimeter.map(|p| p.professional)));
	out.insert("signposts".into(), json!(signposts));
	out.insert("reservedTopics".into(), json!(reserved));
	out.insert("jurisdictionState".into(), json!(state));
	out.insert("crossBorder".into(), json!(cross_border));
	if let Some(version) = rules_version {
		out.insert("rulesVersion".into(), json!(version));
	}
	if country_code.is_empty() {
		out.insert("askFirst".into(), json!(ASK_TAX_COUNTRY));
	}
	Value::Object(out)
}

/// The rule-set version of the country's pack for `year`, or `None` when
/// no pack serves the country or the pack has no rules for that year.
#[must_use]
pub fn rules_version_for(country_code: &str, year: i32) -> Option<String> {
	Jurisdiction::from_country_code(country_code)?.rules_version(year)
}

#[cfg(test)]
mod tests {
	use super::*;

	// Ported from the earlier server's guidance_block_test.

	#[test]
	fn pack_country_with_reviewed_maturity_is_full() {
		let block = block("GB", None, Some("reviewed"), false);
		assert_eq!(block["jurisdictionState"], "full");
		assert!(!block["disclaimerKey"].is_null());
		assert!(!block["scopeStatement"].is_null());
		assert!(block.get("scopeSentence").is_none());
		assert!(block.get("state").is_none());
		assert!(block.get("signpostTo").is_none());
	}

	#[test]
	fn pack_country_with_preview_maturity_is_preview() {
		assert_eq!(block("GB", None, Some("preview"), false)["jurisdictionState"], "preview");
	}

	#[test]
	fn no_tax_country_yet_says_to_ask_first() {
		let block = block("", None, None, false);
		assert_eq!(block["jurisdictionState"], "universal");
		assert_eq!(block["askFirst"], ASK_TAX_COUNTRY);
		assert!(block["disclaimerKey"].is_null());
	}

	#[test]
	fn non_pack_country_is_universal_with_null_perimeter_fields() {
		let block = block("KE", None, None, false);
		assert!(block.get("askFirst").is_none());
		assert_eq!(block["jurisdictionState"], "universal");
		assert!(block["disclaimerKey"].is_null());
		assert!(block["scopeStatement"].is_null());
		assert!(block["professional"].is_null());
		assert_eq!(block["signposts"], json!([]));
		assert_eq!(block["reservedTopics"], json!([]));
		assert_eq!(block["crossBorder"], false);
	}
}
