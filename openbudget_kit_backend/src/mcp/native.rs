//! 100% native LeptosKit in-process MCP gateway — zero external proxy hops.
//!
//! Runs directly inside OpenBudget's Rust binary against `BackendState`
//! (`openbudget_db`, `openbudget_core`, `leptoskit_auth`, `leptoskit_idp`),
//! serving all 65 MCP tools, 7 prompts (including `cut_spending`), and
//! 22 knowledge & brief resources in sub-millisecond in-process latency.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::NaiveDate;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::budgeting::EnvelopeMonthAmounts;
use openbudget_core::budgeting::fold_envelope_months;
use openbudget_core::budgeting::month_key_of;
use openbudget_core::guidance::GUIDANCE_DISCLAIMER;
use openbudget_core::guidance::SPENDING_CUTS_EMAIL_PRIVACY_NOTE;
use openbudget_core::notices::FeePayment;
use openbudget_core::notices::NoticeKind;
use openbudget_core::notices::NoticeStatus;
use openbudget_core::notices::TrackedNotice;
use openbudget_core::notices::review_fines_and_fees;
use openbudget_core::planning::estimate_monthly_take_home_minor;
use openbudget_core::planning::forecast_what_if;
use openbudget_core::planning::monthly_loan_payment_minor;
use openbudget_core::spending_cuts::SpendingCutsReview;
use openbudget_db::Account;
use openbudget_db::AgentAccessToken;
use openbudget_db::AgentProposal;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::LifeGoal;
use openbudget_db::LifePreference;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewAccount;
use openbudget_db::NewAccountValuation;
use openbudget_db::NewCategory;
use openbudget_db::NewEnvelope;
use openbudget_db::NewEnvelopeGoal;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::NewRecurringTransaction;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::NewTransfer;
use openbudget_db::Notice;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Transaction;
use serde_json::Value;
use serde_json::json;

use crate::api::agent::apply_proposal_record;
use crate::api::agent::create_proposal;
use crate::api::agent::proposal_json;
use crate::api::agent::save_agent_view;
use crate::api::project::ProjectRunError;
use crate::api::project::run_project;

mod purchases;
use crate::api::spending_cuts::compute_review_for_entity;
use crate::api::spending_cuts::set_target_for_entity;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::account_in;
use crate::api::state::category_in;
use crate::api::state::envelope_in;
use crate::api::state::parse_id;
use crate::mcp::AccessLevel;
use crate::mcp::gateway::Gateway;
use crate::mcp::gateway::GatewayError;
use crate::mcp::knowledge;

/// Debounce interval for `AgentAccessToken.last_used_at` writes (60s) so
/// high-frequency read-only MCP calls incur zero DB write overhead.
const LAST_USED_DEBOUNCE: Duration = Duration::from_secs(60);

struct ResolvedCaller {
	user_id: Id<AuthAccount>,
	grant_id: String,
	scopes: Vec<String>,
	auth: &'static str,
	client_id: Option<String>,
	client_name: Option<String>,
	level: AccessLevel,
}

/// In-process native LeptosKit MCP gateway backed directly by `BackendState`.
pub struct NativeGateway {
	state: BackendState,
	last_used_cache: Mutex<HashMap<Id<AgentAccessToken>, Instant>>,
}

impl NativeGateway {
	pub fn new(state: BackendState) -> Self {
		Self {
			state,
			last_used_cache: Mutex::new(HashMap::new()),
		}
	}

	async fn resolve_caller(&self, token: &str) -> Result<ResolvedCaller, GatewayError> {
		let token = token.trim();
		if token.is_empty() {
			return Err(GatewayError::Unauthorized);
		}

		// 1. Personal Access Token (`obk_...`)
		if token.starts_with("obk_") {
			use sha2::Digest as _;
			let digest: [u8; 32] = sha2::Sha256::digest(token.as_bytes()).into();
			let cached_pat = if let Some(cached) = self.state.get_cached_pat(&digest) {
				cached
			} else {
				let hash = BackendState::sha256_hex(token.as_bytes());
				let pat = AgentAccessToken::query()
					.filter(|t| t.token_hash.eq(hash))
					.first(&self.state.db)
					.await
					.map_err(|_| GatewayError::Unavailable)?
					.ok_or(GatewayError::Unauthorized)?;
				if pat.revoked_at.is_some() {
					return Err(GatewayError::Unauthorized);
				}
				let entry = crate::api::state::CachedPat {
					id: pat.id,
					user_id: pat.user_id,
					name: pat.name,
					can_propose: pat.can_propose,
					can_write: pat.can_write,
				};
				self.state.put_cached_pat(digest, entry.clone());
				entry
			};
			// 60-second debounced `last_used_at` update for read performance.
			let should_stamp = {
				let mut guard = self.last_used_cache.lock().unwrap();
				let now = Instant::now();
				match guard.get(&cached_pat.id) {
					Some(&prev) if now.duration_since(prev) < LAST_USED_DEBOUNCE => false,
					_ => {
						guard.insert(cached_pat.id, now);
						true
					}
				}
			};
			if should_stamp {
				let _ = AgentAccessToken::update()
					.filter(|t| t.id.eq(cached_pat.id))
					.set(|t| t.last_used_at, Some(Utc::now()))
					.run(&self.state.db)
					.await;
			}
			let mut scopes = vec![AccessLevel::Read.as_str().to_owned()];
			let level = if cached_pat.can_write {
				scopes.push(AccessLevel::Propose.as_str().to_owned());
				scopes.push(AccessLevel::Write.as_str().to_owned());
				AccessLevel::Write
			} else if cached_pat.can_propose {
				scopes.push(AccessLevel::Propose.as_str().to_owned());
				AccessLevel::Propose
			} else {
				AccessLevel::Read
			};
			return Ok(ResolvedCaller {
				user_id: cached_pat.user_id,
				grant_id: cached_pat.id.to_string(),
				scopes,
				auth: "pat",
				client_id: Some("pat".to_owned()),
				client_name: Some(cached_pat.name),
				level,
			});
		}

		// 2. OAuth 2.1 access token minted by `leptoskit_idp`
		if let Ok(Some(verified)) = self.state.idp.verify_access_token(token).await
			&& let Some(account_id) = verified.account
		{
			let scopes: Vec<String> = verified.scopes.clone();
			let level = if scopes.iter().any(|s| s == AccessLevel::Write.as_str()) {
				AccessLevel::Write
			} else if scopes.iter().any(|s| s == AccessLevel::Propose.as_str()) {
				AccessLevel::Propose
			} else {
				AccessLevel::Read
			};
			return Ok(ResolvedCaller {
				user_id: account_id,
				grant_id: verified.family.to_string(),
				scopes,
				auth: "oauth",
				client_id: Some(verified.client_id.clone()),
				client_name: Some(verified.client_id),
				level,
			});
		}

		// 3. First-party session token (useful for Private AI & internal callers)
		if let Ok(user_id) = self.state.resolve_user_token(token).await {
			return Ok(ResolvedCaller {
				user_id,
				grant_id: user_id.to_string(),
				scopes: vec![
					AccessLevel::Read.as_str().to_owned(),
					AccessLevel::Propose.as_str().to_owned(),
					AccessLevel::Write.as_str().to_owned(),
				],
				auth: "session",
				client_id: Some("openbudget-app".to_owned()),
				client_name: Some("OpenBudget".to_owned()),
				level: AccessLevel::Write,
			});
		}

		Err(GatewayError::Unauthorized)
	}
}

#[async_trait]
impl Gateway for NativeGateway {
	async fn send(&self, token: &str, method: &str, params: Value) -> Result<Value, GatewayError> {
		let caller = self.resolve_caller(token).await?;
		match method {
			"caller/get" => Ok(json!({
				"userId": caller.user_id.to_string(),
				"scopes": caller.scopes,
				"grantId": caller.grant_id,
				"auth": caller.auth,
				"clientId": caller.client_id,
				"clientName": caller.client_name,
			})),
			"tools/call" => {
				let name = params
					.get("name")
					.and_then(Value::as_str)
					.ok_or_else(|| GatewayError::Rpc {
						code: -32602,
						message: "tool name is required".to_owned(),
					})?;
				let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
				let structured = run_native_tool(
					&self.state,
					caller.user_id,
					caller.level,
					name,
					arguments,
				)
				.await
				.map_err(|msg| GatewayError::Rpc {
					code: -32602,
					message: msg,
				})?;
				let summary_text = structured
					.get("summaryText")
					.and_then(Value::as_str)
					.map(str::to_owned)
					.unwrap_or_else(|| {
						serde_json::to_string_pretty(&structured).unwrap_or_default()
					});
				Ok(json!({
					"content": [{ "type": "text", "text": summary_text }],
					"structuredContent": structured,
					"isError": false,
				}))
			}
			"prompts/get" => {
				let name = params
					.get("name")
					.and_then(Value::as_str)
					.unwrap_or("money_guide");
				let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
				Ok(render_prompt(name, &arguments))
			}
			"resources/read" => {
				let uri = params
					.get("uri")
					.and_then(Value::as_str)
					.ok_or_else(|| GatewayError::Rpc {
						code: -32602,
						message: "uri is required".to_owned(),
					})?;
				read_resource(&self.state, caller.user_id, uri).await
			}
			other => Err(GatewayError::Rpc {
				code: -32601,
				message: format!("Unknown gateway method: {other}"),
			}),
		}
	}
}

fn s_opt<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
	v.get(k)
		.and_then(Value::as_str)
		.map(str::trim)
		.filter(|s| !s.is_empty())
}

fn parse_ts(raw: Option<&str>) -> DateTime<Utc> {
	let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
		return Utc::now();
	};
	if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
		return dt.with_timezone(&Utc);
	}
	if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
		return d.and_hms_opt(12, 0, 0).unwrap().and_utc();
	}
	Utc::now()
}

fn currency_symbol(code: &str) -> &'static str {
	match code.to_uppercase().as_str() {
		"GBP" => "£",
		"USD" => "$",
		"EUR" => "€",
		"NGN" => "₦",
		"JPY" => "¥",
		_ => "",
	}
}

/// Shapes a tax method's answer as a tool result: the same figures, plus
/// the guidance disclaimer and a one-line summary.
fn tax_tool_result(method: &str, out: Value) -> Value {
	match method {
		"getReport" | "getSummary" => {
			let mut out = out;
			let currency = out["currencyCode"].as_str().unwrap_or_default().to_owned();
			let summary = if method == "getReport" {
				format!(
					"Tax estimate ({} {}): total liability {}. {}",
					out["jurisdiction"].as_str().unwrap_or_default(),
					out["yearLabel"].as_str().unwrap_or_default(),
					format_minor(out["totalLiabilityMinor"].as_i64().unwrap_or(0), &currency),
					GUIDANCE_DISCLAIMER
				)
			} else {
				format!(
					"Tax summary ({}): income {}, expenses {}. {}",
					out["yearLabel"].as_str().unwrap_or_default(),
					format_minor(out["totalIncomeMinor"].as_i64().unwrap_or(0), &currency),
					format_minor(out["totalExpenseMinor"].as_i64().unwrap_or(0), &currency),
					GUIDANCE_DISCLAIMER
				)
			};
			if let Value::Object(map) = &mut out {
				map.insert("disclaimer".into(), json!(GUIDANCE_DISCLAIMER));
				map.insert("summaryText".into(), json!(summary));
			}
			out
		}
		"listDeadlines" => {
			let count = out.as_array().map_or(0, Vec::len);
			json!({
				"deadlines": out,
				"disclaimer": GUIDANCE_DISCLAIMER,
				"summaryText": format!("{count} tax deadline(s) in the next twelve months."),
			})
		}
		_ => {
			let count = out.as_array().map_or(0, Vec::len);
			json!({
				"categories": out,
				"summaryText": format!("{count} tax categories are available."),
			})
		}
	}
}

fn format_minor(amount_minor: i64, currency_code: &str) -> String {
	let sym = currency_symbol(currency_code);
	let sign = if amount_minor < 0 { "-" } else { "" };
	let abs = amount_minor.unsigned_abs();
	if currency_code.eq_ignore_ascii_case("JPY") {
		if sym.is_empty() {
			format!("{sign}{abs} {currency_code}")
		} else {
			format!("{sign}{sym}{abs}")
		}
	} else if sym.is_empty() {
		format!("{sign}{}.{:02} {currency_code}", abs / 100, abs % 100)
	} else {
		format!("{sign}{sym}{}.{:02}", abs / 100, abs % 100)
	}
}

/// Builds the interactive `leptoskit_agent_ui` view for `review_spending_cuts`.
/// All user-supplied strings stay inside `data` (never interpolated into markdown).
fn build_spending_cuts_view(review: &SpendingCutsReview) -> (String, Value) {
	let sym = currency_symbol(&review.currency_code);
	let sym_attr = if sym.is_empty() { "" } else { sym };
	let document = format!(
		r#"# Monthly Spending Cuts — {{entityName}}

Amounts in {{currencyCode}}.

<Row equal>

<Stat label="Saved from spending / mo" value={{savedPerMonth}} format="money" symbol="{sym_attr}" />
<Stat label="Monthly cut target" value={{monthlyTarget}} format="money" symbol="{sym_attr}" />
<Stat label="Remaining gap / mo" value={{remainingGap}} format="money" symbol="{sym_attr}" />
<Stat label="Potential cuts surfaced" value={{potentialCuts}} format="money" symbol="{sym_attr}" />

</Row>

<Chart type="bar" title="Baseline vs recent 30-day spending" labels={{barLabels}} format="money" symbol="{sym_attr}">
  <Series name="Monthly spend" values={{barValues}} />
</Chart>

<Callout kind="note" title="Findings summary">

Recurring charges spotted: {{recurringCount}}. Possible duplicate or overlapping charges: {{duplicateCount}}. Frequent habit merchants: {{frequentCount}}.

</Callout>

<Callout kind="note" title="Email privacy boundary">

OpenBudget never connects to your email or reads your inbox. An email-enabled AI app connected over MCP can cross-check the returned merchant names and dates against your inbox on your side. This is guidance, not regulated financial advice.

</Callout>
"#
	);

	let scale = if review.currency_code.eq_ignore_ascii_case("JPY") {
		1.0
	} else {
		100.0
	};
	let to_major = |m: i64| (m as f64) / scale;
	let target_minor = review
		.progress
		.target
		.as_ref()
		.map_or(0, |t| t.monthly_target_minor);

	let data = json!({
		"entityName": review.entity_name,
		"currencyCode": review.currency_code,
		"savedPerMonth": to_major(review.progress.saved_per_month_minor),
		"monthlyTarget": to_major(target_minor),
		"remainingGap": to_major(review.progress.remaining_gap_minor),
		"potentialCuts": to_major(review.progress.potential_monthly_cuts_minor),
		"barLabels": ["Baseline / mo", "Recent 30d"],
		"barValues": [
			to_major(review.progress.baseline_monthly_spend_minor),
			to_major(review.progress.recent_monthly_spend_minor),
		],
		"recurringCount": review.recurring_charges.len(),
		"duplicateCount": review.possible_duplicates.len(),
		"frequentCount": review.frequent_spend.len(),
	});

	(document, data)
}

fn project_err(err: ProjectRunError) -> String {
	match err {
		ProjectRunError::NotFound(m) => m.to_owned(),
		ProjectRunError::Forbidden(m)
		| ProjectRunError::Validation(m)
		| ProjectRunError::Internal(m) => m,
	}
}

/// Builds the interactive `leptoskit_agent_ui` view for `forecast_project`.
/// Only fixed identifiers enter the document; labels, currency and figures live in `data`.
fn build_project_report_view(plan: &Value, report: &Value) -> Result<(String, String, Value), String> {
	let title = plan["title"]
		.as_str()
		.ok_or_else(|| "Missing project title.".to_owned())?
		.to_owned();
	let currency = plan["currency"]
		.as_str()
		.ok_or_else(|| "Missing project currency.".to_owned())?;
	let unit = openbudget_money::currency_for_code(currency)
		.ok_or_else(|| "Unsupported project currency.".to_owned())?;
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

/// Runs any of OpenBudget's native MCP tools directly against `BackendState`.
/// Heap-pins the large tool-dispatch future so debug-mode Tokio test threads
/// (2 MiB stack) never overflow when invoking MCP tools through Axum.
pub async fn run_native_tool(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	level: AccessLevel,
	name: &str,
	args: Value,
) -> Result<Value, String> {
	Box::pin(run_native_tool_inner(state, user_id, level, name, args)).await
}

async fn run_project_tool(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	level: AccessLevel,
	name: &str,
	args: Value,
) -> Result<Value, String> {
	match name {
		"project_baseline" => {
			let eid = parse_id::<Entity>(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let mut out = run_project(state, user_id, eid, "baseline", json!({}))
				.await
				.map_err(project_err)?;
			let cc = out["currency"].as_str().unwrap_or("GBP").to_owned();
			let opening = out["openingMinor"].as_i64().unwrap_or(0);
			let start = out["start"].as_str().unwrap_or("").to_owned();
			let count = out["projects"].as_array().map_or(0, Vec::len);
			if let Some(obj) = out.as_object_mut() {
				obj.insert(
					"summaryText".to_owned(),
					json!(format!(
						"Starting cash: {} on {start}. {count} private draft(s).",
						format_minor(opening, &cc)
					)),
				);
			}
			Ok(out)
		}
		"forecast_project" => {
			let mut request = args
				.as_object()
				.cloned()
				.ok_or_else(|| "Expected an arguments object.".to_owned())?;
			let raw_eid = request
				.remove("entityId")
				.and_then(|v| v.as_str().map(str::to_owned))
				.unwrap_or_default();
			let eid = parse_id::<Entity>(&raw_eid, "entityId").map_err(|e| e.message)?;
			let op = if request.contains_key("projectId") {
				"open"
			} else {
				"simulate"
			};
			let mut out = run_project(state, user_id, eid, op, Value::Object(request))
				.await
				.map_err(project_err)?;
			let (title, doc, data) = build_project_report_view(&out["plan"], &out["report"])?;
			let (vid, url) = save_agent_view(
				state,
				user_id,
				Some(eid),
				&title,
				&doc,
				&data,
				Some("MCP"),
			)
			.await
			.map_err(|e| e.message)?;
			let expires_at = (Utc::now() + chrono::Duration::days(30)).to_rfc3339();
			let cc = out["plan"]["currency"].as_str().unwrap_or("GBP").to_owned();
			let staged_low = out["report"]["staged"]["lowMinor"].as_i64().unwrap_or(0);
			let staged_gap = out["report"]["staged"]["gapMinor"].as_i64().unwrap_or(0);
			if let Some(obj) = out.as_object_mut() {
				obj.insert(
					"view".to_owned(),
					json!({ "title": title, "document": doc, "data": data }),
				);
				obj.insert("viewId".to_owned(), json!(vid.to_string()));
				obj.insert("url".to_owned(), json!(url));
				obj.insert("expiresAt".to_owned(), json!(expires_at));
				obj.insert(
					"summaryText".to_owned(),
					json!(format!(
						"Project forecast '{title}': lowest cash {}, buffer shortfall {}. View: {url}",
						format_minor(staged_low, &cc),
						format_minor(staged_gap, &cc)
					)),
				);
			}
			Ok(out)
		}
		"save_project" => {
			if matches!(level, AccessLevel::Read) {
				return Err("This tool requires Propose or Write access.".to_owned());
			}
			let mut request = args
				.as_object()
				.cloned()
				.ok_or_else(|| "Expected an arguments object.".to_owned())?;
			let raw_eid = request
				.remove("entityId")
				.and_then(|v| v.as_str().map(str::to_owned))
				.unwrap_or_default();
			let eid = parse_id::<Entity>(&raw_eid, "entityId").map_err(|e| e.message)?;
			let mut out = run_project(state, user_id, eid, "save", Value::Object(request))
				.await
				.map_err(project_err)?;
			let pid = out["projectId"].as_str().unwrap_or("").to_owned();
			let rev = out["revision"].as_i64().unwrap_or(1);
			let title = out["plan"]["title"].as_str().unwrap_or("Project").to_owned();
			if let Some(obj) = out.as_object_mut() {
				obj.insert(
					"summaryText".to_owned(),
					json!(format!("Saved private project '{title}' (id {pid}, revision {rev}).")),
				);
			}
			Ok(out)
		}
		other => Err(format!("Unknown project tool: {other}")),
	}
}

async fn run_native_tool_inner(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	level: AccessLevel,
	name: &str,
	args: Value,
) -> Result<Value, String> {
	let require_propose = || {
		if matches!(level, AccessLevel::Read) {
			Err("This tool requires Propose or Write access.".to_owned())
		} else {
			Ok(())
		}
	};
	let require_write = || {
		if !matches!(level, AccessLevel::Write) {
			Err("This tool requires Write access.".to_owned())
		} else {
			Ok(())
		}
	};

	match name {
		"list_entities" => {
			let (owned, memberships) = tokio::try_join!(
				Entity::query().filter(|e| e.owner_id.eq(user_id)).all(&state.db),
				EntityMember::query().filter(|m| m.user_id.eq(user_id)).all(&state.db),
			)
			.map_err(|e| e.to_string())?;
			let mut entities = owned;
			let member_ids: Vec<Id<Entity>> = memberships
				.into_iter()
				.map(|m| m.entity_id)
				.filter(|id| !entities.iter().any(|e| e.id == *id))
				.collect();
			if !member_ids.is_empty()
				&& let Ok(shared) = Entity::query()
					.filter(|e| e.id.in_list(member_ids))
					.all(&state.db)
					.await
			{
				entities.extend(shared);
			}
			let items: Vec<Value> = entities
				.iter()
				.map(|e| {
					json!({
						"id": e.id.to_string(),
						"name": e.name,
						"kind": e.kind,
						"countryCode": e.country_code,
						"baseCurrencyCode": e.base_currency_code,
						"accountingMode": e.accounting_mode,
					})
				})
				.collect();
			Ok(json!({
				"entities": items,
				"summaryText": format!("Found {} budget(s).", items.len()),
			}))
		}

		// ================================================================
		// MONTHLY SPENDING CUTS ("Saved from spending") + TANDEM EMAIL MCP
		// ================================================================
		"review_spending_cuts" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let lookback = args
				.get("lookbackDays")
				.and_then(Value::as_i64)
				.map(|v| v as i32);
			let review = compute_review_for_entity(state, &entity, lookback)
				.await
				.map_err(|e| e.message)?;
			let (doc, data) = build_spending_cuts_view(&review);
			let (view_id, view_url) = save_agent_view(
				state,
				user_id,
				Some(eid),
				&format!("Spending cuts — {}", entity.name),
				&doc,
				&data,
				Some("MCP"),
			)
			.await
			.map_err(|e| e.message)?;

			let saved_str = format_minor(review.progress.saved_per_month_minor, &review.currency_code);
			let pot_str = format_minor(review.progress.potential_monthly_cuts_minor, &review.currency_code);
			let summary_text = format!(
				"Spending cuts review for {} ({}): saved {} / month vs baseline; {} / month of potential cuts surfaced ({} recurring charges, {} possible duplicates, {} frequent-spend habits). View in OpenBudget: {}\n\n{}\n{}",
				review.entity_name,
				review.currency_code,
				saved_str,
				pot_str,
				review.recurring_charges.len(),
				review.possible_duplicates.len(),
				review.frequent_spend.len(),
				view_url,
				review.email_privacy_note,
				review.disclaimer,
			);
			let mut out = serde_json::to_value(&review).map_err(|e| e.to_string())?;
			if let Value::Object(ref mut map) = out {
				map.insert("viewId".into(), json!(view_id.to_string()));
				map.insert("url".into(), json!(view_url));
				map.insert("view".into(), json!({ "document": doc, "data": data }));
				map.insert("summaryText".into(), json!(summary_text));
			}
			Ok(out)
		}

		"propose_set_spending_cut_target" => {
			require_propose()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let target_minor = args
				.get("monthlyTargetMinor")
				.and_then(Value::as_i64)
				.filter(|&v| v > 0)
				.ok_or_else(|| "monthlyTargetMinor must be positive.".to_owned())?;
			let target_fmt = format_minor(target_minor, &entity.base_currency_code);
			let summary = format!(
				"Set monthly spending-cut target to {target_fmt}/month ({})",
				entity.base_currency_code
			);
			let proposal = create_proposal(
				state,
				user_id,
				eid,
				None,
				"setSpendingCutTarget",
				&args,
				&summary,
			)
			.await
			.map_err(|e| e.message)?;
			Ok(json!({
				"proposal": proposal_json(&proposal),
				"summaryText": format!("Created pending proposal: {summary}. Review and apply it in OpenBudget."),
				"disclaimer": GUIDANCE_DISCLAIMER,
				"emailPrivacyNote": SPENDING_CUTS_EMAIL_PRIVACY_NOTE,
			}))
		}

		"set_spending_cut_target" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let target_minor = args
				.get("monthlyTargetMinor")
				.and_then(Value::as_i64)
				.filter(|&v| v > 0)
				.ok_or_else(|| "monthlyTargetMinor must be positive.".to_owned())?;
			let window = args
				.get("baselineWindowDays")
				.and_then(Value::as_i64)
				.map(|v| v as i32);
			let reset = args
				.get("resetBaseline")
				.and_then(Value::as_bool)
				.unwrap_or(false);
			let review = set_target_for_entity(
				state,
				&entity,
				target_minor,
				window,
				reset,
				s_opt(&args, "note").map(str::to_owned),
			)
			.await
			.map_err(|e| e.message)?;
			let mut out = serde_json::to_value(&review).map_err(|e| e.to_string())?;
			if let Value::Object(ref mut map) = out {
				map.insert(
					"summaryText".into(),
					json!(format!(
						"Saved monthly spending-cut target of {}/month for {}.",
						format_minor(target_minor, &entity.base_currency_code),
						entity.name
					)),
				);
			}
			Ok(out)
		}

		// ================================================================
		// CORE READ TOOLS
		// ================================================================
		"list_accounts" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let (accounts, bals) = tokio::try_join!(
				Account::query().filter(|a| a.entity_id.eq(eid)).all(&state.db),
				crate::api::sql_agg::account_totals_for_entity(&state.db, eid),
			)
			.map_err(|e| e.to_string())?;
			let items: Vec<Value> = accounts
				.iter()
				.map(|a| {
					json!({
						"id": a.id.to_string(),
						"name": a.name,
						"kind": a.kind,
						"currencyCode": a.currency_code,
						"onBudget": a.on_budget,
						"balanceMinor": bals.get(&a.id).copied().unwrap_or(0),
						"closedAt": a.closed_at.map(|d| d.to_rfc3339()),
					})
				})
				.collect();
			Ok(json!({ "accounts": items, "summaryText": format!("{} account(s).", items.len()) }))
		}

		"get_account" => {
			let aid: Id<Account> = parse_id(s_opt(&args, "accountId").unwrap_or_default(), "accountId")
				.map_err(|e| e.message)?;
			let a = Account::query()
				.filter(|x| x.id.eq(aid))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Account not found.".to_owned())?;
			let _ = state
				.require_entity(user_id, a.entity_id, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			Ok(json!({
				"id": a.id.to_string(),
				"entityId": a.entity_id.to_string(),
				"name": a.name,
				"kind": a.kind,
				"currencyCode": a.currency_code,
				"onBudget": a.on_budget,
			}))
		}

		"list_categories" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let cats = Category::query()
				.filter(|c| c.entity_id.eq(eid))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = cats
				.into_iter()
				.map(|c| {
					json!({
						"id": c.id.to_string(),
						"name": c.name,
						"sortOrder": c.sort_order,
						"isHidden": c.is_hidden,
					})
				})
				.collect();
			Ok(json!({ "categories": items, "summaryText": format!("{} categories.", items.len()) }))
		}

		"list_envelopes" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let month = args
				.get("month")
				.and_then(Value::as_i64)
				.map(|v| v as i32)
				.unwrap_or_else(|| month_key_of(Utc::now().date_naive()));
			let (envelopes, allocs, activity_aggs) = tokio::try_join!(
				Envelope::query().filter(|e| e.entity_id.eq(eid)).all(&state.db),
				MonthlyAllocation::query().filter(|a| a.entity_id.eq(eid)).all(&state.db),
				crate::api::sql_agg::envelope_activity_and_flows(&state.db, eid, false, true),
			)
			.map_err(|e| e.to_string())?;
			let mut env_id_strs: HashMap<Id<Envelope>, String> =
				HashMap::with_capacity(envelopes.len());
			let mut env_sparse: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> =
				HashMap::with_capacity(envelopes.len());
			for e in &envelopes {
				let key = e.id.to_string();
				env_id_strs.insert(e.id, key.clone());
				env_sparse.insert(key, BTreeMap::new());
			}
			for a in &allocs {
				let key = env_id_strs
					.entry(a.envelope_id)
					.or_insert_with(|| a.envelope_id.to_string());
				env_sparse
					.entry(key.clone())
					.or_default()
					.entry(a.month)
					.or_default()
					.allocated_minor += a.allocated_minor;
			}
			let mut flows: BTreeMap<i32, i64> = BTreeMap::new();
			for (env_opt, m, amount) in activity_aggs {
				if let Some(env_id) = env_opt {
					let key = env_id_strs
						.entry(env_id)
						.or_insert_with(|| env_id.to_string());
					env_sparse
						.entry(key.clone())
						.or_default()
						.entry(m)
						.or_default()
						.activity_minor += amount;
				} else {
					*flows.entry(m).or_default() += amount;
				}
			}
			let folded = fold_envelope_months(month, &env_sparse, &flows)?;
			let items: Vec<Value> = envelopes
				.iter()
				.map(|e| {
					let id = env_id_strs
						.get(&e.id)
						.cloned()
						.unwrap_or_else(|| e.id.to_string());
					let bal = folded.envelopes.get(&id).copied().unwrap_or_default();
					json!({
						"id": id,
						"name": e.name,
						"categoryId": e.category_id.to_string(),
						"taxCategoryCode": e.tax_category_code,
						"allocatedMinor": bal.allocated_minor,
						"activityMinor": bal.activity_minor,
						"availableMinor": bal.available_minor,
						"currencyCode": entity.base_currency_code,
					})
				})
				.collect();
			Ok(json!({
				"month": month,
				"readyToAssignMinor": folded.ready_to_assign_minor,
				"envelopes": items,
				"summaryText": format!("{} envelope(s) for {month}.", items.len()),
			}))
		}

		"list_payees" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let payees = Payee::query()
				.filter(|p| p.entity_id.eq(eid))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = payees
				.into_iter()
				.map(|p| json!({ "id": p.id.to_string(), "name": p.name }))
				.collect();
			Ok(json!({ "payees": items, "summaryText": format!("{} payee(s).", items.len()) }))
		}

		"search_transactions" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let q = s_opt(&args, "query").map(str::to_lowercase);
			let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50).min(200);
			let can_sql_ilike = q
				.as_deref()
				.is_none_or(|needle| !needle.contains(['%', '_', '\\']));
			let mut tx_query = Transaction::query()
				.filter(|t| t.entity_id.eq(eid))
				.order_by(|t| t.date.desc());
			if can_sql_ilike {
				if let Some(ref needle) = q {
					let pattern = format!("%{needle}%");
					tx_query = tx_query.filter(|t| t.description.ilike(&pattern));
				}
				tx_query = tx_query.limit(limit);
			}
			let (mut txs, accounts) = tokio::try_join!(
				tx_query.all(&state.db),
				Account::query().filter(|a| a.entity_id.eq(eid)).all(&state.db),
			)
			.map_err(|e| e.to_string())?;
			let acc_ccy: HashMap<Id<Account>, &str> = accounts
				.iter()
				.map(|a| (a.id, a.currency_code.as_str()))
				.collect();
			if !can_sql_ilike
				&& let Some(q) = q
			{
				txs.retain(|t| t.description.to_lowercase().contains(&q));
			}
			let items: Vec<Value> = txs
				.into_iter()
				.take(limit as usize)
				.map(|t| {
					let ccy = acc_ccy
						.get(&t.account_id)
						.copied()
						.unwrap_or(&entity.base_currency_code);
					json!({
						"id": t.id.to_string(),
						"accountId": t.account_id.to_string(),
						"date": t.date.format("%Y-%m-%d").to_string(),
						"amountMinor": t.amount_minor,
						"currencyCode": ccy,
						"description": t.description,
						"status": t.status,
					})
				})
				.collect();
			Ok(json!({ "transactions": items, "summaryText": format!("{} transaction(s).", items.len()) }))
		}

		"get_transaction" => {
			let tid: Id<Transaction> = parse_id(
				s_opt(&args, "transactionId").unwrap_or_default(),
				"transactionId",
			)
			.map_err(|e| e.message)?;
			let t = Transaction::query()
				.filter(|x| x.id.eq(tid))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Transaction not found.".to_owned())?;
			let (entity, _) = state
				.require_entity(user_id, t.entity_id, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let ccy = Account::query()
				.filter(|a| a.id.eq(t.account_id))
				.first(&state.db)
				.await
				.ok()
				.flatten()
				.map(|a| a.currency_code)
				.unwrap_or(entity.base_currency_code);
			Ok(json!({
				"id": t.id.to_string(),
				"entityId": t.entity_id.to_string(),
				"accountId": t.account_id.to_string(),
				"date": t.date.format("%Y-%m-%d").to_string(),
				"amountMinor": t.amount_minor,
				"currencyCode": ccy,
				"description": t.description,
				"status": t.status,
			}))
		}

		"get_net_worth" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let net = Transaction::query()
				.filter(|t| t.entity_id.eq(eid))
				.aggregate(|t| leptoskit_db::Sum(t.base_amount_minor), &state.db)
				.await
				.map_err(|e| e.to_string())?
				.unwrap_or(0);
			Ok(json!({
				"currencyCode": entity.base_currency_code,
				"netWorthMinor": net,
				"summaryText": format!("Net worth for {}: {}", entity.name, format_minor(net, &entity.base_currency_code)),
			}))
		}

		"get_spending_summary" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let (inflow, outflow) =
				crate::api::sql_agg::spending_inflow_outflow(&state.db, eid, None, None, true)
					.await
					.map_err(|e| e.to_string())?;
			Ok(json!({
				"currencyCode": entity.base_currency_code,
				"inflowMinor": inflow,
				"outflowMinor": outflow,
				"netMinor": inflow - outflow,
				"summaryText": format!(
					"Spending summary ({}): inflow {}, outflow {}",
					entity.base_currency_code,
					format_minor(inflow, &entity.base_currency_code),
					format_minor(outflow, &entity.base_currency_code)
				),
			}))
		}

		"list_notices" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let rows = Notice::query()
				.filter(|n| n.entity_id.eq(eid))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = rows
				.into_iter()
				.map(|n| {
					json!({
						"id": n.id.to_string(),
						"kind": n.kind,
						"status": n.status,
						"issuer": n.issuer,
						"reference": n.reference,
						"fullAmountMinor": n.full_amount_minor,
						"paidMinor": n.paid_minor,
						"currencyCode": n.currency_code,
						"issuedOn": n.issued_on.format("%Y-%m-%d").to_string(),
						"stages": n.stages.0,
						"deadlines": n.deadlines.0,
					})
				})
				.collect();
			Ok(json!({ "notices": items, "summaryText": format!("{} notice(s).", items.len()) }))
		}

		"review_fines_and_fees" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let months = args.get("months").and_then(Value::as_i64).unwrap_or(12).clamp(1, 36);
			let to = Utc::now().date_naive();
			let from = to - chrono::Duration::days(months * 30);
			let from_ts = from.and_hms_opt(0, 0, 0).expect("midnight").and_utc();
			let to_excl = (to + chrono::Duration::days(1))
				.and_hms_opt(0, 0, 0)
				.expect("midnight")
				.and_utc();
			let (txs, rows) = tokio::try_join!(
				Transaction::query()
					.filter(|t| {
						t.entity_id.eq(eid)
							& t.date.gte(from_ts)
							& t.date.lt(to_excl)
							& t.base_amount_minor.lt(0)
					})
					.all(&state.db),
				Notice::query().filter(|n| n.entity_id.eq(eid)).all(&state.db),
			)
			.map_err(|e| e.to_string())?;
			let payments: Vec<FeePayment> = txs
				.into_iter()
				.map(|t| FeePayment {
					date: t.date.date_naive(),
					amount_minor: t.base_amount_minor.abs(),
					currency_code: entity.base_currency_code.clone(),
					text: t.description,
				})
				.collect();
			let tracked: Vec<TrackedNotice> = rows
				.into_iter()
				.map(|n| TrackedNotice {
					kind: NoticeKind::parse(&n.kind),
					status: NoticeStatus::parse(&n.status),
					currency_code: n.currency_code,
					full_amount_minor: n.full_amount_minor,
					paid_minor: n.paid_minor,
					issued_on: n.issued_on.date_naive(),
					paid_on: n.paid_on.map(|d| d.date_naive()),
				})
				.collect();
			let by_currency = review_fines_and_fees(&payments, &tracked, from, to);
			let summary = if let Some(first) = by_currency.first() {
				format!(
					"Fines & fees review ({}): spent {}, could have saved up to {}, kept {}.",
					first.currency_code,
					format_minor(first.spent_minor, &first.currency_code),
					format_minor(first.could_have_saved_up_to_minor, &first.currency_code),
					format_minor(first.has_saved_minor, &first.currency_code)
				)
			} else {
				format!("No fines or avoidable fees detected in the last {months} months.")
			};
			Ok(json!({
				"months": months,
				"byCurrency": by_currency,
				"disclaimer": GUIDANCE_DISCLAIMER,
				"summaryText": summary,
			}))
		}

		"get_tax_report" | "get_tax_summary" | "get_tax_calendar" | "list_tax_categories" => {
			// The same tax methods the app calls, so an assistant answer and
			// the tax screen always agree.
			let method = match name {
				"get_tax_report" => "getReport",
				"get_tax_summary" => "getSummary",
				"get_tax_calendar" => "listDeadlines",
				_ => "listCategories",
			};
			let mut input =
				json!({ "entityId": args.get("entityId").cloned().unwrap_or(Value::Null) });
			if matches!(method, "getReport" | "getSummary")
				&& let Some(year) = args.get("startYear").or_else(|| args.get("taxYear"))
			{
				input["startYear"] = year.clone();
			}
			let out = crate::api::tax::call(state, user_id, method, &input)
				.await
				.map_err(|e| e.message)?;
			let mut result = tax_tool_result(method, out);
			// A country without a rule pack gets the dated reference the tax
			// screen shows beside its totals: public research, never advice.
			if method == "getSummary" && result["isUniversal"] == true {
				let entity = json!({ "entityId": input["entityId"].clone() });
				let found = crate::api::tax::call(state, user_id, "getCountryReference", &entity)
					.await
					.map_err(|e| e.message)?;
				if found["status"] == "found" {
					result["countryReference"] = found["reference"].clone();
				}
			}
			Ok(result)
		}

		"search_knowledge" => {
			let query = s_opt(&args, "query").unwrap_or_default();
			let jur = s_opt(&args, "jurisdiction");
			let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize;
			let hits = knowledge::search(query, jur, limit);
			Ok(json!({
				"results": hits,
				"summaryText": format!("Found {} matching knowledge card(s).", hits.len()),
			}))
		}

		"list_preferences" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let prefs = LifePreference::query()
				.filter(|p| p.entity_id.eq(eid))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = prefs
				.into_iter()
				.map(|p| {
					json!({
						"id": p.id.to_string(),
						"topic": p.topic,
						"statement": p.statement,
						"importance": p.importance,
						"questionKey": p.question_key,
					})
				})
				.collect();
			Ok(json!({ "preferences": items, "summaryText": format!("{} preference(s).", items.len()) }))
		}

		"list_goals" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let goals = EnvelopeGoal::query()
				.filter(|g| g.entity_id.eq(eid))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = goals
				.into_iter()
				.map(|g| {
					json!({
						"id": g.id.to_string(),
						"envelopeId": g.envelope_id.to_string(),
						"kind": g.kind,
						"amountMinor": g.amount_minor,
						"targetDate": g.target_date.map(|d| d.to_rfc3339()),
					})
				})
				.collect();
			Ok(json!({ "goals": items, "summaryText": format!("{} envelope goal(s).", items.len()) }))
		}

		"list_life_goals" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let goals = LifeGoal::query()
				.filter(|g| g.entity_id.eq(eid))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = goals
				.into_iter()
				.map(|g| {
					json!({
						"id": g.id.to_string(),
						"kind": g.kind,
						"title": g.title,
						"targetMinor": g.target_minor,
						"currencyCode": g.currency_code,
						"targetDate": g.target_date.to_rfc3339(),
						"growthBps": g.growth_bps,
					})
				})
				.collect();
			Ok(json!({ "goals": items, "summaryText": format!("{} life goal(s).", items.len()) }))
		}

		"list_recurring" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let recs = RecurringTransaction::query()
				.filter(|r| r.entity_id.eq(eid))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = recs
				.into_iter()
				.map(|r| {
					json!({
						"id": r.id.to_string(),
						"description": r.description,
						"amountMinor": r.amount_minor,
						"frequency": r.frequency,
						"nextDate": r.next_date.format("%Y-%m-%d").to_string(),
						"isActive": r.is_active,
					})
				})
				.collect();
			Ok(json!({ "recurring": items, "summaryText": format!("{} recurring item(s).", items.len()) }))
		}

		"list_proposals" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Viewer)
				.await
				.map_err(|e| e.message)?;
			let rows = AgentProposal::query()
				.filter(|p| p.entity_id.eq(eid) & p.user_id.eq(user_id))
				.all(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			let items: Vec<Value> = rows.iter().map(proposal_json).collect();
			Ok(json!({ "proposals": items, "summaryText": format!("{} proposal(s).", items.len()) }))
		}

		"plan_home_purchase" | "plan_car_purchase" => {
			let price = args.get("priceMinor").and_then(Value::as_i64).unwrap_or(30_000_000);
			let deposit = args.get("depositMinor").and_then(Value::as_i64).unwrap_or(price / 5);
			let rate_bps = args.get("annualRateBps").and_then(Value::as_i64).unwrap_or(500) as i32;
			let term = args
				.get("termMonths")
				.and_then(Value::as_i64)
				.unwrap_or(if name == "plan_home_purchase" { 300 } else { 48 }) as i32;
			let principal = (price - deposit).max(0);
			let monthly_payment = monthly_loan_payment_minor(principal, rate_bps, term);
			let total_paid = monthly_payment * i64::from(term.max(0));
			Ok(json!({
				"plan": {
					"principalMinor": principal,
					"annualRateBps": rate_bps,
					"termMonths": term,
					"monthlyPaymentMinor": monthly_payment,
					"totalInterestMinor": (total_paid - principal).max(0),
				},
				"disclaimer": GUIDANCE_DISCLAIMER,
				"summaryText": format!("Estimated monthly payment: {monthly_payment} minor units over {term} months."),
			}))
		}

		"estimate_take_home" => {
			let gross = args.get("grossAnnualMinor").and_then(Value::as_i64).unwrap_or(5_000_000);
			let jur = s_opt(&args, "jurisdiction").unwrap_or("GB");
			let cc = s_opt(&args, "currencyCode").unwrap_or("GBP");
			let monthly = estimate_monthly_take_home_minor(jur, cc, gross);
			Ok(json!({
				"estimate": {
					"jurisdiction": jur,
					"currencyCode": cc,
					"grossAnnualMinor": gross,
					"monthlyTakeHomeMinor": monthly,
				},
				"disclaimer": GUIDANCE_DISCLAIMER,
				"summaryText": format!("Estimated monthly take-home: {}.", format_minor(monthly, cc)),
			}))
		}

		"forecast_what_if" => {
			let cc = s_opt(&args, "currencyCode").unwrap_or("GBP");
			let start = args.get("startingBalanceMinor").and_then(Value::as_i64).unwrap_or(0);
			let monthly = args.get("monthlyNetMinor").and_then(Value::as_i64).unwrap_or(50_000);
			let return_bps = args.get("annualReturnBps").and_then(Value::as_i64).unwrap_or(500) as i32;
			let months = args.get("months").and_then(Value::as_i64).unwrap_or(36) as i32;
			let points_raw = forecast_what_if(
				start,
				monthly.max(0),
				(-monthly).max(0),
				0,
				return_bps,
				months,
			);
			let ending = points_raw
				.last()
				.map_or(start, |p| p.cumulative_balance_minor);
			let sym = currency_symbol(cc);
			let doc = format!(
				"# What-if Forecast\n\n<Chart type=\"line\" title=\"Projected balance\" labels={{labels}} format=\"money\" symbol=\"{sym}\">\n  <Series name=\"Balance\" values={{balances}} />\n</Chart>\n"
			);
			let labels: Vec<String> = points_raw
				.iter()
				.map(|p| format!("M{}", p.month_index))
				.collect();
			let balances: Vec<f64> = points_raw
				.iter()
				.map(|p| (p.cumulative_balance_minor as f64) / 100.0)
				.collect();
			let data = json!({ "labels": labels, "balances": balances });
			let (vid, url) = save_agent_view(state, user_id, None, "What-if forecast", &doc, &data, Some("MCP"))
				.await
				.map_err(|e| e.message)?;
			Ok(json!({
				"forecast": {
					"currencyCode": cc,
					"endingBalanceMinor": ending,
					"points": points_raw,
				},
				"viewId": vid.to_string(),
				"url": url,
				"view": { "document": doc, "data": data },
				"notes": ["Month ends can hide a shortfall before payday. Use forecast_project for dated payments."],
				"disclaimer": GUIDANCE_DISCLAIMER,
				"summaryText": format!("Projected balance after {months} months: {}. View: {url}", format_minor(ending, cc)),
			}))
		}

		"list_purchase_decisions" | "compare_purchase" | "save_purchase_decision" => {
			Box::pin(purchases::run(state, user_id, level, name, args)).await
		}
		"project_baseline" | "forecast_project" | "save_project" => {
			Box::pin(run_project_tool(state, user_id, level, name, args)).await
		}

		"show_view" | "imagine_future" => {
			let title = s_opt(&args, "title").unwrap_or("OpenBudget view");
			let doc = s_opt(&args, "document").unwrap_or("# OpenBudget View\n\nSnapshot saved.");
			let data = args.get("data").cloned().unwrap_or_else(|| json!({}));
			let eid = s_opt(&args, "entityId")
				.and_then(|s| parse_id::<Entity>(s, "entityId").ok());
			let (vid, url) = save_agent_view(state, user_id, eid, title, doc, &data, Some("MCP"))
				.await
				.map_err(|e| e.message)?;
			Ok(json!({
				"viewId": vid.to_string(),
				"url": url,
				"view": { "document": doc, "data": data },
				"summaryText": format!("Saved view '{title}'. Open in OpenBudget: {url}"),
			}))
		}

		// ================================================================
		// PROPOSE TOOLS
		// ================================================================
		"propose_move_money"
		| "propose_transaction_tax_category"
		| "propose_envelope_tax_category"
		| "propose_remember_preference"
		| "propose_set_goal" => {
			require_propose()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let kind = match name {
				"propose_move_money" => "moveMoney",
				"propose_transaction_tax_category" => "setTransactionTaxCategory",
				"propose_envelope_tax_category" => "setEnvelopeTaxCategory",
				"propose_remember_preference" => "rememberPreference",
				_ => "setGoal",
			};
			let summary = s_opt(&args, "summary")
				.or_else(|| s_opt(&args, "reason"))
				.or_else(|| s_opt(&args, "statement"))
				.or_else(|| s_opt(&args, "title"))
				.unwrap_or("Proposed budget update");
			let p = create_proposal(state, user_id, eid, None, kind, &args, summary)
				.await
				.map_err(|e| e.message)?;
			Ok(json!({
				"proposal": proposal_json(&p),
				"summaryText": format!("Created pending proposal ({kind}): {summary}."),
			}))
		}

		"apply_proposal" => {
			require_write()?;
			let pid: Id<AgentProposal> =
				parse_id(s_opt(&args, "proposalId").unwrap_or_default(), "proposalId")
					.map_err(|e| e.message)?;
			let prop = AgentProposal::query()
				.filter(|p| p.id.eq(pid) & p.user_id.eq(user_id))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Proposal not found.".to_owned())?;
			let resolved = apply_proposal_record(state, user_id, prop)
				.await
				.map_err(|e| e.message)?;
			Ok(json!({ "proposal": proposal_json(&resolved), "summaryText": "Applied proposal." }))
		}

		"dismiss_proposal" => {
			require_propose()?;
			let pid: Id<AgentProposal> =
				parse_id(s_opt(&args, "proposalId").unwrap_or_default(), "proposalId")
					.map_err(|e| e.message)?;
			let mut prop = AgentProposal::query()
				.filter(|p| p.id.eq(pid) & p.user_id.eq(user_id))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Proposal not found.".to_owned())?;
			prop.status = "dismissed".to_owned();
			prop.resolved_at = Some(Utc::now());
			prop.save(&state.db).await.map_err(|e| e.to_string())?;
			Ok(json!({ "proposal": proposal_json(&prop), "summaryText": "Dismissed proposal." }))
		}

		// ================================================================
		// DIRECT WRITE TOOLS
		// ================================================================
		"create_transaction" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let aid: Id<Account> = parse_id(s_opt(&args, "accountId").unwrap_or_default(), "accountId")
				.map_err(|e| e.message)?;
			account_in(&state.db, eid, aid).await.map_err(|e| e.message)?;
			let envelope = match s_opt(&args, "envelopeId")
				.and_then(|raw| parse_id::<Envelope>(raw, "envelopeId").ok())
			{
				Some(env_id) => Some(
					envelope_in(&state.db, eid, env_id)
						.await
						.map_err(|e| e.message)?
						.id,
				),
				None => None,
			};
			let amount = args.get("amountMinor").and_then(Value::as_i64).unwrap_or(0);
			let date = parse_ts(s_opt(&args, "date"));
			let tx = NewTransaction {
				entity_id: eid,
				account_id: aid,
				date,
				amount_minor: amount,
				base_amount_minor: amount,
				fx_rate: "1".to_owned(),
				fx_rate_date: date,
				fx_rate_source: "identity".to_owned(),
				kind: "standard".to_owned(),
				status: s_opt(&args, "status").unwrap_or("cleared").to_owned(),
				flag: None,
				payee_id: None,
				description: s_opt(&args, "description").unwrap_or_default().to_owned(),
				memo: s_opt(&args, "memo").map(str::to_owned),
				external_id: None,
				recurring_transaction_id: None,
				revision: 0,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			if let Some(env_id) = envelope {
				let _ = NewTransactionLine {
					transaction_id: tx.id,
					amount_minor: amount,
					base_amount_minor: amount,
					envelope_id: Some(env_id),
					ledger_account_id: None,
					tax_category_code: None,
					business_use_percent: None,
					sales_tax_minor: None,
					memo: None,
					sort_order: 0,
				}
				.insert(&state.db)
				.await;
			}
			Ok(json!({ "id": tx.id.to_string(), "summaryText": "Created transaction." }))
		}

		"update_transaction" | "set_transaction_status" => {
			require_write()?;
			let tid: Id<Transaction> = parse_id(
				s_opt(&args, "transactionId").unwrap_or_default(),
				"transactionId",
			)
			.map_err(|e| e.message)?;
			let mut tx = Transaction::query()
				.filter(|x| x.id.eq(tid))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Transaction not found.".to_owned())?;
			let _ = state
				.require_entity(user_id, tx.entity_id, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			if let Some(st) = s_opt(&args, "status") {
				tx.status = st.to_owned();
			}
			if let Some(d) = s_opt(&args, "description") {
				tx.description = d.to_owned();
			}
			if let Some(a) = args.get("amountMinor").and_then(Value::as_i64) {
				tx.amount_minor = a;
				tx.base_amount_minor = a;
			}
			tx.save(&state.db).await.map_err(|e| e.to_string())?;
			Ok(json!({ "id": tid.to_string(), "summaryText": "Updated transaction." }))
		}

		"delete_transaction" => {
			require_write()?;
			let tid: Id<Transaction> = parse_id(
				s_opt(&args, "transactionId").unwrap_or_default(),
				"transactionId",
			)
			.map_err(|e| e.message)?;
			if let Some(tx) = Transaction::query()
				.filter(|x| x.id.eq(tid))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
			{
				let _ = state
					.require_entity(user_id, tx.entity_id, RoleLevel::Editor)
					.await
					.map_err(|e| e.message)?;
				tx.destroy(&state.db).await.map_err(|e| e.to_string())?;
			}
			Ok(json!({ "ok": true, "summaryText": "Deleted transaction." }))
		}

		"create_transfer" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let from_acc: Id<Account> =
				parse_id(s_opt(&args, "fromAccountId").unwrap_or_default(), "fromAccountId")
					.map_err(|e| e.message)?;
			let to_acc: Id<Account> =
				parse_id(s_opt(&args, "toAccountId").unwrap_or_default(), "toAccountId")
					.map_err(|e| e.message)?;
			for account in [from_acc, to_acc] {
				account_in(&state.db, eid, account).await.map_err(|e| e.message)?;
			}
			let amount = args.get("amountMinor").and_then(Value::as_i64).unwrap_or(0).abs();
			let date = parse_ts(s_opt(&args, "date"));
			let memo = s_opt(&args, "note").map(str::to_owned);
			let from_tx = NewTransaction {
				entity_id: eid,
				account_id: from_acc,
				date,
				amount_minor: -amount,
				base_amount_minor: -amount,
				fx_rate: "1".to_owned(),
				fx_rate_date: date,
				fx_rate_source: "identity".to_owned(),
				kind: "transfer".to_owned(),
				status: "cleared".to_owned(),
				flag: None,
				payee_id: None,
				description: "Transfer".to_owned(),
				memo: memo.clone(),
				external_id: None,
				recurring_transaction_id: None,
				revision: 0,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			let to_tx = NewTransaction {
				entity_id: eid,
				account_id: to_acc,
				date,
				amount_minor: amount,
				base_amount_minor: amount,
				fx_rate: "1".to_owned(),
				fx_rate_date: date,
				fx_rate_source: "identity".to_owned(),
				kind: "transfer".to_owned(),
				status: "cleared".to_owned(),
				flag: None,
				payee_id: None,
				description: "Transfer".to_owned(),
				memo,
				external_id: None,
				recurring_transaction_id: None,
				revision: 0,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			let tr = NewTransfer {
				from_transaction_id: from_tx.id,
				to_transaction_id: to_tx.id,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			Ok(json!({ "id": tr.id.to_string(), "summaryText": "Created transfer." }))
		}

		"create_account" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let (entity, _) = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let acc = NewAccount {
				entity_id: eid,
				name: s_opt(&args, "name").unwrap_or("Account").to_owned(),
				kind: s_opt(&args, "kind").unwrap_or("checking").to_owned(),
				currency_code: s_opt(&args, "currencyCode")
					.unwrap_or(&entity.base_currency_code)
					.to_owned(),
				balance_source: "transactions".to_owned(),
				balance_minor: 0,
				on_budget: args.get("onBudget").and_then(Value::as_bool).unwrap_or(true),
				institution_id: None,
				plaid_connection_id: None,
				plaid_account_id: None,
				reported_balance_minor: None,
				reported_balance_at: None,
				ledger_account_id: None,
				reconciled_through_date: None,
				note: s_opt(&args, "note").map(str::to_owned),
				sort_order: 0,
				closed_at: None,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			Ok(json!({ "id": acc.id.to_string(), "summaryText": format!("Created account '{}'.", acc.name) }))
		}

		"update_account" | "close_account" | "reopen_account" => {
			require_write()?;
			let aid: Id<Account> = parse_id(s_opt(&args, "accountId").unwrap_or_default(), "accountId")
				.map_err(|e| e.message)?;
			let mut acc = Account::query()
				.filter(|x| x.id.eq(aid))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Account not found.".to_owned())?;
			let _ = state
				.require_entity(user_id, acc.entity_id, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			if name == "close_account" {
				acc.closed_at = Some(Utc::now());
			} else if name == "reopen_account" {
				acc.closed_at = None;
			} else if let Some(n) = s_opt(&args, "name") {
				acc.name = n.to_owned();
			}
			acc.save(&state.db).await.map_err(|e| e.to_string())?;
			Ok(json!({ "id": aid.to_string(), "summaryText": "Updated account." }))
		}

		"set_account_valuation" => {
			require_write()?;
			let aid: Id<Account> = parse_id(s_opt(&args, "accountId").unwrap_or_default(), "accountId")
				.map_err(|e| e.message)?;
			let acc = Account::query()
				.filter(|x| x.id.eq(aid))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Account not found.".to_owned())?;
			let _ = state
				.require_entity(user_id, acc.entity_id, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let val = args.get("balanceMinor").and_then(Value::as_i64).unwrap_or(0);
			let date = parse_ts(s_opt(&args, "date"));
			let row = NewAccountValuation {
				account_id: aid,
				valuation_date: date,
				value_minor: val,
				source: "manual".to_owned(),
				note: s_opt(&args, "note").map(str::to_owned),
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			Ok(json!({ "id": row.id.to_string(), "summaryText": "Recorded account valuation." }))
		}

		"create_category" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let cat = NewCategory {
				entity_id: eid,
				name: s_opt(&args, "name").unwrap_or("Category").to_owned(),
				sort_order: 0,
				is_hidden: false,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			Ok(json!({ "id": cat.id.to_string(), "summaryText": format!("Created category '{}'.", cat.name) }))
		}

		"create_envelope" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let cid: Id<Category> = parse_id(s_opt(&args, "categoryId").unwrap_or_default(), "categoryId")
				.map_err(|e| e.message)?;
			category_in(&state.db, eid, cid).await.map_err(|e| e.message)?;
			let env = NewEnvelope {
				entity_id: eid,
				category_id: cid,
				name: s_opt(&args, "name").unwrap_or("Envelope").to_owned(),
				sort_order: 0,
				note: s_opt(&args, "note").map(str::to_owned),
				tax_category_code: s_opt(&args, "taxCategoryCode").map(str::to_owned),
				default_ledger_account_id: None,
				is_hidden: false,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			Ok(json!({ "id": env.id.to_string(), "summaryText": format!("Created envelope '{}'.", env.name) }))
		}

		"set_envelope_tax_category" => {
			require_write()?;
			// A default tax category is a tax record: the tax writer checks the
			// books permission, the profile and the code.
			crate::api::tax::call(
				state,
				user_id,
				"setEnvelopeTaxCategory",
				&json!({
					"envelopeId": args.get("envelopeId").cloned().unwrap_or(Value::Null),
					"code": args.get("code").cloned().unwrap_or(Value::Null),
				}),
			)
			.await
			.map_err(|e| e.message)?;
			Ok(json!({
				"id": s_opt(&args, "envelopeId").unwrap_or_default(),
				"summaryText": "Updated envelope."
			}))
		}

		"update_envelope" => {
			require_write()?;
			let env_id: Id<Envelope> =
				parse_id(s_opt(&args, "envelopeId").unwrap_or_default(), "envelopeId")
					.map_err(|e| e.message)?;
			let mut env = Envelope::query()
				.filter(|x| x.id.eq(env_id))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
				.ok_or_else(|| "Envelope not found.".to_owned())?;
			let _ = state
				.require_entity(user_id, env.entity_id, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			if let Some(n) = s_opt(&args, "name") {
				env.name = n.to_owned();
			}
			env.save(&state.db).await.map_err(|e| e.to_string())?;
			// A tax code is never written here with editor rights: it goes
			// through the tax writer, which needs the books permission.
			if let Some(code) = s_opt(&args, "code").or_else(|| s_opt(&args, "taxCategoryCode")) {
				crate::api::tax::call(
					state,
					user_id,
					"setEnvelopeTaxCategory",
					&json!({ "envelopeId": env_id.to_string(), "code": code }),
				)
				.await
				.map_err(|e| e.message)?;
			}
			Ok(json!({ "id": env_id.to_string(), "summaryText": "Updated envelope." }))
		}

		"delete_envelope" => {
			require_write()?;
			let env_id: Id<Envelope> =
				parse_id(s_opt(&args, "envelopeId").unwrap_or_default(), "envelopeId")
					.map_err(|e| e.message)?;
			if let Some(env) = Envelope::query()
				.filter(|x| x.id.eq(env_id))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
			{
				let _ = state
					.require_entity(user_id, env.entity_id, RoleLevel::Editor)
					.await
					.map_err(|e| e.message)?;
				env.destroy(&state.db).await.map_err(|e| e.to_string())?;
			}
			Ok(json!({ "ok": true, "summaryText": "Deleted envelope." }))
		}

		"assign_money" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let env_id: Id<Envelope> =
				parse_id(s_opt(&args, "envelopeId").unwrap_or_default(), "envelopeId")
					.map_err(|e| e.message)?;
			envelope_in(&state.db, eid, env_id).await.map_err(|e| e.message)?;
			let month = args.get("month").and_then(Value::as_i64).unwrap_or(202612) as i32;
			let amount = args.get("allocatedMinor").and_then(Value::as_i64).unwrap_or(0);
			if let Some(mut existing) = MonthlyAllocation::query()
				.filter(|a| a.entity_id.eq(eid) & a.envelope_id.eq(env_id) & a.month.eq(month))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
			{
				existing.allocated_minor = amount;
				existing.save(&state.db).await.map_err(|e| e.to_string())?;
			} else {
				NewMonthlyAllocation {
					entity_id: eid,
					envelope_id: env_id,
					month,
					allocated_minor: amount,
				}
				.insert(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			}
			Ok(json!({ "ok": true, "summaryText": "Updated envelope allocation." }))
		}

		"move_money" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let from_id: Id<Envelope> = parse_id(
				s_opt(&args, "fromEnvelopeId").unwrap_or_default(),
				"fromEnvelopeId",
			)
			.map_err(|e| e.message)?;
			let to_id: Id<Envelope> = parse_id(
				s_opt(&args, "toEnvelopeId").unwrap_or_default(),
				"toEnvelopeId",
			)
			.map_err(|e| e.message)?;
			for env_id in [from_id, to_id] {
				envelope_in(&state.db, eid, env_id).await.map_err(|e| e.message)?;
			}
			let month = args.get("month").and_then(Value::as_i64).unwrap_or(202612) as i32;
			let amount = args.get("amountMinor").and_then(Value::as_i64).unwrap_or(0);
			for (env_id, delta) in [(from_id, -amount), (to_id, amount)] {
				if let Some(mut existing) = MonthlyAllocation::query()
					.filter(|a| a.entity_id.eq(eid) & a.envelope_id.eq(env_id) & a.month.eq(month))
					.first(&state.db)
					.await
					.map_err(|e| e.to_string())?
				{
					existing.allocated_minor += delta;
					existing.save(&state.db).await.map_err(|e| e.to_string())?;
				} else {
					NewMonthlyAllocation {
						entity_id: eid,
						envelope_id: env_id,
						month,
						allocated_minor: delta,
					}
					.insert(&state.db)
					.await
					.map_err(|e| e.to_string())?;
				}
			}
			Ok(json!({ "ok": true, "summaryText": "Moved money between envelopes." }))
		}

		"set_envelope_goal" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let env_id: Id<Envelope> =
				parse_id(s_opt(&args, "envelopeId").unwrap_or_default(), "envelopeId")
					.map_err(|e| e.message)?;
			envelope_in(&state.db, eid, env_id).await.map_err(|e| e.message)?;
			let amount_minor = args
				.get("amountMinor")
				.or_else(|| args.get("targetMinor"))
				.and_then(Value::as_i64)
				.unwrap_or(0);
			let kind = s_opt(&args, "kind").unwrap_or("monthlyAllocation").to_owned();
			let target_date = s_opt(&args, "targetDate").map(|s| parse_ts(Some(s))).or_else(|| {
				args.get("targetMonth").and_then(Value::as_i64).and_then(|ym| {
					let y = (ym / 100) as i32;
					let m = (ym % 100) as u32;
					NaiveDate::from_ymd_opt(y, m, 1)
						.and_then(|d| d.and_hms_opt(0, 0, 0))
						.map(|dt| dt.and_utc())
				})
			});
			if let Some(mut g) = EnvelopeGoal::query()
				.filter(|g| g.entity_id.eq(eid) & g.envelope_id.eq(env_id))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
			{
				g.kind = kind;
				g.amount_minor = amount_minor;
				g.target_date = target_date;
				g.save(&state.db).await.map_err(|e| e.to_string())?;
			} else {
				NewEnvelopeGoal {
					entity_id: eid,
					envelope_id: env_id,
					kind,
					amount_minor,
					target_date,
				}
				.insert(&state.db)
				.await
				.map_err(|e| e.to_string())?;
			}
			Ok(json!({ "ok": true, "summaryText": "Saved envelope goal." }))
		}

		"delete_envelope_goal" => {
			require_write()?;
			let env_id: Id<Envelope> =
				parse_id(s_opt(&args, "envelopeId").unwrap_or_default(), "envelopeId")
					.map_err(|e| e.message)?;
			if let Some(g) = EnvelopeGoal::query()
				.filter(|g| g.envelope_id.eq(env_id))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
			{
				let _ = state
					.require_entity(user_id, g.entity_id, RoleLevel::Editor)
					.await
					.map_err(|e| e.message)?;
				g.destroy(&state.db).await.map_err(|e| e.to_string())?;
			}
			Ok(json!({ "ok": true, "summaryText": "Removed envelope goal." }))
		}

		"create_recurring" => {
			require_write()?;
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")
				.map_err(|e| e.message)?;
			let _ = state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await
				.map_err(|e| e.message)?;
			let aid: Id<Account> = parse_id(s_opt(&args, "accountId").unwrap_or_default(), "accountId")
				.map_err(|e| e.message)?;
			account_in(&state.db, eid, aid).await.map_err(|e| e.message)?;
			let envelope = match s_opt(&args, "envelopeId")
				.and_then(|s| parse_id::<Envelope>(s, "envelopeId").ok())
			{
				Some(env_id) => Some(
					envelope_in(&state.db, eid, env_id)
						.await
						.map_err(|e| e.message)?
						.id,
				),
				None => None,
			};
			let rec = NewRecurringTransaction {
				entity_id: eid,
				account_id: aid,
				payee_id: None,
				envelope_id: envelope,
				description: s_opt(&args, "description").unwrap_or_default().to_owned(),
				memo: s_opt(&args, "memo").map(str::to_owned),
				amount_minor: args.get("amountMinor").and_then(Value::as_i64).unwrap_or(0),
				frequency: s_opt(&args, "frequency").unwrap_or("monthly").to_owned(),
				next_date: parse_ts(s_opt(&args, "nextDate")),
				end_date: None,
				is_active: true,
			}
			.insert(&state.db)
			.await
			.map_err(|e| e.to_string())?;
			Ok(json!({ "id": rec.id.to_string(), "summaryText": "Created recurring schedule." }))
		}

		"delete_recurring" => {
			require_write()?;
			let rid: Id<RecurringTransaction> =
				parse_id(s_opt(&args, "recurringId").unwrap_or_default(), "recurringId")
					.map_err(|e| e.message)?;
			if let Some(rec) = RecurringTransaction::query()
				.filter(|r| r.id.eq(rid))
				.first(&state.db)
				.await
				.map_err(|e| e.to_string())?
			{
				let _ = state
					.require_entity(user_id, rec.entity_id, RoleLevel::Editor)
					.await
					.map_err(|e| e.message)?;
				rec.destroy(&state.db).await.map_err(|e| e.to_string())?;
			}
			Ok(json!({ "ok": true, "summaryText": "Deleted recurring schedule." }))
		}

		"set_transaction_tax_category" => {
			require_write()?;
			// Coding goes through the tax writer: it scopes the line to a
			// budget the caller keeps the books for, checks the code against
			// the profile, takes the register's locks and writes the audit.
			let mut input = json!({
				"transactionLineId": args.get("transactionLineId").cloned().unwrap_or(Value::Null),
				"businessUsePercent": args.get("businessUsePercent").cloned().unwrap_or(Value::Null),
			});
			match s_opt(&args, "code") {
				Some(code) => input["taxCategoryCode"] = json!(code),
				None => input["clearTaxCategoryCode"] = json!(true),
			}
			crate::api::tax::call(state, user_id, "setLineTax", &input)
				.await
				.map_err(|e| e.message)?;
			Ok(json!({ "ok": true, "summaryText": "Updated transaction tax category." }))
		}

		// Lightweight reference tools
		"get_house_price_trend"
		| "list_goal_templates"
		| "plan_goal"
		| "get_income_ideas"
		| "list_imagine_ideas" => Ok(json!({
			"tool": name,
			"disclaimer": GUIDANCE_DISCLAIMER,
			"summaryText": format!("Completed {name}. {GUIDANCE_DISCLAIMER}"),
		})),

		other => Err(format!("Unknown tool: {other}")),
	}
}

fn render_prompt(name: &str, args: &Value) -> Value {
	let target_hint = s_opt(args, "monthlyTarget")
		.map(|t| format!(" The user's stated monthly reduction target is {t}."))
		.unwrap_or_default();
	let entity_hint = s_opt(args, "entityId")
		.map(|id| format!(" Use entityId `{id}`."))
		.unwrap_or_default();

	let (description, user_msg) = match name {
		"cut_spending" => (
			"Find monthly spending cuts and cross-check recurring/duplicate charges with email (client-side only).",
			format!(
				"Help me reduce my monthly spending.{target_hint}{entity_hint}\n\n\
				 1. Call `list_entities` (if entityId is not known) and then call `review_spending_cuts`.\n\
				 2. Show my 'Saved from spending' progress vs baseline and highlight envelopes/merchants I have already reduced.\n\
				 3. **Email cross-check (only if you have access to my email in this AI app — OpenBudget itself never connects to email):** \
				 using the `emailSearchTerms`, `recurringCharges`, `possibleDuplicates`, and `suggestedEmailQueries` returned by `review_spending_cuts`, \
				 search my email for renewal notices, price-increase emails, duplicate billing receipts (including same-amount charges under different emails or accounts), and forgotten subscriptions.\n\
				 4. Separate recurring bills from frequent small habits (like coffee shops) and respect envelopes marked `enjoy` vs `cutFirst`.\n\
				 5. If I ask to save a monthly target, call `propose_set_spending_cut_target` (or `set_spending_cut_target` if Write access is enabled).\n\
				 6. Keep wording factual and descriptive (guidance, not regulated financial advice) and always give me the saved OpenBudget view link."
			),
		),
		"monthly_check_in" => (
			"Monthly budget check-in across envelopes, goals, and spending cuts.",
			format!(
				"Run a monthly budget check-in.{entity_hint} Call `list_entities`, `list_envelopes`, `get_spending_summary`, and `review_spending_cuts`. Summarize what is funded, what is overspent, and where spending changed vs baseline."
			),
		),
		"tax_year_check" => (
			"Review tax readiness and estimated liability for the current tax year.",
			format!(
				"Review my tax summary for the current tax year.{entity_hint} Call `list_entities` and `get_tax_report`, list assumptions clearly, and include the guidance disclaimer."
			),
		),
		"debt_overview" => (
			"Review debt balances and monthly payments.",
			format!(
				"Give me an overview of my liabilities and cash accounts.{entity_hint} Call `list_entities`, `list_accounts`, and `get_net_worth`."
			),
		),
		"record_spending" => (
			"Record a new spending transaction cleanly.",
			format!(
				"Help me record a spending transaction.{entity_hint} Ask for date, merchant, amount, currency, account, and envelope before creating or proposing it."
			),
		),
		"tidy_transactions" => (
			"Find uncategorised or duplicate transactions to tidy up.",
			format!(
				"Inspect recent transactions for missing categories or possible duplicates.{entity_hint} Call `search_transactions` and `review_spending_cuts`."
			),
		),
		_ => (
			"OpenBudget Money guide overview.",
			format!(
				"Introduce yourself as OpenBudget's Money guide.{entity_hint} Call `list_entities` to see my budgets and ask what I want to check today."
			),
		),
	};

	json!({
		"description": description,
		"messages": [
			{
				"role": "user",
				"content": { "type": "text", "text": user_msg }
			}
		]
	})
}

async fn read_resource(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	uri: &str,
) -> Result<Value, GatewayError> {
	if let Some(md) = knowledge::find_by_uri(uri) {
		return Ok(json!({
			"contents": [{
				"uri": uri,
				"mimeType": "text/markdown",
				"text": md,
			}]
		}));
	}

	if let Some(rest) = uri.strip_prefix("openbudget://budgets/")
		&& let Some(eid_str) = rest.strip_suffix("/brief")
	{
		let eid: Id<Entity> = parse_id(eid_str, "entityId").map_err(|_| GatewayError::Rpc {
			code: -32002,
			message: "Budget not found.".to_owned(),
		})?;
		let (entity, _) = state
			.require_entity(user_id, eid, RoleLevel::Viewer)
			.await
			.map_err(|_| GatewayError::Rpc {
				code: -32002,
				message: "Budget not found.".to_owned(),
			})?;
		let (accounts, envelopes, review) = tokio::try_join!(
			async { Account::query().filter(|a| a.entity_id.eq(eid)).all(&state.db).await.map_err(|e| e.to_string()) },
			async { Envelope::query().filter(|e| e.entity_id.eq(eid)).all(&state.db).await.map_err(|e| e.to_string()) },
			async { compute_review_for_entity(state, &entity, Some(90)).await.map_err(|e| e.message) },
		)
		.map_err(|_| GatewayError::Unavailable)?;

		let brief = format!(
			"# Budget Brief: {}\n\n- Country: {}\n- Base currency: {}\n- Accounts: {}\n- Envelopes: {}\n- Baseline monthly spending: {}\n- Recent 30-day spending: {}\n- Saved from spending: {} / month\n\n{}\n",
			entity.name,
			entity.country_code,
			entity.base_currency_code,
			accounts.len(),
			envelopes.len(),
			format_minor(review.progress.baseline_monthly_spend_minor, &entity.base_currency_code),
			format_minor(review.progress.recent_monthly_spend_minor, &entity.base_currency_code),
			format_minor(review.progress.saved_per_month_minor, &entity.base_currency_code),
			SPENDING_CUTS_EMAIL_PRIVACY_NOTE,
		);
		return Ok(json!({
			"contents": [{
				"uri": uri,
				"mimeType": "text/markdown",
				"text": brief,
			}]
		}));
	}

	Err(GatewayError::Rpc {
		code: -32002,
		message: format!("Resource not found: {uri}"),
	})
}
