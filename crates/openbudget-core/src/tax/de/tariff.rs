//! The §32a EStG tariff and the assessment arithmetic around it: Soli,
//! children, Basisrente, commuting, capital income, Gewerbesteuer and §35.
//!
//! The quadratic zones use `i128` so the products stay exact, as the earlier
//! engine used arbitrary-precision integers.

use crate::tax::model::TaxBandSlice;

use super::tables::DeChildRules;
use super::tables::DeCommuterRules;
use super::tables::DeSolidaritySurcharge;
use super::tables::DeTariff;

const ZONE_ONE_OFFSET: i64 = 1400;
const ZONE_TWO_SLOPE_OFFSET: i64 = 2397;
const QUADRATIC_DENOMINATOR: i128 = 10_000_000_000;

/// Income tax on taxable income, floored to whole euros at both ends.
pub fn de_income_tax_minor(taxable_income_minor: i64, tariff: &DeTariff) -> i64 {
	let income = taxable_income_minor / 100;
	if income <= tariff.grundfreibetrag {
		return 0;
	}
	let euros = if income <= tariff.zone_one_end {
		first_zone(income, tariff)
	} else if income <= tariff.zone_two_end {
		second_zone(income, tariff)
	} else if income <= tariff.top_zone_start {
		linear_zone(income, 42, tariff.zone_three_offset_hundredths)
	} else {
		linear_zone(income, 45, tariff.zone_four_offset_hundredths)
	};
	euros * 100
}

pub fn de_marginal_rate_basis_points(taxable_income_minor: i64, tariff: &DeTariff) -> i64 {
	let income = taxable_income_minor / 100;
	if income <= tariff.grundfreibetrag {
		return 0;
	}
	if income <= tariff.zone_one_end {
		let excess = income - tariff.grundfreibetrag;
		return (2 * tariff.zone_one_coefficient_hundredths * excess) / 1_000_000 + ZONE_ONE_OFFSET;
	}
	if income <= tariff.zone_two_end {
		let excess = income - tariff.zone_one_end;
		return (2 * tariff.zone_two_coefficient_hundredths * excess) / 1_000_000
			+ ZONE_TWO_SLOPE_OFFSET;
	}
	if income <= tariff.top_zone_start {
		4200
	} else {
		4500
	}
}

/// The tax by tariff zone, each slice the difference of two tariff results.
pub fn de_tariff_slices(taxable_income_minor: i64, tariff: &DeTariff) -> Vec<TaxBandSlice> {
	let income = taxable_income_minor / 100;
	if income <= tariff.grundfreibetrag {
		return Vec::new();
	}
	let boundaries: Vec<i64> = [
		tariff.grundfreibetrag,
		tariff.zone_one_end,
		tariff.zone_two_end,
		tariff.top_zone_start,
		income,
	]
	.iter()
	.map(|v| (*v).min(income))
	.collect();
	const LABELS: [&str; 4] = [
		"Stufe 1: Eingangssatz 14 %",
		"Stufe 2: Progressionsstufe",
		"Stufe 3: 42 %",
		"Stufe 4: 45 %",
	];
	let mut slices = Vec::new();
	for (index, label) in LABELS.iter().enumerate() {
		let start = boundaries[index];
		let end = boundaries[index + 1];
		if end <= start {
			continue;
		}
		let base = end - start;
		let tax = de_income_tax_minor(end * 100, tariff) - de_income_tax_minor(start * 100, tariff);
		slices.push(TaxBandSlice {
			label: (*label).to_string(),
			base_minor: base * 100,
			rate_basis_points: tax * 10_000 / (base * 100),
			tax_minor: tax,
		});
	}
	slices
}

fn first_zone(income: i64, tariff: &DeTariff) -> i64 {
	let excess = i128::from(income - tariff.grundfreibetrag);
	let numerator = (i128::from(tariff.zone_one_coefficient_hundredths) * excess
		+ i128::from(ZONE_ONE_OFFSET * 1_000_000))
		* excess;
	divide(numerator)
}

fn second_zone(income: i64, tariff: &DeTariff) -> i64 {
	let excess = i128::from(income - tariff.zone_one_end);
	let numerator = (i128::from(tariff.zone_two_coefficient_hundredths) * excess
		+ i128::from(ZONE_TWO_SLOPE_OFFSET * 1_000_000))
		* excess
		+ i128::from(tariff.zone_two_offset_hundredths) * 100_000_000;
	divide(numerator)
}

fn linear_zone(income: i64, rate_percent: i64, offset_hundredths: i64) -> i64 {
	(rate_percent * income - offset_hundredths) / 100
}

fn divide(numerator: i128) -> i64 {
	i64::try_from(numerator / QUADRATIC_DENOMINATOR).expect("tariff fits in i64")
}

/// Soli: nothing up to the Freigrenze, then the lower of 5.5% and the
/// Milderungszone rate on the excess.
pub fn de_solidarity_surcharge_minor(
	income_tax_minor: i64,
	freigrenze_minor: i64,
	rules: &DeSolidaritySurcharge,
) -> i64 {
	if income_tax_minor <= freigrenze_minor {
		return 0;
	}
	let proportional = income_tax_minor * rules.rate_basis_points / 10_000;
	let mild = (income_tax_minor - freigrenze_minor) * rules.mild_rate_basis_points / 10_000;
	proportional.min(mild)
}

pub fn de_child_allowance_minor(
	children: i64,
	joint_assessment: bool,
	rules: &DeChildRules,
) -> i64 {
	if children <= 0 {
		return 0;
	}
	let per_child = if joint_assessment {
		rules.kinderfreibetrag_per_child_minor
	} else {
		rules.kinderfreibetrag_per_child_minor / 2
	};
	children * per_child
}

pub fn de_kindergeld_minor(children: i64, rules: &DeChildRules) -> i64 {
	if children <= 0 {
		0
	} else {
		children * 12 * rules.kindergeld_monthly_minor
	}
}

pub fn de_basisrente_cap_minor(
	basisrente_max_minor: i64,
	joint_assessment: bool,
	statutory_pension_minor: i64,
) -> i64 {
	(basisrente_max_minor * if joint_assessment { 2 } else { 1 } - statutory_pension_minor).max(0)
}

pub fn de_entfernungspauschale_minor(days: i64, km_one_way: i64, rules: &DeCommuterRules) -> i64 {
	if days <= 0 || km_one_way <= 0 {
		return 0;
	}
	let mut per_day = 0;
	for tier in rules.tiers {
		if km_one_way < tier.from_km {
			continue;
		}
		let tier_km = match tier.to_km {
			None => km_one_way - tier.from_km + 1,
			Some(to_km) => km_one_way.min(to_km) - tier.from_km + 1,
		};
		if tier_km > 0 {
			per_day += tier_km * tier.minor_per_km;
		}
	}
	(per_day * days).min(rules.annual_cap_minor)
}

/// Abgeltungsteuer: 25%, or `income / (4 + k)` with church tax rate k.
pub fn de_capital_income_tax_minor(base_minor: i64, church_tax_rate_basis_points: i64) -> i64 {
	if base_minor <= 0 {
		return 0;
	}
	if church_tax_rate_basis_points <= 0 {
		return base_minor / 4;
	}
	base_minor * 10_000 / (40_000 + church_tax_rate_basis_points)
}

pub fn de_capital_income_soli_minor(capital_income_tax_minor: i64) -> i64 {
	capital_income_tax_minor * 55 / 1000
}

/// Gewerbeertrag floored to 100 euro, less the Freibetrag, times the
/// Messzahl. The result is in cents.
pub fn de_trade_tax_messbetrag_minor(
	profit_minor: i64,
	free_amount_minor: i64,
	messzahl_basis_points: i64,
) -> i64 {
	let euros = profit_minor / 100;
	let rounded_down = (euros / 100) * 100;
	let free = free_amount_minor / 100;
	let reduced = if rounded_down > free {
		rounded_down - free
	} else {
		0
	};
	reduced * messzahl_basis_points / 100
}

pub fn de_trade_tax_minor(messbetrag_minor: i64, hebesatz: i64) -> i64 {
	messbetrag_minor * hebesatz / 100
}

/// §35: four times the Messbetrag, capped by the Gewerbesteuer and by the
/// income tax share of the business income.
pub fn de_section_35_credit_minor(
	income_tax_minor: i64,
	business_profit_minor: i64,
	positive_income_minor: i64,
	trade_tax_minor: i64,
	messbetrag_minor: i64,
) -> i64 {
	if business_profit_minor <= 0 || messbetrag_minor <= 0 {
		return 0;
	}
	let mut credit = (messbetrag_minor * 4).min(trade_tax_minor);
	if positive_income_minor > 0 {
		credit = credit.min(income_tax_minor * business_profit_minor / positive_income_minor);
	}
	credit.min(income_tax_minor)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::tax::de::tables::DE_TAX_TABLE_2026;

	#[test]
	fn the_2026_tariff_is_zero_up_to_the_grundfreibetrag_and_continuous_after() {
		let tariff = DE_TAX_TABLE_2026.tariff;
		assert_eq!(de_income_tax_minor(1_234_800, &tariff), 0);
		// Zone 5 is linear: 45% of x less the offset, floored to euros.
		let zone_four = de_income_tax_minor(30_000_000, &tariff);
		assert_eq!(zone_four, (45 * 300_000 - 1_947_038) / 100 * 100);
	}
}
