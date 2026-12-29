//! The staged-purchase project tools: read the baseline, forecast dated
//! cash, and save a private draft. None of them changes the budget.

use openbudget_db::Entity;
use openbudget_money::format_minor_for_code;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::Call;
use super::entity_arg;
use crate::api::codec::ApiError;
use crate::api::guide::views::drop_written_amounts;
use crate::api::project::run_project;

pub(super) const TOOLS: [&str; 3] = ["project_baseline", "forecast_project", "save_project"];

pub(super) async fn run(call: &Call<'_>, name: &str, mut args: Value) -> Result<Value, ApiError> {
	// A model changes the plan it was given and sends it back.
	drop_written_amounts(&mut args);
	let mut out = match name {
		"project_baseline" => return baseline(call, &args).await,
		"forecast_project" => forecast(call, args).await?,
		_ => {
			call.require_propose()?;
			save(call, args).await?
		}
	};
	// The report beside the plan is in the plan's currency.
	out["currencyCode"] = out["plan"]["currency"].clone();
	Ok(out)
}

/// The project engine's request: every argument except the budget it is for.
fn request(args: Value) -> Result<(openbudget_db::Id<Entity>, Map<String, Value>), ApiError> {
	let id = entity_arg(&args)?;
	let Value::Object(mut request) = args else {
		return Err(ApiError::validation("Expected an arguments object."));
	};
	request.remove("entityId");
	Ok((id, request))
}

async fn baseline(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let mut out = run_project(call.state, call.user, entity_arg(args)?, "baseline", json!({})).await?;
	let currency = out["currency"].as_str().unwrap_or_default();
	out["summaryText"] = json!(format!(
		"Starting cash: {} on {}. {} private draft(s).",
		format_minor_for_code(out["openingMinor"].as_i64().unwrap_or(0), currency),
		out["start"].as_str().unwrap_or_default(),
		out["projects"].as_array().map_or(0, Vec::len),
	));
	Ok(out)
}

async fn forecast(call: &Call<'_>, args: Value) -> Result<Value, ApiError> {
	let (id, request) = request(args)?;
	let operation = if request.contains_key("projectId") { "open" } else { "simulate" };
	let mut out = run_project(call.state, call.user, id, operation, Value::Object(request)).await?;
	let (title, document, data) = view(&out["plan"], &out["report"])?;
	call.show(&mut out, Some(id), &title, document, data).await?;
	let currency = out["plan"]["currency"].as_str().unwrap_or_default();
	let staged = |key: &str| {
		format_minor_for_code(out["report"]["staged"][key].as_i64().unwrap_or(0), currency)
	};
	out["summaryText"] = json!(format!(
		"Project forecast '{title}': lowest cash {}, buffer shortfall {}. View: {}",
		staged("lowMinor"),
		staged("gapMinor"),
		out["url"].as_str().unwrap_or_default(),
	));
	Ok(out)
}

async fn save(call: &Call<'_>, args: Value) -> Result<Value, ApiError> {
	let (id, request) = request(args)?;
	let mut out = run_project(call.state, call.user, id, "save", Value::Object(request)).await?;
	out["summaryText"] = json!(format!(
		"Saved private project '{}' (id {}, revision {}).",
		out["plan"]["title"].as_str().unwrap_or("Project"),
		out["projectId"].as_str().unwrap_or_default(),
		out["revision"].as_i64().unwrap_or(1),
	));
	Ok(out)
}

/// Builds the interactive `leptoskit_agent_ui` view for `forecast_project`.
/// Only fixed identifiers enter the document; labels, currency and figures live in `data`.
fn view(plan: &Value, report: &Value) -> Result<(String, String, Value), ApiError> {
	let title = plan["title"]
		.as_str()
		.ok_or_else(|| ApiError::internal("Missing project title."))?
		.to_owned();
	let currency = plan["currency"]
		.as_str()
		.ok_or_else(|| ApiError::internal("Missing project currency."))?;
	let unit = openbudget_money::currency_for_code(currency)
		.ok_or_else(|| ApiError::internal("Unsupported project currency."))?;
	let scale = 10_f64.powi(i32::from(unit.decimals));
	let major = |v: &Value| -> f64 { (v.as_i64().unwrap_or_default() as f64) / scale };

	let mut paths = vec!["baseline", "staged"];
	let mut names = vec![
		json!("Baseline"),
		plan["scenario"].clone(),
	];
	if report.get("cash").is_some_and(Value::is_object) {
		paths.push("cash");
		names.push(json!("Cash now"));
	}
	if report.get("deferred").is_some_and(Value::is_object) {
		paths.push("deferred");
		names.push(json!("Deferred"));
	}

	let mut data = serde_json::Map::new();
	data.insert("title".to_owned(), json!(title));
	data.insert("currency".to_owned(), json!(currency));
	data.insert("symbol".to_owned(), json!(unit.symbol));
	data.insert("options".to_owned(), json!(paths));
	data.insert("names".to_owned(), Value::Array(names));
	data.insert("buffer".to_owned(), json!(major(&plan["bufferMinor"])));
	data.insert("review".to_owned(), json!(report["openingReview"].as_str().unwrap_or("")));
	data.insert(
		"warning".to_owned(),
		json!(report.get("warning").and_then(Value::as_str).unwrap_or("")),
	);

	if let Some(payoff) = report.get("deferred").and_then(Value::as_object) {
		data.insert("due".to_owned(), plan["deferred"]["due"].clone());
		data.insert("clear".to_owned(), plan["deferred"]["clear"].clone());
		data.insert(
			"fee".to_owned(),
			json!(major(&plan["deferred"]["feeMinor"])),
		);
		data.insert("interest".to_owned(), json!(major(&payoff["interestMinor"])));
		data.insert("payoff".to_owned(), json!(major(&payoff["payoffMinor"])));
	}

	let mut doc = String::from(
		"# {title}\n\n<Var name=\"path\" value=\"staged\" />\n\n<Choice bind=\"path\" options={options} labels={names} label=\"Compare assumptions\" />\n\n",
	);

	for key in &paths {
		let path = &report[*key];
		let rows = path["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
		let mut dates = Vec::with_capacity(rows.len() + 1);
		dates.push(plan["start"].clone());
		let mut cash = Vec::with_capacity(rows.len() + 1);
		cash.push(json!(major(&plan["openingMinor"])));
		for r in rows {
			dates.push(r["date"].clone());
			cash.push(json!(major(&r["cashMinor"])));
		}
		let deadline = path
			.get("firstBreach")
			.filter(|v| !v.is_null())
			.unwrap_or(&path["lowDate"])
			.clone();
		data.insert(
			(*key).to_owned(),
			json!({
				"low": major(&path["lowMinor"]),
				"date": path["lowDate"],
				"gap": major(&path["gapMinor"]),
				"end": major(&path["endMinor"]),
				"deadline": deadline,
				"dates": dates,
				"cash": cash,
			}),
		);
		doc.push_str(&format!(
			"<Show when={{path == \"{key}\"}}>\n\n\
			 <Row equal>\n\n\
			 <Stat label=\"Lowest cash\" value={{{key}.low}} format=\"money\" symbol={{symbol}} />\n\n\
			 <Stat label=\"Buffer shortfall\" value={{{key}.gap}} format=\"money\" symbol={{symbol}} />\n\n\
			 <Stat label=\"Closing cash\" value={{{key}.end}} format=\"money\" symbol={{symbol}} />\n\n\
			 </Row>\n\n\
			 Low on {{{key}.date}} · Buffer {{money(buffer, symbol)}} · {{currency}}\n\n\
			 <Show when={{{key}.gap > 0}}>\n\n\
			 <Callout kind=\"warning\">\n\n\
			 Bring in {{money({key}.gap, symbol)}} more or reduce costs by that amount before the first gap on {{{key}.deadline}}.\n\n\
			 </Callout>\n\n\
			 </Show>\n\n\
			 <Chart type=\"line\" title=\"Cash after each payment\" labels={{{key}.dates}} format=\"money\" symbol={{symbol}}>\n  \
			 <Series name=\"Running cash\" values={{{key}.cash}} />\n\
			 </Chart>\n\n\
			 </Show>\n\n"
		));
	}

	if report.get("deferred").is_some_and(Value::is_object) {
		doc.push_str(
			"Deferred payment due {due}, clearing {clear}. Payoff {money(payoff, symbol)} includes {money(fee, symbol)} fees and {money(interest, symbol)} late interest.\n\n",
		);
	}
	doc.push_str(
		"{review}\n\n{warning}\n\nGuidance only. Costs clear before same-day income. Switching here leaves the project and budget unchanged.\n",
	);

	Ok((title, doc, Value::Object(data)))
}
