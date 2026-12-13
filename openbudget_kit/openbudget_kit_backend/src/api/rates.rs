//! Frozen reference data. No refresh, credentials or provider requests here.
use super::*;
use chrono::{DateTime, Duration};
use num_bigint::BigUint;
use openbudget_money::{currency_decimals_for_code as decimals, currency_for_code};
use std::collections::BTreeSet;

pub(super) fn decimal(raw: &str) -> Result<(BigUint, BigUint)> {
	let raw = raw.trim();
	let (whole, fraction) = match raw.split_once('.') {
		Some((_, "")) => return Err(INVALID),
		Some(pair) => pair,
		None => (raw, ""),
	};
	if whole.is_empty()
		|| raw.len() > 128
		|| !whole
			.bytes()
			.chain(fraction.bytes())
			.all(|b| b.is_ascii_digit())
	{
		return Err(INVALID);
	}
	let n = format!("{whole}{fraction}")
		.parse::<BigUint>()
		.map_err(|_| INVALID)?;
	if n == BigUint::ZERO {
		return Err(INVALID);
	}
	Ok((n, BigUint::from(10u8).pow(fraction.len() as u32)))
}

// Round the ratio once, half up to twelve significant digits, never f64.
fn divide(mut n: BigUint, mut d: BigUint) -> Result<String> {
	if n == BigUint::ZERO || d == BigUint::ZERO {
		return Err(INVALID);
	}
	let ten = BigUint::from(10u8);
	let mut order = n.to_string().len() as i32 - d.to_string().len() as i32;
	if if order >= 0 {
		n < &d * ten.pow(order as u32)
	} else {
		&n * ten.pow(order.unsigned_abs()) < d
	} {
		order -= 1
	}
	let scale = 11 - order;
	if scale >= 0 {
		n *= ten.pow(scale as u32)
	} else {
		d *= ten.pow(scale.unsigned_abs())
	}
	let x = (n + (&d / 2u8)) / d;
	if scale <= 0 {
		return Ok((x * ten.pow(scale.unsigned_abs())).to_string());
	}
	let mut value = format!("{x:0width$}", width = scale as usize + 1);
	value.insert(value.len() - scale as usize, '.');
	Ok(value.trim_end_matches('0').trim_end_matches('.').into())
}
fn cross(from: &str, to: &str) -> Result<String> {
	let (a, b) = decimal(from)?;
	let (c, d) = decimal(to)?;
	divide(c * b, a * d)
}
pub(super) fn implied(native: i64, base: i64, code: &str, target: &str) -> Result<String> {
	divide(
		BigUint::from(base.unsigned_abs()) * BigUint::from(10u8).pow(decimals(code).into()),
		BigUint::from(native.unsigned_abs()) * BigUint::from(10u8).pow(decimals(target).into()),
	)
}
pub(super) fn valid(rate: &str, identity: bool) -> Result<()> {
	let (n, d) = decimal(rate)?;
	if identity && n != d {
		return Err(INVALID);
	}
	Ok(())
}
#[derive(Default)]
pub(super) struct Rates(BTreeMap<String, BTreeMap<NaiveDate, (String, DateTime<Utc>)>>);
#[derive(Debug)]
pub(super) struct Quote {
	pub rate: String,
	pub day: NaiveDate,
	pub source: &'static str,
	pub stale: bool,
	fetched: Option<DateTime<Utc>>,
}
impl Rates {
	fn add(&mut self, v: &V) -> Result<()> {
		let code = text(&v["currencyCode"])?;
		let day = date(&v["rateDate"])?;
		let fetched = text(&v["fetchedAt"])?.parse().map_err(|_| INVALID)?;
		let rate = text(&v["rate"])?;
		valid(rate, code == "USD")?;
		if self
			.0
			.entry(code.into())
			.or_default()
			.insert(day, (rate.into(), fetched))
			.is_some()
		{
			return Err(CONFLICT);
		}
		Ok(())
	}
	pub(super) fn quote(&self, from: &str, to: &str, day: NaiveDate) -> Result<Option<Quote>> {
		if currency_for_code(from).is_none() || currency_for_code(to).is_none() {
			return Err(INVALID);
		}
		if from == to {
			return Ok(Some(Quote {
				rate: "1".into(),
				day,
				source: "identity",
				stale: false,
				fetched: None,
			}));
		}
		let best = |code: &str| {
			self.0
				.get(code)?
				.range(..=day)
				.next_back()
				.filter(|(d, _)| (day - **d).num_days() < 7)
		};
		let (Some((fd, (a, fa))), Some((td, (b, fb)))) = (best(from), best(to)) else {
			return Ok(None);
		};
		let at = *fd.min(td);
		let fetched = *fa.min(fb);
		let now = Utc::now();
		Ok(Some(Quote {
			rate: cross(a, b)?,
			day: at,
			source: "market",
			fetched: Some(fetched),
			stale: (day - at).num_days() > 2
				|| (at == now.date_naive() && now - fetched > Duration::hours(48)),
		}))
	}
	async fn load(
		tx: &Tx,
		codes: BTreeSet<&str>,
		start: Option<NaiveDate>,
		end: Option<NaiveDate>,
	) -> Result<Self> {
		let mut rates = Self::default();
		if codes.len() < 2 {
			return Ok(rates);
		}
		let first = start
			.and_then(|d| d.checked_sub_signed(Duration::days(6)))
			.map(|d| d.to_string())
			.unwrap_or_default();
		let last = end
			.map(|d| d.to_string())
			.unwrap_or_else(|| "9999-12-31".into());
		let keys = serde_json::to_string(&codes).map_err(|_| INTERNAL)?;
		for r in rows(tx,"SELECT payload FROM daily_rates WHERE code IN (SELECT jsonb_array_elements_text($1::text::jsonb)) AND day BETWEEN $2 AND $3",
            vec![Sql::Text(keys),Sql::Text(first),Sql::Text(last)]).await? {rates.add(&decode(&r[0])?)?;}
		Ok(rates)
	}
}

impl Book {
	pub(super) async fn load_rates(&self, tx: &Tx, s: &str, m: &str, a: &V) -> Result<Rates> {
		let report = matches!(
			(s, m),
			("report", "netWorth" | "netWorthHistory") | ("agent", "worth")
		);
		if !report
			&& !matches!(
				(s, m),
				(
					"transaction",
					"create" | "update" | "createTransfer" | "importRows" | "reconcile"
				) | ("account", "create")
					| ("dataImport", "apply")
					| ("recurringTransaction", _)
			) {
			return Ok(Rates::default());
		}
		let base = text(&self.details["baseCurrencyCode"])?;
		let target = if report {
			a["currencyCode"].as_str().unwrap_or(base)
		} else {
			base
		};
		let mut codes = BTreeSet::from([target]);
		for acc in self.list("account") {
			codes.insert(text(&acc["currencyCode"])?);
		}
		if s == "account" {
			codes.insert(text(&a["currencyCode"])?);
		}
		let (first, last) = if m == "netWorthHistory" {
			(Some(date(&a["fromDate"])?), Some(date(&a["toDate"])?))
		} else if report {
			let zone: chrono_tz::Tz = text(&self.details["timeZone"])?
				.parse()
				.map_err(|_| INVALID)?;
			let at = if a["asOf"].is_null() {
				Utc::now().with_timezone(&zone).date_naive()
			} else {
				date(&a["asOf"])?
			};
			(Some(at), Some(at))
		} else {
			let at = date(&a["input"]["date"])
				.or_else(|_| date(&a["openingDate"]))
				.ok();
			(at, at)
		};
		Rates::load(tx, codes, first, last).await
	}
}
pub(super) async fn exchange(tx: &Tx, m: &str, a: &V) -> Result<V> {
	if m == "quote" {
		let from = text(&a["fromCurrencyCode"])?.trim().to_ascii_uppercase();
		let to = text(&a["toCurrencyCode"])?.trim().to_ascii_uppercase();
		let day = date(&a["date"])?;
		let r = Rates::load(
			tx,
			BTreeSet::from([from.as_str(), to.as_str()]),
			Some(day),
			Some(day),
		)
		.await?;
		let q = r.quote(&from, &to, day)?.ok_or(MISSING)?;
		return Ok(
			json!({"fromCurrencyCode":from,"toCurrencyCode":to,"rate":q.rate,"source":q.source,
            "rateDate":format!("{}T00:00:00Z",q.day),"fetchedAt":q.fetched,"isStale":q.stale}),
		);
	}
	if m != "latest" {
		return Err(UNSUPPORTED);
	}
	let now = Utc::now();
	let today = now.date_naive();
	let mut day = today;
	let mut fetched = None::<DateTime<Utc>>;
	let mut output = vec![];
	for r in rows(tx,"SELECT payload FROM daily_rates WHERE day=(SELECT max(day) FROM daily_rates WHERE day<=$1) ORDER BY code",vec![Sql::Text(today.to_string())]).await?{
        let v=decode(&r[0])?;
        day=date(&v["rateDate"])?;
        let t=text(&v["fetchedAt"])?.parse::<DateTime<Utc>>().map_err(|_|INVALID)?;
        fetched=Some(fetched.unwrap_or(t).min(t));
        output.push(json!({"currencyCode":v["currencyCode"],"rate":v["rate"]}));
    }
	let stale = output.is_empty()
		|| (today - day).num_days() > 2
		|| now - fetched.unwrap_or(now) > Duration::hours(48);
	if output.is_empty() {
		output.push(json!({"currencyCode":"USD","rate":"1"}))
	}
	Ok(
		json!({"baseCurrencyCode":"USD","rateDate":format!("{day}T00:00:00Z"),"fetchedAt":fetched.unwrap_or(now),"isStale":stale,"rates":output}),
	)
}

// Only the shared directory is visible here. Never enumerate attached accounts.
pub(super) async fn institutions(tx: &Tx, a: &V) -> Result<V> {
	let location = a["locationCode"]
		.as_str()
		.map(str::trim)
		.filter(|s| !s.is_empty())
		.unwrap_or("US")
		.to_ascii_uppercase();
	let europe="AT BE BG CH CY CZ DE DK EE ES FI FR GB GR HR HU IE IS IT LT LU LV MT NL NO PL PT RO SE SI SK EU".split_whitespace().any(|c|c==location);
	let mut ranks = BTreeMap::<Uuid, (bool, i64)>::new();
	for r in rows(
		tx,
		"SELECT payload FROM institution_locations WHERE code IN ('GLOBAL',$1,$2)",
		vec![
			Sql::Text(location),
			Sql::Text(if europe { "EU" } else { "GLOBAL" }.into()),
		],
	)
	.await?
	{
		let v = decode(&r[0])?;
		let rank = ranks
			.entry(id(&v["institutionId"])?)
			.or_insert((false, i64::MAX));
		rank.0 |= v["isPopular"] == true;
		rank.1 = rank.1.min(v["popularityRank"].as_i64().unwrap_or(9999));
	}
	let mut list = vec![];
	for r in rows(tx, "SELECT payload FROM institutions ORDER BY id", vec![]).await? {
		let v = decode(&r[0])?;
		let (popular, rank) = ranks.get(&id(&v["id"])?).copied().unwrap_or_default();
		list.push((
			(
				!popular,
				if popular { rank } else { 0 },
				v["isDigitalBank"] != true,
				text(&v["name"])?.to_lowercase(),
			),
			v,
		));
	}
	list.sort_by(|a, b| a.0.cmp(&b.0));
	Ok(list.into_iter().map(|(_, v)| v).collect())
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn significant_digits_and_exponents() {
		assert_eq!(cross("3", "1").unwrap(), "0.333333333333");
		assert_eq!(cross("3", "2").unwrap(), "0.666666666667");
		assert_eq!(
			cross("0.0000000000001", "1.234567890125").unwrap(),
			"12345678901300"
		);
		assert_eq!(
			cross("1", "0.00000000001234567890125").unwrap(),
			"0.0000000000123456789013"
		);
		assert_eq!(
			implied(-150, 100, "JPY", "USD").unwrap(),
			"0.00666666666667"
		);
		assert_eq!(implied(1200, -300, "KWD", "GBP").unwrap(), "2.5");
		for bad in ["0", "-1", ".1", "1.", "1e-2", "NaN"] {
			assert!(cross(bad, "1").is_err());
		}
	}
	#[test]
	fn latest_on_each_side_with_exclusive_window() {
		let mut r = Rates::default();
		for (day, code, value) in [(1, "GBP", "0.75"), (2, "JPY", "150"), (8, "GBP", "0.9")] {
			r.add(&json!({"currencyCode":code,"rateDate":format!("2026-01-{day:02}"),"rate":value,"fetchedAt":format!("2026-01-{day:02}T12:00:00Z")})).unwrap();
		}
		let day = |n| NaiveDate::from_ymd_opt(2026, 1, n).unwrap();
		assert!(r.quote("GBP", "JPY", day(1)).unwrap().is_none());
		let q = r.quote("JPY", "GBP", day(7)).unwrap().unwrap();
		assert_eq!(q.day, day(1));
		assert_eq!(q.rate, "0.005");
		assert!(q.stale);
		assert!(!r.quote("JPY", "GBP", day(3)).unwrap().unwrap().stale);
		assert!(r.quote("JPY", "GBP", day(9)).unwrap().is_none());
		assert_eq!(r.quote("JPY", "JPY", day(9)).unwrap().unwrap().rate, "1");
	}
}
