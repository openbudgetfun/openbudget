//! The tools an AI app reads answer with the app's own figures, in text and
//! in `structuredContent`, and a refusal is a result the model can read.

use openbudget_db::AgentView;
use serde_json::Value;
use serde_json::json;

use super::World;
use super::accepted;
use super::big_stack;
use super::ok;
use super::post;
use super::refused;
use super::rpc;
use super::tax_profile;
use super::tool;
use super::uuid;
use super::world;

/// The structured answer of a tool call that must work. Its text block must
/// carry the same JSON, less the view, for clients that read only text.
async fn answer(w: &World, token: &str, name: &str, args: Value) -> Value {
	let res = tool(&w.mcp, token, name, args.clone()).await;
	assert!(accepted(&res), "{name} {args}: {res}");
	let structured = res["result"]["structuredContent"].clone();
	assert!(structured["viewProblems"].is_null(), "{name}: {}", structured["viewProblems"]);
	if structured["view"].is_null() {
		let text = res["result"]["content"][0]["text"].as_str().unwrap();
		assert_eq!(serde_json::from_str::<Value>(text).unwrap(), structured, "{name}");
	}
	structured
}

/// The message of a tool call that must be refused, as a tool result.
async fn refusal(w: &World, token: &str, name: &str, args: Value) -> String {
	let res = tool(&w.mcp, token, name, args.clone()).await;
	assert!(refused(&res), "{name} {args}: {res}");
	assert!(res["error"].is_null(), "{name}: a tool error, not a protocol error: {res}");
	res["result"]["content"][0]["text"].as_str().unwrap().to_owned()
}

/// Alice's budget with a second, dollar account, a closed one, a loan and
/// £500 assigned to rent.
async fn furnished() -> (World, Value) {
	let w = world().await;
	let (eid, session) = (w.alice.entity.clone(), w.alice.session.clone());
	let post = async |path: &str, args: Value| ok(&w.api, &session, path, args).await;
	let account = |name: &str, kind: &str, currency: &str, opening: i64, plan: bool| {
		json!({"entityId":eid,"name":name,"kind":kind,"currencyCode":currency,"onBudget":plan,"openingBalanceMinor":opening})
	};
	post("/account/create", account("Savings", "savings", "GBP", 480_000, true)).await;
	post("/account/create", account("Car loan", "loan", "GBP", -120_000, false)).await;
	let old = post("/account/create", account("Old", "checking", "GBP", 0, true)).await;
	post("/account/close", json!({"accountId":old["id"]})).await;
	let month = post("/budget/getMonth", json!({"entityId":eid,"month":this_month()})).await;
	assert_eq!(month["entityId"], json!(eid));
	post(
		"/budget/setAllocations",
		json!({"entityId":eid,"month":this_month(),"allocations":[{"envelopeId":w.alices.envelope,"allocatedMinor":50_000}]}),
	)
	.await;
	let month = post("/budget/getMonth", json!({"entityId":eid,"month":this_month()})).await;
	(w, month)
}

fn this_month() -> i32 {
	use chrono::Datelike;
	let today = chrono::Utc::now().date_naive();
	today.year() * 100 + i32::try_from(today.month()).unwrap()
}

#[test]
fn the_reads_answer_with_the_apps_figures() {
	big_stack(the_reads_answer_with_the_apps_figures_body);
}

async fn the_reads_answer_with_the_apps_figures_body() {
	let (w, month) = furnished().await;
	let (eid, token) = (&w.alice.entity, &w.alice.token);
	let id = json!({"entityId":eid});

	let entities = answer(&w, token, "list_entities", json!({})).await;
	assert_eq!(entities["entities"].as_array().unwrap().len(), 1);
	assert_eq!(entities["entities"][0]["id"], json!(eid));
	assert_eq!(entities["entities"][0]["role"], "owner");
	assert_eq!(entities["entities"][0]["isArchived"], false);

	let worth = answer(&w, token, "get_net_worth", id.clone()).await;
	let report = ok(&w.api, &w.alice.session, "/report/netWorth", json!({"entityIds":[eid]})).await;
	for key in ["netWorthMinor", "assetsMinor", "liabilitiesMinor", "currencyCode", "isComplete", "asOf"] {
		assert_eq!(worth[key], report[key], "{key}");
	}
	assert_eq!(worth["netWorthMinor"], 480_000 - 120_000 - 1_200);
	assert_eq!(worth["entities"][0]["netWorthMinor"], report["netWorthMinor"]);
	// Without a budget it covers every one the person counts.
	let whole = answer(&w, token, "get_net_worth", json!({})).await;
	assert_eq!(whole["netWorthMinor"], worth["netWorthMinor"]);

	let accounts = answer(&w, token, "list_accounts", id.clone()).await;
	let names = |found: &Value| -> Vec<String> {
		found["accounts"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap().to_owned()).collect()
	};
	assert_eq!(names(&accounts), ["Current", "Savings", "Car loan"]);
	let all = answer(&w, token, "list_accounts", json!({"entityId":eid,"includeClosed":true})).await;
	assert_eq!(names(&all).len(), 4);
	let savings = &accounts["accounts"][1];
	assert_eq!((&savings["balanceMinor"], &savings["closed"]), (&json!(480_000), &json!(false)));
	let one = answer(&w, token, "get_account", json!({"accountId":savings["id"]})).await;
	assert_eq!(one["account"]["name"], "Savings");
	assert_eq!(one["balances"]["balanceMinor"], 480_000);

	let plan = answer(&w, token, "list_envelopes", id.clone()).await;
	assert_eq!(plan["month"], this_month());
	assert_eq!(plan["readyToAssignMinor"], month["summary"]["readyToAssignMinor"]);
	assert_eq!(plan["assignedMinor"], 50_000);
	let rent = &plan["envelopes"][0];
	assert_eq!((&rent["name"], &rent["category"]), (&json!("Rent"), &json!("Bills")));
	assert_eq!((&rent["assignedMinor"], &rent["activityMinor"]), (&json!(50_000), &json!(-1_200)));
	assert_eq!(rent["availableMinor"], 48_800);
	let before = answer(&w, token, "list_envelopes", json!({"entityId":eid,"month":202401})).await;
	assert_eq!((&before["month"], &before["assignedMinor"]), (&json!(202_401), &json!(0)));

	let categories = answer(&w, token, "list_categories", id.clone()).await;
	assert_eq!(categories["categories"][0]["envelopes"][0]["id"], json!(w.alices.envelope));

	let transaction = answer(&w, token, "get_transaction", json!({"transactionId":w.alices.transaction})).await;
	assert_eq!(transaction["lines"][0]["id"], json!(w.alices.line));
	assert_eq!(transaction["transaction"]["amountMinor"], -1_200);
	let found = answer(&w, token, "search_transactions", json!({"entityId":eid,"query":"rent"})).await;
	assert_eq!(found["transactions"].as_array().unwrap().len(), 1, "{found}");
	let none = answer(&w, token, "search_transactions", json!({"entityId":eid,"toDate":"2020-01-01"})).await;
	assert!(none["transactions"].as_array().unwrap().is_empty(), "{none}");
}

#[test]
fn proposals_need_no_budget_beyond_the_line_and_list_by_state() {
	big_stack(proposals_need_no_budget_beyond_the_line_and_list_by_state_body);
}

/// The catalogue's tax proposals name only the line or the envelope.
async fn proposals_need_no_budget_beyond_the_line_and_list_by_state_body() {
	let w = world().await;
	tax_profile(&w).await;
	let (eid, token) = (&w.alice.entity, &w.alice.token);
	let args = json!({"transactionLineId":w.alices.line,"code":"gb.co.turnover","reason":"Sales"});
	let proposed = answer(&w, token, "propose_transaction_tax_category", args).await;
	assert_eq!(proposed["status"], "pending");
	let pending = answer(&w, token, "list_proposals", json!({"entityId":eid})).await;
	assert_eq!(pending["proposals"][0]["id"], proposed["proposalId"]);
	let dismissed = answer(&w, token, "dismiss_proposal", json!({"proposalId":proposed["proposalId"]})).await;
	assert_eq!(dismissed["status"], "dismissed");
	let pending = answer(&w, token, "list_proposals", json!({"entityId":eid})).await;
	assert_eq!(pending["proposals"], json!([]));
	let all = answer(&w, token, "list_proposals", json!({"entityId":eid,"pendingOnly":false})).await;
	assert_eq!(all["proposals"][0]["status"], "dismissed");
}

#[test]
fn a_what_if_starts_from_the_budget_and_adds_the_scenarios() {
	big_stack(a_what_if_starts_from_the_budget_and_adds_the_scenarios_body);
}

async fn a_what_if_starts_from_the_budget_and_adds_the_scenarios_body() {
	let (w, _) = furnished().await;
	let (eid, token) = (&w.alice.entity, &w.alice.token);
	let scenarios = json!([
		{"label":"A windfall","events":[{"label":"Bonus","kind":"oneOff","amountMinor":100_000}]},
		{"label":"A new cost","events":[{"label":"Nursery","kind":"monthly","amountMinor":-50_000}]},
	]);
	let out = answer(
		&w,
		token,
		"forecast_what_if",
		json!({"entityId":eid,"months":24,"monthlyIncomeMinor":0,"scenarios":scenarios}),
	)
	.await;
	// Cash is the on-budget accounts; the loan counts against net worth.
	assert_eq!(out["baseline"]["cashMinor"], 480_000 - 1_200);
	assert_eq!(out["baseline"]["debtMinor"], 120_000);
	assert_eq!(out["baseline"]["monthlyIncomeMinor"], 0);
	let today = out["today"]["endNetWorthMinor"].as_i64().unwrap();
	assert_eq!(out["scenarios"][0]["netWorthDifferenceMinor"], 100_000);
	assert_eq!(out["scenarios"][0]["endNetWorthMinor"], today + 100_000);
	assert_eq!(out["scenarios"][1]["netWorthDifferenceMinor"], -50_000 * 24);
	assert_eq!(out["scenarios"][1]["firstMonthCashBelowZero"], 10);
	assert_eq!(out["yearly"].as_array().unwrap().len(), 2);
	assert_eq!(out["view"]["title"], "What if: A windfall or A new cost");
	assert!(
		!out["view"]["document"].as_str().unwrap().contains("windfall"),
		"labels stay in the data"
	);

	// The saved view opens in the app and names the token that made it.
	let view = AgentView::query()
		.filter(|v| v.id.eq(uuid::<AgentView>(out["viewId"].as_str().unwrap())))
		.one(&w.db)
		.await
		.unwrap();
	assert_eq!(view.entity_id, Some(uuid(eid)));
	let names: Vec<String> = openbudget_db::AgentAccessToken::query()
		.filter(|t| t.user_id.eq(uuid::<leptoskit_auth::Account>(&w.alice.user)))
		.all(&w.db)
		.await
		.unwrap()
		.into_iter()
		.map(|t| t.name)
		.collect();
	assert!(names.contains(&view.app_name.unwrap()), "{names:?}");

	for (args, says) in [
		(json!({"entityId":eid}), "scenarios"),
		(json!({"entityId":eid,"scenarios":[]}), "scenarios"),
		(json!({"entityId":eid,"months":601,"scenarios":scenarios}), "months"),
		(
			json!({"entityId":eid,"scenarios":[{"label":"x","events":[{"label":"y","kind":"lottery","amountMinor":1}]}]}),
			"lottery",
		),
	] {
		let message = refusal(&w, token, "forecast_what_if", args).await;
		assert!(message.contains(says), "{says}: {message}");
	}
}

#[test]
fn the_planners_answer_the_question_that_was_asked() {
	big_stack(the_planners_answer_the_question_that_was_asked_body);
}

async fn the_planners_answer_the_question_that_was_asked_body() {
	let (w, _) = furnished().await;
	let (eid, token) = (&w.alice.entity, &w.alice.token);
	let ask = async |name: &str, args: Value| answer(&w, token, name, args).await;

	let pay = async |gross: i64| {
		let out = ask("estimate_take_home", json!({"entityId":eid,"grossAnnualMinor":gross})).await;
		out["netMonthlyMinor"].as_i64().unwrap_or_else(|| panic!("{out}"))
	};
	assert!(pay(6_000_000).await > pay(3_000_000).await);

	let home = async |price: i64| {
		ask("plan_home_purchase", json!({"entityId":eid,"priceMinor":price,"depositMinor":3_000_000,"termMonths":300,"initialRateBps":500,"initialMonths":60,"repayment":"repayment","buyerType":"firstTime"})).await
	};
	let (small, large) = (home(20_000_000).await, home(40_000_000).await);
	assert_ne!(small, large);
	assert!(small.to_string().contains("disclaimerKey") || small.to_string().contains("signpost"), "{small}");

	let templates = ask("list_goal_templates", json!({"entityId":eid})).await;
	assert!(templates.to_string().len() > 200, "{templates}");

	let imagined = ask(
		"imagine_future",
		json!({"entityId":eid,"title":"The raise","changes":[{"kind":"salary","label":"New job","amountMinor":6_000_000}]}),
	)
	.await;
	assert_eq!(imagined["title"], "The raise");
	assert!(imagined["url"].as_str().unwrap().contains("/views/"));
	assert_eq!(imagined["view"]["data"]["takeHomeImagined"].as_i64().unwrap(), {
		let minor = imagined["takeHomeImagined"]["netMonthlyMinor"].as_i64().unwrap();
		(minor + 50) / 100
	});
}

#[test]
fn a_refusal_is_a_result_and_never_shows_the_servers_own_errors() {
	big_stack(a_refusal_is_a_result_and_never_shows_the_servers_own_errors_body);
}

async fn a_refusal_is_a_result_and_never_shows_the_servers_own_errors_body() {
	let w = world().await;
	let catalog: Value = serde_json::from_str(include_str!("../../catalog.json")).unwrap();
	for entry in catalog["tools"].as_array().unwrap() {
		let name = entry["name"].as_str().unwrap();
		if entry["inputSchema"]["required"].as_array().is_none_or(Vec::is_empty) {
			continue;
		}
		let message = refusal(&w, &w.alice.token, name, json!({})).await;
		assert!(
			!message.is_empty() && !message.contains("Something went wrong"),
			"{name} without its arguments: {message}"
		);
	}
	let message = refusal(&w, &w.alice.token, "show_view", json!({"title":"Only a title"})).await;
	assert_eq!(message, "document is required.");
}

#[test]
fn prompts_and_resources_carry_the_guides_rules_and_the_budgets_brief() {
	big_stack(prompts_and_resources_carry_the_guides_rules_and_the_budgets_brief_body);
}

async fn prompts_and_resources_carry_the_guides_rules_and_the_budgets_brief_body() {
	let w = world().await;
	let eid = &w.alice.entity;
	let ask = async |token: &str, method: &str, params: Value| post(&w.mcp, Some(token), rpc(method, params), &[]).await.2;
	let text = |res: &Value| {
		res["result"]["messages"][0]["content"]["text"]
			.as_str()
			.unwrap_or_else(|| panic!("{res}"))
			.to_owned()
	};
	let read = async |token: &str, uri: &str| ask(token, "resources/read", json!({"uri":uri})).await;

	let guide = ask(&w.alice.token, "prompts/get", json!({"name":"money_guide","arguments":{"entityId":eid}})).await;
	let guide = text(&guide);
	assert!(guide.contains("This connection has full control") && guide.contains("Jurisdiction"), "{guide}");
	let check_in = async |args: Value| {
		ask(&w.alice.token, "prompts/get", json!({"name":"monthly_check_in","arguments":args})).await
	};
	assert!(text(&check_in(json!({"entityId":eid,"month":"202611"})).await).contains("in month 202611"));
	assert!(check_in(json!({})).await["error"].is_object());
	assert!(check_in(json!({"entityId":eid,"month":"soon"})).await["error"].is_object());

	let uri = format!("openbudget://budgets/{eid}/brief");
	let brief = read(&w.alice.token, &uri).await;
	assert!(brief["result"]["contents"][0]["text"].as_str().unwrap().contains("base currency GBP"), "{brief}");
	assert!(read(&w.bob.token, &uri).await["error"].is_object(), "someone else's budget is missing");

	let card = read(&w.alice.token, "openbudget://knowledge/gb-company-ct-marginal-relief").await;
	assert!(card["result"]["contents"][0]["text"].as_str().unwrap().contains("Cite as [^gb-company-ct-marginal-relief]"));
	assert!(read(&w.alice.token, "openbudget://knowledge/not-a-card").await["error"].is_object());

	// Every resource the server lists can be read.
	let listed = ask(&w.alice.token, "resources/list", json!({})).await;
	for resource in listed["result"]["resources"].as_array().unwrap() {
		let uri = resource["uri"].as_str().unwrap();
		let res = read(&w.alice.token, uri).await;
		assert!(!res["result"]["contents"][0]["text"].as_str().unwrap_or_default().is_empty(), "{uri}: {res}");
	}
}

