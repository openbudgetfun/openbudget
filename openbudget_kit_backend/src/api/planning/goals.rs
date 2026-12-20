use std::cmp::Reverse;
use std::sync::LazyLock;

use chrono::Datelike;
use chrono::Months;
use chrono::NaiveDate;
use openbudget_core::budgeting::month_key_of;
use openbudget_core::planning::SCALE;
use openbudget_core::planning::grow;
use openbudget_core::planning::monthly_factor;
use openbudget_core::planning::saving_needed;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::LifeGoal;
use openbudget_db::NewCategory;
use openbudget_db::NewEnvelope;
use openbudget_db::NewEnvelopeGoal;
use openbudget_db::NewLifeGoal;
use openbudget_money::MAX_SAFE_MINOR;
use serde_json::Value;
use serde_json::json;

use super::ApiError;
use super::BackendState;
use super::baseline;
use super::baseline::Baseline;
use super::parse_id;
use super::preferences::list as preferences;
use super::preferences::sources;
use super::service::*;
use crate::api::budget::build_budget_month_json;
use crate::api::budget::parse_timestamp;

static TEMPLATES: LazyLock<Vec<Value>> =
	LazyLock::new(|| serde_json::from_str(include_str!("templates.json")).unwrap());
fn between(a: NaiveDate, b: NaiveDate) -> i32 {
	(b.year() - a.year()) * 12 + b.month() as i32 - a.month() as i32
}
fn start(e: &Entity, b: &Baseline, goals: &[LifeGoal]) -> Value {
	let mut suggestions = vec![];
	let mut suggest = |kind: &str, reason: &str, sentence: &str, amount: i64| {
		if !goals.iter().any(|g| g.kind == kind) {
			suggestions
				.push(json!({"kind":kind,"reason":reason,"sentence":sentence,"amountMinor":amount}))
		}
	};
	let needs = b.needs();
	let net = b.cash.max(0) / needs.max(1);
	if needs > 0 && net < 3 {
		let span = match net {
			0 => "less than a month",
			1 => "about 1 month",
			_ => "about 2 months",
		};
		suggest(
			"emergencyFund",
			"thinSafetyNet",
			&format!(
				"Your cash covers {span} of bills and needs. MoneyHelper suggests at least 3."
			),
			needs,
		)
	}
	let travel = b.lines.iter().filter(|l| l.travel).map(|l| l.monthly).sum();
	if travel > 0 {
		suggest(
			"travel",
			"travelSpending",
			"You already spend on travel each month. A goal turns it into the trips you want most.",
			travel,
		)
	}
	if b.rent() > 0 {
		suggest(
			"firstHome",
			"paysRent",
			"You pay rent each month. A deposit goal shows how long a first home would take.",
			b.rent(),
		)
	}
	if needs > 0 && net >= 3 && b.debt == 0 && b.spare() > 0 {
		suggest(
			"invest",
			"spareMoney",
			"You have a safety net, no debts showing and money left over each month. MoneyHelper explains what to check before investing.",
			b.spare(),
		)
	}
	json!({
		"templates": *TEMPLATES,
		"currencyCode": e.base_currency_code,
		"essentialsMonthlyMinor": needs,
		"suggestions": suggestions
	})
}
struct Target {
	kind: String,
	title: String,
	amount: i64,
	saved: i64,
	months: i32,
	date: Time,
	growth: i64,
	workings: Vec<String>,
	answers: String,
}
fn resolve(e: &Entity, b: &Baseline, v: &Value) -> Result<Target> {
	let kind = text(v, "kind")?;
	let template = TEMPLATES
		.iter()
		.find(|t| t["kind"] == kind)
		.ok_or_else(|| ApiError::validation("Unknown goal kind."))?;
	let title = decode::<Option<String>>(&v["title"])?
		.unwrap_or_else(|| template["title"].as_str().unwrap().into())
		.trim()
		.to_owned();
	if title.is_empty() || title.encode_utf16().count() > 80 {
		return Err(ApiError::validation(
			"The title must be 1 to 80 characters long.",
		));
	}
	let answers = decode::<Option<std::collections::BTreeMap<String, i64>>>(&v["answers"])?
		.unwrap_or_default();
	let answer = |k: &str| -> Result<i128> {
		let input = template["inputs"]
			.as_array()
			.unwrap()
			.iter()
			.find(|i| i["id"] == k)
			.unwrap();
		let n = answers
			.get(k)
			.copied()
			.or(input["defaultValue"].as_i64())
			.or((input["optional"] == true).then_some(0))
			.ok_or_else(|| {
				ApiError::validation(format!("{} is needed.", input["label"].as_str().unwrap()))
			})?;
		if n < 0 {
			return Err(ApiError::validation(format!(
				"{} cannot be negative.",
				text(input, "label")?
			)));
		}
		Ok(range(n, k, 0, MAX_SAFE_MINOR)?.into())
	};
	let mut workings = vec![];
	let amount = if !v["targetMinor"].is_null() {
		i128::from(decode::<i64>(&v["targetMinor"])?)
	} else {
		match kind {
			"travel" => {
				let n = answer("trips")?;
				if n == 0 {
					return Err(ApiError::validation("Pick at least one trip."));
				}
				workings.push(format!("{n} trips at the cost of one trip each."));
				n * answer("costPerTrip")?
			}
			"firstHome" | "homeForFamily" => {
				let price = answer("price")?;
				let rate = answer("depositPercent")?;
				if rate > 10000 {
					return Err(ApiError::validation("The deposit is at most 100%."));
				}
				let costs = answer("costs")?;
				workings.push(format!("A {}% deposit on the price.", percent(rate as i64)));
				if costs > 0 {
					workings.push("Plus the fees, tax and moving costs given.".into())
				}
				(price * rate + 9999) / 10000 + costs
			}
			"emergencyFund" => {
				let n = answer("months")?;
				if b.needs() == 0 {
					return Err(ApiError::validation(
						"No bills or needs show in the last three months yet, so the safety net has nothing to cover. Give a target instead.",
					));
				}
				workings.push(format!(
					"{n} months of the bills and needs your budget shows."
				));
				n * i128::from(b.needs())
			}
			_ => answer("target")?,
		}
	};
	if amount <= 0 {
		return Err(ApiError::validation("The target must be above zero."));
	}
	if amount > i128::from(MAX_SAFE_MINOR) {
		return Err(ApiError::validation(
			"The target must be above zero and within the ledger range.",
		));
	}
	let now = today(e)?;
	let months = if !v["targetDate"].is_null() {
		between(now, parse_timestamp(text(v, "targetDate")?)?.date_naive()).into()
	} else {
		number(v, "months", template["defaultMonths"].as_i64().unwrap())?
	};
	let months = range(months, "months", 1, 600)
		.map_err(|_| ApiError::validation("The goal must be 1 to 600 months away."))?
		as i32;
	let date = midnight(
		(now.with_day(1).unwrap() + Months::new(months as u32 + 1))
			.pred_opt()
			.unwrap(),
	);
	let saved = number(v, "savedMinor", 0)?;
	if saved < 0 {
		return Err(ApiError::validation("Saved cannot be negative."));
	}
	Ok(Target {
		kind: kind.into(),
		title,
		amount: amount as i64,
		saved: range(saved, "savedMinor", 0, MAX_SAFE_MINOR)?,
		months,
		date,
		growth: range(number(v, "growthBps", 0)?, "growthBps", 0, 2000)
			.map_err(|_| ApiError::validation("Growth must be 0% to 20% a year."))?,
		workings,
		answers: json!(answers).to_string(),
	})
}
fn percent(n: i64) -> String {
	format!("{}.{:02}", n / 100, n % 100)
		.trim_end_matches('0')
		.trim_end_matches('.')
		.into()
}
async fn plan(s: &BackendState, e: &Entity, b: &Baseline, t: Target) -> Result<Value> {
	let prefs = preferences(s, e).await?;
	let needed = saving_needed(t.amount - t.saved, t.months, t.growth);
	let spare = b.spare().max(0);
	let gap = (needed - spare).max(0);
	let mut left = gap;
	let mut questions = vec![];
	let mut lines = vec![];
	for l in b.lines.iter().filter(|l| !l.essential) {
		let mut liked = false;
		if let Some(id) = &l.id {
			let key = format!("spending.{id}");
			let answer = prefs
				.iter()
				.find(|p| p.question_key.as_ref() == Some(&key))
				.map(|p| p.importance >= 3);
			liked = answer == Some(true);
			if questions.len() < 6 {
				questions.push(json!({
					"questionKey": key,
					"envelopeId": id,
					"name": l.name,
					"monthlyMinor": l.monthly,
					"question": format!("Do you enjoy what you spend on {}?", l.name),
					"enjoys": answer
				}))
			}
		}
		lines.push((l, liked, 0i64));
	}
	let round = |n: i64| ((n + 99) / 100) * 100;
	for (liked, div) in [(false, 4), (false, 2), (true, 10)] {
		for (l, enjoyed, trim) in &mut lines {
			if left <= 0 {
				break;
			}
			if liked == *enjoyed {
				let take = round(left).min(round(l.monthly / div).min(l.monthly) - *trim);
				*trim += take;
				left -= take
			}
		}
	}
	lines.sort_by_key(|l| Reverse(l.2));
	let adjustments: Vec<_> = lines
		.into_iter()
		.filter(|l| l.2 > 0)
		.map(|(l, enjoyed, n)| {
			json!({
				"name": l.name,
				"envelopeId": l.id,
				"monthlyMinor": l.monthly,
				"trimMinor": n,
				"enjoyed": enjoyed
			})
		})
		.collect();
	let pace = if t.saved >= t.amount {
		"reached"
	} else if gap == 0 {
		"onTrack"
	} else if left <= 0 {
		"needsTrims"
	} else {
		"needsIncome"
	};
	let mut balance = i128::from(t.saved) * SCALE;
	let f = monthly_factor(t.growth);
	let months_at = (0..=1200).find(|_| {
		if balance >= i128::from(t.amount) * SCALE {
			return true;
		}
		balance = grow(balance, f) + i128::from(spare) * SCALE;
		false
	});
	let mut assumptions = vec![
        "Spare money is average income less spending and debt payments over the last three complete months.".to_string(),
        "Trims only touch spending not guessed to be a bill or need: up to a quarter, then up to a half, and a tenth of anything you enjoy.".into(),
        if t.growth == 0 {
            "Savings are assumed not to grow, so the monthly figure is what you put in.".into()
        } else {
            format!("Savings are assumed to grow by {}% a year, compounded monthly. Real returns vary.",percent(t.growth))
        },
    ];
	let mut illustrations = vec![];
	let mut evidence = vec![];
	let mut links = vec![];
	if t.kind == "invest" {
		evidence.push("fca-projection-rates");
		assumptions.push("Growth at 2%, 5% and 8% a year are illustrations at the FCA's projection rates, not a forecast. Investments can fall as well as rise, and you may get back less than you put in.".into());
		assumptions.push("This is general information, not a recommendation to invest or to choose any product. MoneyHelper explains what to check first, and an authorised financial adviser can recommend.".into());
		for rate in [200, 500, 800] {
			let f = monthly_factor(rate);
			let mut value = i128::from(t.saved) * SCALE;
			for _ in 0..t.months {
				value = grow(value, f) + i128::from(needed) * SCALE;
				if value / SCALE > i128::from(i64::MAX) {
					return Err(ApiError::validation("Illustration is out of range."));
				}
			}
			illustrations.push(json!({"rateBps":rate,"valueMinor":(value/SCALE) as i64}))
		}
	}
	if matches!(t.kind.as_str(), "firstHome" | "homeForFamily") {
		assumptions.push("The target is the deposit and costs, not the mortgage. The home planner models the mortgage and stamp duty.".into())
	}
	if matches!(t.kind.as_str(), "savingsTarget" | "invest") {
		links.extend([
			"moneyhelper-debt-save-invest",
			"moneyhelper-investing-risks",
			"moneyhelper-save-or-invest",
		])
	}
	if t.kind == "emergencyFund" {
		links.push("moneyhelper-emergency");
		evidence.push("moneyhelper-emergency")
	}
	Ok(json!({
		"currencyCode": e.base_currency_code,
		"kind": t.kind,
		"title": t.title,
		"targetMinor": t.amount,
		"savedMinor": t.saved,
		"months": t.months,
		"targetDate": t.date,
		"growthBps": t.growth,
		"monthlyNeededMinor": needed,
		"surplusNowMinor": b.spare(),
		"gapMinor": gap,
		"adjustments": adjustments,
		"trimsMinor": gap-left,
		"incomeNeededMinor": left.max(0),
		"monthsAtCurrentPace": months_at,
		"pace": pace,
		"workings": t.workings,
		"illustrations": illustrations,
		"spendingQuestions": questions,
		"baselineNotes": b.notes,
		"assumptions": assumptions,
		"sources": sources(e, &evidence),
		"signposts": sources(e, &links),
		"disclaimerKey": disclaimer(e)
	}))
}
async fn list(s: &BackendState, e: &Entity, b: &Baseline) -> Result<Vec<Value>> {
	let mut goals = LifeGoal::query()
		.filter(|g| g.entity_id.eq(e.id))
		.all(&s.db)
		.await?;
	goals.sort_by_key(|g| g.target_date);
	let now = today(e)?;
	let view = build_budget_month_json(s, e, month_key_of(now)).await?;
	let mut committed = 0;
	let mut out = vec![];
	for g in goals {
		if g.currency_code != e.base_currency_code {
			return Err(ApiError::validation(
				"Goal currency does not match the budget.",
			));
		}
		let envelope = g.envelope_id.and_then(|id| {
			view.envelopes
				.iter()
				.find(|r| r.envelope.id == id.to_string())
		});
		let saved = envelope.map_or(0, |r| r.available_minor.max(0));
		let months = between(now, g.target_date.date_naive()).max(1);
		let needed = saving_needed(g.target_minor - saved, months, g.growth_bps.into());
		committed += needed;
		let pace = if saved >= g.target_minor {
			"reached"
		} else if committed <= b.spare().max(0) {
			"onTrack"
		} else {
			"needsTrims"
		};
		out.push(json!({
			"goal": {
				"id": g.id.to_string(), "entityId": e.id.to_string(), "envelopeId": envelope.map(|r|&r.envelope.id), "kind": g.kind, "title": g.title, "targetMinor": g.target_minor, "currencyCode": g.currency_code, "targetDate": g.target_date, "answersJson": g.answers_json, "growthBps": g.growth_bps, "createdAt": g.created_at, "updatedAt": g.updated_at},
			"envelopeName": envelope.map(|r|&r.envelope.name),
			"savedMinor": saved,
			"monthlyNeededMinor": needed,
			"monthsLeft": months,
			"pace": pace
		}));
	}
	Ok(out)
}
pub(super) async fn handle(s: &BackendState, e: &Entity, m: &str, v: &Value) -> Result<Value> {
	let b = baseline::read(s, e, &Value::Null).await?;
	match m {
		"start" | "templates" => {
			let goals = LifeGoal::query()
				.filter(|g| g.entity_id.eq(e.id))
				.all(&s.db)
				.await?;
			return Ok(start(e, &b, &goals));
		}
		"list" => return Ok(Value::Array(list(s, e, &b).await?)),
		"plan" => return plan(s, e, &b, resolve(e, &b, &v["request"])?).await,
		"save" | "create" | "delete" => {}
		_ => return Err(ApiError::not_found("Unknown goal method")),
	}
	let tx = s.db.begin_serializable().await?;
	let mut goals = LifeGoal::query()
		.filter(|g| g.entity_id.eq(e.id))
		.all(&tx)
		.await?;
	let existing = if m == "delete" || !v["id"].is_null() {
		let id = parse_id::<LifeGoal>(text(v, "id")?, "id")?;
		let at = goals
			.iter()
			.position(|g| g.id == id)
			.ok_or_else(|| ApiError::not_found("Goal not found"))?;
		Some(goals.swap_remove(at))
	} else {
		None
	};
	let envelope = if let Some(id) = existing.as_ref().and_then(|g| g.envelope_id) {
		Envelope::query()
			.filter(|x| x.entity_id.eq(e.id) & x.id.eq(id))
			.first(&tx)
			.await?
	} else {
		None
	};
	let linked = if let Some(env) = &envelope {
		EnvelopeGoal::query()
			.filter(|g| g.entity_id.eq(e.id) & g.envelope_id.eq(env.id))
			.first(&tx)
			.await?
	} else {
		None
	};
	if let Some(g) = &existing
		&& m == "delete"
	{
		if let Some(l) = linked {
			l.destroy(&tx).await?;
		}
		g.clone().destroy(&tx).await?;
		tx.commit().await?;
		return Ok(Value::Null);
	}
	if existing.is_none() && goals.len() >= 20 {
		return Err(ApiError::validation("This budget already has 20 goals."));
	}
	let t = resolve(e, &b, &v["request"])?;
	let env = if let Some(env) = envelope {
		env
	} else {
		let cats = Category::query()
			.filter(|c| c.entity_id.eq(e.id))
			.all(&tx)
			.await?;
		let category_id =
			if let Some(c) = cats.iter().find(|c| c.name.eq_ignore_ascii_case("Goals")) {
				c.id
			} else {
				NewCategory {
					entity_id: e.id,
					name: "Goals".into(),
					sort_order: cats.len() as i32,
					is_hidden: false,
				}
				.insert(&tx)
				.await?
				.id
			};
		let sort_order = Envelope::query()
			.filter(|x| x.entity_id.eq(e.id) & x.category_id.eq(category_id))
			.count(&tx)
			.await? as i32;
		NewEnvelope {
			entity_id: e.id,
			category_id,
			name: t.title.clone(),
			sort_order,
			note: Some("Saving for a goal set in Goals.".into()),
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden: false,
		}
		.insert(&tx)
		.await?
	};
	if let Some(mut l) = linked {
		l.kind = "targetByDate".into();
		l.target_date = Some(t.date);
		l.amount_minor = t.amount;
		l.save(&tx).await?;
	} else {
		NewEnvelopeGoal {
			entity_id: e.id,
			envelope_id: env.id,
			kind: "targetByDate".into(),
			target_date: Some(t.date),
			amount_minor: t.amount,
		}
		.insert(&tx)
		.await?;
	}
	let id = if let Some(mut g) = existing {
		g.kind = t.kind;
		g.title = t.title;
		g.envelope_id = Some(env.id);
		g.target_minor = t.amount;
		g.target_date = t.date;
		g.answers_json = t.answers;
		g.growth_bps = t.growth as i32;
		g.save(&tx).await?;
		g.id
	} else {
		NewLifeGoal {
			entity_id: e.id,
			envelope_id: Some(env.id),
			kind: t.kind,
			title: t.title,
			target_minor: t.amount,
			currency_code: e.base_currency_code.clone(),
			target_date: t.date,
			answers_json: t.answers,
			growth_bps: t.growth as i32,
		}
		.insert(&tx)
		.await?
		.id
	};
	tx.commit().await?;
	list(s, e, &b)
		.await?
		.into_iter()
		.find(|r| r["goal"]["id"] == id.to_string())
		.ok_or_else(|| ApiError::not_found("Goal not found"))
}
