//! The paid plans OpenBudget sells and their fixed terms.
//!
//! The price is the same on every rail. Stores may show a local equivalent,
//! but the server meters the agent allowance in US dollars.

/// OpenBudget Plus: the id every rail's product or price configuration uses.
/// An entitlement with no plan id is Plus.
pub const PLUS_PLAN_ID: &str = "openbudget_plus_monthly";

/// OpenBudget Private: Plus with privacy mode. Stripe checkouts carry it as
/// `plan` metadata, and store products use it as their product id.
pub const PRIVATE_PLAN_ID: &str = "openbudget_private_monthly";

/// The plan ids the rails may report.
pub const PLAN_IDS: [&str; 2] = [PLUS_PLAN_ID, PRIVATE_PLAN_ID];

/// Monthly price of Plus in US cents: $20.00.
pub const PLUS_MONTHLY_PRICE_USD_CENTS: i64 = 2000;

/// Monthly price of Private in US cents: $30.00.
pub const PRIVATE_MONTHLY_PRICE_USD_CENTS: i64 = 3000;

/// Built-in agent usage included in each billing period, in micro-dollars
/// (one millionth of a US dollar): $5.00.
pub const INCLUDED_AGENT_USAGE_MICRO_USD: i64 = 5_000_000;

/// Whether `plan_id` names one of the plans OpenBudget sells.
#[must_use]
pub fn is_known_plan(plan_id: &str) -> bool {
	PLAN_IDS.contains(&plan_id)
}

/// Whether `plan_id` includes privacy mode. Only Private does; a missing plan
/// id is Plus.
#[must_use]
pub fn plan_includes_privacy(plan_id: Option<&str>) -> bool {
	plan_id == Some(PRIVATE_PLAN_ID)
}

/// Fixed terms of the Plus subscription on the Solana subscriptions program.
pub mod solana {
	/// 20 USDC, in the mint's six-decimal base units.
	pub const AMOUNT_BASE_UNITS: u64 = 20_000_000;

	/// 30 days, in seconds.
	pub const PERIOD_SECONDS: i64 = 30 * 24 * 60 * 60;

	/// 30 days, in hours, as the program stores plan terms.
	pub const PERIOD_HOURS: u64 = 30 * 24;
}

#[cfg(test)]
mod tests {
	use super::*;

	// billing_plan_test.dart: Given BillingPlan
	#[test]
	fn plus_costs_twenty_dollars_a_month() {
		assert_eq!(PLUS_MONTHLY_PRICE_USD_CENTS, 2000);
	}

	#[test]
	fn each_period_includes_five_dollars_of_agent_usage() {
		assert_eq!(INCLUDED_AGENT_USAGE_MICRO_USD, 5_000_000);
	}

	// billing_plan_test.dart: Given SolanaBillingPlan
	#[test]
	fn each_solana_period_charges_twenty_usdc_in_base_units() {
		assert_eq!(solana::AMOUNT_BASE_UNITS, 20_000_000);
	}

	#[test]
	fn each_solana_period_runs_for_thirty_days() {
		assert_eq!(solana::PERIOD_SECONDS, 30 * 24 * 60 * 60);
		assert_eq!(solana::PERIOD_HOURS, 30 * 24);
	}

	#[test]
	fn private_costs_thirty_dollars_and_only_private_includes_privacy() {
		assert_eq!(PRIVATE_MONTHLY_PRICE_USD_CENTS, 3000);
		assert!(plan_includes_privacy(Some(PRIVATE_PLAN_ID)));
		assert!(!plan_includes_privacy(Some(PLUS_PLAN_ID)));
		assert!(!plan_includes_privacy(None));
		assert!(is_known_plan(PLUS_PLAN_ID));
		assert!(is_known_plan(PRIVATE_PLAN_ID));
		assert!(!is_known_plan("openbudget_gold"));
	}
}
