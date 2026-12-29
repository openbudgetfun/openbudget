use super::{Mcp, post, rpc};
use axum::{
	Router,
	body::{Body, to_bytes},
	http::{Request, StatusCode, header},
};
use openbudget_db::{Account, Id, NewEntity, NewEntityMember, Transaction};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn api(router: &Router, token: &str, path: &str, args: Value) -> (StatusCode, Value) {
	// Run each request in its own task, as in the native server.
	let response = tokio::spawn(
		router.clone().oneshot(
			Request::post(path)
				.header(header::AUTHORIZATION, format!("Bearer {token}"))
				.header(header::CONTENT_TYPE, "application/json")
				.body(Body::from(args.to_string()))
				.unwrap(),
		),
	)
	.await
	.unwrap()
	.unwrap();
	let status = response.status();
	let data = to_bytes(response.into_body(), usize::MAX).await.unwrap();
	(status, serde_json::from_slice(&data).unwrap_or_default())
}
async fn pat(router: &Router, token: &str, propose: bool) -> String {
	let (status, data) = api(
		router,
		token,
		"/agentToken/create",
		json!({"name":"Example","canPropose":propose,"canWrite":false}),
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	data["token"].as_str().unwrap().into()
}
async fn tool(router: &Router, token: &str, name: &str, args: Value) -> Value {
	let router = router.clone();
	let token = token.to_owned();
	let body = rpc("tools/call", json!({"name":name,"arguments":args}));
	tokio::spawn(async move { post(&router, Some(&token), body, &[]).await.2 })
		.await
		.unwrap()
}
fn content(res: &Value) -> &Value {
	assert!(
		res["error"].is_null() && res["result"]["isError"] != true,
		"{res}"
	);
	&res["result"]["structuredContent"]
}

#[tokio::test]
async fn private_decision_reopens_across_mcp_and_app_without_moving_money() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let state = crate::BackendState::new(
		db.clone(),
		"https://example.org",
		b"synthetic-purchase-decision-test",
		None,
	)
	.unwrap();
	let api_router: Router = crate::api::router(state.clone());
	let mcp: Router = Mcp::from_state(state.clone()).unwrap().router();
	let register = |email: &'static str| {
		let state = state.clone();
		tokio::spawn(async move {
			crate::api::auth::register_email_password(
				&state,
				email,
				"Example-password-ForTests-47!",
				&leptoskit_auth::RequestInfo::default(),
			)
			.await
			.unwrap()
		})
	};
	let owner = register("owner@example.org").await.unwrap();
	let other = register("other@example.org").await.unwrap();
	let owner_id =
		openbudget_db::Id::from_uuid(uuid::Uuid::parse_str(&owner.auth_user_id).unwrap());

	let entity = NewEntity {
		owner_id,
		name: "Studio".into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&db)
	.await
	.unwrap();

	let entity_id = entity.id.to_string();
	let eid = entity_id.as_str();
	let propose = pat(&api_router, &owner.token, true).await;
	let read = pat(&api_router, &owner.token, false).await;
	let outsider = pat(&api_router, &other.token, true).await;
	let app = |op: &'static str, request: Value| {
		let router = api_router.clone();
		let token = owner.token.clone();
		async move {
			let (status, data) = api(
				&router,
				&token,
				"/project/forecast",
				json!({"entityId":eid,"operation":op,"request":request.to_string()}),
			)
			.await;
			assert_eq!(status, StatusCode::OK, "{data}");
			serde_json::from_str::<Value>(data.as_str().unwrap()).unwrap()
		}
	};
	let mut plan = json!({"title":"Studio","scenario":"Setup","currency":"GBP","start":"2027-01-01","openingMinor":100000,"bufferMinor":20000,
         "flows":[{"label":"Supplies","kind":"cost","phase":"Setup","date":"2027-04-01","amountMinor":100,"months":1,"optional":false}]});
	let pid = app("save", json!({"plan":plan})).await["projectId"].clone();
	let mut decision: Value = serde_json::from_str(include_str!(
		"../../../../crates/openbudget-core/tests/fixtures/desk.json"
	))
	.unwrap();
	let standalone = tool(
		&mcp,
		&propose,
		"save_purchase_decision",
		json!({"entityId":eid,"decision":decision}),
	)
	.await;
	let standalone_id = content(&standalone)["decisionId"].clone();
	assert_eq!(
		app("purchase.open", json!({"decisionId":standalone_id})).await["decision"],
		decision
	);
	for key in ["start", "openingMinor", "bufferMinor"] {
		decision.as_object_mut().unwrap().remove(key);
	}
	decision["projectId"] = pid.clone();
	decision["phase"] = json!("Furnish");
	let args = json!({"entityId":eid,"decision":decision});
	let denied = tool(&mcp, &read, "save_purchase_decision", args.clone()).await;
	assert!(denied["result"]["isError"] == true || denied["error"].is_object());
	let saved = tool(&mcp, &propose, "save_purchase_decision", args).await;
	let id = content(&saved)["decisionId"].clone();
	let key = json!({"entityId":eid,"decisionId":id});
	let mut changed = decision.clone();
	changed["offers"][0]["seller"] = json!("Changed seller");
	assert!(app("purchase.save", json!({"decision":changed})).await["error"].is_string());
	let update = json!({"decisionId":id,"revision":1,"decision":decision});
	assert_eq!(app("purchase.save", update.clone()).await["revision"], 2);
	assert!(app("purchase.save", update.clone()).await["error"].is_string());
	let opened = tool(&mcp, &read, "compare_purchase", key.clone()).await;
	let result = content(&opened);
	let mut shown = result["decision"].clone();
	assert_eq!(shown["ceilingDisplay"], "510.00 GBP");
	crate::api::guide::views::drop_written_amounts(&mut shown);
	assert_eq!(shown, decision);
	assert!(result["viewProblems"].is_null(), "{result}");
	assert!(
		opened["result"]["_meta"]["leptoskit/agentUi"]["html"]
			.as_str()
			.unwrap()
			.contains("Payment schedule")
	);
	let view = json!({"viewId":result["viewId"]});
	assert_eq!(
		api(&api_router, &owner.token, "/agentView/get", view.clone())
			.await
			.0,
		StatusCode::OK
	);
	let denied = tool(&mcp, &outsider, "compare_purchase", key.clone()).await;
	assert!(
		denied["error"].is_object() || denied["result"]["isError"] == true,
		"{denied}"
	);
	assert!(denied["result"]["structuredContent"].is_null());
	NewEntityMember {
		entity_id: entity.id,
		user_id: Id::from_uuid(uuid::Uuid::parse_str(&other.auth_user_id).unwrap()),
		role: "editor".into(),
		invited_by_id: None,
	}
	.insert(&db)
	.await
	.unwrap();
	let denied = tool(&mcp, &outsider, "compare_purchase", key.clone()).await;
	assert!(
		denied["error"].is_object() || denied["result"]["isError"] == true,
		"{denied}"
	);
	assert!(denied["result"]["structuredContent"].is_null());
	let list = tool(
		&mcp,
		&outsider,
		"list_purchase_decisions",
		json!({"entityId":eid}),
	)
	.await;
	assert_eq!(content(&list)["decisions"], json!([]));
	assert_eq!(
		api(&api_router, &other.token, "/agentView/get", view.clone())
			.await
			.0,
		StatusCode::NOT_FOUND
	);
	let select = |choice: Value, r: i32, p: i32| {
		app(
			"purchase.select",
			json!({"decisionId":id,"planId":choice,"revision":r,"projectRevision":p}),
		)
	};
	assert!(select(json!("Store-credit"), 2, 1).await["error"].is_string());
	assert_eq!(select(json!("Upfront"), 2, 1).await["revision"], 3);
	assert!(select(json!("Instalments"), 3, 1).await["error"].is_string());
	assert_eq!(select(json!("Instalments"), 3, 2).await["revision"], 4);
	assert!(
		app(
			"purchase.save",
			json!({"decision":decision,"revision":4,"decisionId":id})
		)
		.await["error"]
			.is_string()
	);
	plan["start"] = json!("2027-01-09");
	plan["openingMinor"] = json!(90000);
	let mut edit = json!({"projectId":pid,"revision":3,"plan":plan});
	let reserved = app("simulate", edit.clone()).await;
	assert_eq!(reserved["report"]["staged"]["endMinor"], 38500);
	assert_eq!(
		reserved["report"]["staged"]["rows"][0]["date"],
		"2027-01-09"
	);
	edit["includedPayments"][id.as_str().unwrap()]["0"] = json!(true);
	let mut forged = edit.clone();
	forged["entityId"] = json!(eid);
	let denied = tool(&mcp, &propose, "save_project", forged).await;
	assert!(denied["result"]["isError"] == true || denied["error"].is_object());
	let refreshed = app("save", edit.clone()).await;
	assert_eq!(refreshed["revision"], 4, "{refreshed}");
	assert!(app("save", edit).await["error"].is_string());
	let project = tool(
		&mcp,
		&read,
		"forecast_project",
		json!({"entityId":eid,"projectId":pid}),
	)
	.await;
	let restored = content(&project);
	assert_eq!(restored["purchases"].as_object().unwrap().len(), 1);
	assert_eq!(
		restored["report"]["staged"]["rows"]
			.as_array()
			.unwrap()
			.len(),
		3
	);
	assert_eq!(restored["report"]["staged"]["endMinor"], 48500);
	let comparison = tool(&mcp, &read, "compare_purchase", key).await;
	let option = &content(&comparison)["report"]["options"][1];
	assert_eq!(option["totalMinor"], 51400);
	assert_eq!(option["outstandingMinor"], 41400);
	assert_eq!(option["nextDue"], "2027-02-08");
	assert_eq!(option["endMinor"], 48500);
	assert_eq!(select(Value::Null, 4, 4).await["revision"], 5);
	assert_eq!(
		app("open", json!({"projectId":pid})).await["purchases"],
		json!({})
	);
	assert!(Transaction::query().all(&db).await.unwrap().is_empty());
	assert!(Account::query().all(&db).await.unwrap().is_empty());
}
