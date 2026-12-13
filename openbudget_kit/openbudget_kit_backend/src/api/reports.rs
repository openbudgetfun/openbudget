use super::budget::lines;
use super::*;
use std::collections::{BTreeSet, VecDeque};

impl Book {
	// Internal transfers change neither income nor spending. Only the
	// on-budget side of a transfer outside the plan contributes.
	pub(super) fn reportable(&self) -> Result<Vec<&V>> {
		let mut transfers = BTreeMap::new();
		let mut rows = vec![];
		for t in self.list("transaction") {
			if self.get("account", &t["accountId"])?["onBudget"] != true {
				continue;
			}
			if let Some(key) = t["transferId"].as_str() {
				*transfers.entry(key).or_insert(0) += 1;
			}
			rows.push(t);
		}
		rows.retain(|t| t["transferId"].as_str().is_none_or(|id| transfers[id] == 1));
		Ok(rows)
	}
	pub(super) fn age(&self) -> Result<V> {
		let tz: chrono_tz::Tz = text(&self.details["timeZone"])?
			.parse()
			.map_err(|_| INVALID)?;
		let today = Utc::now().with_timezone(&tz).date_naive();
		let mut income = VecDeque::new();
		let mut spent = vec![];
		let mut entries = self.reportable()?;
		entries.sort_by_key(|v| {
			(
				v["date"].as_str().unwrap_or(""),
				v["id"].as_str().unwrap_or(""),
			)
		});
		for t in entries {
			let day = date(&t["date"])?;
			if !(0..=365).contains(&(today - day).num_days()) {
				continue;
			}
			for line in lines(t) {
				let n = amount(&line["baseAmountMinor"])?;
				if n > 0 && line["envelopeId"].is_null() {
					income.push_back((day, n))
				} else if n < 0 && !line["envelopeId"].is_null() {
					spent.push((day, -n))
				}
			}
		}
		let mut ages = VecDeque::new();
		for (day, mut remaining) in spent {
			while remaining > 0 {
				let Some((received, available)) = income.front_mut() else {
					break;
				};
				if *received > day {
					break;
				}
				let used = remaining.min(*available);
				ages.push_back((day - *received).num_days());
				if ages.len() > 10 {
					ages.pop_front();
				}
				remaining -= used;
				*available -= used;
				if *available == 0 {
					income.pop_front();
				}
			}
		}
		let n = ages.len() as i64;
		Ok(if n == 0 {
			V::Null
		} else {
			json!((ages.iter().sum::<i64>() + n / 2) / n)
		})
	}
	pub(super) fn worth(&self, a: &V, history: bool) -> Result<V> {
		let currency = a["currencyCode"]
			.as_str()
			.unwrap_or(text(&self.details["baseCurrencyCode"])?);
		if openbudget_money::currency_for_code(currency).is_none() {
			return Err(INVALID);
		}
		let tz: chrono_tz::Tz = text(&self.details["timeZone"])?
			.parse()
			.map_err(|_| INVALID)?;
		let today = Utc::now().with_timezone(&tz).date_naive();
		let end = if history {
			date(&a["toDate"])?
		} else if a["asOf"].is_null() {
			today
		} else {
			date(&a["asOf"])?
		};
		let mut start = if history { date(&a["fromDate"])? } else { end };
		let granularity = a["granularity"].as_str().unwrap_or("month");
		let mut records = vec![];
		for t in self.list("transaction") {
			records.push((
				date(&t["date"])?,
				id(&t["accountId"])?,
				amount(&t["amountMinor"])?,
			));
		}
		records.sort_unstable();
		// Values are snapshots, unlike additive register movements.
		let mut values = vec![];
		for v in self.list("valuation") {
			values.push((
				date(&v["valuationDate"])?,
				id(&v["accountId"])?,
				amount(&v["valueMinor"])?,
			));
		}
		values.sort_unstable();
		let mut valuations = values.into_iter().peekable();
		let mut stream = records.into_iter().peekable();
		let mut balances = BTreeMap::new();
		let mut points = vec![];
		if start > end {
			return Err(INVALID);
		}
		loop {
			let at = end.min(match granularity {
				"day" if points.len() < 92 => start,
				"week" if points.len() < 106 => {
					start
						+ chrono::Duration::days(6 - start.weekday().num_days_from_monday() as i64)
				}
				"month" if points.len() < 400 => start
					.with_day(1)
					.unwrap()
					.checked_add_months(chrono::Months::new(1))
					.and_then(|v| v.pred_opt())
					.ok_or(INVALID)?,
				_ => return Err(INVALID),
			});
			while stream.peek().is_some_and(|(d, _, _)| *d <= at) {
				let (_, key, n) = stream.next().ok_or(INTERNAL)?;
				*balances.entry(key).or_insert(0i128) += n as i128;
			}
			while valuations.peek().is_some_and(|(d, _, _)| *d <= at) {
				let (_, key, n) = valuations.next().ok_or(INTERNAL)?;
				balances.insert(key, n as i128);
			}
			let (mut assets, mut debts) = (0i128, 0i128);
			let mut accounts = vec![];
			let mut missing = BTreeSet::new();
			let mut totals = BTreeMap::new();
			let mut stale = false;
			for acc in self.list("account") {
				let code = text(&acc["currencyCode"])?;
				let liability = matches!(
					text(&acc["kind"])?,
					"creditCard" | "loan" | "mortgage" | "otherLiability"
				);
				let n = *balances.get(&id(&acc["id"])?).unwrap_or(&0);
				let q = self.rates.quote(code, currency, at)?;
				let converted = if let Some(q) = &q {
					let value = openbudget_money::convert_minor_units(
						safe(n)?,
						&q.rate,
						openbudget_money::currency_decimals_for_code(code),
						openbudget_money::currency_decimals_for_code(currency),
					)
					.ok_or(INVALID)?;
					if liability {
						debts += value as i128
					} else {
						assets += value as i128
					}
					stale |= q.stale;
					Some(value)
				} else {
					missing.insert(code);
					None
				};
				let subtotal = totals.entry(code).or_insert((0i128, 0, 0i128, q));
				subtotal.0 += n;
				subtotal.1 += 1;
				subtotal.2 += converted.unwrap_or(0) as i128;
				if !history {
					accounts.push(json!({"accountId":acc["id"],"entityId":self.key,"name":acc["name"],"kind":acc["kind"],"currencyCode":code,"isLiability":liability,"balanceMinor":safe(n)?,"convertedMinor":converted}));
				}
			}
			let mut point = json!({"date":format!("{at}T00:00:00.000Z"),"assetsMinor":safe(assets)?,"liabilitiesMinor":safe(debts)?,"netWorthMinor":safe(assets+debts)?,"isComplete":missing.is_empty(),"hasStaleRates":stale,"missingCurrencyCodes":missing});
			if !history {
				let mut currencies = vec![];
				for (code, (n, count, converted, q)) in totals {
					currencies.push(json!({"currencyCode":code,"nativeMinor":safe(n)?,"accountCount":count,"convertedMinor":q.is_some().then_some(safe(converted)?),"fxRate":q.as_ref().map(|v|&v.rate),"fxRateDate":q.as_ref().map(|v|format!("{}T00:00:00Z",v.day)),"fxRateSource":q.as_ref().map(|v|v.source),"isStale":q.is_some_and(|v|v.stale)}));
				}
				point["entities"] = json!([{"entityId":self.key,"name":self.details["name"],"kind":self.details["kind"],"assetsMinor":point["assetsMinor"],"liabilitiesMinor":point["liabilitiesMinor"],"netWorthMinor":point["netWorthMinor"],"isComplete":point["isComplete"]}]);
				point["asOf"] = point["date"].clone();
				point["accounts"] = accounts.into();
				point["currencies"] = currencies.into();
				point["missingCurrencyCodes"] = json!(missing);
				point["hasStaleRates"] = stale.into();
				point["currencyCode"] = currency.into();
				return Ok(point);
			}
			points.push(point);
			if at == end {
				break;
			}
			start = at.succ_opt().ok_or(INVALID)?;
		}
		Ok(json!({"currencyCode":currency,"granularity":granularity,"points":points}))
	}
}
