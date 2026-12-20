use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::Datelike;
use chrono::Duration;
use num_bigint::BigUint;
use openbudget_api::ImagineChangeKind as Kind;
use openbudget_api::ImagineRequest;
use openbudget_api::ImagineWorkKind as Work;
use openbudget_api::ImaginedChangeInput as Change;
use openbudget_core::planning::Pay;
use openbudget_core::planning::PayRules;
use openbudget_core::planning::SCALE;
use openbudget_core::planning::monthly_factor;
use openbudget_core::planning::saving_needed;
use openbudget_db::Entity;
use openbudget_db::FxRate;
use openbudget_db::ImaginedScenario;
use openbudget_db::NewImaginedScenario;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_for_code;
use serde_json::Value;
use serde_json::json;

use super::ApiError;
use super::BackendState;
use super::baseline;
use super::baseline::Baseline;
use super::baseline::Line;
use super::parse_id;
use super::preferences::BENCHMARKS;
use super::preferences::SOURCES;
use super::service::*;

static IDEAS: LazyLock<Vec<Value>> =
	LazyLock::new(|| serde_json::from_str(include_str!("ideas.json")).unwrap());
static REFERENCES: LazyLock<Vec<Value>> =
	LazyLock::new(|| serde_json::from_str(include_str!("imagine_sources.json")).unwrap());
const MAX: i64 = 1_000_000_000_000_000;
fn overflow() -> ApiError {
	ApiError::validation("The projection exceeds the supported amount range.")
}

fn plain(n: BigUint, scale: i32) -> String {
	let digits = n.to_string();
	if scale <= 0 {
		return digits + &"0".repeat((-scale) as usize);
	}
	let scale = scale as usize;
	let mut s = format!("{digits:0>width$}", width = scale + 1);
	s.insert(s.len() - scale, '.');
	s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
fn cross(from: &str, to: &str) -> String {
	fn parts(s: &str) -> (BigUint, u32) {
		(
			s.replace('.', "").parse().unwrap(),
			s.split_once('.').map_or(0, |(_, f)| f.len() as u32),
		)
	}
	let (f, fs) = parts(from);
	let (t, ts) = parts(to);
	let ten = BigUint::from(10u8);
	let mut n = t * ten.pow(fs);
	let mut d = f * ten.pow(ts);
	// Scale into [10^11, 10^12) and round exactly once.
	let mut scale = 11 + d.to_string().len() as i32 - n.to_string().len() as i32;
	if scale >= 0 {
		n *= ten.pow(scale as u32)
	} else {
		d *= ten.pow((-scale) as u32)
	}
	if n < &d * ten.pow(11) {
		n *= 10u8;
		scale += 1
	}
	plain((&n + (&d / 2u8)) / d, scale)
}
struct Rates {
	base: String,
	quotes: BTreeMap<String, (String, String)>,
}
impl Rates {
	async fn load(s: &BackendState, e: &Entity) -> Result<Self> {
		let day = today(e)?;
		let base = e.base_currency_code.clone();
		let mut quotes = BTreeMap::new();
		let rows = FxRate::query()
			.filter(|f| {
				f.currency_code
					.in_list(vec![base.clone(), "GBP".into(), "USD".into()])
					& f.rate_date.gt(midnight(day) - Duration::days(7))
					& f.rate_date.lte(midnight(day))
			})
			.order_by(|f| f.rate_date.desc())
			.all(&s.db)
			.await?;
		let leg = |code: &str| {
			rows.iter().find(|r| {
				r.currency_code == code
					&& r.rate.len() <= 1024
					&& r.rate.bytes().all(|b| b.is_ascii_digit() || b == b'.')
					&& r.rate.matches('.').count() <= 1
					&& r.rate.bytes().any(|b| matches!(b, b'1'..=b'9'))
			})
		};
		for code in ["GBP", "USD"] {
			if code != base
				&& let (Some(a), Some(b)) = (leg(code), leg(&base))
			{
				let rate = cross(&a.rate, &b.rate);
				let date = a.rate_date.min(b.rate_date).date_naive();
				let stale = if day - date > Duration::days(2) {
					", not today's rate"
				} else {
					""
				};
				let note = format!(
					"Figures in {code} are converted at {rate} {base} per {code} (market, {date}{stale})."
				);
				quotes.insert(code.into(), (rate, note));
			}
		}
		Ok(Self { base, quotes })
	}

	fn convert(&self, code: &str, n: i64) -> Option<i64> {
		if code == self.base {
			return Some(n);
		}
		convert_minor_units(
			n,
			&self.quotes.get(code)?.0,
			currency_for_code(code)?.decimals,
			currency_for_code(&self.base)?.decimals,
		)
	}

	fn ideas(&self, e: &Entity) -> Vec<Value> {
		let mut ideas = IDEAS.clone();
		let jobs: Vec<_> = BENCHMARKS
			.iter()
			.filter(|b| b["countryCode"] == e.country_code)
			.map(|b| {
				json!({
					"id": b["id"],
					"label": b["label"],
					"amountMinor": b["medianAnnualMinor"],
					"currencyCode": b["currencyCode"],
					"sourceId": b["sourceId"]
				})
			})
			.collect();
		ideas.retain(|i| i["id"] != "dreamJob" || !jobs.is_empty());
		for idea in &mut ideas {
			if idea["id"] == "dreamJob" {
				idea["inputs"][0]["choices"] = json!(jobs);
				idea["sourceIds"] = json!(
					jobs.iter()
						.filter_map(|j| j["sourceId"].as_str())
						.collect::<BTreeSet<_>>()
				);
			}
			for field in idea["inputs"].as_array_mut().unwrap() {
				for c in field["choices"].as_array_mut().unwrap() {
					if let Some(code) = c["currencyCode"].as_str().map(str::to_owned) {
						let n = c["amountMinor"].as_i64().unwrap();
						c["referenceMinor"] = json!(n);
						c["referenceCurrencyCode"] = c["currencyCode"].take();
						c["amountMinor"] = json!(self.convert(&code, n));
					}
				}
			}
		}
		ideas
	}
}
fn idea_change(
	idea: &Value,
	r: &ImagineRequest,
	rates: &Rates,
	notes: &mut Vec<String>,
) -> Result<Change> {
	let field = |id: &str| {
		idea["inputs"]
			.as_array()
			.unwrap()
			.iter()
			.find(|f| f["id"] == id)
			.unwrap()
	};
	let answer = |k: &str| {
		range(
			r.answers
				.get(k)
				.copied()
				.unwrap_or_else(|| field(k)["defaultValue"].as_i64().unwrap()),
			k,
			0,
			MAX,
		)
	};
	let months = |k: &str| -> Result<i32> { Ok(range(answer(k)?, k, 0, 1200)? as i32) };
	let choice = |k: &str| -> Result<&Value> {
		field(k)["choices"]
			.get(answer(k)? as usize)
			.ok_or_else(|| ApiError::validation(format!("Pick one of the {k} choices.")))
	};
	let mut converted = |code: &str, n: Option<i64>| -> Result<i64> {
		if let Some((_, note)) = rates.quotes.get(code) {
			notes.push(note.clone())
		}
		n.ok_or_else(||ApiError::validation(format!("There is no exchange rate for {code} today, so this idea cannot be worked out in your currency yet.")))
	};
	let mut c = Change::new(Kind::Salary, "");
	match text(idea, "id")? {
		"million" => {
			c.label = "Pay of a million a year".into();
			c.amount_minor = answer("salary")?;
			c.work = decode(&choice("work")?["id"])?
		}
		"raise" => {
			c.kind = Kind::Raise;
			c.bps = answer("raise")?;
			c.label = format!("A {}.{:02}% raise", c.bps / 100, c.bps % 100);
			c.start_month = months("start")?
		}
		"dreamJob" | "footballer" => {
			let job = idea["id"] == "dreamJob";
			let ch = choice(if job { "job" } else { "level" })?;
			c.amount_minor = converted(
				text(ch, "referenceCurrencyCode")?,
				ch["amountMinor"].as_i64(),
			)?;
			c.label = format!(
				"{} {}",
				if job { "Working as:" } else { "Playing in the" },
				text(ch, "label")?
			)
		}
		"fourDayWeek" => {
			let days = answer("days")?.min(5);
			c.kind = Kind::Raise;
			c.bps = (days - 5) * 2000;
			c.label = format!("{days} days a week")
		}
		"yearOff" => {
			c.kind = Kind::Pause;
			c.start_month = months("start")?;
			c.months = Some(months("months")?);
			c.label = format!("{} months off", answer("months")?)
		}
		"buildHouse" => {
			let route = choice("route")?;
			let unit = converted("GBP", route["amountMinor"].as_i64())?;
			let total = unit
				.checked_mul(answer("area")?)
				.and_then(|n| n.checked_add(answer("plot").ok()?))
				.ok_or_else(overflow)?;
			c.amount_minor = (i128::from(total) * (10000 + i128::from(answer("buffer")?)) / 10000)
				.try_into()
				.map_err(|_| overflow())?;
			c.label = "building my house".into();
			c.kind = Kind::BigCost;
			c.months = Some(months("months")?);
			c.keeps_value = true
		}
		"buildCity" => {
			let n = answer("residents")?;
			c.amount_minor = converted("USD", rates.convert("USD", 8000000))?
				.checked_mul(n)
				.ok_or_else(overflow)?;
			c.kind = Kind::BigCost;
			c.label = format!("a city for {n} people");
			c.months = Some(months("months")?)
		}
		_ => return Err(ApiError::validation("Unknown idea.")),
	}
	Ok(c)
}
fn pay_view(e: &Entity, rules: PayRules, p: &Pay, work: Work) -> Value {
	let step = (p.gross / 1000).max(10000);
	let next = rules.estimate(p.gross + step, work == Work::SelfEmployed);
	let ratio = |n: i64, d: i64| {
		if d <= 0 {
			0
		} else {
			((i128::from(n) * 10000 + i128::from(d) / 2) / i128::from(d)).clamp(0, 10000) as i64
		}
	};
	let lines: Vec<_> = p
		.lines
		.iter()
		.map(|(label, kind, n)| json!({"label":label,"kind":kind,"annualMinor":n}))
		.collect();
	json!({
		"countryCode": e.country_code,
		"currencyCode": e.base_currency_code,
		"work": work,
		"taxYearLabel": p.year,
		"grossAnnualMinor": p.gross,
		"lines": lines,
		"taxMinor": p.total("tax"),
		"contributionsMinor": p.total("contribution"),
		"netAnnualMinor": p.net(),
		"netMonthlyMinor": p.net()/12,
		"effectiveRateBps": ratio(p.gross-p.net(), p.gross),
		"marginalRateBps": ratio(step+p.net()-next.net(), step),
		"supported": rules.supported(),
		"notes": p.notes,
		"sourceUrls": p.sources,
		"disclaimerKey": disclaimer(e)
	})
}
fn active(c: &Change, m: i32) -> bool {
	m > c.start_month && c.months.is_none_or(|n| m <= c.start_month + n)
}
fn scale(n: i64, bps: i64) -> Result<i64> {
	(i128::from(n) + i128::from(n) * i128::from(bps) / 10000)
		.max(0)
		.try_into()
		.map_err(|_| overflow())
}
fn scaled(l: &Line, bps: i64) -> Result<i64> {
	if l.essential {
		Ok(l.monthly)
	} else {
		scale(l.monthly, bps)
	}
}
struct Month {
	gross: i64,
	work: Work,
	income: i64,
	spending: i64,
	lifestyle: i64,
}
fn month(
	b: &Baseline,
	changes: &[Change],
	m: i32,
	today: &Pay,
	work: Work,
	rules: PayRules,
	cache: &mut HashMap<(i64, Work), Pay>,
) -> Result<Month> {
	let mut gross = today.gross;
	let mut job = work;
	let (mut paused, mut extra, mut spending, mut lifestyle) = (false, 0i64, 0i64, 0i64);
	for c in changes.iter().filter(|c| active(c, m)) {
		match c.kind {
			Kind::Salary => {
				gross = c.amount_minor;
				job = c.work
			}
			Kind::Raise => gross = scale(gross, c.bps)?,
			Kind::Pause => paused = true,
			Kind::ExtraIncome => extra += c.amount_minor * 12,
			Kind::Lifestyle => lifestyle += c.bps,
			Kind::NewCost => spending += c.amount_minor,
			Kind::BigCost => {}
		}
	}
	gross = if paused {
		extra
	} else {
		gross.checked_add(extra).ok_or_else(overflow)?
	};
	range(gross, "pay", 0, MAX * 150)?;
	let income = if gross == today.gross && job == work {
		b.income
	} else {
		let pay = cache
			.entry((gross, job))
			.or_insert_with(|| rules.estimate(gross, job == Work::SelfEmployed));
		(b.income - today.net() / 12).max(0) + pay.net() / 12
	};
	for l in &b.lines {
		spending = spending
			.checked_add(scaled(l, lifestyle)?)
			.ok_or_else(overflow)?
	}
	Ok(Month {
		gross,
		work: job,
		income,
		spending,
		lifestyle,
	})
}
struct Path {
	cash: i128,
	held: i128,
	met: Vec<i32>,
}
impl Path {
	fn step(
		&mut self,
		m: i32,
		flow: i64,
		factor: i128,
		costs: &[&Change],
		buffer: i64,
	) -> Result<()> {
		if self.cash > 0 {
			self.cash = self.cash.checked_mul(factor).ok_or_else(overflow)? / SCALE
		}
		self.cash += i128::from(flow);
		while let Some(c) = costs.get(self.met.len()) {
			let price = i128::from(c.amount_minor);
			if self.cash - price < i128::from(buffer) {
				break;
			}
			self.cash -= price;
			if c.keeps_value {
				self.held += price
			}
			self.met.push(m)
		}
		Ok(())
	}

	fn point(&self, b: &Baseline) -> Result<(i64, i64)> {
		Ok((
			self.cash.try_into().map_err(|_| overflow())?,
			(self.cash + self.held + i128::from(b.assets) - i128::from(b.debt))
				.try_into()
				.map_err(|_| overflow())?,
		))
	}
}

fn simulate(
	e: &Entity,
	b: &Baseline,
	r: &ImagineRequest,
	rules: PayRules,
	rates: &Rates,
) -> Result<Value> {
	let mut changes = vec![];
	let mut notes = b.notes.clone();
	let mut fallback = None;
	let mut ids = vec![];
	if let Some(id) = &r.idea_id {
		let ideas = rates.ideas(e);
		let idea = ideas
			.iter()
			.find(|i| i["id"] == *id)
			.ok_or_else(|| ApiError::validation(format!("There is no idea \"{id}\".")))?;
		fallback = Some(text(idea, "question")?.to_string());
		ids = decode::<Vec<String>>(&idea["sourceIds"])?;
		changes.push(idea_change(idea, r, rates, &mut notes)?);
	}
	changes.extend_from_slice(&r.changes);
	if changes.is_empty() {
		return Err(ApiError::validation(
			"Pick an idea or add at least one change to imagine.",
		));
	}
	if changes.len() > 12 {
		return Err(ApiError::validation(
			"An imagined future has at most 12 changes.",
		));
	}
	for c in &changes {
		if !(1..=80).contains(&c.label.trim().encode_utf16().count()) {
			return Err(ApiError::validation(
				"Each change needs a name of 1 to 80 letters.",
			));
		}
		range(c.amount_minor, &c.label, 0, MAX)?;
		range(c.bps, "percentage", -10000, 1000000)
			.map_err(|_| ApiError::validation("A percentage must be between -100% and 10,000%."))?;
		if !(0..=1200).contains(&c.start_month) || !(1..=1200).contains(&c.months.unwrap_or(1)) {
			return Err(ApiError::validation("Months must be between 1 and 1200."));
		}
	}
	let title = r
		.title
		.as_ref()
		.or(fallback.as_ref())
		.unwrap_or(&changes[0].label)
		.trim();
	if !(1..=80).contains(&title.encode_utf16().count()) {
		return Err(ApiError::validation(
			"The title must be 1 to 80 characters long.",
		));
	}
	let horizon = range(r.years.unwrap_or(10).into(), "years", 1, 50)
		.map_err(|_| ApiError::validation("Imagine between 1 and 50 years ahead."))?
		as i32
		* 12;
	let growth = range(r.growth_bps.unwrap_or(0).into(), "growthBps", 0, 2000)
		.map_err(|_| ApiError::validation("Growth must be between 0% and 20% a year."))?;
	let work = r.work.unwrap_or_default();
	let gross = if let Some(n) = r.current_gross_annual_minor {
		range(n, "Today's pay", 0, MAX)?
	} else {
		notes.push("Today's pay before tax is worked back from the money that came in.".into());
		rules
			.gross_for(
				b.income.checked_mul(12).ok_or_else(overflow)?,
				work == Work::SelfEmployed,
			)
			.ok_or_else(overflow)?
	};
	let today = rules.estimate(gross, work == Work::SelfEmployed);
	let costs: Vec<_> = changes
		.iter()
		.filter(|c| c.kind == Kind::BigCost && c.amount_minor > 0)
		.collect();
	let buffer = b.needs() * 3;
	let path = || {
		Path {
			cash: b.cash.into(),
			held: 0,
			met: vec![],
		}
	};
	let (mut base, mut future) = (path(), path());
	let mut years = vec![];
	let mut below = None;
	let mut cache = HashMap::new();
	let factor = monthly_factor(growth);
	let mut scenario = |m| month(b, &changes, m, &today, work, rules, &mut cache);
	for m in 0..=1200 {
		if m > 0 {
			let current = scenario(m)?;
			base.step(m, b.spare(), factor, &costs, buffer)?;
			future.step(m, current.income - current.spending, factor, &costs, buffer)?;
			if m <= horizon && future.cash < 0 && below.is_none() {
				below = Some(m)
			}
		}
		if m <= horizon && m % 12 == 0 {
			let (cash, worth) = base.point(b)?;
			let (other, net) = future.point(b)?;
			years.push(json!({
				"year": m/12,
				"todayCashMinor": cash,
				"imaginedCashMinor": other,
				"todayNetWorthMinor": worth,
				"imaginedNetWorthMinor": net
			}))
		}
		if m >= horizon && base.met.len() == costs.len() && future.met.len() == costs.len() {
			break;
		}
	}
	let budget_month = changes
		.iter()
		.filter(|c| c.kind != Kind::BigCost)
		.map(|c| c.start_month + 1)
		.max()
		.unwrap_or(1)
		.min(horizon);
	let a = scenario(budget_month)?;
	let pay = rules.estimate(a.gross, a.work == Work::SelfEmployed);
	let mut budget = vec![];
	let mut line = |section: &str, label: &str, n: i64, after: i64| {
		budget.push(json!({"section":section,"label":label,"todayMinor":n,"imaginedMinor":after}))
	};
	line("pay", "Pay before tax", gross / 12, a.gross / 12);
	let mut seen = BTreeSet::new();
	for &(label, ..) in today.lines.iter().chain(&pay.lines) {
		if !seen.insert(label) {
			continue;
		}
		let deduction = |p: &Pay| {
			p.lines
				.iter()
				.find(|l| l.0 == label)
				.map_or(0, |l| l.2 / 12)
		};
		line("deduction", label, deduction(&today), deduction(&pay))
	}
	let other = (b.income - today.net() / 12).max(0);
	let after = a.income - pay.net() / 12;
	if other >= 100 || after.abs() >= 100 {
		line("otherIncome", "Other money in", other, after)
	}
	line("takeHome", "Money in after tax", b.income, a.income);
	for essential in [true, false] {
		for l in b.lines.iter().filter(|l| l.essential == essential) {
			line(
				if essential { "needs" } else { "wants" },
				&l.name,
				l.monthly,
				scaled(l, a.lifestyle)?,
			)
		}
	}
	for c in changes.iter().filter(|c| c.kind == Kind::NewCost) {
		line(
			"newCost",
			&c.label,
			0,
			if active(c, budget_month) {
				c.amount_minor
			} else {
				0
			},
		)
	}
	let mut outcomes = vec![];
	let mut savings = 0;
	for (i, c) in costs.iter().enumerate() {
		let target = c.months.unwrap_or(horizon);
		let saving = saving_needed(c.amount_minor + buffer - b.cash, target, growth);
		let net = a
			.spending
			.checked_add(saving)
			.and_then(|n| n.checked_sub(after))
			.and_then(|n| n.checked_mul(12))
			.ok_or_else(overflow)?;
		let required = rules
			.gross_for(net, a.work == Work::SelfEmployed)
			.ok_or_else(overflow)?;
		outcomes.push(json!({
			"label": c.label,
			"amountMinor": c.amount_minor,
			"targetMonths": target,
			"monthOnTodaysPath": base.met.get(i),
			"monthOnImaginedPath": future.met.get(i),
			"monthlySavingNeededMinor": saving,
			"grossAnnualNeededMinor": required
		}));
		savings += saving;
		line("saving", &format!("Saving for {}", c.label), 0, saving);
	}
	line(
		"leftOver",
		"Left over",
		b.spare(),
		a.income - a.spending - savings,
	);
	if !costs.is_empty() {
		notes.push(
			"A big cost is paid once cash covers it and still leaves three months of needs.".into(),
		)
	}
	notes.push(if growth > 0 {
		format!(
			"Savings grow at {}.{:02}% a year as an illustration, not a forecast.",
			growth / 100,
			growth % 100
		)
	} else {
		"Savings are kept flat: no growth or inflation.".into()
	});
	notes.push("Spending is today's average. Needs stay the same and wants change only as the future says.".into());
	notes.extend(pay.notes.iter().cloned());
	let sources: Vec<_> = REFERENCES
		.iter()
		.chain(SOURCES.iter())
		.filter(|s| ids.iter().any(|id| s["id"] == *id))
		.collect();
	Ok(json!({
		"title": title,
		"ideaId": r.idea_id,
		"currencyCode": e.base_currency_code,
		"countryCode": e.country_code,
		"changes": changes,
		"todayGrossAnnualMinor": gross,
		"grossEstimated": r.current_gross_annual_minor.is_none(),
		"takeHomeToday": pay_view(e, rules, &today, work),
		"takeHomeImagined": pay_view(e, rules, &pay, a.work),
		"budgetMonth": budget_month,
		"budget": budget,
		"years": years,
		"bigCosts": outcomes,
		"bufferMinor": buffer,
		"firstMonthCashBelowZero": below,
		"notes": notes,
		"sources": sources,
		"disclaimerKey": disclaimer(e)
	}))
}
fn view(r: &ImaginedScenario) -> Value {
	json!({
		"id": r.id.to_string(),
		"entityId": r.entity_id.to_string(),
		"title": r.title,
		"ideaId": r.idea_id,
		"requestJson": r.request_json,
		"takeHomeMonthlyMinor": r.take_home_monthly_minor,
		"leftOverMonthlyMinor": r.left_over_monthly_minor,
		"currencyCode": r.currency_code,
		"createdAt": r.created_at,
		"updatedAt": r.updated_at
	})
}
pub(super) async fn handle(s: &BackendState, e: &Entity, m: &str, v: &Value) -> Result<Value> {
	let day = today(e)?;
	let mut rules = PayRules {
		country: &e.country_code,
		currency: &e.base_currency_code,
		year: day.year() - i32::from(e.country_code == "GB" && (day.month(), day.day()) < (4, 6)),
		scottish: false,
	};
	if matches!(m, "takeHome" | "estimateTakeHome") {
		let n = range(decode(&v["grossAnnualMinor"])?, "Pay", 0, MAX)?;
		let w = decode::<Option<Work>>(&v["work"])?.unwrap_or_default();
		return Ok(pay_view(
			e,
			rules,
			&rules.estimate(n, w == Work::SelfEmployed),
			w,
		));
	}
	if m == "list" {
		let rows = ImaginedScenario::query()
			.filter(|r| r.entity_id.eq(e.id))
			.order_by(|r| r.updated_at.desc())
			.all(&s.db)
			.await?;
		return Ok(Value::Array(rows.iter().map(view).collect()));
	}
	let existing = if m == "delete" || m == "save" && !v["id"].is_null() {
		let id = parse_id::<ImaginedScenario>(text(v, "id")?, "id")?;
		let row = ImaginedScenario::query()
			.filter(|r| r.entity_id.eq(e.id) & r.id.eq(id))
			.first(&s.db)
			.await?
			.ok_or_else(|| ApiError::not_found("That imagined future was not found."))?;
		if m == "delete" {
			row.destroy(&s.db).await?;
			return Ok(Value::Null);
		}
		Some(row)
	} else {
		None
	};
	let b = baseline::read(s, e, &Value::Null).await?;
	let rates = Rates::load(s, e).await?;
	if matches!(m, "start" | "ideas") {
		let sources: Vec<_> = REFERENCES.iter().chain(SOURCES.iter()).collect();
		return Ok(json!({
			"currencyCode": e.base_currency_code,
			"countryCode": e.country_code,
			"taxSupported": rules.supported(),
			"monthlyIncomeMinor": b.income,
			"monthlySpendingMinor": b.spending(),
			"cashMinor": b.cash,
			"ideas": rates.ideas(e),
			"sources": sources,
			"disclaimerKey": disclaimer(e)
		}));
	}
	if !matches!(m, "future" | "save") {
		return Err(ApiError::not_found("Unknown imagine method"));
	}
	let mut request: ImagineRequest = decode(&v["request"])?;
	rules.scottish = request.scottish.unwrap_or(false);
	let result = simulate(e, &b, &request, rules, &rates)?;
	if m == "future" {
		return Ok(result);
	}
	let title = text(&result, "title")?.to_owned();
	request.title = Some(title.clone());
	let request_json = json!(request).to_string();
	let line = |section: &str| {
		result["budget"]
			.as_array()
			.unwrap()
			.iter()
			.find(|l| l["section"] == section)
			.unwrap()["imaginedMinor"]
			.as_i64()
			.unwrap()
	};
	let take_home_monthly_minor = line("takeHome");
	let left_over_monthly_minor = line("leftOver");
	let currency_code = e.base_currency_code.clone();
	let row = if let Some(mut row) = existing {
		row.title = title;
		row.idea_id = request.idea_id;
		row.request_json = request_json;
		row.take_home_monthly_minor = take_home_monthly_minor;
		row.left_over_monthly_minor = left_over_monthly_minor;
		row.currency_code = currency_code;
		row.updated_at = chrono::Utc::now();
		row.save(&s.db).await?;
		row
	} else {
		if ImaginedScenario::query()
			.filter(|r| r.entity_id.eq(e.id))
			.count(&s.db)
			.await?
			>= 30
		{
			return Err(ApiError::validation(
				"A budget keeps at most 30 imagined futures.",
			));
		}
		NewImaginedScenario {
			entity_id: e.id,
			title,
			idea_id: request.idea_id,
			request_json,
			take_home_monthly_minor,
			left_over_monthly_minor,
			currency_code,
		}
		.insert(&s.db)
		.await?
	};
	Ok(view(&row))
}
