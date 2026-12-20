//! Prices for the built-in OpenCode Zen provider, in micro-dollars per
//! million tokens. A micro-dollar is a millionth of a US dollar.

/// The model priced by this rate card.
pub const ZEN_MODEL: &str = "deepseek-v4.1-flash";

/// Uncached input tokens.
pub const INPUT_MICRO_USD_PER_MILLION_TOKENS: i128 = 300_000;

/// Cached input tokens, which the provider bills far cheaper.
pub const CACHED_INPUT_MICRO_USD_PER_MILLION_TOKENS: i128 = 6_000;

/// Completion tokens.
pub const OUTPUT_MICRO_USD_PER_MILLION_TOKENS: i128 = 1_200_000;

/// Sanity bounds on provider reports, with room beyond dispatch estimates.
pub const MAX_REPORTED_PROMPT_TOKENS: i64 = 2_000_000;
pub const MAX_REPORTED_COMPLETION_TOKENS: i64 = 131_072;

const TOKENS_PER_MILLION: i128 = 1_000_000;

/// A cost that does not fit the database's 64-bit integer column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Usage cost exceeds the database integer range.")]
pub struct CostOverflow;

/// The cost of one call in micro-dollars, rounded up.
///
/// Negative counts never make a call cheaper and cached tokens above the
/// prompt are clamped to it. Integer math keeps the charge exact; the
/// products are taken in 128 bits so large reports cannot wrap.
///
/// # Errors
///
/// [`CostOverflow`] when the result does not fit an `i64`.
pub fn cost_micro_usd(
	prompt_tokens: i64,
	cached_tokens: i64,
	completion_tokens: i64,
) -> Result<i64, CostOverflow> {
	let prompt = i128::from(prompt_tokens.max(0));
	let completion = i128::from(completion_tokens.max(0));
	let cached = i128::from(cached_tokens.max(0)).min(prompt);
	let uncached = prompt - cached;
	let numerator = uncached * INPUT_MICRO_USD_PER_MILLION_TOKENS
		+ cached * CACHED_INPUT_MICRO_USD_PER_MILLION_TOKENS
		+ completion * OUTPUT_MICRO_USD_PER_MILLION_TOKENS;
	let cost = (numerator + TOKENS_PER_MILLION - 1) / TOKENS_PER_MILLION;
	i64::try_from(cost).map_err(|_| CostOverflow)
}

#[cfg(test)]
mod tests {
	use super::*;

	// the earlier agent_pricing_test: Given AgentPricing
	#[test]
	fn prices_large_intermediate_products_without_signed_overflow() {
		assert_eq!(cost_micro_usd(0, 0, 8_000_000_000_000), Ok(9_600_000_000_000));
		assert_eq!(cost_micro_usd(0, 0, i64::MAX), Err(CostOverflow));
	}

	#[test]
	fn then_uncached_input_cached_input_and_output_are_priced_apart() {
		// 800 x 300000 + 200 x 6000 + 500 x 1200000 = 841200000, rounded up.
		assert_eq!(cost_micro_usd(1000, 200, 500), Ok(842));
	}

	#[test]
	fn then_an_absent_cached_token_count_is_treated_as_zero() {
		assert_eq!(cost_micro_usd(1000, 0, 0), Ok(300));
	}

	#[test]
	fn then_a_fraction_of_a_micro_dollar_rounds_up() {
		assert_eq!(cost_micro_usd(0, 0, 1), Ok(2));
	}

	#[test]
	fn then_a_zero_token_call_costs_nothing() {
		assert_eq!(cost_micro_usd(0, 0, 0), Ok(0));
	}

	#[test]
	fn then_cached_tokens_above_the_prompt_are_clamped() {
		assert_eq!(cost_micro_usd(100, 500, 0), cost_micro_usd(100, 100, 0));
	}

	#[test]
	fn then_negative_token_counts_never_make_a_call_cheaper() {
		assert_eq!(cost_micro_usd(-5, -5, -5), Ok(0));
	}

	#[test]
	fn then_the_first_micro_dollar_is_charged_exactly_at_three_and_a_third_million_input_tokens() {
		assert_eq!(cost_micro_usd(3_333_333, 0, 0), Ok(1_000_000));
	}
}
