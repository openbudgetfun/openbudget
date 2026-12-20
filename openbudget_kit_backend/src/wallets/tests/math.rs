//! Ported from `test/unit/wallets/wallet_math_test.dart`.

use chrono::TimeZone;
use chrono::Utc;
use num_bigint::BigInt;

use crate::wallets::decimal::ExactDecimal;
use crate::wallets::math::*;

fn dec(text: &str) -> ExactDecimal {
	ExactDecimal::parse(text).unwrap()
}

#[test]
fn value_minor_keeps_raw_quantities_beyond_2_53_exact() {
	let value = value_minor(&"9007199254740993".parse().unwrap(), 9, &dec("1"), "USD").unwrap();
	assert_eq!(value, Some(900719925));
}

#[test]
fn value_minor_rounds_the_usd_minor_value_half_up_once() {
	assert_eq!(
		value_minor(&BigInt::from(1005), 3, &dec("1"), "USD").unwrap(),
		Some(101)
	);
}

#[test]
fn value_minor_rejects_a_negative_raw_quantity() {
	assert!(value_minor(&BigInt::from(-1), 9, &ExactDecimal::one(), "USD").is_err());
}

#[test]
fn value_minor_rejects_invalid_token_decimals() {
	assert!(value_minor(&BigInt::from(1), 37, &ExactDecimal::one(), "USD").is_err());
}

#[test]
fn value_minor_rejects_a_value_beyond_the_web_safe_range() {
	let result = value_minor(
		&BigInt::from(1_000_000_000),
		9,
		&dec("1000000000000000000"),
		"USD",
	);
	assert!(result.is_err());
}

#[test]
fn totals_round_a_provider_total_once_instead_of_a_derived_unit_price() {
	assert_eq!(total_value_minor(&dec("1.005"), "USD").unwrap(), Some(101));
}

#[test]
fn totals_derive_a_display_unit_price_from_a_total() {
	let price = unit_price_from_total(&dec("10"), &BigInt::from(3_000_000), 6).unwrap();
	assert_eq!(price.as_deref(), Some("3.33333333333333333"));
}

fn movement(from: &str, to: &str, amount: i64) -> TokenMovement {
	TokenMovement {
		mint: "mint".into(),
		from_account: from.into(),
		to_account: to.into(),
		amount_raw: BigInt::from(amount),
	}
}

fn holding(quantity: i64) -> PnlHolding {
	PnlHolding {
		asset_id: "mint".into(),
		quantity_raw: BigInt::from(quantity),
		decimals: 6,
		unit_price: dec("10"),
		currency_code: "USD".into(),
	}
}

#[test]
fn pnl_keeps_lots_in_raw_units_and_reports_exact_minor_estimates() {
	let estimate = estimate_pnl(
		"wallet",
		&[
			PnlTransaction {
				signature: "buy".into(),
				slot: 1,
				occurred_at: Some(Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()),
				movements: vec![movement("other", "wallet", 2_000_000)],
			},
			PnlTransaction {
				signature: "sell".into(),
				slot: 2,
				occurred_at: Some(Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap()),
				movements: vec![movement("wallet", "other", 1_000_000)],
			},
		],
		&[holding(1_000_000)],
	)
	.unwrap();
	let sell = &estimate.transactions["sell"];
	assert_eq!(sell.cost_basis_minor, 1000);
	assert_eq!(sell.proceeds_minor, 1000);
	assert_eq!(sell.realized_pnl_minor, 0);
	let mint = &estimate.holdings["mint"];
	assert_eq!(mint.cost_basis_minor, Some(1000));
	assert_eq!(mint.realized_pnl_minor, Some(0));
	assert_eq!(mint.currency_code, "USD");
}

#[test]
fn pnl_warns_about_a_disposal_larger_than_the_tracked_lots() {
	let estimate = estimate_pnl(
		"wallet",
		&[PnlTransaction {
			signature: "sell".into(),
			slot: 1,
			occurred_at: Some(Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()),
			movements: vec![movement("wallet", "other", 2_000_000)],
		}],
		&[holding(0)],
	)
	.unwrap();
	assert!(
		estimate
			.warnings
			.join(" ")
			.contains("disposal exceeded tracked basis quantity")
	);
}

#[test]
fn pnl_skips_every_estimate_when_a_holding_has_no_price() {
	let estimate = estimate_pnl("wallet", &[], &[]).unwrap();
	assert!(estimate.transactions.is_empty());
	assert!(estimate.holdings.is_empty());
}

#[test]
fn exact_decimal_reads_provider_numbers_to_fifteen_significant_digits() {
	assert_eq!(
		ExactDecimal::from_f64(1940.13).unwrap().to_string(),
		"1940.13"
	);
	assert_eq!(
		ExactDecimal::from_f64(0.1 + 0.2).unwrap().to_string(),
		"0.3"
	);
	assert_eq!(
		ExactDecimal::from_f64(2e-7).unwrap().to_string(),
		"0.0000002"
	);
	assert_eq!(ExactDecimal::from_f64(2000.0).unwrap().to_string(), "2000");
	assert!(ExactDecimal::from_f64(0.0).is_none());
	assert!(ExactDecimal::parse("0.00").is_none());
	assert!(ExactDecimal::parse("-1").is_none());
	assert!(ExactDecimal::parse("1e3").is_none());
	assert!(ExactDecimal::parse("1.").is_none());
}
