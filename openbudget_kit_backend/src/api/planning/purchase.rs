use std::cmp::Reverse;
use std::sync::LazyLock;

use openbudget_core::planning::LoanMonth;
use openbudget_core::planning::SCALE;
use openbudget_core::planning::amortise;
use openbudget_core::planning::grow;
use openbudget_core::planning::level_payment;
use openbudget_core::planning::monthly_factor;
use openbudget_core::planning::monthly_interest;
use openbudget_db::Entity;
use openbudget_db::LifePreference;
use serde_json::Value;
use serde_json::json;

use super::ApiError;
use super::BackendState;
use super::baseline;
use super::baseline::Baseline;
use super::baseline::Line;
use super::preferences;
use super::prices;
use super::service::*;

static LINKS: LazyLock<Vec<Value>> =
	LazyLock::new(|| serde_json::from_str(include_str!("purchase_sources.json")).unwrap());
fn links(car: bool, signposts: bool) -> Vec<&'static Value> {
	LINKS
		.iter()
		.filter(|l| {
			let id = l["id"].as_str().unwrap();
			let advice = id.starts_with("moneyhelper-") || id == "fca-mortgage-advice";
			let auto =
				id.contains("pcp") || id.ends_with("-hp") || id == "leasing-depreciation-2026";
			advice == signposts && auto == car
		})
		.collect()
}
const MAX: i64 = 100_000_000_000;
fn money(v: &Value, k: &str) -> Result<i64> {
	range(number(v, k, 0)?, k, 0, MAX)
}
fn sum(v: &Value, keys: &[&str]) -> Result<i64> {
	keys.iter().map(|k| money(v, k)).sum()
}
fn flag(v: &Value, k: &str) -> Result<bool> {
	Ok(decode::<Option<bool>>(&v[k])?.unwrap_or(false))
}
fn clip(v: &Value, n: usize) -> Result<String> {
	Ok(text(v, "label")?.trim().chars().take(n).collect())
}
struct Impact {
	upfront: i64,
	cost: Vec<i64>,
	value: Vec<i64>,
	balance: Vec<i64>,
}
fn project(b: &Baseline, impact: Impact, replaces: impl Fn(&Line) -> bool) -> Value {
	let replace: i64 = b
		.lines
		.iter()
		.filter(|l| replaces(l))
		.map(|l| l.monthly)
		.sum();
	let spare = b.spare();
	let after = spare + replace - impact.cost[0];
	let short = (-after).max(0);
	let mut left = short;
	let mut cuts = vec![];
	for l in b.lines.iter().filter(|l| !l.essential && !replaces(l)) {
		if left <= 0 {
			break;
		}
		let cut = left.min(l.monthly);
		left -= cut;
		cuts.push(json!({"name":l.name,"envelopeId":l.id,"monthlyMinor":l.monthly,"cutMinor":cut}))
	}
	let mut cash = b.cash - impact.upfront;
	let mut below = None;
	let mut months = vec![];
	for m in 0..=impact.cost.len() {
		if m > 0 {
			cash += spare + replace - impact.cost[m - 1]
		}
		if cash < 0 && below.is_none() {
			below = Some(m)
		}
		let base = b.cash + spare * m as i64;
		let other = b.assets - b.debt;
		let value = impact.value[m];
		let owed = impact.balance[m];
		months.push(json!({
			"month": m,
			"baselineCashMinor": base,
			"scenarioCashMinor": cash,
			"baselineNetWorthMinor": base+other,
			"scenarioNetWorthMinor": cash+other+value-owed,
			"assetMinor": value,
			"liabilityMinor": owed
		}))
	}
	json!({
		"months": months,
		"surplusNowMinor": spare,
		"surplusAfterMinor": after,
		"shortfallMinor": short,
		"cuts": cuts,
		"cutsCoverShortfall": left==0,
		"incomeNeededMinor": left,
		"firstMonthCashBelowZero": below,
		"baselineNotes": b.notes
	})
}
fn stamp(price: i64, buyer: &str) -> i64 {
	let surcharge = if buyer == "additional" { 500 } else { 0 };
	let bands: &[(i64, i64)] = if buyer == "firstTime" && price <= 50_000_000 {
		&[(30_000_000, 0), (50_000_000, 500)]
	} else {
		&[
			(12_500_000, 0),
			(25_000_000, 200),
			(92_500_000, 500),
			(150_000_000, 1000),
			(MAX, 1200),
		]
	};
	let mut low = 0;
	let mut tax = 0;
	for &(limit, rate) in bands {
		tax += (price.min(limit) - low) * (rate + surcharge) / 10000;
		if price <= limit {
			break;
		}
		low = limit
	}
	tax / 100 * 100
}
fn rounded(n: i128) -> i64 {
	((n + SCALE / 2) / SCALE) as i64
}
fn home_values(price: i64, bps: i64, months: usize) -> Vec<i64> {
	let factor = monthly_factor(bps);
	let mut n = i128::from(price) * SCALE;
	(0..=months)
		.map(|m| {
			if m > 0 {
				n = grow(n, factor)
			}
			rounded(n)
		})
		.collect()
}
struct Mortgage {
	loan: i64,
	rows: Vec<LoanMonth>,
	running: i64,
	upfront: i64,
}
impl Mortgage {
	fn owed(&self, m: usize) -> i64 {
		if m == 0 {
			self.loan
		} else {
			self.rows[m.min(self.rows.len()) - 1].balance
		}
	}

	fn cost(&self, m: usize) -> i64 {
		self.running + self.rows.get(m - 1).map_or(0, |r| r.payment + r.extra)
	}

	fn growth(
		&self,
		price: i64,
		rent: i64,
		rate: i64,
		id: &str,
		term: usize,
	) -> (Value, Vec<Value>) {
		let values = home_values(price, rate, term.div_ceil(12).max(10) * 12);
		let mut negative = None;
		let mut equity = vec![];
		for y in 0..=term.div_ceil(12) {
			let amount = values[y * 12];
			let balance = self.owed(y * 12);
			if amount < balance && negative.is_none() {
				negative = Some(y)
			}
			equity.push(json!({
				"year": y,
				"valueMinor": amount,
				"balanceMinor": balance,
				"equityMinor": amount-balance
			}))
		}
		let mut points = vec![];
		let mut even = None;
		if rent > 0 {
			let mut tenant = i128::from(self.upfront) * SCALE;
			let mut buyer = 0i128;
			let mut rent = i128::from(rent) * SCALE;
			for m in 1..=120 {
				let diff = i128::from(self.cost(m)) * SCALE - rent;
				tenant += tenant * 350 / 120000 + diff.max(0);
				buyer += buyer * 350 / 120000 + (-diff).max(0);
				if m % 12 == 0 {
					let year = m / 12;
					let value = values[m];
					let owned = value - value * 150 / 10000 - self.owed(m) + rounded(buyer);
					let rented = rounded(tenant);
					if owned >= rented && even.is_none() {
						even = Some(year)
					}
					points
						.push(json!({"year":year,"buyWealthMinor":owned,"rentWealthMinor":rented}));
					rent += rent * 3 / 100;
				}
			}
		}
		(
			json!({
				"id": id,
				"annualGrowthBps": rate,
				"years": equity,
				"firstNegativeEquityYear": negative,
				"rentBuyBreakEvenYear": even
			}),
			points,
		)
	}
}
fn check(id: &str, actual: Option<i64>, target: i64, met: bool, gap: Option<i64>) -> Value {
	json!({
		"id": id,
		"actual": actual,
		"target": target,
		"status": if actual.is_none(){"unknown"}else if met{"met"}else{"notMet"},
		"gapMinor": gap
	})
}
fn minimum(id: &str, n: i64, target: i64) -> Value {
	check(
		id,
		Some(n),
		target,
		n >= target,
		(n < target).then_some(target - n),
	)
}
pub(super) fn home(
	e: &Entity,
	mut b: Baseline,
	v: &Value,
	months: usize,
	trend: Option<Value>,
) -> Result<Value> {
	let price = range(field(v, "priceMinor")?, "priceMinor", 1, MAX)?;
	let deposit = money(v, "depositMinor")?;
	if deposit >= price {
		return Err(ApiError::validation(
			"depositMinor must be less than priceMinor.",
		));
	}
	let term = range(field(v, "termMonths")?, "termMonths", 12, 480)? as usize;
	let fix = range(
		field(v, "initialMonths")?,
		"initialMonths",
		1,
		term as i64,
	)? as usize;
	let ltv = ((price - deposit) * 10000 + price - 1) / price;
	let edges = [6000, 7500, 8000, 8500, 9000, 9500];
	let band = edges.iter().copied().find(|n| *n >= ltv);
	let lower = edges
		.iter()
		.rev()
		.find(|n| **n < ltv)
		.map(|n| price - price * n / 10000);
	let typical = v["initialRateBps"].is_null();
	let default = match (band.unwrap_or(9500), fix <= 36) {
		(9500, true) => 637,
		(9500, false) => 633,
		(9000, false) => 609,
		_ => 619,
	};
	let rate = range(number(v, "initialRateBps", default)?, "rate", 0, 3000)?;
	let reset = if v["reversionRateBps"].is_null() {
		rate + 150
	} else {
		range(field(v, "reversionRateBps")?, "rate", 0, 3000)?
	};
	let fee = money(v, "productFeeMinor")?;
	let added = flag(v, "feeAddedToLoan")?;
	let loan = price - deposit + if added { fee } else { 0 };
	let deferred = match text(v, "repayment")? {
		"repayment" => 0,
		"interestOnly" => loan,
		"partAndPart" => money(v, "interestOnlyMinor")?.min(loan),
		_ => return Err(ApiError::validation("Unknown repayment method.")),
	};
	let _: openbudget_api::HomeBuyerType = field(v, "buyerType")?;
	let region = v["taxRegion"].as_str().unwrap_or_default().to_uppercase();
	let tax = (e.base_currency_code == "GBP"
		&& matches!(region.as_str(), "GB-ENG" | "GB-NIR" | "GB-ENG-NI"))
	.then(|| stamp(price, v["buyerType"].as_str().unwrap()));
	let costs = tax.unwrap_or(0)
		+ sum(
			v,
			&[
				"legalFeesMinor",
				"surveyMinor",
				"brokerFeeMinor",
				"movingMinor",
			],
		)?
		+ if added { 0 } else { fee };
	let upfront = costs + deposit;
	let running = range(
		number(v, "monthlyRunningCostsMinor", price / 1200)?,
		"monthlyRunningCostsMinor",
		0,
		MAX,
	)?;
	let rows = amortise(
		loan,
		deferred,
		term,
		rate,
		fix,
		reset,
		money(v, "monthlyOverpaymentMinor")?,
	);
	let initial = rows[0].payment;
	let end = rows.last().unwrap().balance;
	let interest: i64 = rows.iter().map(|r| r.interest).sum();
	let mortgage = Mortgage {
		loan,
		rows,
		running,
		upfront,
	};
	let owning = initial + running;
	let rent = range(
		number(v, "monthlyRentMinor", b.rent())?,
		"monthlyRentMinor",
		0,
		MAX,
	)?;
	if !v["monthlyRentMinor"].is_null() {
		b.lines.retain(|l| !l.rent);
		b.lines.push(Line {
			id: None,
			name: "Rent".into(),
			essential: true,
			monthly: rent,
			rent: true,
			travel: false,
		})
	}
	let must: i64 = b
		.lines
		.iter()
		.filter(|l| l.essential && !l.rent)
		.map(|l| l.monthly)
		.sum();
	let buffer = 3 * (must + owning);
	let stress =
		level_payment(loan - deferred, rate + 300, term) + monthly_interest(deferred, rate + 300);
	let gross = money(v, "grossAnnualIncomeMinor")?;
	let lti = (gross > 0).then(|| (loan * 100 + gross - 1) / gross);
	let share = (b.income > 0).then(|| initial * 10000 / b.income);
	let after = b.spare() + rent - owning;
	let checks = vec![
		minimum("cash-for-upfront", b.cash, upfront),
		minimum("buffer-after-purchase", b.cash - upfront, buffer),
		check(
			"deposit-band",
			Some(ltv),
			9500,
			band.is_some(),
			lower.filter(|_| band.is_none()).map(|n| n - deposit),
		),
		check(
			"loan-to-income",
			lti,
			450,
			lti.is_some_and(|n| n < 450),
			None,
		),
		check(
			"payment-share",
			share,
			3500,
			share.is_some_and(|n| n <= 3500),
			None,
		),
		minimum("surplus-after", after, 0),
		minimum("stressed-surplus", after - stress + initial, 0),
	];
	let need = upfront + buffer - b.cash;
	let ready = if need <= 0 {
		Some(0)
	} else {
		(b.spare() > 0).then(|| (need + b.spare() - 1) / b.spare())
	};
	let expected = if v["growthBps"].is_null() {
		trend
			.as_ref()
			.and_then(|t| t["annualChangeBps"].as_i64())
			.unwrap_or(0)
	} else {
		range(field(v, "growthBps")?, "growthBps", -2000, 2000)?
	}
	.clamp(-500, 800);
	let mut cases = vec![];
	let mut compare = vec![];
	for (id, r) in [
		("low", expected - 400),
		("expected", expected),
		("high", expected + 300),
	] {
		let (case, points) = mortgage.growth(price, rent, r, id, term);
		cases.push(case);
		if id == "expected" {
			compare = points
		}
	}
	if rent == 0 {
		b.notes
			.push("No rent was found, so rent against buy is left out.".into())
	}
	let impact = Impact {
		upfront,
		cost: (1..=months).map(|m| mortgage.cost(m)).collect(),
		value: home_values(price, expected, months),
		balance: (0..=months).map(|m| mortgage.owed(m)).collect(),
	};
	let what = project(&b, impact, |l| l.rent);
	let mut assumptions = vec![
		"Illustration from the figures entered, not a mortgage offer or advice. Lenders decide what they lend, at what rate, after their own checks.",
		"Interest is a twelfth of the yearly rate each month. Lenders that charge daily differ slightly.",
		"Real house prices can fall. The growth cases illustrate possible values.",
		"The stress line adds 3 percentage points to the deal rate. Lenders use their own stress rate.",
		"A mortgage adviser or broker can check which lenders would offer this. MoneyHelper explains the choices for free.",
		"Rent against buy assumes rent rises 3% a year and savings earn 3.5%.",
	];
	if typical {
		assumptions.push(
			"The deal rate is an illustrative UK market average from November 2026, not a quote.",
		)
	}
	if tax.is_none() {
		assumptions
			.push("Property tax is left out. Only England and Northern Ireland are covered so far.")
	}
	if v["monthlyRunningCostsMinor"].is_null() {
		assumptions.push("Running costs are upkeep of 1% of the price a year. Council tax, insurance and any service charge are extra.")
	}
	let mut out = json!({
		"currencyCode": e.base_currency_code,
		"loanMinor": loan,
		"ltvBps": ltv,
		"ltvBandBps": band,
		"depositForLowerBandMinor": lower,
		"initialRateBps": rate,
		"rateIsTypical": typical,
		"reversionRateBps": reset,
		"initialPaymentMinor": initial,
		"reversionPaymentMinor": mortgage.rows.get(fix).map(|r|r.payment),
		"fixedMonths": fix.min(mortgage.rows.len()),
		"paymentYears": mortgage.rows.chunks(12).enumerate().map(|(i, year)| json!({
			"year": i + 1,
			"interestMinor": year.iter().map(|r| r.interest).sum::<i64>(),
			"capitalMinor": year.iter().map(|r| r.payment - r.interest + r.extra).sum::<i64>(),
		})).collect::<Vec<_>>(),
		"interestOnlyPaymentMinor": monthly_interest(loan, rate),
		"totalInterestMinor": interest,
		"balanceAtEndMinor": end,
		"monthsToOwn": (end==0).then_some(mortgage.rows.len()),
		"propertyTaxMinor": tax,
		"propertyTaxRuleId": tax.map(|_|"gb-eng-ni.sdlt.2025-04-01"),
		"buyingCostsMinor": costs,
		"upfrontCashMinor": upfront,
		"monthlyOwningMinor": owning,
		"stressedPaymentMinor": stress,
		"loanToIncomeHundredths": lti,
		"checks": checks,
		"monthsUntilCashReady": ready,
		"growthCases": cases,
		"rentVsBuy": compare,
		"marketTrend": trend,
		"assumptions": assumptions,
		"sources": links(false, false),
		"signposts": links(false, true),
		"disclaimerKey": "gb",
		"rulesVerifiedOn": "2026-12-06T00:00:00Z"
	});
	out["whatIf"] = what;
	Ok(out)
}

fn car_option(
	v: &Value,
	used: bool,
	horizon: usize,
	months: usize,
	running: i64,
	alternative: Option<i64>,
) -> Result<(Value, Impact)> {
	let _: openbudget_api::CarFinanceType = field(v, "type")?;
	let kind = text(v, "type")?;
	let price = range(field(v, "priceMinor")?, "priceMinor", 1, MAX)?;
	let deposit = money(v, "depositMinor")?;
	if deposit > price {
		return Err(ApiError::validation("A deposit cannot exceed the price."));
	}
	let term = if kind == "cash" {
		0
	} else {
		range(number(v, "termMonths", 0)?, "termMonths", 6, 120)? as usize
	};
	let rate = range(number(v, "aprBps", 0)?, "aprBps", 0, 5000)?;
	let balloon = if kind == "pcp" {
		money(v, "finalPaymentMinor")?
	} else {
		0
	};
	let owns = kind != "lease" && !(kind == "pcp" && flag(v, "handBack")?);
	let fees = money(v, "feesMinor")?;
	let mut rows = vec![];
	let mut upfront = deposit;
	let (monthly, payments) = match kind {
		"cash" => {
			upfront = price;
			(0, 0)
		}
		"lease" => {
			let rent = money(v, "monthlyRentalMinor")?;
			if rent == 0 {
				return Err(ApiError::validation("A lease needs monthlyRentalMinor."));
			}
			(rent, rent * term.min(horizon) as i64)
		}
		_ => {
			if balloon > price - deposit {
				return Err(ApiError::validation("Final payment exceeds the loan."));
			}
			rows = amortise(price - deposit, balloon, term, rate, term, rate, 0);
			(
				rows[0].payment,
				rows.iter().take(horizon).map(|r| r.payment).sum(),
			)
		}
	};
	let final_payment = if owns && horizon >= term { balloon } else { 0 };
	let interest: i64 = rows.iter().take(horizon).map(|r| r.interest).sum();
	let running = running * if owns { horizon } else { horizon.min(term) } as i64;
	let balance = |m: usize| {
		if m >= rows.len() || m > horizon {
			0
		} else if m == 0 {
			price - deposit
		} else {
			rows[m - 1].balance
		}
	};
	let value = |m: usize| {
		if kind == "lease" || !owns && (m >= term || m > horizon) {
			return 0;
		}
		let mut n = i128::from(price) * SCALE;
		let mut left = m.min(horizon);
		while left > 0 {
			let bps = if !used && left == m.min(horizon) {
				2670
			} else {
				1500
			};
			n = n * (120000 - bps * left.min(12) as i128) / 120000;
			left = left.saturating_sub(12)
		}
		rounded(n)
	};
	let net =
		upfront + payments + final_payment + fees + running - value(horizon) + balance(horizon);
	let per = net / horizon as i64;
	let out = json!({
		"label": clip(v, 60)?,
		"type": kind,
		"owns": owns,
		"monthlyPaymentMinor": monthly,
		"upfrontMinor": upfront,
		"paymentsMinor": payments,
		"finalPaymentMinor": final_payment,
		"interestMinor": interest,
		"runningMinor": running,
		"valueAtEndMinor": value(horizon),
		"balanceAtEndMinor": balance(horizon),
		"netCostMinor": net,
		"netMonthlyCostMinor": per,
		"extraOverAlternativeMinor": alternative.map(|a|per-a),
		"valueByYear": (0..=horizon).step_by(12).map(value).collect::<Vec<_>>()
	});
	let impact = Impact {
		upfront: upfront + fees,
		cost: (1..=months)
			.map(|m| {
				let payment = if m <= term { monthly } else { 0 };
				let last = if m == term && owns { balloon } else { 0 };
				payment
					+ last
					+ if owns || m <= term {
						running / horizon as i64
					} else {
						0
					}
			})
			.collect(),
		balance: (0..=months).map(balance).collect(),
		value: (0..=months).map(value).collect(),
	};
	Ok((out, impact))
}
fn car(
	e: &Entity,
	b: &Baseline,
	v: &Value,
	months: usize,
	prefs: &[LifePreference],
) -> Result<Value> {
	let opts = v["options"]
		.as_array()
		.filter(|a| (1..=5).contains(&a.len()))
		.ok_or_else(|| ApiError::validation("Give one to five car options."))?;
	let horizon = range(field(v, "horizonMonths")?, "horizonMonths", 6, 180)? as usize;
	let index = range(
		number(v, "whatIfOption", 0)?,
		"whatIfOption",
		0,
		opts.len() as i64 - 1,
	)? as usize;
	let used: bool = field(v, "used")?;
	let running = sum(
		v,
		&[
			"insuranceMinor",
			"fuelMinor",
			"roadTaxMinor",
			"servicingMinor",
			"parkingMinor",
		],
	)?;
	let alternative = if v["alternativeMonthlyCostMinor"].is_null() {
		None
	} else {
		Some(money(v, "alternativeMonthlyCostMinor")?)
	};
	let mut options = vec![];
	let mut impacts = vec![];
	for opt in opts {
		let (row, impact) = car_option(opt, used, horizon, months, running, alternative)?;
		options.push(row);
		impacts.push(impact)
	}
	let mut reasons = field::<Option<Vec<Value>>>(v, "reasons")?.unwrap_or_default();
	if reasons.len() > 12 {
		return Err(ApiError::validation("Give at most twelve reasons."));
	}
	let mut stated = 0;
	for r in &mut reasons {
		let _: openbudget_api::LifePreferenceTopic = field(r, "topic")?;
		let pref = prefs
			.iter()
			.filter(|p| r["topic"] == p.topic)
			.map(|p| p.importance)
			.max();
		let weight = number(r, "importance", pref.unwrap_or(0).into())?.clamp(0, 5);
		stated += money(r, "monthlyValueMinor")?;
		*r = json!({
			"label": clip(r, 120)?,
			"topic": r["topic"],
			"importance": weight,
			"fromPreference": r["importance"].is_null()&&pref.is_some(),
			"monthlyValueMinor": r["monthlyValueMinor"]
		});
	}
	reasons.sort_by_key(|r| Reverse(r["importance"].as_i64()));
	let names = field::<Option<Vec<String>>>(v, "replacesEnvelopes")?.unwrap_or_default();
	let what = project(b, impacts.swap_remove(index), |l| {
		names
			.iter()
			.any(|n| n.to_lowercase() == l.name.to_lowercase())
	});
	let mut assumptions = vec![
		"Illustration from the figures entered, not a finance offer or advice.",
		"Payments use a twelfth of the APR each month. Quotes with fees differ.",
		"A PCP handed back assumes the car is within its mileage and wear limits.",
	];
	assumptions.push(if used{"A used car loses 15% a year from the price paid in this illustration."}else{"A new car loses 26.7% of its value in the first year and 15% a year thereafter in this illustration."});
	Ok(json!({
		"currencyCode": e.base_currency_code,
		"horizonMonths": horizon,
		"options": options,
		"reasons": reasons,
		"alternativeMonthlyCostMinor": alternative,
		"statedMonthlyValueMinor": stated,
		"whatIfLabel": options[index]["label"],
		"whatIf": what,
		"assumptions": assumptions,
		"sources": links(true, false),
		"signposts": links(true, true),
		"disclaimerKey": "gb"
	}))
}
pub(super) async fn handle(s: &BackendState, e: &Entity, m: &str, v: &Value) -> Result<Value> {
	let v = &v["request"];
	let months = range(number(v, "months", 60)?, "months", 12, 120)? as usize;
	let mut b = baseline::read(s, e, v).await?;
	match m {
		"planHome" => {
			let trend = if !v["marketRegion"].is_null() && v["growthBps"].is_null() {
				let slug = prices::slug(text(v, "marketRegion")?)?;
				match prices::latest(s, &slug).await {
					Ok(t) => Some(t),
					Err(err) => {
						b.notes
							.push(format!("{} Growth assumes 0% a year instead.", err.message));
						None
					}
				}
			} else {
				None
			};
			home(e, b, v, months, trend)
		}
		"planCar" => car(e, &b, v, months, &preferences::list(s, e).await?),
		_ => Err(ApiError::not_found("Unknown purchase method")),
	}
}
