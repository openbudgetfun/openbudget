//! Planning calculators shared by goals, purchases and imagined futures:
//! loan payments, growth and take-home pay. What-if forecasts live in
//! [`crate::what_if`].

use crate::tax::de::tables::DE_SUPPORTED_START_YEARS;
use crate::tax::de::tables::de_table;
use crate::tax::de::tariff::de_income_tax_minor;
use crate::tax::de::tariff::de_solidarity_surcharge_minor;
use crate::tax::gb::rates::GB_SUPPORTED_START_YEARS;
use crate::tax::gb::rates::compute_gb_income_tax;
use crate::tax::gb::rates::gb_rates;
use crate::tax::ng::rates::NG_SUPPORTED_START_YEARS;
use crate::tax::ng::rates::ng_table;
use crate::tax::pack::TaxBand;
use crate::tax::pack::apply_tax_bands;
use crate::tax::pack::sum_band_tax;
use crate::tax::profile::UsFilingStatus;
use crate::tax::us::tables::US_SUPPORTED_START_YEARS;
use crate::tax::us::tables::us_table;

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
fn band_tax(taxable: i64, bands: &[TaxBand]) -> i64 {
	sum_band_tax(&apply_tax_bands(taxable, bands, 0))
}

/// The first and last year `country` has rules for. An estimate for any other
/// year uses the nearest one.
fn rule_years(country: &str) -> (i32, i32) {
	let years = match country {
		"GB" => GB_SUPPORTED_START_YEARS,
		"US" => US_SUPPORTED_START_YEARS,
		"DE" => DE_SUPPORTED_START_YEARS,
		// The Nigeria Tax Act's bands start in 2026. An imagined future looks
		// ahead, so an earlier year uses them too.
		_ => return (2026, NG_SUPPORTED_START_YEARS[NG_SUPPORTED_START_YEARS.len() - 1]),
	};
	(years[0], years[years.len() - 1])
}

impl PayRules<'_> {
	pub fn supported(self) -> bool {
		matches!(
			(self.country, self.currency),
			("GB", "GBP") | ("US", "USD") | ("DE", "EUR") | ("NG", "NGN")
		)
	}

	/// Reads every rate and allowance from the tax packs' own tables, so an
	/// estimate here and the tax report agree.
	pub fn estimate(self, gross: i64, independent: bool) -> Pay {
		let (first, last) = rule_years(self.country);
		let year = self.year.clamp(first, last);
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
				let rates = gb_rates(year).expect("a table for every supported year");
				let tax = compute_gb_income_tax(&rates, self.scottish, gross, 0, 0, 0, 0)
					.total_tax_minor();
				let (from, to, main, upper) = if independent {
					(
						rates.class4_lower_profits_limit_minor,
						rates.class4_upper_profits_limit_minor,
						rates.class4_lower_rate_basis_points,
						rates.class4_upper_rate_basis_points,
					)
				} else {
					(
						rates.class1_primary_threshold_minor,
						rates.class1_upper_earnings_limit_minor,
						rates.class1_employee_rate_basis_points,
						rates.class1_employee_upper_rate_basis_points,
					)
				};
				let nic = share(gross.min(to) - from, main) + share(gross - to, upper);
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
				p.year = rates.label.to_owned();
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
				let table = us_table(year).expect("a table for every supported year");
				let single = UsFilingStatus::Single;
				let base = table.social_security_wage_base_minor;
				let medicare_threshold = table.additional_medicare_threshold_for(single);
				let mut taxable = gross - table.standard_deduction_for(single);
				if independent {
					let earnings = share(gross, 9235);
					let se = share(earnings.min(base), 1240) + share(earnings, 290);
					taxable -= se / 2;
					lines.push(("Self-employment tax", "contribution", se));
					let additional = share(earnings - medicare_threshold, 90);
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
						share(gross, 145) + share(gross - medicare_threshold, 90),
					));
				}
				lines.insert(
					0,
					(
						"Federal income tax",
						"tax",
						band_tax(taxable, table.ordinary_brackets_for(single)),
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
				let table = de_table(year).expect("a table for every supported year");
				let mut taxable = gross - table.allowances.sonderausgaben_pauschbetrag;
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
					taxable -= table.allowances.werbungskosten_pauschbetrag
						+ pension + health * 96 / 100 + care;
					p.notes.push("Social insurance uses 2026 rates and caps, the average health Zusatzbeitrag of 2.9% and the childless care surcharge.".into())
				} else {
					p.notes.push(
						"Health, care and pension cover paid privately are not included.".into(),
					)
				}
				let tax = de_income_tax_minor(taxable.max(0), &table.tariff);
				let soli = de_solidarity_surcharge_minor(
					tax,
					table.solidarity.freigrenze,
					&table.solidarity,
				);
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
				let table = ng_table(year).expect("a table for every supported year");
				p.year = self.year.max(first).to_string();
				p.notes
					.push("Nigeria Tax Act 2025 bands. No rent relief, NHF or NHIS.".into());
				let pension = if independent { 0 } else { share(gross, 800) };
				lines.push((
					"Personal income tax",
					"tax",
					band_tax(gross - pension, table.bands),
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
		if self.year > last {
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
