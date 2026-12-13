//! Monthly spending-cuts ("Saved from spending") analysis engine.
//!
//! Tracks how much monthly expenditure has been reduced relative to a baseline
//! snapshot, surfaces recurring subscriptions (with price-increase flags),
//! possible duplicate charges, overlapping services, rising categories,
//! frequent habit spend (e.g. coffee shops), enjoy-aware envelope trims, and
//! avoidable fines/fees.
//!
//! **Privacy guarantee:** OpenBudget never connects to Gmail or reads email.
//! Instead, this engine emits clean `email_search_terms` and
//! `suggested_email_queries` so an external email-enabled AI app (Claude,
//! ChatGPT, Gemini) connected over MCP can cross-check receipts, renewal
//! notices, and duplicate bills on the user's side.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use chrono::Duration;
use chrono::NaiveDate;
use regex::Regex;
use serde::Deserialize;
use serde::Serialize;

use crate::guidance::GUIDANCE_DISCLAIMER;
use crate::guidance::SPENDING_CUTS_EMAIL_PRIVACY_NOTE;
use crate::notices::FeePayment;
use crate::notices::TrackedNotice;
use crate::notices::review_fines_and_fees;

/// One outgoing spending transaction in the entity's base currency.
/// `amount_minor` is a positive magnitude in minor units.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingExpense {
	pub id: String,
	pub date: NaiveDate,
	pub amount_minor: i64,
	pub currency_code: String,
	pub merchant_name: String,
	pub description: String,
	pub account_id: String,
	pub account_name: String,
	pub envelope_id: Option<String>,
	pub envelope_name: Option<String>,
	pub category_name: Option<String>,
}

/// An active scheduled recurring outgoing transaction.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledRecurringCharge {
	pub id: String,
	pub merchant_name: String,
	pub description: String,
	pub amount_minor: i64,
	pub frequency: String,
	pub next_date: NaiveDate,
	pub account_id: String,
	pub account_name: String,
	pub envelope_id: Option<String>,
	pub envelope_name: Option<String>,
}

/// User's "Do you enjoy this?" preference for an envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnjoyPreference {
	Enjoy,
	Neutral,
	CutFirst,
}

/// Optional active spending-cut target anchored to a baseline snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSpendingCutTarget {
	pub monthly_target_minor: i64,
	pub currency_code: String,
	pub baseline_monthly_spend_minor: i64,
	pub baseline_window_days: i32,
	pub baseline_set_at: String,
	pub note: Option<String>,
}

/// Progress against the user's monthly spending-reduction target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingCutProgress {
	pub target: Option<ActiveSpendingCutTarget>,
	pub baseline_monthly_spend_minor: i64,
	pub recent_monthly_spend_minor: i64,
	pub saved_per_month_minor: i64,
	pub change_vs_baseline_minor: i64,
	pub remaining_gap_minor: i64,
	pub target_met: bool,
	pub potential_monthly_cuts_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingReductionItem {
	pub name: String,
	pub id: Option<String>,
	pub prior_monthly_minor: i64,
	pub recent_monthly_minor: i64,
	pub saved_per_month_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringChargeFinding {
	pub merchant_key: String,
	pub merchant_name: String,
	pub cadence: String,
	pub source: String,
	pub latest_amount_minor: i64,
	pub estimated_monthly_minor: i64,
	pub charge_count: usize,
	pub last_charged_on: String,
	pub price_increased: bool,
	pub price_increase_minor: i64,
	pub account_names: Vec<String>,
	pub envelope_name: Option<String>,
	pub email_search_terms: Vec<String>,
	pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PossibleDuplicateFinding {
	pub kind: String,
	pub title: String,
	pub merchants: Vec<String>,
	pub accounts: Vec<String>,
	pub dates: Vec<String>,
	pub amount_minor: i64,
	pub estimated_monthly_saving_minor: i64,
	pub email_search_terms: Vec<String>,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RisingCategoryFinding {
	pub envelope_id: Option<String>,
	pub envelope_name: String,
	pub prior_monthly_minor: i64,
	pub recent_monthly_minor: i64,
	pub increase_monthly_minor: i64,
	pub increase_bps: i64,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrequentSpendFinding {
	pub merchant_key: String,
	pub merchant_name: String,
	pub visit_count: usize,
	pub average_visit_minor: i64,
	pub monthly_spend_minor: i64,
	pub trim_quarter_monthly_minor: i64,
	pub envelope_name: Option<String>,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeTrimFinding {
	pub envelope_id: String,
	pub envelope_name: String,
	pub category_name: Option<String>,
	pub monthly_spend_minor: i64,
	pub suggested_trim_monthly_minor: i64,
	pub preference: EnjoyPreference,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvoidableFeesSummary {
	pub currency_code: String,
	pub total_spent_minor: i64,
	pub could_have_saved_up_to_minor: i64,
	pub monthly_up_to_minor: i64,
	pub has_saved_minor: i64,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailCrossCheckPrompt {
	pub label: String,
	pub query_hint: String,
	pub reason: String,
}

/// Complete spending-cuts review returned by core, API, and MCP tools.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingCutsReview {
	pub entity_id: String,
	pub entity_name: String,
	pub currency_code: String,
	pub as_of_date: String,
	pub lookback_days: i32,
	pub progress: SpendingCutProgress,
	pub already_reduced_envelopes: Vec<SpendingReductionItem>,
	pub already_reduced_merchants: Vec<SpendingReductionItem>,
	pub recurring_charges: Vec<RecurringChargeFinding>,
	pub possible_duplicates: Vec<PossibleDuplicateFinding>,
	pub rising_categories: Vec<RisingCategoryFinding>,
	pub frequent_spend: Vec<FrequentSpendFinding>,
	pub envelope_trims: Vec<EnvelopeTrimFinding>,
	pub avoidable_fees: Option<AvoidableFeesSummary>,
	pub suggested_email_queries: Vec<EmailCrossCheckPrompt>,
	pub assumptions: Vec<String>,
	pub disclaimer: String,
	pub email_privacy_note: String,
}

static CARD_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"(?i)^(card payment to |pos |debit card |visa |mastercard |amex |dd |so |direct debit |sq \*|tst\*|sp |paypal \*|apple\.com/bill |google \*|amzn mktp |amzn\*|crv\*)")
		.unwrap()
});
static STORE_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"(?i)(\s+#\d+|\s+\d{3,}|\s+(uk|gb|us|de|ng|ltd|limited|llc|inc|plc|gmbh|london|manchester|ny|ca)\b)+$")
		.unwrap()
});
static NON_ALNUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9+]+").unwrap());
static MULTI_SPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

static OVERLAP_BUCKETS: LazyLock<Vec<(&'static str, &'static str, Regex)>> = LazyLock::new(|| {
	vec![
		(
			"video_streaming",
			"Video streaming subscriptions",
			// Note: `Disney+` and `Discovery+` end in `+` (non-word), so do NOT wrap `+` inside `\b...\b`.
			Regex::new(
				r"(?i)(?:\b(?:netflix|disney plus|prime video|amazon prime|apple tv|hulu|max|hbo|now tv|paramount|peacock|youtube premium|crunchyroll|mubi)\b|disney\+|discovery\+|apple tv\+|paramount\+)",
			)
			.unwrap(),
		),
		(
			"music_streaming",
			"Music & audio subscriptions",
			Regex::new(r"(?i)\b(?:spotify|apple music|tidal|deezer|youtube music|amazon music|audible|soundcloud)\b")
				.unwrap(),
		),
		(
			"cloud_storage",
			"Cloud storage plans",
			Regex::new(r"(?i)(?:\b(?:icloud|google one|dropbox|onedrive|box|backblaze|pcloud)\b|icloud\+)")
				.unwrap(),
		),
		(
			"ai_subscriptions",
			"AI assistant subscriptions",
			Regex::new(r"(?i)\b(?:openai|chatgpt|claude|anthropic|perplexity|cursor|midjourney|github copilot|gemini advanced)\b")
				.unwrap(),
		),
		(
			"delivery_passes",
			"Delivery memberships",
			Regex::new(r"(?i)(?:\b(?:deliveroo plus|uber one|dashpass|doordash|instacart|just eat|grubhub)\b|deliveroo\+)")
				.unwrap(),
		),
		(
			"fitness_gym",
			"Fitness & gym memberships",
			Regex::new(r"(?i)\b(?:puregym|virgin active|david lloyd|nuffield|peloton|classpass|equinox|planet fitness|anytime fitness|gymbox|third space|strava)\b")
				.unwrap(),
		),
	]
});

/// Normalizes a merchant / payee string into a stable grouping key while
/// preserving meaningful `+` marks (such as `disney+`).
#[must_use]
pub fn normalize_merchant_key(raw: &str) -> String {
	let mut s = raw.trim().to_lowercase();
	loop {
		let next = CARD_PREFIX_RE.replace(&s, "").trim().to_owned();
		if next == s {
			break;
		}
		s = next;
	}
	s = STORE_SUFFIX_RE.replace(&s, "").trim().to_owned();
	let s = NON_ALNUM_RE.replace_all(&s, " ");
	MULTI_SPACE_RE.replace_all(s.trim(), " ").into_owned()
}

/// Produces clean search keywords an email-enabled AI app can search for in
/// the user's inbox (e.g., `["Netflix", "netflix receipt"]`).
#[must_use]
pub fn merchant_email_search_terms(merchant_name: &str) -> Vec<String> {
	let trimmed = merchant_name.trim();
	if trimmed.is_empty() {
		return Vec::new();
	}
	let key = normalize_merchant_key(trimmed);
	let mut out = Vec::new();
	out.push(trimmed.to_owned());
	if !key.is_empty() && key != trimmed.to_lowercase() {
		out.push(key.clone());
	}
	if let Some(first_word) = key.split_whitespace().next()
		&& first_word.len() >= 4
		&& first_word != key
	{
		out.push(first_word.to_owned());
	}
	out
}

/// Computes the average monthly spend over a lookback window in days (30-day
/// month normalization, integer minor units).
#[must_use]
pub fn compute_baseline_monthly_spend(
	expenses: &[SpendingExpense],
	as_of: NaiveDate,
	window_days: i32,
) -> i64 {
	let days = window_days.clamp(30, 365) as i64;
	let start = as_of - Duration::days(days - 1);
	let total: i64 = expenses
		.iter()
		.filter(|e| e.amount_minor > 0 && e.date >= start && e.date <= as_of)
		.map(|e| e.amount_minor)
		.sum();
	(total * 30) / days
}

fn monthly_equivalent(amount_minor: i64, cadence: &str) -> i64 {
	let mag = amount_minor.abs();
	match cadence {
		"daily" => mag * 30,
		"weekly" => (mag * 52) / 12,
		"biweekly" | "fortnightly" => (mag * 26) / 12,
		"monthly" => mag,
		"quarterly" => mag / 3,
		"semiannually" | "halfYearly" => mag / 6,
		"yearly" | "annually" => mag / 12,
		_ => mag,
	}
}

/// Main pure spending-cuts analysis entry point.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn analyze_spending_cuts(
	entity_id: &str,
	entity_name: &str,
	currency_code: &str,
	as_of: NaiveDate,
	lookback_days: i32,
	target: Option<ActiveSpendingCutTarget>,
	expenses: &[SpendingExpense],
	scheduled: &[ScheduledRecurringCharge],
	preferences: &BTreeMap<String, EnjoyPreference>,
	tracked_notices: &[TrackedNotice],
) -> SpendingCutsReview {
	let lookback = lookback_days.clamp(30, 365);
	let window_start = as_of - Duration::days((lookback as i64) - 1);
	let recent_start = as_of - Duration::days(29);
	let prior_end = recent_start - Duration::days(1);
	let prior_days = ((lookback as i64) - 30).max(30);
	let prior_start = prior_end - Duration::days(prior_days - 1);

	let in_window: Vec<&SpendingExpense> = expenses
		.iter()
		.filter(|e| e.amount_minor > 0 && e.date >= window_start && e.date <= as_of)
		.collect();

	// 1. Baseline vs recent monthly spending ("saved from spending").
	let recent_30_total: i64 = expenses
		.iter()
		.filter(|e| e.amount_minor > 0 && e.date >= recent_start && e.date <= as_of)
		.map(|e| e.amount_minor)
		.sum();
	let prior_total: i64 = expenses
		.iter()
		.filter(|e| e.amount_minor > 0 && e.date >= prior_start && e.date <= prior_end)
		.map(|e| e.amount_minor)
		.sum();
	let prior_monthly = (prior_total * 30) / prior_days;

	let baseline_monthly = target
		.as_ref()
		.map(|t| t.baseline_monthly_spend_minor)
		.unwrap_or_else(|| {
			if prior_monthly > 0 {
				prior_monthly
			} else {
				compute_baseline_monthly_spend(expenses, as_of, lookback)
			}
		});

	let saved_per_month_minor = (baseline_monthly - recent_30_total).max(0);
	let change_vs_baseline_minor = recent_30_total - baseline_monthly;
	let target_minor = target.as_ref().map(|t| t.monthly_target_minor).unwrap_or(0);
	let remaining_gap_minor = if target_minor > 0 {
		(target_minor - saved_per_month_minor).max(0)
	} else {
		0
	};
	let target_met = target_minor > 0 && saved_per_month_minor >= target_minor;

	// 2. Per-envelope and per-merchant comparison (prior window vs recent 30 days).
	let mut env_prior: BTreeMap<String, (Option<String>, i64)> = BTreeMap::new();
	let mut env_recent: BTreeMap<String, (Option<String>, i64)> = BTreeMap::new();
	let mut env_window: BTreeMap<String, (String, Option<String>, i64)> = BTreeMap::new();
	let mut merchant_prior: BTreeMap<String, (String, i64)> = BTreeMap::new();
	let mut merchant_recent: BTreeMap<String, (String, i64)> = BTreeMap::new();

	for e in expenses {
		if e.amount_minor <= 0 {
			continue;
		}
		let env_label = e
			.envelope_name
			.clone()
			.unwrap_or_else(|| "Uncategorised".to_owned());
		let m_key = normalize_merchant_key(&e.merchant_name);
		let m_display = if e.merchant_name.trim().is_empty() {
			e.description.trim().to_owned()
		} else {
			e.merchant_name.trim().to_owned()
		};

		if e.date >= recent_start && e.date <= as_of {
			let entry = env_recent
				.entry(env_label.clone())
				.or_insert_with(|| (e.envelope_id.clone(), 0));
			entry.1 += e.amount_minor;
			if !m_key.is_empty() {
				let me = merchant_recent
					.entry(m_key.clone())
					.or_insert_with(|| (m_display.clone(), 0));
				me.1 += e.amount_minor;
			}
		} else if e.date >= prior_start && e.date <= prior_end {
			let entry = env_prior
				.entry(env_label.clone())
				.or_insert_with(|| (e.envelope_id.clone(), 0));
			entry.1 += e.amount_minor;
			if !m_key.is_empty() {
				let me = merchant_prior
					.entry(m_key.clone())
					.or_insert_with(|| (m_display.clone(), 0));
				me.1 += e.amount_minor;
			}
		}

		if e.date >= window_start
			&& e.date <= as_of
			&& let Some(env_id) = &e.envelope_id
		{
			let entry = env_window
				.entry(env_id.clone())
				.or_insert_with(|| (env_label.clone(), e.category_name.clone(), 0));
			entry.2 += e.amount_minor;
		}
	}

	let mut already_reduced_envelopes = Vec::new();
	let mut rising_categories = Vec::new();
	let all_env_names: BTreeSet<String> = env_prior
		.keys()
		.chain(env_recent.keys())
		.cloned()
		.collect();
	for env_name in all_env_names {
		let (id_p, p_tot) = env_prior.get(&env_name).cloned().unwrap_or((None, 0));
		let (id_r, r_tot) = env_recent.get(&env_name).cloned().unwrap_or((None, 0));
		let p_monthly = (p_tot * 30) / prior_days;
		let r_monthly = r_tot;
		if p_monthly > r_monthly && (p_monthly - r_monthly) >= 500 {
			already_reduced_envelopes.push(SpendingReductionItem {
				name: env_name.clone(),
				id: id_r.or(id_p),
				prior_monthly_minor: p_monthly,
				recent_monthly_minor: r_monthly,
				saved_per_month_minor: p_monthly - r_monthly,
			});
		} else if p_monthly >= 1_000 && r_monthly > p_monthly {
			let diff = r_monthly - p_monthly;
			let bps = (diff * 10_000) / p_monthly;
			if diff >= 1_000 && bps >= 1_500 {
				rising_categories.push(RisingCategoryFinding {
					envelope_id: id_r.or(id_p),
					envelope_name: env_name.clone(),
					prior_monthly_minor: p_monthly,
					recent_monthly_minor: r_monthly,
					increase_monthly_minor: diff,
					increase_bps: bps,
					explanation: format!(
						"Recent 30-day spending in {env_name} is higher than the prior monthly average."
					),
				});
			}
		}
	}
	already_reduced_envelopes.sort_by(|a, b| b.saved_per_month_minor.cmp(&a.saved_per_month_minor));
	rising_categories.sort_by(|a, b| b.increase_monthly_minor.cmp(&a.increase_monthly_minor));

	let mut already_reduced_merchants = Vec::new();
	for (key, (name, p_tot)) in &merchant_prior {
		let p_monthly = (p_tot * 30) / prior_days;
		let r_monthly = merchant_recent.get(key).map(|(_, v)| *v).unwrap_or(0);
		if p_monthly > r_monthly && (p_monthly - r_monthly) >= 500 {
			already_reduced_merchants.push(SpendingReductionItem {
				name: name.clone(),
				id: None,
				prior_monthly_minor: p_monthly,
				recent_monthly_minor: r_monthly,
				saved_per_month_minor: p_monthly - r_monthly,
			});
		}
	}
	already_reduced_merchants.sort_by(|a, b| b.saved_per_month_minor.cmp(&a.saved_per_month_minor));
	already_reduced_merchants.truncate(10);

	// 3. Group in-window expenses by normalized merchant key.
	let mut by_merchant: BTreeMap<String, Vec<&SpendingExpense>> = BTreeMap::new();
	for e in &in_window {
		let key = normalize_merchant_key(&e.merchant_name);
		if !key.is_empty() {
			by_merchant.entry(key).or_default().push(*e);
		}
	}

	// 4. Recurring charges (scheduled + detected) and frequent habit spend.
	let mut recurring_charges: Vec<RecurringChargeFinding> = Vec::new();
	let mut recurring_keys: BTreeSet<String> = BTreeSet::new();
	let mut frequent_spend: Vec<FrequentSpendFinding> = Vec::new();
	let mut possible_duplicates: Vec<PossibleDuplicateFinding> = Vec::new();

	// 4a. Scheduled recurring charges.
	let mut scheduled_by_key: BTreeMap<String, Vec<&ScheduledRecurringCharge>> = BTreeMap::new();
	for s in scheduled {
		if s.amount_minor >= 0 {
			continue; // only outflows
		}
		let key = normalize_merchant_key(if s.merchant_name.trim().is_empty() {
			&s.description
		} else {
			&s.merchant_name
		});
		if !key.is_empty() {
			scheduled_by_key.entry(key).or_default().push(s);
		}
	}

	for (key, items) in &scheduled_by_key {
		let first = items[0];
		let display = if first.merchant_name.trim().is_empty() {
			first.description.trim().to_owned()
		} else {
			first.merchant_name.trim().to_owned()
		};
		let latest_amount = first.amount_minor.abs();
		let est_monthly: i64 = items
			.iter()
			.map(|i| monthly_equivalent(i.amount_minor, &i.frequency))
			.sum();
		let accounts: Vec<String> = items
			.iter()
			.map(|i| i.account_name.clone())
			.collect::<BTreeSet<_>>()
			.into_iter()
			.collect();
		recurring_keys.insert(key.clone());
		recurring_charges.push(RecurringChargeFinding {
			merchant_key: key.clone(),
			merchant_name: display.clone(),
			cadence: first.frequency.clone(),
			source: "scheduled".into(),
			latest_amount_minor: latest_amount,
			estimated_monthly_minor: est_monthly,
			charge_count: items.len(),
			last_charged_on: first.next_date.format("%Y-%m-%d").to_string(),
			price_increased: false,
			price_increase_minor: 0,
			account_names: accounts.clone(),
			envelope_name: first.envelope_name.clone(),
			email_search_terms: merchant_email_search_terms(&display),
			note: "Active scheduled recurring charge.".into(),
		});

		if items.len() >= 2 {
			possible_duplicates.push(PossibleDuplicateFinding {
				kind: "duplicate_recurring".into(),
				title: format!("Multiple recurring schedules for {display}"),
				merchants: vec![display.clone()],
				accounts,
				dates: items
					.iter()
					.map(|i| i.next_date.format("%Y-%m-%d").to_string())
					.collect(),
				amount_minor: latest_amount,
				estimated_monthly_saving_minor: monthly_equivalent(latest_amount, &first.frequency),
				email_search_terms: merchant_email_search_terms(&display),
				explanation: format!(
					"{} active recurring schedules share the merchant {display}. Checking inbox billing confirmations can verify whether both are intended.",
					items.len()
				),
			});
		}
	}

	// 4b. Detect recurring charges + same-window duplicates + frequent habit spend from history.
	for (key, mut list) in by_merchant {
		list.sort_by_key(|e| e.date);
		let display = list
			.last()
			.map(|e| e.merchant_name.trim().to_owned())
			.unwrap_or_else(|| key.clone());

		// Same-window duplicate check (same merchant, same or <=2% amount difference, within 3 days).
		let mut flagged_indices = BTreeSet::new();
		for i in 1..list.len() {
			let prev = list[i - 1];
			let curr = list[i];
			let gap_days = (curr.date - prev.date).num_days();
			let diff = (curr.amount_minor - prev.amount_minor).abs();
			let max_amt = curr.amount_minor.max(prev.amount_minor).max(1);
			if (0..=3).contains(&gap_days)
				&& curr.amount_minor >= 300
				&& diff * 100 <= max_amt * 2
				&& !flagged_indices.contains(&(i - 1))
			{
				flagged_indices.insert(i - 1);
				flagged_indices.insert(i);
				let accounts: Vec<String> = [prev.account_name.clone(), curr.account_name.clone()]
					.into_iter()
					.collect::<BTreeSet<_>>()
					.into_iter()
					.collect();
				possible_duplicates.push(PossibleDuplicateFinding {
					kind: "same_window_duplicate".into(),
					title: format!("Possible duplicate charge at {display}"),
					merchants: vec![display.clone()],
					accounts,
					dates: vec![
						prev.date.format("%Y-%m-%d").to_string(),
						curr.date.format("%Y-%m-%d").to_string(),
					],
					amount_minor: curr.amount_minor,
					estimated_monthly_saving_minor: curr.amount_minor,
					email_search_terms: merchant_email_search_terms(&display),
					explanation: format!(
						"Two matching charges for {display} appeared within {gap_days} day(s). Email receipts for those dates can confirm whether one was a duplicate."
					),
				});
			}
		}

		// Detect recurring cadence vs frequent small habit spending.
		let mut detected_cadence: Option<&'static str> = None;
		if list.len() >= 2 && !recurring_keys.contains(&key) {
			let mut gaps: Vec<i64> = list
				.windows(2)
				.map(|w| (w[1].date - w[0].date).num_days())
				.filter(|&g| g > 0)
				.collect();
			if !gaps.is_empty() {
				gaps.sort_unstable();
				let median_gap = gaps[gaps.len() / 2];
				let min_gap = gaps[0];
				let max_gap = *gaps.last().unwrap();
				let min_amt = list.iter().map(|e| e.amount_minor).min().unwrap_or(0);
				let max_amt = list.iter().map(|e| e.amount_minor).max().unwrap_or(0);
				let regular_amount = max_amt > 0 && (min_amt * 100 >= max_amt * 75);

				// Strict weekly cadence prevents frequent coffee runs (every 5-6 days) from
				// being misclassified as weekly subscriptions!
				if median_gap == 7
					&& (max_gap - min_gap) <= 2
					&& list.len() >= 3
					&& regular_amount
				{
					detected_cadence = Some("weekly");
				} else if (13..=15).contains(&median_gap) && list.len() >= 3 && regular_amount {
					detected_cadence = Some("biweekly");
				} else if (25..=35).contains(&median_gap) && regular_amount {
					detected_cadence = Some("monthly");
				} else if (80..=100).contains(&median_gap) && regular_amount {
					detected_cadence = Some("quarterly");
				} else if (350..=380).contains(&median_gap) && regular_amount {
					detected_cadence = Some("yearly");
				}
			}
		}

		if let Some(cadence) = detected_cadence {
			let first = list[0];
			let last = list[list.len() - 1];
			let price_increase_minor = (last.amount_minor - first.amount_minor).max(0);
			let price_increased =
				first.amount_minor > 0 && price_increase_minor * 100 >= first.amount_minor * 5;
			let est_monthly = monthly_equivalent(last.amount_minor, cadence);
			let accounts: Vec<String> = list
				.iter()
				.map(|e| e.account_name.clone())
				.collect::<BTreeSet<_>>()
				.into_iter()
				.collect();

			let note = if price_increased {
				"Detected recurring charge with a recent price increase.".to_owned()
			} else {
				"Detected recurring charge from transaction history.".to_owned()
			};

			recurring_keys.insert(key.clone());
			recurring_charges.push(RecurringChargeFinding {
				merchant_key: key.clone(),
				merchant_name: display.clone(),
				cadence: cadence.into(),
				source: "detected".into(),
				latest_amount_minor: last.amount_minor,
				estimated_monthly_minor: est_monthly,
				charge_count: list.len(),
				last_charged_on: last.date.format("%Y-%m-%d").to_string(),
				price_increased,
				price_increase_minor,
				account_names: accounts.clone(),
				envelope_name: last.envelope_name.clone(),
				email_search_terms: merchant_email_search_terms(&display),
				note,
			});

			// Same recurring merchant billed on 2+ distinct accounts.
			if accounts.len() >= 2 {
				possible_duplicates.push(PossibleDuplicateFinding {
					kind: "duplicate_recurring".into(),
					title: format!("{display} billed on multiple accounts"),
					merchants: vec![display.clone()],
					accounts,
					dates: list
						.iter()
						.rev()
						.take(4)
						.map(|e| e.date.format("%Y-%m-%d").to_string())
						.collect(),
					amount_minor: last.amount_minor,
					estimated_monthly_saving_minor: est_monthly,
					email_search_terms: merchant_email_search_terms(&display),
					explanation: format!(
						"Recurring charges for {display} appear across more than one account. Checking billing emails can confirm whether two accounts or plans are active."
					),
				});
			}
		} else if !recurring_keys.contains(&key) && list.len() >= 4 {
			// Frequent small habit spending (e.g. coffee shops, takeaway lunches).
			let total: i64 = list.iter().map(|e| e.amount_minor).sum();
			let monthly = (total * 30) / (lookback as i64);
			let avg_visit = total / (list.len() as i64);
			if monthly >= 1_000 {
				let trim_quarter = monthly / 4;
				frequent_spend.push(FrequentSpendFinding {
					merchant_key: key.clone(),
					merchant_name: display.clone(),
					visit_count: list.len(),
					average_visit_minor: avg_visit,
					monthly_spend_minor: monthly,
					trim_quarter_monthly_minor: trim_quarter,
					envelope_name: list.last().and_then(|e| e.envelope_name.clone()),
					explanation: format!(
						"{} visits to {display} over the last {lookback} days. Cutting roughly 1 in 4 visits would lower monthly spending by about this amount.",
						list.len()
					),
				});
			}
		}
	}

	// 5. Overlapping subscription category detection (e.g., Netflix + Disney+).
	for (_bucket_id, bucket_label, regex) in OVERLAP_BUCKETS.iter() {
		let matches: Vec<&RecurringChargeFinding> = recurring_charges
			.iter()
			.filter(|r| regex.is_match(&r.merchant_name) || regex.is_match(&r.merchant_key))
			.collect();
		if matches.len() >= 2 {
			let merchants: Vec<String> = matches.iter().map(|m| m.merchant_name.clone()).collect();
			let accounts: Vec<String> = matches
				.iter()
				.flat_map(|m| m.account_names.iter().cloned())
				.collect::<BTreeSet<_>>()
				.into_iter()
				.collect();
			let dates: Vec<String> = matches.iter().map(|m| m.last_charged_on.clone()).collect();
			let mut monthly_costs: Vec<i64> = matches
				.iter()
				.map(|m| m.estimated_monthly_minor)
				.collect();
			monthly_costs.sort_unstable();
			// Conservative saving estimate: dropping all but the largest single service.
			let saving_est: i64 = monthly_costs
				.iter()
				.take(monthly_costs.len().saturating_sub(1))
				.sum();
			let total_combined: i64 = monthly_costs.iter().sum();
			let terms: Vec<String> = matches
				.iter()
				.flat_map(|m| m.email_search_terms.iter().take(1).cloned())
				.collect();
			possible_duplicates.push(PossibleDuplicateFinding {
				kind: "overlapping_category".into(),
				title: format!("Multiple {bucket_label}"),
				merchants: merchants.clone(),
				accounts,
				dates,
				amount_minor: total_combined,
				estimated_monthly_saving_minor: saving_est,
				email_search_terms: terms,
				explanation: format!(
					"{} active services appear in {bucket_label} ({}). Checking renewal emails and recent usage can show whether any are unused.",
					merchants.len(),
					merchants.join(", ")
				),
			});
		}
	}

	recurring_charges.sort_by(|a, b| b.estimated_monthly_minor.cmp(&a.estimated_monthly_minor));
	frequent_spend.sort_by(|a, b| b.monthly_spend_minor.cmp(&a.monthly_spend_minor));
	possible_duplicates.sort_by(|a, b| {
		b.estimated_monthly_saving_minor
			.cmp(&a.estimated_monthly_saving_minor)
	});

	// 6. Enjoy-aware flexible envelope trims.
	let mut envelope_trims: Vec<EnvelopeTrimFinding> = env_window
		.into_iter()
		.filter_map(|(env_id, (env_name, category_name, total))| {
			let monthly = (total * 30) / (lookback as i64);
			if monthly < 2_000 {
				return None;
			}
			let pref = preferences
				.get(&env_id)
				.copied()
				.unwrap_or(EnjoyPreference::Neutral);
			let (trim_bps, explanation) = match pref {
				EnjoyPreference::CutFirst => (
					2_500i64,
					format!(
						"Marked as lower priority in your preferences. A 25% trim in {env_name} illustrates the monthly impact."
					),
				),
				EnjoyPreference::Neutral => (
					2_000i64,
					format!(
						"A 20% trim in {env_name} illustrates one way to lower monthly spending."
					),
				),
				EnjoyPreference::Enjoy => (
					1_000i64,
					format!(
						"Marked as something you enjoy; kept last in order. A 10% figure is shown for reference only."
					),
				),
			};
			Some(EnvelopeTrimFinding {
				envelope_id: env_id,
				envelope_name: env_name,
				category_name,
				monthly_spend_minor: monthly,
				suggested_trim_monthly_minor: (monthly * trim_bps) / 10_000,
				preference: pref,
				explanation,
			})
		})
		.collect();

	envelope_trims.sort_by(|a, b| {
		let rank = |p: EnjoyPreference| match p {
			EnjoyPreference::CutFirst => 0,
			EnjoyPreference::Neutral => 1,
			EnjoyPreference::Enjoy => 2,
		};
		rank(a.preference)
			.cmp(&rank(b.preference))
			.then_with(|| b.suggested_trim_monthly_minor.cmp(&a.suggested_trim_monthly_minor))
	});

	// 7. Avoidable fines & fees (in entity currency only — never summing across currencies).
	let fee_payments: Vec<FeePayment> = in_window
		.iter()
		.map(|e| FeePayment {
			date: e.date,
			amount_minor: e.amount_minor,
			currency_code: e.currency_code.clone(),
			text: format!("{} {}", e.merchant_name, e.description),
		})
		.collect();
	let fee_reviews = review_fines_and_fees(&fee_payments, tracked_notices, window_start, as_of);
	let months_in_window = ((lookback as i64) / 30).max(1);
	let avoidable_fees = fee_reviews
		.into_iter()
		.find(|r| r.currency_code.eq_ignore_ascii_case(currency_code))
		.filter(|r| r.spent_minor > 0 || r.has_saved_minor > 0)
		.map(|r| {
			let monthly_up_to = r.monthly_up_to_minor(months_in_window);
			AvoidableFeesSummary {
				currency_code: r.currency_code,
				total_spent_minor: r.spent_minor,
				could_have_saved_up_to_minor: r.could_have_saved_up_to_minor,
				monthly_up_to_minor: monthly_up_to,
				has_saved_minor: r.has_saved_minor,
				explanation: "Payments matching parking penalties, late fees, or bank charges during the review window.".into(),
			}
		});

	// 8. Total non-double-counted illustrative monthly reduction pool.
	let dup_pool: i64 = possible_duplicates
		.iter()
		.map(|d| d.estimated_monthly_saving_minor)
		.sum();
	let freq_pool: i64 = frequent_spend
		.iter()
		.map(|f| f.trim_quarter_monthly_minor)
		.sum();
	let fee_pool = avoidable_fees
		.as_ref()
		.map(|f| f.monthly_up_to_minor)
		.unwrap_or(0);
	let potential_monthly_cuts_minor = dup_pool + freq_pool + fee_pool;

	// 9. Ready-made email search queries for tandem MCP workflows.
	let mut suggested_email_queries = Vec::new();
	for dup in possible_duplicates.iter().take(4) {
		if let Some(first) = dup.email_search_terms.first() {
			suggested_email_queries.push(EmailCrossCheckPrompt {
				label: dup.title.clone(),
				query_hint: format!("\"{first}\" (receipt OR invoice OR subscription OR renewal)"),
				reason: dup.explanation.clone(),
			});
		}
	}
	for rec in recurring_charges.iter().filter(|r| r.price_increased).take(3) {
		if let Some(first) = rec.email_search_terms.first() {
			suggested_email_queries.push(EmailCrossCheckPrompt {
				label: format!("Price change check for {}", rec.merchant_name),
				query_hint: format!("\"{first}\" (price OR plan OR renewal OR increase)"),
				reason: "Check whether a price change or tier upgrade notice was emailed.".into(),
			});
		}
	}
	for rec in recurring_charges.iter().take(4) {
		if suggested_email_queries.len() >= 8 {
			break;
		}
		if let Some(first) = rec.email_search_terms.first()
			&& !suggested_email_queries
				.iter()
				.any(|q| q.query_hint.contains(first))
		{
			suggested_email_queries.push(EmailCrossCheckPrompt {
				label: format!("Subscription status for {}", rec.merchant_name),
				query_hint: format!("\"{first}\" (subscription OR membership OR billing)"),
				reason: "Verify active plan, renewal date, and cancellation terms in email.".into(),
			});
		}
	}

	let assumptions = vec![
		format!(
			"Monthly averages normalize {lookback}-day totals to a 30-day month using integer minor units in {currency_code}."
		),
		"Transfers between your own accounts and positive inflows are excluded from spending totals.".into(),
		"Saved from spending compares recent 30-day expenditure against the baseline monthly spending snapshot.".into(),
		"Duplicate and overlapping service flags are patterns for manual or email verification, not confirmed billing errors.".into(),
	];

	SpendingCutsReview {
		entity_id: entity_id.to_owned(),
		entity_name: entity_name.to_owned(),
		currency_code: currency_code.to_owned(),
		as_of_date: as_of.format("%Y-%m-%d").to_string(),
		lookback_days: lookback,
		progress: SpendingCutProgress {
			target,
			baseline_monthly_spend_minor: baseline_monthly,
			recent_monthly_spend_minor: recent_30_total,
			saved_per_month_minor,
			change_vs_baseline_minor,
			remaining_gap_minor,
			target_met,
			potential_monthly_cuts_minor,
		},
		already_reduced_envelopes,
		already_reduced_merchants,
		recurring_charges,
		possible_duplicates,
		rising_categories,
		frequent_spend,
		envelope_trims,
		avoidable_fees,
		suggested_email_queries,
		assumptions,
		disclaimer: GUIDANCE_DISCLAIMER.to_owned(),
		email_privacy_note: SPENDING_CUTS_EMAIL_PRIVACY_NOTE.to_owned(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::guidance::find_wording_issues;

	fn d(y: i32, m: u32, day: u32) -> NaiveDate {
		NaiveDate::from_ymd_opt(y, m, day).unwrap()
	}

	#[test]
	fn detects_saved_from_spending_coffee_habit_duplicates_and_disney_plus_overlap() {
		let as_of = d(2026, 12, 10);
		let mut expenses = Vec::new();
		// Prior months: heavy coffee habit (10 visits @ £4.50 = £45/mo -> dropped to 2 visits in recent 30 days)
		for day in [12, 16, 20, 24, 28] {
			expenses.push(SpendingExpense {
				id: format!("c-oct-{day}"),
				date: d(2026, 10, day),
				amount_minor: 450,
				currency_code: "GBP".into(),
				merchant_name: "CARD PAYMENT TO PRET A MANGER #421".into(),
				description: "Coffee".into(),
				account_id: "acc-1".into(),
				account_name: "Current".into(),
				envelope_id: Some("env-coffee".into()),
				envelope_name: Some("Coffee".into()),
				category_name: Some("Dining".into()),
			});
		}
		for day in [15, 21, 27] {
			expenses.push(SpendingExpense {
				id: format!("c-nov-{day}"),
				date: d(2026, 11, day),
				amount_minor: 450,
				currency_code: "GBP".into(),
				merchant_name: "Pret A Manger".into(),
				description: "Coffee".into(),
				account_id: "acc-1".into(),
				account_name: "Current".into(),
				envelope_id: Some("env-coffee".into()),
				envelope_name: Some("Coffee".into()),
				category_name: Some("Dining".into()),
			});
		}
		// Monthly Netflix (with price hike £10.99 -> £12.99) + Disney+ (overlap!)
		for (idx, (date, amt)) in [
			(d(2026, 10, 5), 1_099),
			(d(2026, 11, 5), 1_099),
			(d(2026, 12, 5), 1_299),
		]
		.into_iter()
		.enumerate()
		{
			expenses.push(SpendingExpense {
				id: format!("nf-{idx}"),
				date,
				amount_minor: amt,
				currency_code: "GBP".into(),
				merchant_name: "Netflix".into(),
				description: "Subscription".into(),
				account_id: "acc-1".into(),
				account_name: "Current".into(),
				envelope_id: Some("env-subs".into()),
				envelope_name: Some("Subscriptions".into()),
				category_name: Some("Fun".into()),
			});
		}
		for (idx, date) in [d(2026, 10, 8), d(2026, 11, 8), d(2026, 12, 8)]
			.into_iter()
			.enumerate()
		{
			expenses.push(SpendingExpense {
				id: format!("dp-{idx}"),
				date,
				amount_minor: 899,
				currency_code: "GBP".into(),
				merchant_name: "Disney+".into(),
				description: "Streaming".into(),
				account_id: "acc-1".into(),
				account_name: "Current".into(),
				envelope_id: Some("env-subs".into()),
				envelope_name: Some("Subscriptions".into()),
				category_name: Some("Fun".into()),
			});
		}
		// Same-window duplicate charge
		expenses.push(SpendingExpense {
			id: "dup-1".into(),
			date: d(2026, 12, 2),
			amount_minor: 1_999,
			currency_code: "GBP".into(),
			merchant_name: "CloudBackup Pro".into(),
			description: "Monthly plan".into(),
			account_id: "acc-1".into(),
			account_name: "Current".into(),
			envelope_id: Some("env-subs".into()),
			envelope_name: Some("Subscriptions".into()),
			category_name: Some("Fun".into()),
		});
		expenses.push(SpendingExpense {
			id: "dup-2".into(),
			date: d(2026, 12, 3),
			amount_minor: 1_999,
			currency_code: "GBP".into(),
			merchant_name: "CloudBackup Pro".into(),
			description: "Monthly plan".into(),
			account_id: "acc-1".into(),
			account_name: "Current".into(),
			envelope_id: Some("env-subs".into()),
			envelope_name: Some("Subscriptions".into()),
			category_name: Some("Fun".into()),
		});

		let mut prefs = BTreeMap::new();
		prefs.insert("env-coffee".into(), EnjoyPreference::Enjoy);
		prefs.insert("env-subs".into(), EnjoyPreference::CutFirst);

		let target = Some(ActiveSpendingCutTarget {
			monthly_target_minor: 5_000,
			currency_code: "GBP".into(),
			baseline_monthly_spend_minor: 12_000,
			baseline_window_days: 90,
			baseline_set_at: "2026-11-01T00:00:00Z".into(),
			note: Some("Cut unused streaming and coffee runs".into()),
		});

		let review = analyze_spending_cuts(
			"ent-1",
			"Personal",
			"GBP",
			as_of,
			90,
			target,
			&expenses,
			&[],
			&prefs,
			&[],
		);

		// Saved from spending > 0 relative to 12,000 baseline
		assert!(review.progress.saved_per_month_minor > 0);
		// Pret A Manger must land in frequent_spend, NOT recurring_charges!
		assert!(
			review
				.frequent_spend
				.iter()
				.any(|f| f.merchant_key == "pret a manger")
		);
		assert!(
			!review
				.recurring_charges
				.iter()
				.any(|r| r.merchant_key == "pret a manger")
		);
		// Netflix price increase detected
		let nf = review
			.recurring_charges
			.iter()
			.find(|r| r.merchant_key == "netflix")
			.expect("netflix recurring");
		assert!(nf.price_increased);
		assert_eq!(nf.price_increase_minor, 200);
		// Disney+ + Netflix overlapping category detected!
		assert!(
			review
				.possible_duplicates
				.iter()
				.any(|d| d.kind == "overlapping_category"
					&& d.merchants.iter().any(|m| m.contains("Disney+")))
		);
		// Same-window duplicate detected!
		assert!(
			review
				.possible_duplicates
				.iter()
				.any(|d| d.kind == "same_window_duplicate")
		);
		// CutFirst envelope ranked ahead of Enjoy envelope
		assert_eq!(review.envelope_trims[0].envelope_id, "env-subs");
		assert_eq!(review.envelope_trims[0].preference, EnjoyPreference::CutFirst);
		// Guardrails & wording lint across every generated string
		assert!(review.email_privacy_note.contains("does not connect to Gmail"));
		for dup in &review.possible_duplicates {
			assert!(
				find_wording_issues(&dup.title, &dup.explanation).is_empty(),
				"wording issue in dup: {dup:?}"
			);
		}
		for trim in &review.envelope_trims {
			assert!(
				find_wording_issues(&trim.envelope_name, &trim.explanation).is_empty(),
				"wording issue in trim: {trim:?}"
			);
		}
	}
}
