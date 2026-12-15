//! MCP is limited to reading, simulating and versioned draft saves.
//! All variable strings (including seller data) stay in bound view data.
use super::{
	AccessLevel, AuthAccount, BackendState, Entity, Id, parse_id, project_err, run_project,
	save_agent_view,
};
use chrono::{Duration, Utc};
use openbudget_money::format_minor_for_code;
use serde_json::{Value, json};
use std::fmt::Write;

pub(super) async fn run(
	state: &BackendState,
	user: Id<AuthAccount>,
	level: AccessLevel,
	name: &str,
	mut args: Value,
) -> Result<Value, String> {
	let request = args.as_object_mut().ok_or("Expected purchase arguments.")?;
	let entity = request.remove("entityId").ok_or("Missing entityId.")?;
	let eid = parse_id::<Entity>(entity.as_str().unwrap_or_default(), "entityId")
		.map_err(|e| e.message)?;
	let action = match name {
		"list_purchase_decisions" => "purchase.list",
		"compare_purchase" if request.contains_key("decision") => "purchase.simulate",
		"compare_purchase" => "purchase.open",
		"save_purchase_decision" if matches!(level, AccessLevel::Read) => {
			return Err("This tool requires Propose or Write access.".into());
		}
		"save_purchase_decision" => "purchase.save",
		_ => return Err("Unknown purchase operation.".into()),
	};
	let mut out = run_project(state, user, eid, action, args)
		.await
		.map_err(project_err)?;
	if name == "compare_purchase" && out["report"].is_object() {
		let title = out["decision"]["title"]
			.as_str()
			.ok_or("Missing title.")?
			.to_owned();
		let (document, data) = view(&out["decision"], &out["report"])?;
		let (id, url) = save_agent_view(
			state,
			user,
			Some(eid),
			&title,
			&document,
			&data,
			Some("MCP"),
		)
		.await
		.map_err(|e| e.message)?;
		out["view"] = json!({"title":title,"document":document,"data":data});
		out["viewId"] = json!(id.to_string());
		out["url"] = json!(url);
		out["expiresAt"] = json!((Utc::now() + Duration::days(30)).to_rfc3339());
		out["summaryText"] = json!(format!(
			"Compare payment schedules for {title}. Unverified illustrations. View: {url}"
		));
	}
	Ok(out)
}

fn view(d: &Value, report: &Value) -> Result<(String, Value), String> {
	let currency = d["currency"].as_str().ok_or("Missing currency.")?;
	let money = |v: &Value| {
		v.as_i64()
			.map(|n| format_minor_for_code(n, currency))
			.unwrap_or_else(|| "Unknown".into())
	};
	let options = report["options"].as_array().ok_or("Missing schedules.")?;
	let mut data = json!({"title":d["title"],"currency":currency,"scenario":report["scenario"],
        "base":money(&report["baseline"]["lowMinor"]),"date":report["baseline"]["lowDate"],"buffer":money(&report["bufferMinor"]),
        "ids":[],"labels":[]});
	let mut doc = String::from(
		"# {title}\n\n{scenario} · {currency} · Without this purchase, cash falls to {base} on {date}. Buffer {buffer}.\n\n<Var name=\"plan\" value=\"p0\" />\n\n<Choice bind=\"plan\" options={ids} labels={labels} label=\"Payment schedule\" />\n\n",
	);
	for (index, option) in options.iter().enumerate() {
		let key = format!("p{index}");
		let offer = d["offers"]
			.as_array()
			.and_then(|a| a.iter().find(|o| o["offerId"] == option["offerId"]))
			.ok_or("Missing offer.")?;
		let plan = offer["plans"]
			.as_array()
			.and_then(|a| a.iter().find(|p| p["planId"] == option["planId"]))
			.ok_or("Missing plan.")?;
		let label = format!(
			"{} · {}",
			offer["seller"].as_str().unwrap(),
			plan["planId"].as_str().unwrap()
		);
		data["ids"].as_array_mut().unwrap().push(json!(key));
		data["labels"].as_array_mut().unwrap().push(json!(label));
		let variant = ["product", "model", "size", "colour", "spec"]
			.map(|k| offer[k].as_str().unwrap())
			.join(" · ");
		let summary = option["warning"]
			.as_str()
			.map(str::to_owned)
			.unwrap_or_else(|| {
				format!(
					"Upfront {} · Total {} · Outstanding {} · Low {} on {} · Buffer gap {}",
					money(&option["upfrontMinor"]),
					money(&option["totalMinor"]),
					money(&option["outstandingMinor"]),
					money(&option["lowMinor"]),
					option["lowDate"].as_str().unwrap_or_default(),
					money(&option["gapMinor"])
				)
			});
		let mut flags = Vec::new();
		if d.get("ceilingMinor").is_some() {
			flags.push(format!(
				"Ceiling {} · Over by {}",
				money(&d["ceilingMinor"]),
				money(&option["overMinor"])
			));
		}
		if option["reviewOpening"] == true {
			flags.push("Unconfirmed payments on or before opening are reserved at opening.".into());
		}
		if option["expired"] == true {
			flags.push("Expires before purchase.".into());
		}
		if option["late"] == true {
			flags.push("Payment after due date. Check charges.".into());
		}
		let mut rows = Vec::new();
		for (i, p) in plan["payments"].as_array().unwrap().iter().enumerate() {
			let mut kind = p["kind"].as_str().unwrap().to_owned();
			if option["includedPayments"]
				.as_array()
				.is_some_and(|a| a.contains(&json!(i)))
			{
				kind.push_str(" (in opening cash)");
			}
			rows.push(json!({"type":kind,"due":p["due"],"date":p["date"],"principal":money(&p["principalMinor"]),"interest":money(&p["interestMinor"]),"fee":money(&p["feeMinor"])}));
		}
		data[&key] = json!({"variant":variant,"terms":option["terms"],"due":option["nextDue"].as_str().unwrap_or("None"),
            "order":plan["purchaseDate"],"kind":plan["kind"],"summary":summary,"flags":flags.join(" · "),"rows":rows,
            "url":offer["url"],"captured":offer["capturedAt"],"price":money(&offer["priceMinor"]),"shipping":money(&offer["shippingMinor"])});
		writeln!(doc,r#"<Show when={{plan == "{key}"}}>

## {{{key}.variant}}

{{{key}.price}} + {{{key}.shipping}} shipping · {{{key}.captured}}

{{{key}.url}}

{{{key}.kind}} · Order {{{key}.order}} · Next due {{{key}.due}}

{{{key}.summary}}

{{{key}.flags}}

<DataTable rows={{{key}.rows}} columns={{["type","due","date","principal","interest","fee"]}} headers={{["Payment","Due","Cash date","Principal","Interest","Fee"]}} />

Unverified terms · {{{key}.terms}}

</Show>
"#).unwrap();
	}
	doc.push_str("Illustration only. Check terms with the seller. Switching here leaves the project and budget unchanged.");
	Ok((doc, data))
}
