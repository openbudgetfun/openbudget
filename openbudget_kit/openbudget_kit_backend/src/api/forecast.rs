//! Monthly scenarios on main. Dated milestones in #471 remain separate.
use super::*;
impl Book {
	pub(super) fn forecast(&self, a: &V) -> Result<V> {
		let months = a["months"].as_i64().unwrap_or(60);
		let scenarios = a["scenarios"].as_array().ok_or(INVALID)?;
		if !(1..=600).contains(&months) || !(1..=4).contains(&scenarios.len()) {
			return Err(INVALID);
		}
		let cur = text(&self.details["baseCurrencyCode"])?;
		let mut opening = 0i128;
		for acc in self.list("account").filter(|v| v["onBudget"] == true) {
			if acc["currencyCode"] != cur && a["cashMinor"].is_null() {
				return Err(UNSUPPORTED);
			}
			opening += amount(&acc["balanceMinor"])? as i128;
		}
		if !a["cashMinor"].is_null() {
			opening = amount(&a["cashMinor"])? as i128
		}
		let mut period = current_month(&self.details)?;
		let mut income = 0i128;
		let mut spending = 0i128;
		for _ in 0..3 {
			period -= if period % 100 == 1 { 89 } else { 1 };
			let plan = self.snapshot(period)?;
			let s = &plan["summary"];
			income += amount(&s["incomeMinor"])? as i128;
			spending -=
				amount(&s["activityMinor"])? as i128 + amount(&s["uncategorizedMinor"])? as i128;
		}
		let net = if a["monthlyIncomeMinor"].is_null() {
			income / 3
		} else {
			amount(&a["monthlyIncomeMinor"])? as i128
		} - spending / 3;
		let mut paths = vec![];
		let baseline = json!({"label":"Today","events":[]});
		for scenario in std::iter::once(&baseline).chain(scenarios) {
			let events = scenario["events"].as_array().ok_or(INVALID)?;
			if events.len() > 12 || events.is_empty() && !std::ptr::eq(scenario, &baseline) {
				return Err(INVALID);
			}
			let mut pots = vec![0.0f64; events.len()];
			let mut points = vec![];
			let mut cash = opening;
			let mut lowest = cash;
			let mut first = None;
			for i in 0..=months {
				if i != 0 {
					cash += net;
				}
				for (idx, event) in events.iter().enumerate() {
					let n = amount(&event["amountMinor"])?;
					let start = event["startMonth"].as_i64().unwrap_or(1);
					let bps = event["annualReturnBps"].as_i64().unwrap_or(0);
					let count = event["months"].as_i64().unwrap_or(months);
					let kind = text(&event["kind"])?;
					if !matches!(kind, "monthly" | "oneOff" | "invest" | "investMonthly")
						|| !(1..=months).contains(&start)
						|| !(1..=600).contains(&count)
						|| bps.unsigned_abs() > 5000
						|| n.unsigned_abs() > 10_000_000_000_000
					{
						return Err(INVALID);
					}
					let repeats = matches!(kind, "monthly" | "investMonthly");
					let active = i == start || repeats && i > start && i - start < count;
					if matches!(kind, "invest" | "investMonthly") {
						if n <= 0 {
							return Err(INVALID);
						}
						pots[idx] *= (1. + bps as f64 / 10000.).powf(1. / 12.);
						if active {
							cash -= n as i128;
							pots[idx] += n as f64
						}
						if pots[idx] > openbudget_money::MAX_SAFE_MINOR as f64 {
							return Err(INVALID);
						}
					} else if active {
						cash += n as i128
					}
				}
				let held: i128 = pots.iter().map(|p| p.round() as i128).sum();
				if cash < 0 && first.is_none() {
					first = Some(i)
				}
				lowest = lowest.min(cash);
				points.push(json!({"month":i,"cashMinor":safe(cash)?,"investedMinor":safe(held)?,"netWorthMinor":safe(cash+held)?}));
			}
			paths.push(json!({"label":name(&scenario["label"])?,"lowestCashMinor":safe(lowest)?,"firstMonthCashBelowZero":first,"endCashMinor":safe(cash)?,"points":points}));
		}
		let title = a["title"].as_str().unwrap_or("What if?");
		let rows:Vec<_>=paths.iter().map(|p|json!({"path":p["label"],"lowestCashMinor":p["lowestCashMinor"],"endCashMinor":p["endCashMinor"]})).collect();
		Ok(
			json!({"currencyCode":cur,"months":months,"monthlySurplusMinor":safe(net)?,"paths":paths,
 "view":{"title":title,"document":"# {title}\n\nCash at month end in {currency} minor units. Based on three completed months. No debt amortization or intramonth timing.\n\n<DataTable rows={rows} />","data":{"title":title,"currency":cur,"rows":rows}}}),
		)
	}
}
