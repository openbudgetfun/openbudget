//! Financial planning calculators: life goals, home & car purchase planners,
//! mortgage amortization, rent-vs-buy, what-if cashflow forecasting, and
//! imagine-future take-home estimates.

use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalPlanResult {
	pub target_minor: i64,
	pub current_saved_minor: i64,
	pub remaining_minor: i64,
	pub months_remaining: i32,
	pub monthly_needed_minor: i64,
	pub projected_at_current_pace_minor: i64,
	pub on_track: bool,
}

/// Computes integer-minor-unit monthly saving needed for a life goal.
#[must_use]
pub fn compute_goal_plan(
	target_minor: i64,
	current_saved_minor: i64,
	months_remaining: i32,
	current_monthly_contribution_minor: i64,
	annual_growth_bps: i32,
) -> GoalPlanResult {
	let months = months_remaining.max(1);
	let remaining = (target_minor - current_saved_minor).max(0);
	let monthly_needed = (remaining + i64::from(months) - 1) / i64::from(months);

	// Simple monthly compounding projection in integer minor units.
	let mut balance = current_saved_minor.max(0);
	for _ in 0..months {
		let interest =
			(i128::from(balance) * i128::from(annual_growth_bps.max(0)) / (12 * 10_000)) as i64;
		balance = balance
			.saturating_add(interest)
			.saturating_add(current_monthly_contribution_minor.max(0));
	}

	GoalPlanResult {
		target_minor,
		current_saved_minor,
		remaining_minor: remaining,
		months_remaining: months,
		monthly_needed_minor: monthly_needed,
		projected_at_current_pace_minor: balance,
		on_track: balance >= target_minor,
	}
}

/// Computes fixed-rate monthly mortgage/loan repayment in minor units.
#[must_use]
pub fn monthly_loan_payment_minor(
	principal_minor: i64,
	annual_rate_bps: i32,
	term_months: i32,
) -> i64 {
	if principal_minor <= 0 || term_months <= 0 {
		return 0;
	}
	if annual_rate_bps <= 0 {
		return (principal_minor + i64::from(term_months) - 1) / i64::from(term_months);
	}
	level_payment(
		principal_minor,
		annual_rate_bps.into(),
		term_months as usize,
	)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastPoint {
	pub month_index: i32,
	pub net_cashflow_minor: i64,
	pub cumulative_balance_minor: i64,
}

/// Projects a simple what-if monthly balance trajectory.
#[must_use]
pub fn forecast_what_if(
	starting_balance_minor: i64,
	monthly_income_minor: i64,
	monthly_expenses_minor: i64,
	monthly_spending_cut_minor: i64,
	annual_return_bps: i32,
	months: i32,
) -> Vec<ForecastPoint> {
	let count = months.clamp(1, 360);
	let mut balance = starting_balance_minor;
	let mut points = Vec::with_capacity(count as usize);
	let net_monthly =
		monthly_income_minor - (monthly_expenses_minor - monthly_spending_cut_minor).max(0);
	for m in 1..=count {
		let growth = if balance > 0 && annual_return_bps > 0 {
			(i128::from(balance) * i128::from(annual_return_bps) / (12 * 10_000)) as i64
		} else {
			0
		};
		balance = balance.saturating_add(net_monthly).saturating_add(growth);
		points.push(ForecastPoint {
			month_index: m,
			net_cashflow_minor: net_monthly + growth,
			cumulative_balance_minor: balance,
		});
	}
	points
}

/// Estimates monthly take-home pay for "Imagine future" scenarios using the
/// jurisdiction's tax pack.
#[must_use]
pub fn estimate_monthly_take_home_minor(
	country_code: &str,
	currency_code: &str,
	annual_gross_minor: i64,
) -> i64 {
	let profile = crate::tax::TaxProfileConfig {
		jurisdiction: country_code.to_owned(),
		entity_kind: "individual".into(),
		..Default::default()
	};
	let report = crate::tax::compute_tax_report(
		&profile,
		currency_code,
		2026,
		&crate::tax::TaxCategoryTotals {
			employment_income_minor: annual_gross_minor.max(0),
			..Default::default()
		},
	);
	((annual_gross_minor - report.total_liability_minor).max(0)) / 12
}

/// Principal and payment are in the same currency. Keep the annuity ratio
/// exact until rounding the regular payment to the nearest minor unit.
pub fn level_payment(principal: i64, rate: i64, term: usize) -> i64 {
	use num_bigint::BigUint;
	if principal <= 0 || term == 0 {
		return principal.max(0);
	}
	let term = term.min(1200);
	if rate <= 0 {
		return (principal - 1) / term as i64 + 1;
	}
	let d = BigUint::from(120000u32);
	let a = (&d + rate as u64).pow(term as u32);
	let denominator = (&a - d.pow(term as u32)) * d;
	let n = a * principal as u64 * rate as u64;
	((n + &denominator / 2u8) / denominator)
		.try_into()
		.unwrap_or(i64::MAX)
}

pub fn monthly_interest(balance: i64, bps: i64) -> i64 {
	((i128::from(balance.max(0)) * i128::from(bps.max(0)) + 60000) / 120000) as i64
}

#[derive(Clone, Copy, Default)]
pub struct LoanMonth {
	pub payment: i64,
	pub interest: i64,
	pub extra: i64,
	pub balance: i64,
}

/// Deferred capital accrues interest separately and remains due at maturity.
pub fn amortise(
	principal: i64,
	deferred: i64,
	term: usize,
	initial: i64,
	fix: usize,
	reset: i64,
	extra: i64,
) -> Vec<LoanMonth> {
	let mut rows = vec![];
	let mut balance = principal - deferred;
	let mut payment = 0;
	for m in 0..term {
		let rate = if m < fix { initial } else { reset };
		if m == 0 || m == fix && reset != initial {
			payment = level_payment(balance, rate, term - m)
		}
		let charged = monthly_interest(balance, rate);
		let interest = charged + monthly_interest(deferred, rate);
		let capital = if m + 1 == term {
			balance
		} else {
			(payment - charged).clamp(0, balance)
		};
		balance -= capital;
		let extra = extra.min(balance);
		balance -= extra;
		rows.push(LoanMonth {
			payment: interest + capital,
			interest,
			extra,
			balance: balance + deferred,
		});
		if balance + deferred == 0 {
			break;
		}
	}
	rows
}

/// A monthly multiplier in fixed point. Binary search the twelfth root
/// of the annual factor so an annual percentage is effective, not nominal.
pub const SCALE: i128 = 1_000_000_000_000_000_000;
pub fn monthly_factor(bps: i64) -> i128 {
	if bps == 0 {
		return SCALE;
	}
	let target = SCALE + i128::from(bps) * SCALE / 10000;
	let (mut lo, mut hi) = (0, 2 * SCALE);
	while hi - lo > 1 {
		let mid = (lo + hi) / 2;
		let mut x = SCALE;
		for _ in 0..12 {
			x = x * mid / SCALE;
			if x > target && mid >= SCALE {
				break;
			}
		}
		if x <= target { lo = mid } else { hi = mid }
	}
	lo
}

/// Multiply without overflowing the intermediate product for large balances.
pub fn grow(scaled: i128, factor: i128) -> i128 {
	(scaled / SCALE) * factor + (scaled % SCALE) * factor / SCALE
}
pub fn saving_needed(remaining: i64, months: i32, bps: i64) -> i64 {
	if remaining <= 0 {
		return 0;
	}
	let f = monthly_factor(bps);
	let mut units = 0;
	for _ in 0..months.max(1) {
		units = grow(units, f) + SCALE
	}
	((i128::from(remaining) * SCALE + units - 1) / units) as i64
}

/// Single-earner illustrations only. Work and currency travel with each
/// estimate so foreign currency amounts never enter a domestic tax band.
#[derive(Clone, Copy)]
pub struct PayRules<'a> {
	pub country: &'a str,
	pub currency: &'a str,
	pub year: i32,
	pub scottish: bool,
}
#[derive(Default)]
pub struct Pay {
	pub gross: i64,
	pub lines: Vec<(&'static str, &'static str, i64)>,
	pub year: String,
	pub notes: Vec<String>,
	pub sources: Vec<&'static str>,
}
impl Pay {
	pub fn total(&self, kind: &str) -> i64 {
		self.lines.iter().filter(|l| l.1 == kind).map(|l| l.2).sum()
	}

	pub fn net(&self) -> i64 {
		self.gross - self.total("tax") - self.total("contribution")
	}
}
fn share(n: i64, bps: i64) -> i64 {
	(i128::from(n.max(0)) * i128::from(bps) / 10000) as i64
}
fn band_tax(taxable: i64, ceilings: &[i64], rates: &[i64]) -> i64 {
	let mut lower = 0;
	let mut tax = 0;
	for (i, &bps) in rates.iter().enumerate() {
		let top = ceilings.get(i).copied().unwrap_or(taxable).min(taxable);
		tax += share(top - lower, bps);
		if top >= taxable {
			break;
		}
		lower = top;
	}
	tax
}
impl PayRules<'_> {
	pub fn supported(self) -> bool {
		matches!(
			(self.country, self.currency),
			("GB", "GBP") | ("US", "USD") | ("DE", "EUR") | ("NG", "NGN")
		)
	}

	pub fn estimate(self, gross: i64, independent: bool) -> Pay {
		let year = self.year.clamp(2025, 2026);
		let mut p = Pay {
			gross,
			year: year.to_string(),
			..Default::default()
		};
		if !self.supported() {
			p.year.clear();
			p.notes.push(format!(
				"There are no tax rules for {} in {} yet. Figures are before tax.",
				self.country, self.currency
			));
			return p;
		}
		let lines = &mut p.lines;
		match self.country {
			"GB" => {
				let allowance = (1257000 - (gross - 10000000).max(0) / 200 * 100).max(0);
				let taxable = (gross - allowance).max(0) / 100 * 100;
				let tax = if self.scottish {
					let (starter, basic) = if year == 2025 {
						(282700, 1492100)
					} else {
						(396700, 1695600)
					};
					band_tax(
						taxable,
						&[starter, basic, 3109200, 6243000, 12514000],
						&[1900, 2000, 2100, 4200, 4500, 4800],
					)
				} else {
					band_tax(taxable, &[3770000, 12514000], &[2000, 4000, 4500])
				};
				let nic = share(
					gross.min(5027000) - 1257000,
					if independent { 600 } else { 800 },
				) + share(gross - 5027000, 200);
				lines.push((
					if self.scottish {
						"Income tax (Scottish rates)"
					} else {
						"Income tax"
					},
					"tax",
					tax,
				));
				lines.push((
					if independent {
						"National Insurance (Class 4)"
					} else {
						"National Insurance (Class 1)"
					},
					"contribution",
					nic,
				));
				p.year = format!("{year}/{}", year % 100 + 1);
				p.notes = vec![
					format!("Uses {} rates.", p.year),
					"One earner with no pension, student loan or other income.".into(),
				];
				p.sources = vec![
					"https://www.gov.uk/income-tax-rates",
					"https://www.gov.uk/national-insurance-rates-letters",
					"https://www.gov.uk/self-employed-national-insurance-rates",
				];
			}
			"US" => {
				let (base, deduction, ceilings) = if year == 2025 {
					(
						17610000,
						1575000,
						[1192500, 4847500, 10335000, 19730000, 25052500, 62635000],
					)
				} else {
					(
						18450000,
						1610000,
						[1240000, 5040000, 10570000, 20177500, 25622500, 64060000],
					)
				};
				let mut taxable = gross - deduction;
				if independent {
					let earnings = share(gross, 9235);
					let se = share(earnings.min(base), 1240) + share(earnings, 290);
					taxable -= se / 2;
					lines.push(("Self-employment tax", "contribution", se));
					let additional = share(earnings - 20000000, 90);
					if additional > 0 {
						lines.push(("Additional Medicare", "contribution", additional))
					}
					p.notes
						.push("The qualified business income deduction is not included.".into())
				} else {
					lines.push((
						"Social Security (6.2%)",
						"contribution",
						share(gross.min(base), 620),
					));
					lines.push((
						"Medicare",
						"contribution",
						share(gross, 145) + share(gross - 20000000, 90),
					));
				}
				lines.insert(
					0,
					(
						"Federal income tax",
						"tax",
						band_tax(
							taxable,
							&ceilings,
							&[1000, 1200, 2200, 2400, 3200, 3500, 3700],
						),
					),
				);
				p.notes.extend([format!("Federal tax only, filing single, for {year}."),"Uses the standard deduction and bracket estimates. State and local income taxes are not included.".into()]);
				p.sources = vec![
					"https://www.irs.gov/filing/federal-income-tax-rates-and-brackets",
					"https://www.ssa.gov/oact/cola/cbb.html",
					"https://www.irs.gov/taxtopics/tc560",
				];
			}
			"DE" => {
				let mut taxable = gross - 3600;
				p.notes
					.push(format!("Single, tax class I, no church tax, for {year}."));
				if !independent {
					let pension = share(gross.min(10140000), 930);
					let health = share(gross.min(6975000), 875);
					let care = share(gross.min(6975000), 240);
					lines.extend([
						("Pension insurance", "contribution", pension),
						("Health insurance", "contribution", health),
						("Care insurance", "contribution", care),
						(
							"Unemployment insurance",
							"contribution",
							share(gross.min(10140000), 130),
						),
					]);
					taxable -= 123000 + pension + health * 96 / 100 + care;
					p.notes.push("Social insurance uses 2026 rates and caps, the average health Zusatzbeitrag of 2.9% and the childless care surcharge.".into())
				} else {
					p.notes.push(
						"Health, care and pension cover paid privately are not included.".into(),
					)
				}
				let x = taxable.max(0) / 100;
				let (start, end, coefficient, offset, limit) = if year == 2025 {
					(17443, 68480, 17664, 101513, 1995000)
				} else {
					(17799, 69878, 17310, 103487, 2035000)
				};
				let tax = if x > start && x <= end {
					// Retain the fractional offset until the final whole-euro floor.
					let z = x - start;
					((coefficient * z + 2397000000) * z + offset * 100000000) / 10000000000
				} else {
					crate::tax::de_estg_32a_euros(x, year)
				} * 100;
				let soli = share(tax, 550).min(share(tax - limit, 1190));
				lines.insert(0, ("Income tax", "tax", tax));
				if soli > 0 {
					lines.insert(1, ("Solidarity surcharge", "tax", soli))
				}
				p.sources = vec![
					"https://www.gesetze-im-internet.de/estg/__32a.html",
					"https://www.gesetze-im-internet.de/svbezgrv_2026/__4.html",
					"https://www.tk.de/firmenkunden/service/fachthemen/newsletter-bestellen/gesetzlicher-durchschnittlicher-zusatzbeitragssatz-2074060",
				];
			}
			"NG" => {
				p.year = self.year.max(2026).to_string();
				p.notes
					.push("Nigeria Tax Act 2025 bands. No rent relief, NHF or NHIS.".into());
				let pension = if independent { 0 } else { share(gross, 800) };
				lines.push((
					"Personal income tax",
					"tax",
					band_tax(
						gross - pension,
						&[80000000, 300000000, 1200000000, 2500000000, 5000000000],
						&[0, 1500, 1800, 2100, 2300, 2500],
					),
				));
				if !independent {
					lines.push(("Pension (8%)", "contribution", pension));
					p.notes
						.push("The 8% pension is taken on all pay, not only basic pay.".into())
				}
				p.sources = vec![
					"https://taxsummaries.pwc.com/nigeria/individual/significant-developments",
					"https://www.pencom.gov.ng/wp-content/uploads/2018/04/FAQ-CPS-reviewed.-17-Apr.-2018.pdf",
				];
			}
			_ => unreachable!(),
		}
		if self.year > 2026 {
			p.notes.push("Later years may change.".into())
		}
		p
	}

	pub fn gross_for(self, net: i64, independent: bool) -> Option<i64> {
		if net <= 0 {
			return Some(0);
		}
		let mut low = 0;
		let mut high = (net - 1) / 100 + 1;
		while self.estimate(high.checked_mul(100)?, independent).net() < net {
			low = high;
			high = high.checked_mul(2)?
		}
		while low < high {
			let mid = low + (high - low) / 2;
			if self.estimate(mid * 100, independent).net() >= net {
				high = mid
			} else {
				low = mid + 1
			}
		}
		Some(low * 100)
	}
}
