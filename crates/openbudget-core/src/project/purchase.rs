//! Pure comparisons in integer minor units. The same original schedule feeds
//! both the project and its purchase view, including at the opening boundary.
use super::{MAX_MONEY, ProjectError, calculate_inner, err, parse_date, parse_int, parse_object};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, ProjectError>;
pub type Links = BTreeMap<String, Link>;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
	pub plan_id: String,
	pub offer_id: String,
	pub flows: Vec<Value>,
	/// Original payment index -> opening date the owner confirmed.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub included: BTreeMap<usize, String>,
}

impl Link {
	pub fn resolve(&mut self, index: usize, opening: &str, included: bool) -> Result<()> {
		let flow = self
			.flows
			.get(index)
			.ok_or_else(|| err("Unknown linked payment."))?;
		if day(&flow["date"])? > opening {
			return Err(err("Review payments on or before opening."));
		}
		if included {
			self.included.insert(index, opening.to_owned());
		} else {
			self.included.remove(&index);
		}
		Ok(())
	}
}

fn at_opening(flow: &Value, index: usize, start: &str, link: Option<&Link>) -> Option<Value> {
	if link
		.and_then(|l| l.included.get(&index))
		.is_some_and(|date| date.as_str() <= start)
	{
		return None;
	}
	let mut cost = flow.clone();
	if flow["date"].as_str().is_some_and(|d| d < start) {
		cost["date"] = json!(start);
	}
	Some(cost)
}

/// The editor never supplies a projection inside editable project fields.
pub fn with_links(plan: &Value, links: &Links) -> Result<Value> {
	let mut base = plan.clone();
	let opening = day(&plan["start"])?;
	let flows = base["flows"]
		.as_array_mut()
		.filter(|f| !f.is_empty())
		.ok_or_else(|| err("Keep at least one project item."))?;
	for link in links.values() {
		flows.extend(
			link.flows
				.iter()
				.enumerate()
				.filter_map(|(i, flow)| at_opening(flow, i, opening, Some(link))),
		);
	}
	Ok(base)
}

pub fn project_report(plan: &Value, links: &Links, currency: &str) -> Result<Value> {
	let base = with_links(plan, links)?;
	let mut report = super::calculate(&base, currency)?;
	let review = base["flows"]
		.as_array()
		.unwrap()
		.iter()
		.skip(plan["flows"].as_array().unwrap().len())
		.filter(|f| f["date"] == plan["start"])
		.count();
	if review > 0 {
		report["openingReview"] = json!(format!(
			"{review} linked payment(s) reserved at opening. Confirm any already reflected in opening cash in Projects."
		));
	}
	Ok(report)
}

fn day(v: &Value) -> Result<&str> {
	parse_date(Some(v))?;
	Ok(v.as_str().unwrap())
}
fn amount(v: &Value, min: i64) -> Result<i64> {
	parse_int(Some(v), min, MAX_MONEY)
}
fn text(v: &Value, max: usize) -> Result<&str> {
	v.as_str()
		.filter(|s| {
			!s.trim().is_empty()
				&& s.chars().count() <= max
				&& !s.contains(['<', '>'])
				&& !s.chars().any(char::is_control)
		})
		.ok_or_else(|| err(format!("Enter plain text up to {max} characters.")))
}
fn id(v: &Value) -> Result<&str> {
	text(v, 48)?
		.bytes()
		.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
		.then(|| v.as_str().unwrap())
		.ok_or_else(|| err("Use short IDs with letters, digits, _ or -."))
}
fn list(v: &Value, max: usize) -> Result<&[Value]> {
	v.as_array()
		.filter(|a| !a.is_empty() && a.len() <= max)
		.map(Vec::as_slice)
		.ok_or_else(|| err(format!("Supply 1–{max} entries.")))
}

pub struct Comparison {
	pub report: Value,
	pub references: BTreeMap<String, Value>,
}

fn snapshot(
	o: &Value,
	currency: &str,
	refs: &mut BTreeMap<String, Value>,
) -> Result<(i64, String)> {
	parse_object(
		Some(o),
		&[
			"productId",
			"product",
			"variantId",
			"model",
			"size",
			"colour",
			"spec",
			"offerId",
			"seller",
			"url",
			"capturedAt",
			"currency",
			"priceMinor",
			"shippingMinor",
			"expires",
			"availability",
			"plans",
		],
	)?;
	let product = id(&o["productId"])?;
	let variant = id(&o["variantId"])?;
	let offer = id(&o["offerId"])?;
	let source = text(&o["url"], 1500)?;
	if source.chars().any(char::is_whitespace)
		|| !url::Url::parse(source).is_ok_and(|u| {
			matches!(u.scheme(), "http" | "https")
				&& u.has_host()
				&& u.username().is_empty()
				&& u.password().is_none()
		}) {
		return Err(err(
			"Use an exact public HTTP(S) offer URL without credentials.",
		));
	}
	let stamp = text(&o["capturedAt"], 60)?;
	if !stamp.ends_with('Z')
		|| stamp.as_bytes().get(10) != Some(&b'T')
		|| chrono::DateTime::parse_from_rfc3339(stamp).is_err()
	{
		return Err(err("Supply a UTC timestamp including seconds and Z."));
	}
	day(&json!(&stamp[..10]))?;
	if o["currency"] != currency {
		return Err(err("Use the budget currency. No FX conversion."));
	}
	for key in ["product", "model", "size", "colour", "spec", "seller"] {
		text(&o[key], 60)?;
	}
	if let Some(v) = o.get("availability") {
		text(v, 60)?;
	}
	if let Some(v) = o.get("expires") {
		day(v)?;
	}
	let total = amount(&o["priceMinor"], 1)? + amount(&o["shippingMinor"], 0)?;
	let mut insert = |key: String, value: Value| -> Result<()> {
		if let Some(prev) = refs.insert(key.clone(), value.clone())
			&& (prev != value || key.starts_with("offer:"))
		{
			return Err(err("Conflicting product, variant or offer ID."));
		}
		Ok(())
	};
	insert(
		format!("product:{product}"),
		json!({"product":o["product"]}),
	)?;
	insert(
		format!("variant:{variant}"),
		json!({"productId":product,"model":o["model"],"size":o["size"],"colour":o["colour"],"spec":o["spec"]}),
	)?;
	let mut offer_data = o.clone();
	offer_data.as_object_mut().unwrap().remove("plans");
	insert(format!("offer:{offer}"), offer_data)?;
	Ok((total, offer.to_owned()))
}

fn path(base: &Value, costs: &[Value], currency: &str) -> Result<Value> {
	let mut plan = base.clone();
	plan["flows"]
		.as_array_mut()
		.ok_or_else(|| err("Missing project flows."))?
		.extend_from_slice(costs);
	let result = calculate_inner(&plan, currency, true)?;
	let path = &result["staged"];
	Ok(
		json!({"lowMinor":path["lowMinor"],"lowDate":path["lowDate"],"gapMinor":path["gapMinor"],"endMinor":path["endMinor"]}),
	)
}

pub fn compare(
	d: &Value,
	currency: &str,
	project: Option<&Value>,
	selected: Option<&Link>,
) -> Result<Comparison> {
	let linked = project.is_some();
	let mut fields = vec!["title", "currency", "offers", "ceilingMinor"];
	if linked {
		fields.extend(["projectId", "phase"]);
	} else {
		fields.extend(["start", "openingMinor", "bufferMinor"]);
	}
	parse_object(Some(d), &fields)?;
	let title = text(&d["title"], 60)?;
	if d["currency"] != currency || linked != d["projectId"].is_string() {
		return Err(err("Check project and budget currency."));
	}
	let phase = if linked {
		text(&d["phase"], 60)?
	} else {
		"Purchase"
	};
	let ceiling = d.get("ceilingMinor").map(|v| amount(v, 0)).transpose()?;
	let standalone = json!({"title":title,"scenario":"Standalone","currency":currency,"start":d["start"],"openingMinor":d["openingMinor"],"bufferMinor":d["bufferMinor"],"flows":[]});
	let base = project.unwrap_or(&standalone);
	let opening = day(&base["start"])?;
	let baseline = path(base, &[], currency)?;
	let mut options = Vec::new();
	let mut ids = BTreeSet::new();
	let mut references = BTreeMap::new();
	for offer in list(&d["offers"], 6)? {
		let (principal, offer_id) = snapshot(offer, currency, &mut references)?;
		for plan in list(&offer["plans"], 6)? {
			parse_object(
				Some(plan),
				&["planId", "kind", "purchaseDate", "terms", "payments"],
			)?;
			let plan_id = id(&plan["planId"])?;
			let kind = text(&plan["kind"], 20)?;
			if !ids.insert(plan_id)
				|| ids.len() > 6
				|| !matches!(kind, "upfront" | "card" | "storeCredit" | "instalments")
			{
				return Err(err("Use up to six supported schedules with distinct IDs."));
			}
			let order = day(&plan["purchaseDate"])?;
			if !linked && order < opening {
				return Err(err("Purchase before opening."));
			}
			let expired = offer["expires"].as_str().is_some_and(|s| s < order);
			let terms = plan
				.get("terms")
				.map(|v| text(v, 240))
				.transpose()?
				.unwrap_or("Terms unavailable");
			let payments = list(&plan["payments"], 24)?;
			let link = selected.filter(|l| l.plan_id == plan_id && l.offer_id == offer_id);
			let mut included = vec![];
			let mut costs = vec![];
			let mut next: Option<&str> = None;
			let (mut paid, mut total, mut outstanding, mut upfront) = (0, 0, 0, 0);
			let (mut complete, mut late, mut review) = (true, false, false);
			for (index, p) in payments.iter().enumerate() {
				parse_object(
					Some(p),
					&[
						"kind",
						"date",
						"due",
						"principalMinor",
						"interestMinor",
						"feeMinor",
					],
				)?;
				let date = day(&p["date"])?;
				let due = day(&p["due"])?;
				let component = text(&p["kind"], 20)?;
				let part = amount(&p["principalMinor"], 0)?;
				if !matches!(component, "deposit" | "instalment" | "payoff" | "charge")
					|| date < order || due < order
					|| (component == "charge") != (part == 0)
					|| (component == "deposit" && date != order)
					|| (kind == "upfront"
						&& (payments.len() != 1
							|| component != "payoff"
							|| order != date || order != due))
				{
					return Err(err(
						"Check payment types and dates. Upfront requires one payoff on the purchase date.",
					));
				}
				paid += part;
				late |= date > due;
				let charge = |key: &str| p.get(key).map(|v| amount(v, 0)).transpose();
				let (Some(interest), Some(fee)) = (charge("interestMinor")?, charge("feeMinor")?)
				else {
					complete = false;
					next = Some(next.map_or(due, |v| v.min(due)));
					continue;
				};
				let cash = part + interest + fee;
				if !(1..=MAX_MONEY).contains(&cash) {
					return Err(err("Invalid payment total."));
				}
				total += cash;
				if date == order {
					upfront += cash;
				}
				let original = json!({"phase":phase,"label":title,"date":date,"amountMinor":cash,"kind":"cost","optional":true,"months":1});
				if let Some(flow) = at_opening(&original, index, opening, link) {
					next = Some(next.map_or(due, |v| v.min(due)));
					review |= date <= opening;
					outstanding += cash;
					costs.push(flow);
				} else {
					included.push(index);
				}
			}
			if paid != principal {
				return Err(err("Principal must equal item price plus shipping."));
			}
			let mut option = json!({"planId":plan_id,"offerId":offer_id,"kind":kind,"nextDue":next,"terms":terms,"verified":false,"expired":expired,"late":late,"historical":order<opening,"reviewOpening":review,"includedPayments":included});
			if complete {
				option
					.as_object_mut()
					.unwrap()
					.extend(path(base, &costs, currency)?.as_object().unwrap().clone());
				option["totalMinor"] = json!(total);
				option["outstandingMinor"] = json!(outstanding);
				option["upfrontMinor"] = json!(upfront);
				if let Some(cap) = ceiling {
					option["overMinor"] = json!((total - cap).max(0));
				}
				if !expired {
					option["flows"] = json!(costs);
				}
			} else {
				option["warning"] =
					json!("Missing interest or fees. Enter explicit amounts for every payment.");
			}
			options.push(option);
		}
	}
	let report = json!({"baseline":baseline,"options":options,"start":opening,"openingMinor":base["openingMinor"],"bufferMinor":base["bufferMinor"],"scenario":base["scenario"],"projectTitle":base["title"]});
	Ok(Comparison { report, references })
}
