//! Amount formatting helpers for budgets, accounts, and envelope activity.

use openbudget_money::CURRENCIES;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_for_code;

/// Include the code when another supported currency uses the same symbol.
pub(crate) fn budget_amount(minor: i64, code: &str) -> String {
	let formatted = format_minor_for_code(minor, code);
	let ambiguous = currency_for_code(code).is_some_and(|currency| {
		CURRENCIES
			.iter()
			.any(|other| other.code != currency.code && other.symbol == currency.symbol)
	});

	if ambiguous {
		return format!("{code} {formatted}");
	}

	formatted
}

/// An account's balance as people say it: what a credit card owes reads
/// "£120.00 owed" rather than "-£120.00". Other balances keep their sign.
pub(crate) fn account_figure(kind: &str, minor: i64, code: &str) -> String {
	owed_or(kind, minor, code, budget_amount)
}

/// [`account_figure`] with the amount written by `format`.
pub(crate) fn owed_or(kind: &str, minor: i64, code: &str, format: fn(i64, &str) -> String) -> String {
	if kind == "creditCard" && minor < 0 {
		format!("{} owed", format(minor.saturating_neg(), code))
	} else {
		format(minor, code)
	}
}

/// An amount that always names its currency, "USD $1,240.00": for money
/// held outside the budget, which may be in any currency.
pub(crate) fn named_amount(minor: i64, code: &str) -> String {
	let amount = budget_amount(minor, code);
	if amount.contains(code) {
		amount
	} else {
		format!("{code} {amount}")
	}
}

/// Activity as the app shows it everywhere: spending as the plain figure,
/// with no minus sign, and money coming back in marked "+".
pub(crate) fn activity_amount(minor: i64, currency_code: &str) -> String {
	if minor > 0 {
		format!("+{}", budget_amount(minor, currency_code))
	} else {
		budget_amount(minor.saturating_neg(), currency_code)
	}
}

#[cfg(test)]
mod tests {
	use super::account_figure;
	use super::activity_amount;
	use super::budget_amount;
	use super::named_amount;

	#[test]
	fn formats_and_disambiguates_budget_amounts() {
		assert_eq!(budget_amount(-1234, "JPY"), "-¥1,234");
		assert_eq!(budget_amount(1234, "SEK"), "SEK kr\u{a0}12.34");
		assert_eq!(
			budget_amount(i64::MAX, "GBP"),
			"£92,233,720,368,547,758.07"
		);
		assert_eq!(
			budget_amount(i64::MIN, "GBP"),
			"-£92,233,720,368,547,758.08"
		);
	}

	#[test]
	fn formats_account_named_and_activity_amounts() {
		assert_eq!(account_figure("creditCard", -12_000, "GBP"), "£120.00 owed");
		assert_eq!(account_figure("checking", -12_000, "GBP"), "-£120.00");
		assert_eq!(named_amount(124_000, "GBP"), "GBP £1,240.00");
		assert_eq!(named_amount(1234, "SEK"), "SEK kr\u{a0}12.34");
		assert_eq!(activity_amount(500, "GBP"), "+£5.00");
		assert_eq!(activity_amount(-500, "GBP"), "£5.00");
		assert_eq!(activity_amount(0, "GBP"), "£0.00");
	}
}
