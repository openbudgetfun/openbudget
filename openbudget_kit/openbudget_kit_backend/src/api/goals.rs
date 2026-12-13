//! Budget-scoped goals. A saved goal owns a target, never the money in the envelope.
//! Catalogue content and survey provenance from the pre-cutover 6 December snapshot.
use super::*;
static DATA: std::sync::LazyLock<V> = std::sync::LazyLock::new(|| {
	serde_json::from_str(include_str!("goals.json")).expect("goal catalogue")
});
fn catalog(key: &str) -> &'static [V] {
	DATA[key].as_array().unwrap()
}
fn rate(bps: i64) -> f64 {
	(1.0 + bps as f64 / 10000.).powf(1. / 12.) - 1.
}
fn payment(remaining: i64, months: i64, bps: i64) -> i64 {
	if remaining <= 0 {
		return 0;
	}
	if bps == 0 {
		return (remaining + months - 1) / months;
	}
	let r = rate(bps);
	(remaining as f64 * r / ((1. + r).powi(months as i32) - 1.)).ceil() as i64
}
fn optional(v: &V, default: i64) -> Result<i64> {
	if v.is_null() {
		return Ok(default);
	}
	let n = amount(v)?;
	if n < 0 {
		return Err(INVALID);
	}
	Ok(n)
}
fn target(req: &V, needs: i64) -> Result<i64> {
	let a = &req["answers"];
	if !a.is_null() && !a.is_object() {
		return Err(INVALID);
	}
	if let Some(answers) = a.as_object() {
		for v in answers.values() {
			if amount(v)? < 0 {
				return Err(INVALID);
			}
		}
	}
	let value = if !req["targetMinor"].is_null() {
		amount(&req["targetMinor"])?
	} else {
		match text(&req["kind"])? {
			"travel" => {
				safe(optional(&a["trips"], 10)? as i128 * amount(&a["costPerTrip"])? as i128)?
			}
			"homeForFamily" | "firstHome" => {
				let deposit = optional(
					&a["depositPercent"],
					if req["kind"] == "firstHome" {
						1000
					} else {
						2500
					},
				)?;
				if deposit > 10000 {
					return Err(INVALID);
				}
				safe(
					(amount(&a["price"])? as i128 * deposit as i128 + 9999) / 10000
						+ optional(&a["costs"], 0)? as i128,
				)?
			}
			"emergencyFund" => safe(needs as i128 * optional(&a["months"], 3)? as i128)?,
			_ => amount(&a["target"])?,
		}
	};
	if value <= 0 {
		return Err(INVALID);
	}
	Ok(value)
}
fn essential(name: &str) -> bool {
	let lower = name.to_lowercase();
	let keys = [
		"rent",
		"mortgage",
		"council tax",
		"utilit",
		"energy",
		"electric",
		"gas",
		"water",
		"grocer",
		"food shop",
		"supermarket",
		"insurance",
		"phone",
		"mobile",
		"broadband",
		"internet",
		"transport",
		"travel card",
		"commute",
		"fuel",
		"petrol",
		"childcare",
		"nursery",
		"school",
		"medic",
		"prescription",
		"loan",
		"card payment",
		"debt",
		"tax",
		"pension",
		"tv licen",
	];
	lower.char_indices().any(|(i, _)| {
		(i == 0 || !lower[..i].ends_with(char::is_alphanumeric))
			&& keys.iter().any(|key| lower[i..].starts_with(key))
	})
}
struct Baseline {
	surplus: i64,
	needs: i64,
	questions: Vec<V>,
}
impl Book {
	fn preference(&self, key: &V) -> V {
		self.list("preference")
			.find(|v| v["questionKey"] == *key)
			.cloned()
			.unwrap_or_default()
	}
	fn baseline(&self) -> Result<Baseline> {
		let mut mon = current_month(&self.details)?;
		let mut net = 0i128;
		let mut totals: BTreeMap<String, i128> = BTreeMap::new();
		for _ in 0..3 {
			mon -= if mon % 100 == 1 { 89 } else { 1 };
			let snap = self.snapshot(mon)?;
			let s = &snap["summary"];
			for key in ["incomeMinor", "activityMinor", "uncategorizedMinor"] {
				net += amount(&s[key])? as i128
			}
			for row in snap["envelopes"].as_array().ok_or(INTERNAL)? {
				*totals
					.entry(text(&row["envelope"]["id"])?.to_owned())
					.or_default() -= amount(&row["activityMinor"])? as i128;
			}
		}
		let (mut needs, mut questions) = (0i128, vec![]);
		for (key, total) in totals {
			let monthly = safe(total / 3)?;
			if monthly <= 0 {
				continue;
			}
			let envelope = self.get("envelope", &json!(key))?;
			let label = text(&envelope["name"])?;
			if essential(label) {
				needs += monthly as i128;
				continue;
			}
			let q = json!(format!("spending.{key}"));
			questions.push(json!({"questionKey":q,"envelopeId":key,"name":label,"monthlyMinor":monthly,"question":format!("Do you enjoy spending on {label}?"),"enjoys":self.preference(&q)["yes"]}));
		}
		questions.sort_by_key(|v| std::cmp::Reverse(v["monthlyMinor"].as_i64()));
		Ok(Baseline {
			surplus: safe(net / 3)?,
			needs: safe(needs)?,
			questions,
		})
	}
	fn goal_sources(&self, ids: &[&str]) -> Vec<&'static V> {
		catalog("sources")
			.iter()
			.filter(|v| {
				v["countryCode"].is_null() || v["countryCode"] == self.details["countryCode"]
			})
			.filter(|v| ids.iter().any(|key| v["id"] == *key))
			.collect()
	}
	fn ideas(&self) -> V {
		let country = &self.details["countryCode"];
		let pay: Vec<_> = catalog("pay")
			.iter()
			.filter(|v| v["countryCode"] == *country)
			.collect();
		let mut ids: Vec<_> = pay.iter().filter_map(|v| v["sourceId"].as_str()).collect();
		let mut ideas = catalog("ideas").to_vec();
		for idea in &mut ideas {
			idea["enjoys"] = self.preference(&idea["questionKey"])["yes"].clone();
			if *country == "GB" {
				if !idea["ukEarnings"].is_null() {
					idea["earnings"] = idea["ukEarnings"].take()
				}
				idea["taxNote"] = idea["ukTaxNote"].take();
			}
			idea.as_object_mut()
				.unwrap()
				.retain(|k, _| !k.starts_with("uk"));
			let keys = idea["sourceIds"]
				.as_array()
				.unwrap()
				.iter()
				.filter_map(V::as_str)
				.collect::<Vec<_>>();
			let sources = self.goal_sources(&keys);
			ids.extend(sources.iter().filter_map(|s| s["id"].as_str()));
			idea["sourceIds"] = sources.iter().map(|s| s["id"].clone()).collect();
		}
		ideas.sort_by_key(|v| match v["enjoys"].as_bool() {
			Some(true) => 0,
			None => 1,
			Some(false) => 2,
		});
		json!({"countryCode":country,"ideas":ideas,"payBenchmarks":pay,"sectorId":self.list("sector").next().map(|v|&v["benchmarkId"]),"sources":self.goal_sources(&ids)})
	}
	fn goal_view(&self, g: &V, snap: &V, base: &Baseline) -> Result<V> {
		let row = snap["envelopes"]
			.as_array()
			.ok_or(INTERNAL)?
			.iter()
			.find(|v| v["envelope"]["id"] == g["envelopeId"])
			.ok_or(CONFLICT)?;
		let saved = amount(&row["availableMinor"])?.max(0);
		let current = amount(&snap["month"])?;
		let d = date(&g["targetDate"])?;
		let months =
			((d.year() as i64 - current / 100) * 12 + d.month() as i64 - current % 100).max(1);
		let need = payment(
			amount(&g["targetMinor"])? - saved,
			months,
			amount(&g["growthBps"])?,
		);
		let pace = if need == 0 {
			"reached"
		} else if need <= base.surplus {
			"onTrack"
		} else {
			"needsIncome"
		};
		Ok(
			json!({"goal":g,"envelopeName":row["envelope"]["name"],"savedMinor":saved,"monthlyNeededMinor":need,"monthsLeft":months,"pace":pace}),
		)
	}
	pub(super) fn goals(&mut self, m: &str, a: &V) -> Result<V> {
		let currency = self.details["baseCurrencyCode"].clone();
		if m == "incomeIdeas" {
			return Ok(self.ideas());
		}
		if !matches!(m, "plan" | "list" | "start") {
			self.editor()?
		}
		match m {
			"answer" => {
				let key = &a["questionKey"];
				let yes = a["yes"].as_bool().ok_or(INVALID)?;
				let (topic, title) = if let Some(idea) =
					catalog("ideas").iter().find(|v| v["questionKey"] == *key)
				{
					(text(&idea["topic"])?, text(&idea["title"])?)
				} else {
					let env = text(key)?.strip_prefix("spending.").ok_or(INVALID)?;
					let row = self.get("envelope", &json!(env))?;
					("enjoyment", text(&row["name"])?)
				};
				let statement = if yes {
					format!("I enjoy {title}")
				} else {
					format!("Not for me — {title}")
				};
				return self.put("preference",json!({"id":self.preference(key)["id"],"questionKey":key,"topic":topic,"statement":statement,"importance":if yes{5}else{1},"yes":yes}));
			}
			"setSector" => {
				let old = self.list("sector").next().cloned().unwrap_or_default();
				let key = &a["benchmarkId"];
				if key.is_null() {
					if !old.is_null() {
						self.remove("sector", &old["id"])?;
					}
				} else {
					if !catalog("pay")
						.iter()
						.any(|v| v["id"] == *key && v["countryCode"] == self.details["countryCode"])
					{
						return Err(INVALID);
					}
					self.put("sector", json!({"id":old["id"],"benchmarkId":key}))?;
				}
				return Ok(V::Null);
			}
			"delete" => {
				let g = self.get("lifeGoal", &a["id"])?;
				let target = self
					.list("envelopeGoal")
					.find(|v| {
						v["envelopeId"] == g["envelopeId"]
							&& v["targetDate"] == g["targetDate"]
							&& v["amountMinor"] == g["targetMinor"]
					})
					.cloned();
				if let Some(t) = target {
					self.remove("envelopeGoal", &t["id"])?;
				}
				return self.remove("lifeGoal", &a["id"]);
			}
			"start" | "plan" | "save" | "list" => (),
			_ => return Err(UNSUPPORTED),
		}
		let cur = current_month(&self.details)?;
		let base = self.baseline()?;
		if m == "start" {
			let mut hints = vec![];
			if base.needs > 0 {
				hints.push(json!({"kind":"emergencyFund","reason":"essentialSpending","sentence":"Cover three months of bills and needs, estimated from envelope names.","amountMinor":safe(base.needs as i128*3)?}))
			}
			return Ok(
				json!({"currencyCode":currency,"templates":catalog("templates"),"suggestions":hints}),
			);
		}
		if m == "list" {
			let snap = self.snapshot(cur)?;
			return self
				.list("lifeGoal")
				.map(|g| self.goal_view(g, &snap, &base))
				.collect::<Result<Vec<_>>>()
				.map(V::Array);
		}
		let r = &a["request"];
		let template = catalog("templates")
			.iter()
			.find(|t| t["kind"] == r["kind"])
			.ok_or(INVALID)?;
		let title = if r["title"].is_null() {
			text(&template["title"])?
		} else {
			name(&r["title"])?
		};
		let months = optional(&r["months"], amount(&template["defaultMonths"])?)?;
		let growth = optional(&r["growthBps"], 0)?;
		let saved = optional(&r["savedMinor"], 0)?;
		if !(1..=600).contains(&months) || growth > 2000 {
			return Err(INVALID);
		}
		let target = target(r, base.needs)?;
		let d = NaiveDate::from_ymd_opt(cur / 100, (cur % 100) as u32, 1)
			.ok_or(INVALID)?
			.checked_add_months(chrono::Months::new(months as u32 + 1))
			.and_then(|d| d.pred_opt())
			.ok_or(INVALID)?;
		let mut g = json!({"kind":r["kind"],"title":title,"currencyCode":currency,"targetMinor":target,"targetDate":d,"growthBps":growth});
		if m == "plan" {
			return self.projection(g, base, saved, months);
		}
		let old = if !a["id"].is_null() {
			self.get("lifeGoal", &a["id"])?.clone()
		} else {
			V::Null
		};
		let envelope = if old.is_null() {
			if self.list("lifeGoal").count() >= 20 {
				return Err(CONFLICT);
			}
			let cat = self
				.list("category")
				.find(|c| c["name"] == "Goals" && c["isHidden"] == false)
				.cloned();
			let group = match cat {
				Some(c) => c,
				None => self.plan("category", "create", &json!({"name":"Goals"}))?,
			};
			self.plan(
				"envelope",
				"create",
				&json!({"categoryId":group["id"],"name":title,"note":"Saving for a goal set in Goals."}),
			)?["id"]
				.clone()
		} else {
			g["id"] = old["id"].clone();
			g["createdAt"] = old["createdAt"].clone();
			old["envelopeId"].clone()
		};
		self.plan(
			"envelopeGoal",
			"upsert",
			&json!({"envelopeId":envelope,"kind":"targetByDate","amountMinor":target,"targetDate":d}),
		)?;
		g["envelopeId"] = envelope;
		g["answers"] = r["answers"].clone();
		let saved = self.put("lifeGoal", g)?;
		self.goal_view(&saved, &self.snapshot(cur)?, &base)
	}
	fn projection(&self, mut g: V, base: Baseline, saved: i64, months: i64) -> Result<V> {
		let target = amount(&g["targetMinor"])?;
		let growth = amount(&g["growthBps"])?;
		let needed = payment(target - saved, months, growth);
		let spare = base.surplus.max(0);
		let gap = (needed - spare).max(0);
		let mut left = gap;
		let mut cuts = vec![0; base.questions.len()];
		let unit = |n: i64| (n + 99) / 100 * 100;
		for (liked, bps) in [(false, 2500), (false, 5000), (true, 1000)] {
			for (i, q) in base.questions.iter().enumerate() {
				if left <= 0 || (q["enjoys"] == true) != liked {
					continue;
				}
				let monthly = amount(&q["monthlyMinor"])?;
				let cap = unit((monthly as i128 * bps / 10000) as i64).min(monthly);
				let take = (cap - cuts[i]).min(unit(left));
				left -= take;
				cuts[i] += take;
			}
		}
		let adjustments:Vec<_>=base.questions.iter().zip(cuts).filter(|(_,n)|*n>0).map(|(q,n)|json!({"envelopeId":q["envelopeId"],"name":q["name"],"monthlyMinor":q["monthlyMinor"],"trimMinor":n,"enjoyed":q["enjoys"]==true})).collect();
		let pace = if saved >= target {
			"reached"
		} else if gap == 0 {
			"onTrack"
		} else if left <= 0 {
			"needsTrims"
		} else {
			"needsIncome"
		};
		let mut balance = saved as f64;
		let reach = if saved >= target {
			Some(0)
		} else {
			(1..=1200).find(|_| {
				balance = balance * (1. + rate(growth)) + spare as f64;
				balance >= target as f64
			})
		};
		let mut illustrations = vec![];
		let (sources, signposts) = match text(&g["kind"])? {
			"invest" | "savingsTarget" => {
				for bps in [200, 500, 800] {
					let r = rate(bps);
					let factor = (1. + r).powi(months as i32);
					let value = safe(
						(saved as f64 * factor + needed as f64 * (factor - 1.) / r).floor() as i128,
					)?;
					illustrations.push(json!({"rateBps":bps,"valueMinor":value}))
				}
				(
					self.goal_sources(&["fca-projection-rates"]),
					self.goal_sources(&[
						"moneyhelper-debt-save-invest",
						"moneyhelper-investing-risks",
						"moneyhelper-save-or-invest",
					]),
				)
			}
			"emergencyFund" => (
				self.goal_sources(&["moneyhelper-emergency"]),
				self.goal_sources(&["moneyhelper-emergency"]),
			),
			_ => (vec![], vec![]),
		};
		let plan = json!({"savedMinor":saved,"months":months,"monthlyNeededMinor":needed,"surplusNowMinor":base.surplus,"gapMinor":gap,"adjustments":adjustments,"incomeNeededMinor":left.max(0),"monthsAtCurrentPace":reach,"pace":pace,"workings":[format!("The target less existing savings is spread over {months} monthly deposits, rounded up.")],"illustrations":illustrations,"spendingQuestions":base.questions,"baselineNotes":["Average net cash flow for the last three complete months, including empty months. Bills and needs are estimated from envelope names. Debt repayments outside the budget are excluded."],"assumptions":[format!("Annual growth of {}% compounded monthly. Returns are illustrative and investments can fall in value.",growth as f64/100.)],"sources":sources,"signposts":signposts});
		g.as_object_mut()
			.unwrap()
			.extend(plan.as_object().unwrap().clone());
		Ok(g)
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn targets_round_and_reject_unsafe_amounts() {
		assert_eq!(payment(101, 2, 0), 51);
		assert_eq!(payment(120000, 12, 500), 9778);
		assert_eq!(
			target(
				&json!({"kind":"firstHome","answers":{"price":100001,"costs":1200}}),
				0
			),
			Ok(11201)
		);
		assert_eq!(
			target(
				&json!({"kind":"travel","answers":{"trips":9007199254740991_i64,"costPerTrip":100}}),
				0
			),
			Err(INVALID)
		);
		assert_eq!(
			target(&json!({"kind":"emergencyFund","answers":{}}), 1500),
			Ok(4500)
		);
	}
}
