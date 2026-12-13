//! Dated project snapshots. The budget row lock serializes revision checks.
//! A simulation never posts to an account or refreshes saved assumptions.
use super::*;
use chrono::Months;

const LIMIT: i64 = 1_000_000_000_000;
const OCCURRENCES: usize = 120;

fn fields(v: &V, allowed: &[&str]) -> Result<usize> {
	let map = v.as_object().ok_or(INVALID)?;
	if !map.keys().all(|k| allowed.contains(&k.as_str())) {
		return Err(INVALID);
	}
	Ok(map.len())
}
fn bounded(v: &V, min: i64, max: i64) -> Result<i64> {
	v.as_i64()
		.filter(|n| (min..=max).contains(n))
		.ok_or(INVALID)
}
fn day(v: &V) -> Result<NaiveDate> {
	let d = date(v)?;
	if !(2000..2100).contains(&d.year()) || d.to_string() != text(v)? {
		return Err(INVALID);
	}
	Ok(d)
}
fn label(v: &V) -> Result<&str> {
	let s = text(v)?;
	if s.encode_utf16().count() > 60 || s.bytes().any(|b| b < 32) {
		return Err(INVALID);
	}
	Ok(s)
}

#[derive(Clone)]
struct Flow<'a> {
	date: NaiveDate,
	phase: &'a str,
	label: &'a str,
	delta: i64,
	optional: bool,
	stage: bool,
}

fn calculate(plan: &V, currency: &str) -> Result<V> {
	fields(
		plan,
		&[
			"title",
			"scenario",
			"currency",
			"start",
			"openingMinor",
			"bufferMinor",
			"flows",
			"deferred",
		],
	)?;
	label(&plan["title"])?;
	label(&plan["scenario"])?;
	if plan["currency"] != currency {
		return Err(INVALID);
	}
	let start = day(&plan["start"])?;
	let opening = bounded(&plan["openingMinor"], -LIMIT, LIMIT)?;
	let buffer = bounded(&plan["bufferMinor"], 0, LIMIT)?;
	let items = plan["flows"]
		.as_array()
		.filter(|v| (1..=60).contains(&v.len()))
		.ok_or(INVALID)?;
	let mut flows = Vec::new();
	for row in items {
		fields(
			row,
			&[
				"phase",
				"label",
				"date",
				"kind",
				"amountMinor",
				"months",
				"optional",
			],
		)?;
		let first = day(&row["date"])?;
		let amount = bounded(&row["amountMinor"], 1, LIMIT)?;
		let months = bounded(&row["months"], 1, 60)? as u32;
		if first < start || flows.len() + months as usize > OCCURRENCES {
			return Err(INVALID);
		}
		let kind = text(&row["kind"])?;
		let delta = match kind {
			"income" | "refund" => amount,
			"deposit" | "cost" | "stage" => -amount,
			_ => return Err(INVALID),
		};
		for i in 0..months {
			// Always add to the original day to recover March 31 after February.
			let date = first
				.checked_add_months(Months::new(i))
				.filter(|d| d.year() < 2100)
				.ok_or(INVALID)?;
			flows.push(Flow {
				date,
				phase: label(&row["phase"])?,
				label: label(&row["label"])?,
				delta,
				optional: row["optional"].as_bool().ok_or(INVALID)?,
				stage: kind == "stage",
			});
		}
	}
	let path = |mut rows: Vec<Flow<'_>>| {
		// Same-day costs clear before receipts. The client consumes integers.
		rows.sort_by(|a, b| {
			(a.date, a.delta)
				.cmp(&(b.date, b.delta))
				.then_with(|| a.label.encode_utf16().cmp(b.label.encode_utf16()))
		});
		let mut cash = opening;
		let mut low = opening;
		let mut low_date = start;
		let mut breach = (cash < buffer).then_some(start);
		let mut closes = BTreeMap::new();
		let mut events = vec![];
		for f in rows {
			cash += f.delta;
			if cash < low {
				low = cash;
				low_date = f.date;
			}
			if cash < buffer {
				breach.get_or_insert(f.date);
			}
			closes.insert(f.date.format("%Y-%m").to_string(), cash);
			events.push(json!({"date":f.date.to_string(),"phase":f.phase,"label":f.label,"deltaMinor":f.delta,"cashMinor":cash}));
		}
		let mut out = json!({"lowMinor":low,"lowDate":low_date.to_string(),"gapMinor":(buffer-low).max(0),"endMinor":cash,"closes":closes,"rows":events});
		if let Some(d) = breach {
			out["firstBreach"] = d.to_string().into();
		}
		out
	};
	let mut report = json!({"baseline":path(flows.iter().filter(|f| !f.optional).cloned().collect()),"staged":path(flows.clone())});
	let empty = json!({});
	let terms = plan.get("deferred").unwrap_or(&empty);
	let count = fields(terms, &["due", "clear", "feeMinor", "lateBps"])?;
	let mut stages = flows.iter().filter(|f| f.stage);
	let Some(first) = stages.clone().map(|f| f.date).min() else {
		return if count == 0 { Ok(report) } else { Err(INVALID) };
	};
	let principal = stages.by_ref().map(|f| -f.delta).sum::<i64>();
	let purchase = |date, label, cost: i64| {
		let mut rest = flows
			.iter()
			.filter(|f| !f.stage)
			.cloned()
			.collect::<Vec<_>>();
		rest.push(Flow {
			date,
			phase: "Purchase",
			label,
			delta: -cost,
			optional: false,
			stage: false,
		});
		path(rest)
	};
	report["cash"] = purchase(first, "Pay in full", principal);
	let due = terms.get("due").map(day).transpose()?;
	let clear = terms.get("clear").map(day).transpose()?;
	let fee = terms
		.get("feeMinor")
		.map(|v| bounded(v, 0, LIMIT))
		.transpose()?;
	let rate = terms
		.get("lateBps")
		.map(|v| bounded(v, 0, 100_000))
		.transpose()?;
	if due.into_iter().chain(clear).any(|d| d < first) {
		return Err(INVALID);
	}
	let (Some(due), Some(clear), Some(fee), Some(rate)) = (due, clear, fee, rate) else {
		report["warning"] = json!(
			"Deferred estimate unavailable. Enter due and clearing dates, fee and annual late rate, including explicit zeros."
		);
		return Ok(report);
	};
	let late = (clear - due).num_days().max(0);
	// Simple ACT/365, rounded once half up in minor units.
	let interest = (principal as i128 * rate as i128 * late as i128 + 1_825_000) / 3_650_000;
	let total = safe(principal as i128 + fee as i128 + interest)?;
	if total > openbudget_money::MAX_SAFE_MINOR - (OCCURRENCES as i64 + 2) * LIMIT {
		return Err(INVALID);
	}
	let mut payoff = purchase(clear, "Payoff including fee and interest", total);
	payoff["lateDays"] = json!(late);
	payoff["interestMinor"] = json!(interest as i64);
	payoff["payoffMinor"] = json!(total);
	report["deferred"] = payoff;
	report["warning"] = format!(
		"Unverified terms. {late} days late. Simple late interest only. No credit or returns assumed."
	)
	.into();
	Ok(report)
}

fn decode_request(raw: &V) -> Result<V> {
	let raw = text(raw)?;
	if raw.encode_utf16().count() > 65536 {
		return Err(INVALID);
	}
	serde_json::from_str(raw).map_err(|_| INVALID)
}

impl Book {
	pub(super) fn project_endpoint(&mut self, a: &V) -> Result<V> {
		let request = decode_request(&a["request"])?;
		// The Kit editor expects a JSON-encoded string, including validation errors.
		let v = match self.project(text(&a["operation"])?, &request) {
			Err(CONFLICT) => json!({"error":"Project missing or changed. Reopen before editing."}),
			Err(INVALID) => {
				json!({"error":"Check project fields, dates, currency and whole payment amounts."})
			}
			other => other?,
		};
		Ok(v.to_string().into())
	}
	pub(super) fn project_tool(&mut self, method: &str, a: &V) -> Result<V> {
		let mut request = a.clone();
		request
			.as_object_mut()
			.ok_or(INVALID)?
			.remove("entityId")
			.ok_or(INVALID)?;
		let op = match method {
			"projectBaseline" => "baseline",
			"projectSave" => "save",
			"projectReport" if request.get("projectId").is_some() => "open",
			"projectReport" => "simulate",
			_ => return Err(INVALID),
		};
		let mut result = self.project(op, &request)?;
		if method == "projectReport" {
			result["view"] = view(&result["plan"], &result["report"])?;
		}
		Ok(result)
	}
	fn project(&mut self, op: &str, request: &V) -> Result<V> {
		let currency = text(&self.details["baseCurrencyCode"])?;
		let n = fields(request, &["plan", "projectId", "revision"])?;
		if request.to_string().encode_utf16().count() > 65536 {
			return Err(INVALID);
		}
		let user = json!(self.user);
		match op {
			"baseline" if n == 0 => {
				let zone: chrono_tz::Tz = text(&self.details["timeZone"])?
					.parse()
					.map_err(|_| INVALID)?;
				let mut cash = 0i128;
				for a in self.list("account").filter(|a| {
					a["closedAt"].is_null()
						&& a["onBudget"] == true
						&& a["currencyCode"] == currency
						&& matches!(a["kind"].as_str(), Some("cash" | "checking" | "savings"))
				}) {
					cash += amount(&a["balanceMinor"])? as i128;
				}
				let mut drafts = self
					.list("project")
					.filter(|d| d["userId"] == user)
					.collect::<Vec<_>>();
				drafts.sort_by_key(|d| std::cmp::Reverse(d["updatedAt"].as_str()));
				let projects = drafts
					.iter()
					.map(
						|d| json!({"projectId":d["id"],"title":d["title"],"revision":d["revision"]}),
					)
					.collect::<Vec<_>>();
				Ok(
					json!({"currency":currency,"start":Utc::now().with_timezone(&zone).date_naive().to_string(),"openingMinor":safe(cash)?,"projects":projects}),
				)
			}
			"open" if n == 1 => {
				let d = self.own("project", &request["projectId"])?;
				let plan = decode_request(&d["planJson"])?;
				let report = calculate(&plan, currency)?;
				Ok(
					json!({"projectId":d["id"],"revision":d["revision"],"plan":plan,"report":report}),
				)
			}
			"save" | "simulate" if n == 1 || (op == "save" && n == 3) => {
				let plan = &request["plan"];
				let report = calculate(plan, currency)?;
				if op == "simulate" {
					return Ok(json!({"plan":plan,"report":report}));
				}
				let mut draft = if n == 3 {
					let mut d = self
						.own("project", &request["projectId"])
						.map_err(|_| CONFLICT)?;
					let revision = bounded(
						&request["revision"],
						1,
						openbudget_money::MAX_SAFE_MINOR - 1,
					)?;
					if d["revision"] != revision {
						return Err(CONFLICT);
					}
					d["revision"] = json!(revision + 1);
					d
				} else {
					json!({"userId":user,"revision":1})
				};
				draft["title"] = plan["title"].clone();
				draft["planJson"] = plan.to_string().into();
				let saved = self.put("project", draft)?;
				Ok(
					json!({"projectId":saved["id"],"revision":saved["revision"],"plan":plan,"report":report}),
				)
			}
			_ => Err(INVALID),
		}
	}
}

// Only constant identifiers enter the document. User-entered labels stay in data.
fn view(plan: &V, report: &V) -> Result<V> {
	let unit = openbudget_money::currency_for_code(text(&plan["currency"])?).ok_or(INVALID)?;
	let major = |v: &V| -> Result<f64> { Ok(amount(v)? as f64 / 10f64.powi(unit.decimals as i32)) };
	let mut data = json!({"title":plan["title"],"symbol":unit.symbol,"currency":unit.code,
        "buffer":major(&plan["bufferMinor"])?,"warning":report["warning"].as_str().unwrap_or("")});
	let mut options = vec![];
	let mut names = vec![];
	let mut doc = String::from(
		r#"# {title}

<Var name="path" value="staged" />

<Choice bind="path" options={options} labels={names} label="Compare assumptions" />

"#,
	);
	for (key, name) in [
		("baseline", "Baseline"),
		("staged", text(&plan["scenario"])?),
		("cash", "Cash now"),
		("deferred", "Deferred"),
	] {
		let Some(path) = report.get(key) else {
			continue;
		};
		options.push(key);
		names.push(name);
		let mut dates = vec![&plan["start"]];
		let mut cash = vec![major(&plan["openingMinor"])?];
		for row in path["rows"].as_array().ok_or(INTERNAL)? {
			dates.push(&row["date"]);
			cash.push(major(&row["cashMinor"])?);
		}
		data[key] = json!({"low":major(&path["lowMinor"])?,"date":path["lowDate"],"gap":major(&path["gapMinor"])?,
            "end":major(&path["endMinor"])?,"deadline":path.get("firstBreach").unwrap_or(&path["lowDate"]),"dates":dates,"cash":cash});
		doc.push_str(&r#"<Show when={path == "@key"}>

<Row equal>

<Stat label="Lowest cash" value={@key.low} format="money" symbol={symbol} />

<Stat label="Buffer shortfall" value={@key.gap} format="money" symbol={symbol} />

<Stat label="Closing cash" value={@key.end} format="money" symbol={symbol} />

</Row>

Low on {@key.date} · Buffer {money(buffer, symbol)} · {currency}

<Show when={@key.gap > 0}>

<Callout kind="warning">

Bring in {money(@key.gap, symbol)} more or reduce costs by that amount before the first gap on {@key.deadline}.

</Callout>

</Show>

<Chart type="line" title="Cash after each payment" labels={@key.dates} format="money" symbol={symbol}>
  <Series name="Running cash" values={@key.cash} />
</Chart>

</Show>

"#.replace("@key",key));
	}
	data["options"] = json!(options);
	data["names"] = json!(names);
	if let Some(payoff) = report.get("deferred") {
		let terms = &plan["deferred"];
		data["due"] = terms["due"].clone();
		data["clear"] = terms["clear"].clone();
		data["fee"] = json!(major(&terms["feeMinor"])?);
		data["interest"] = json!(major(&payoff["interestMinor"])?);
		data["payoff"] = json!(major(&payoff["payoffMinor"])?);
		doc.push_str("Deferred payment due {due}, clearing {clear}. Payoff {money(payoff, symbol)} includes {money(fee, symbol)} fees and {money(interest, symbol)} late interest.\n\n");
	}
	doc.push_str("{warning}\n\nGuidance only. Costs clear before same-day income. Switching here leaves the project and budget unchanged.");
	Ok(json!({"title":plan["title"],"document":doc,"data":data}))
}

#[cfg(test)]
mod tests {
	use super::*;
	fn flow(date: &str, kind: &str, n: i64, months: i64, optional: bool) -> V {
		json!({"date":format!("2027-{date}"),"kind":kind,"label":kind,"phase":"Move",
            "months":months,"optional":optional,"amountMinor":n})
	}
	fn plan(flows: Vec<V>) -> V {
		json!({"title":"Move","scenario":"Overlap","currency":"GBP","openingMinor":230000,
            "bufferMinor":0,"start":"2027-01-01","flows":flows})
	}
	#[test]
	fn positive_close_can_hide_the_gap_before_payday() {
		let p = plan(vec![
			flow("01-28", "income", 200000, 1, false),
			flow("01-08", "cost", 85000, 1, false),
			flow("01-08", "deposit", 98000, 1, false),
			flow("01-12", "cost", 60000, 1, true),
			flow("02-05", "refund", 50000, 1, false),
		]);
		let r = calculate(&p, "GBP").unwrap();
		let v = &r["staged"];
		assert_eq!(v["lowMinor"], -13000);
		assert_eq!(v["lowDate"], "2027-01-12");
		assert_eq!(v["firstBreach"], "2027-01-12");
		assert_eq!(v["gapMinor"], 13000);
		assert_eq!(v["closes"], json!({"2027-01":187000,"2027-02":237000}));
		assert_eq!(r["baseline"]["lowMinor"], 47000);
	}
	#[test]
	fn monthly_anchors_and_same_day_outflows_first() {
		let mut p = plan(vec![
			flow("01-31", "cost", 100000, 3, false),
			flow("02-28", "income", 120000, 1, false),
		]);
		p["bufferMinor"] = json!(60000);
		let r = calculate(&p, "GBP").unwrap();
		assert_eq!(r["staged"]["lowDate"], "2027-02-28");
		assert_eq!(r["staged"]["gapMinor"], 30000);
		assert_eq!(r["staged"]["rows"][3]["date"], "2027-03-31");
	}
	#[test]
	fn a_single_payoff_with_simple_late_interest() {
		let mut p = plan(vec![
			flow("01-10", "stage", 60000, 1, false),
			flow("01-30", "stage", 40000, 1, false),
		]);
		p["deferred"] =
			json!({"due":"2027-02-01","clear":"2027-02-11","feeMinor":500,"lateBps":3650});
		let r = calculate(&p, "GBP").unwrap();
		let d = &r["deferred"];
		assert_eq!(d["payoffMinor"], 101500);
		assert_eq!(d["endMinor"], 128500);
		assert_eq!(d["interestMinor"], 1000);
		assert_eq!(d["rows"].as_array().unwrap().len(), 1);
		assert_eq!(r["cash"]["lowDate"], "2027-01-10");
		assert_eq!(r["staged"]["lowDate"], "2027-01-30");
		p["deferred"]["clear"] = json!("2027-02-01");
		assert_eq!(
			calculate(&p, "GBP").unwrap()["deferred"]["interestMinor"],
			0
		);
		p["deferred"]["clear"] = json!("2027-01-03");
		assert!(calculate(&p, "GBP").is_err());
		p["deferred"] = json!({"feeMinor":0});
		let partial = calculate(&p, "GBP").unwrap();
		assert!(partial.get("deferred").is_none());
		assert!(text(&partial["warning"]).unwrap().contains("unavailable"));
	}
	#[test]
	fn reject_invalid_or_unbounded_plans() {
		let mut fractional = flow("01-01", "income", 1, 1, false);
		fractional["amountMinor"] = json!(1.25);
		let mut extra = flow("01-01", "cost", 1, 1, false);
		extra["userId"] = json!("spoof");
		for bad in [
			flow("02-30", "income", 1, 1, false),
			flow("01-01", "credit", 1, 1, false),
			flow("01-01", "income", -1, 1, false),
			flow("01-01", "cost", 1, 61, false),
			fractional,
			extra,
		] {
			assert!(calculate(&plan(vec![bad]), "GBP").is_err());
		}
		assert!(calculate(&plan(vec![flow("01-01", "cost", 1, 41, false); 3]), "GBP").is_err());
		assert!(calculate(&plan(vec![flow("01-01", "cost", 1, 1, false)]), "EUR").is_err());
	}
}
