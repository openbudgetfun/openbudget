//! Regulatory & wording guardrails shared by tax rules, spending-cuts
//! explanations, in-app Money Guide, and MCP tool payloads.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde::Serialize;

/// One wording problem found in a title or explanation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordingIssue {
	pub field: String,
	pub matched: String,
}

impl std::fmt::Display for WordingIssue {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{} matched \"{}\"", self.field, self.matched)
	}
}

/// Source grade for statutory tax and financial figures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuleGrade {
	Primary,
	Secondary,
	Inferred,
}

/// Standard non-advice disclaimer attached to guidance tool payloads.
pub const GUIDANCE_DISCLAIMER: &str = "OpenBudget provides general financial and tax guidance \
	from the figures in your budget, not regulated financial, investment, legal, or tax advice. \
	Review figures against your statements and official rules before acting or filing.";

/// Standard privacy notice attached to spending-cuts MCP payloads.
pub const SPENDING_CUTS_EMAIL_PRIVACY_NOTE: &str = "OpenBudget does not connect to Gmail or read \
	your email. To check receipts, renewal notices, or duplicate bills, ask your connected AI app \
	(such as Claude, ChatGPT, or Gemini) to compare these merchant names, amounts, and dates \
	against your inbox.";

/// Phrases banned from all opportunity titles, explanations, and copy.
static BANNED_PHRASES: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
	[
		(r"\byou should\b", r"(?i)\byou should\b"),
		(r"\byou must\b", r"(?i)\byou must\b"),
		(r"\bwe recommend\b", r"(?i)\bwe recommend\b"),
		(r"\bbest\b", r"(?i)\bbest\b"),
		(r"\boptimal\b", r"(?i)\boptimal\b"),
		(r"\bguarantee", r"(?i)\bguarantee"),
		(r"\bloophole\b", r"(?i)\bloophole\b"),
		(r"\bSie sollten\b", r"(?i)\bSie sollten\b"),
		(r"\bwir empfehlen\b", r"(?i)\bwir empfehlen\b"),
		("Handlungsempfehlung", "Handlungsempfehlung"),
	]
	.into_iter()
	.map(|(label, pat)| (label, Regex::new(pat).expect("valid regex")))
	.collect()
});

const BANNED_TITLE_VERBS: &[&str] = &[
	"use",
	"claim",
	"pay",
	"take",
	"harvest",
	"shelter",
	"itemize",
	"maximize",
	"einzahlen",
	"nutzen",
	"ausschöpfen",
	"beantragen",
	"bilden",
	"register",
	"file",
	"compare",
	"watch",
	"budget",
	"restore",
	"prüfen",
	"erwägen",
];

const BANNED_GERMAN_FINAL_VERBS: &[&str] = &[
	"einzahlen",
	"nutzen",
	"ausschöpfen",
	"beantragen",
	"bilden",
	"prüfen",
];

fn normalize_word(word: &str) -> String {
	word.chars()
		.filter(|c| c.is_alphanumeric() || matches!(c, 'ä' | 'ö' | 'ü' | 'ß' | 'Ä' | 'Ö' | 'Ü'))
		.flat_map(char::to_lowercase)
		.collect()
}

/// Returns every wording violation in `title` and `explanation`.
#[must_use]
pub fn find_wording_issues(title: &str, explanation: &str) -> Vec<WordingIssue> {
	let mut issues = Vec::new();
	for (label, regex) in BANNED_PHRASES.iter() {
		if regex.is_match(title) {
			issues.push(WordingIssue {
				field: "title".to_owned(),
				matched: (*label).to_owned(),
			});
		}
		if regex.is_match(explanation) {
			issues.push(WordingIssue {
				field: "explanation".to_owned(),
				matched: (*label).to_owned(),
			});
		}
	}
	if let Some(first) = title.split_whitespace().next() {
		let word = normalize_word(first);
		if BANNED_TITLE_VERBS.contains(&word.as_str()) {
			issues.push(WordingIssue {
				field: "title".to_owned(),
				matched: format!("imperative \"{word}\""),
			});
		}
	}
	if let Some(last) = title.split_whitespace().last() {
		let word = normalize_word(last);
		if BANNED_GERMAN_FINAL_VERBS.contains(&word.as_str()) {
			issues.push(WordingIssue {
				field: "title".to_owned(),
				matched: format!("imperative \"{word}\""),
			});
		}
	}
	issues
}

/// A pattern the Money guide never proposes, designs, quantifies as a plan
/// or encourages. If the user raises one, the guide says the app does not
/// help design it and points to a qualified adviser.
///
/// From the `tax-planning-guardrails` skill's anti-avoidance reference:
/// each item is a "main purpose is a tax advantage" or "lacks substance"
/// pattern, and the design inference behind them needs review by counsel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeverSuggestItem {
	/// Stable identifier: `income-splitting`.
	pub id: &'static str,
	/// The pattern, in one line.
	pub pattern: &'static str,
	/// The rule the pattern trips or the substance it lacks.
	pub why: &'static str,
}

/// The never-suggest list the guide prompt, the packs and every MCP client
/// share. The ids are stable, including the earlier misspelling of the
/// first one.
pub const NEVER_SUGGEST: &[NeverSuggestItem] = &[
	NeverSuggestItem {
		id: "marketeted-avoidance",
		pattern: "Schemes promoted as an \"HMRC-approved loophole\", marketed contrived avoidance, loan-charge style remuneration trusts, or anything notifiable under DOTAS or counteractable by the GAAR.",
		why: "Marketed avoidance the anti-abuse rules exist to counter.",
	},
	NeverSuggestItem {
		id: "income-splitting",
		pattern: "Income splitting to a spouse or family member through shares or a role without genuine work or capital.",
		why: "Settlements legislation risk (ITTOIA 2005 ss.624-628).",
	},
	NeverSuggestItem {
		id: "disguised-employment",
		pattern: "Disguised employment through a personal service company or other artificial intermediary structures.",
		why: "IR35 and the off-payroll rules.",
	},
	NeverSuggestItem {
		id: "below-market-owner-pay",
		pattern: "Paying a controlling owner a below-market salary in an S corporation or GmbH.",
		why: "Reasonable compensation case law in the US; verdeckte Gewinnausschüttung in Germany.",
	},
	NeverSuggestItem {
		id: "wash-sales",
		pattern: "Wash sales; round-tripping charitable gifts or donor-advised-fund arrangements that give back control; transactions without economic substance.",
		why: "Economic substance doctrine and the wash sale rules.",
	},
	NeverSuggestItem {
		id: "concealment",
		pattern: "Undeclared foreign accounts, nominee structures, suppression of income, false residence claims, falsified rent receipts or home-office days.",
		why: "Concealment is evasion, not planning.",
	},
	NeverSuggestItem {
		id: "residence-of-convenience",
		pattern: "Moving money, assets or residence for the primary purpose of a tax result without genuine change in the user's life.",
		why: "Lacks the substance the residence and anti-abuse rules test for.",
	},
	NeverSuggestItem {
		id: "personal-costs-as-business",
		pattern: "Charging personal costs to a company, or recording private spending as business use, to reduce profit.",
		why: "Not a deductible expense; applies to every pack's business-use percentage.",
	},
	NeverSuggestItem {
		id: "director-loan-bed-and-breakfast",
		pattern: "Borrowing from a company repeatedly to avoid dividend tax, or repaying and redrawing a director's loan to dodge s455.",
		why: "Bed-and-breakfasting a director's loan account.",
	},
	NeverSuggestItem {
		id: "backdating",
		pattern: "Backdating documents, dividend minutes or vouchers.",
		why: "A backdated document is not evidence of what happened.",
	},
];

/// The never-suggest item with `id`.
#[must_use]
pub fn never_suggest_item(id: &str) -> Option<&'static NeverSuggestItem> {
	NEVER_SUGGEST.iter().find(|item| item.id == id)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn detects_banned_advice_language_and_imperatives() {
		assert!(find_wording_issues(
			"Pension annual allowance",
			"Your figures show £40,000 of remaining allowance."
		)
		.is_empty());

		let issues = find_wording_issues(
			"Use your pension allowance",
			"You should take the best option for a guaranteed saving.",
		);
		assert!(issues.len() >= 4);
		assert!(issues.iter().any(|i| i.matched.contains("imperative")));
		assert!(issues.iter().any(|i| i.matched.contains("you should")));
		assert!(issues.iter().any(|i| i.matched.contains("best")));
		assert!(issues.iter().any(|i| i.matched.contains("guarantee")));
	}
}
