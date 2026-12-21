//! What a sealed call may cost before it is sent, and what it is charged
//! once the enclave answers. Integer micro-dollars throughout: the reported
//! dollar cost is read as a decimal string, never as a float.

use super::config::MAX_OUTPUT_TOKENS;
use super::config::ModelRate;
use crate::api::guide::pricing::MAX_REPORTED_COMPLETION_TOKENS;
use crate::api::guide::pricing::MAX_REPORTED_PROMPT_TOKENS;
use crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD;

const MILLION: i128 = 1_000_000;

/// What the enclave reported a call cost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnclaveUsage {
	pub prompt_tokens: i64,
	pub completion_tokens: i64,
	/// The cost the enclave reported, rounded up to a whole micro-dollar.
	pub cost_micro_usd: Option<i64>,
	pub model: Option<String>,
}

enum Cost {
	Absent,
	Micro(i64),
	/// Negative, not a number, or infinite: the whole report is refused.
	Refused,
}

impl EnclaveUsage {
	/// Reads `X-Tinfoil-Usage-Metrics`, such as
	/// `prompt=67,completion=42,total=109,model=deepseek-v4-1-flash,cost_usd=0.0002`.
	///
	/// Returns `None` when the header is missing or says nothing usable, or
	/// reports a negative, non-finite or implausibly large figure.
	#[must_use]
	pub fn parse(header: Option<&str>) -> Option<Self> {
		let header = header?.trim();
		if header.is_empty() {
			return None;
		}
		let mut prompt = None;
		let mut completion = None;
		let mut cost = Cost::Absent;
		let mut model = None;
		for part in header.split(',') {
			let Some((key, value)) = part.split_once('=') else { continue };
			let key = key.trim().to_ascii_lowercase();
			if key.is_empty() {
				continue;
			}
			let value = value.trim();
			match key.as_str() {
				"prompt" => prompt = value.parse::<i64>().ok(),
				"completion" => completion = value.parse::<i64>().ok(),
				"cost_usd" => cost = decimal_micro_usd(value),
				"model" => model = Some(value.to_owned()),
				_ => {}
			}
		}
		let cost = match cost {
			Cost::Refused => return None,
			Cost::Absent => None,
			Cost::Micro(micro) => Some(micro),
		};
		if prompt.is_none() && completion.is_none() && cost.is_none() {
			return None;
		}
		let prompt = prompt.unwrap_or(0);
		let completion = completion.unwrap_or(0);
		if prompt < 0 || completion < 0 {
			return None;
		}
		// Counts no enclave call could produce are treated as no report, so
		// the call is charged its whole hold.
		if prompt > MAX_REPORTED_PROMPT_TOKENS || completion > MAX_REPORTED_COMPLETION_TOKENS {
			return None;
		}
		if cost.is_some_and(|c| c > INCLUDED_AGENT_USAGE_MICRO_USD) {
			return None;
		}
		Some(Self {
			prompt_tokens: prompt,
			completion_tokens: completion,
			cost_micro_usd: cost,
			model,
		})
	}
}

/// A decimal dollar amount such as `0.00081` or `2.1e-6`, in micro-dollars
/// rounded up. Text that is not a number at all counts as absent, as the
/// earlier server read it.
fn decimal_micro_usd(raw: &str) -> Cost {
	let lower = raw.to_ascii_lowercase();
	let unsigned = lower.trim_start_matches(['+', '-']);
	if matches!(unsigned, "nan" | "inf" | "infinity") {
		return Cost::Refused;
	}
	let (negative, body) = match lower.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, lower.strip_prefix('+').unwrap_or(&lower)),
	};
	let (mantissa, exponent) = match body.split_once('e') {
		Some((m, e)) => match e.parse::<i32>() {
			Ok(e) => (m, e),
			Err(_) => return Cost::Absent,
		},
		None => (body, 0),
	};
	let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
	if (whole.is_empty() && fraction.is_empty())
		|| !whole.bytes().all(|b| b.is_ascii_digit())
		|| !fraction.bytes().all(|b| b.is_ascii_digit())
	{
		return Cost::Absent;
	}
	let digits = format!("{whole}{fraction}");
	let digits = digits.trim_start_matches('0');
	if digits.is_empty() {
		return Cost::Micro(0);
	}
	if negative {
		return Cost::Refused;
	}
	// value = digits × 10^(exponent − fraction length); in micro-dollars
	// the power is 6 more.
	let Ok(fraction_len) = i32::try_from(fraction.len()) else {
		return Cost::Refused;
	};
	let power = i64::from(exponent) - i64::from(fraction_len) + 6;
	// More than 30 significant digits or a power past 30 is no real cost.
	if digits.len() > 30 || power > 30 {
		return Cost::Refused;
	}
	let Ok(number) = digits.parse::<i128>() else {
		return Cost::Refused;
	};
	let scale = u32::try_from(power.unsigned_abs()).unwrap_or(u32::MAX);
	let micro = if power >= 0 {
		number.checked_mul(10_i128.pow(scale))
	} else if scale > 38 {
		Some(1)
	} else {
		let divisor = 10_i128.pow(scale);
		Some((number + divisor - 1) / divisor)
	};
	micro
		.and_then(|m| i64::try_from(m).ok())
		.map_or(Cost::Refused, Cost::Micro)
}

/// The most a chat request of `body_bytes` can cost: every byte a token at
/// the input ceiling, plus the output cap at the output ceiling.
#[must_use]
pub fn chat_hold_micro_usd(rate: ModelRate, body_bytes: usize) -> i64 {
	let bytes = i128::try_from(body_bytes).unwrap_or(i128::MAX / 4);
	let numerator = bytes * i128::from(rate.input_micro_usd_per_million)
		+ i128::from(MAX_OUTPUT_TOKENS) * i128::from(rate.output_micro_usd_per_million);
	i64::try_from((numerator + MILLION - 1) / MILLION).unwrap_or(i64::MAX)
}

/// What to charge for a call the enclave answered.
///
/// The enclave's reported cost wins. Without one, the tokens it reported
/// are priced at the ceiling rates. Without either, the whole hold is
/// charged, so a reply that hides its usage never costs less.
#[must_use]
pub fn charge_micro_usd(usage: Option<&EnclaveUsage>, rate: Option<ModelRate>, hold_micro_usd: i64) -> i64 {
	let Some(usage) = usage else {
		return hold_micro_usd;
	};
	if let Some(reported) = usage.cost_micro_usd {
		return reported;
	}
	let Some(rate) = rate else {
		return hold_micro_usd;
	};
	let numerator = i128::from(usage.prompt_tokens) * i128::from(rate.input_micro_usd_per_million)
		+ i128::from(usage.completion_tokens) * i128::from(rate.output_micro_usd_per_million);
	i64::try_from((numerator + MILLION - 1) / MILLION).unwrap_or(hold_micro_usd)
}

#[cfg(test)]
mod tests {
	use super::*;

	const RATE: ModelRate = ModelRate {
		input_micro_usd_per_million: 1_000_000,
		output_micro_usd_per_million: 4_000_000,
	};

	// the earlier private_ai_rules_test: Given the enclave usage header
	#[test]
	fn then_tokens_model_and_cost_are_read_cost_rounded_up() {
		let usage = EnclaveUsage::parse(Some(
			"prompt=67,completion=42,total=109,model=deepseek-v4-1-flash,cost_usd=0.0000021",
		))
		.unwrap();
		assert_eq!(usage.prompt_tokens, 67);
		assert_eq!(usage.completion_tokens, 42);
		assert_eq!(usage.model.as_deref(), Some("deepseek-v4-1-flash"));
		assert_eq!(usage.cost_micro_usd, Some(3));
	}

	#[test]
	fn then_a_missing_or_meaningless_header_is_no_usage() {
		assert_eq!(EnclaveUsage::parse(None), None);
		assert_eq!(EnclaveUsage::parse(Some("")), None);
		assert_eq!(EnclaveUsage::parse(Some("model=x")), None);
	}

	#[test]
	fn then_negative_or_non_finite_values_are_refused() {
		assert_eq!(EnclaveUsage::parse(Some("prompt=-1,completion=2")), None);
		assert_eq!(EnclaveUsage::parse(Some("prompt=1,cost_usd=-0.1")), None);
		assert_eq!(EnclaveUsage::parse(Some("prompt=1,cost_usd=NaN")), None);
		assert_eq!(EnclaveUsage::parse(Some("prompt=1,cost_usd=Infinity")), None);
		assert_eq!(EnclaveUsage::parse(Some("prompt=1,cost_usd=-inf")), None);
	}

	#[test]
	fn decimal_costs_are_read_exactly_without_floating_point() {
		let micro = |raw: &str| match decimal_micro_usd(raw) {
			Cost::Micro(m) => Some(m),
			_ => None,
		};
		assert_eq!(micro("0.00081"), Some(810));
		assert_eq!(micro("0.0002"), Some(200));
		assert_eq!(micro("1"), Some(1_000_000));
		assert_eq!(micro("0.0000001"), Some(1));
		assert_eq!(micro("2.1e-6"), Some(3));
		assert_eq!(micro("2.1E-06"), Some(3));
		assert_eq!(micro("1e-30"), Some(1));
		assert_eq!(micro("1.5e0"), Some(1_500_000));
		assert_eq!(micro("0"), Some(0));
		assert_eq!(micro("-0"), Some(0));
		assert_eq!(micro(".5"), Some(500_000));
		assert_eq!(micro("abc"), None);
		assert_eq!(micro("1e400"), None);
		// Unreadable cost text is absent: the tokens still price the call.
		let usage = EnclaveUsage::parse(Some("prompt=1000,completion=0,cost_usd=abc")).unwrap();
		assert_eq!(usage.cost_micro_usd, None);
		assert_eq!(charge_micro_usd(Some(&usage), Some(RATE), 50_000), 1000);
	}

	#[test]
	fn implausible_reports_count_as_no_report() {
		assert_eq!(EnclaveUsage::parse(Some("prompt=99999999999,completion=1")), None);
		assert_eq!(EnclaveUsage::parse(Some("prompt=1,completion=99999999")), None);
		assert_eq!(EnclaveUsage::parse(Some("prompt=1,cost_usd=1000000")), None);
	}

	// the earlier private_ai_rules_test: Given what to charge for an answered call
	#[test]
	fn then_the_cost_the_enclave_reported_wins() {
		let usage = EnclaveUsage {
			prompt_tokens: 1000,
			completion_tokens: 1000,
			cost_micro_usd: Some(7),
			model: None,
		};
		assert_eq!(charge_micro_usd(Some(&usage), Some(RATE), 50_000), 7);
	}

	#[test]
	fn then_reported_tokens_are_priced_at_the_ceiling_rates() {
		let usage = EnclaveUsage {
			prompt_tokens: 1000,
			completion_tokens: 500,
			cost_micro_usd: None,
			model: None,
		};
		// 1000 x $1/M + 500 x $4/M = $0.003.
		assert_eq!(charge_micro_usd(Some(&usage), Some(RATE), 50_000), 3000);
	}

	#[test]
	fn then_a_reply_that_hides_its_usage_costs_the_whole_hold() {
		assert_eq!(charge_micro_usd(None, Some(RATE), 50_000), 50_000);
	}

	#[test]
	fn then_the_hold_covers_every_byte_as_a_token_and_the_output_cap() {
		// 10000 x $1/M + 8192 x $4/M = $0.042768.
		assert_eq!(chat_hold_micro_usd(RATE, 10_000), 42_768);
	}
}
