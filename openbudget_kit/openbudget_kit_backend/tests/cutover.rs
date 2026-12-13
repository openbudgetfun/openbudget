//! Real binary, HTTP, synthetic SMTP and isolated loopback Postgres.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value as V, json};
use std::{
	io::{BufRead, BufReader, Write},
	net::TcpListener,
	process::{Child, Command},
	sync::mpsc,
	thread,
	time::Duration,
};
use uuid::Uuid;

struct Process(Child);
impl Drop for Process {
	fn drop(&mut self) {
		let _ = self.0.kill();
		let _ = self.0.wait();
	}
}
fn mailbox() -> (u16, mpsc::Receiver<String>) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	let (tx, rx) = mpsc::channel();
	thread::spawn(move || {
		for socket in listener.incoming() {
			let mut out = socket.unwrap();
			let tx = tx.clone();
			thread::spawn(move || {
				let mut data = false;
				let _ = out.write_all(b"220 localhost\r\n");
				for line in BufReader::new(out.try_clone().unwrap())
					.lines()
					.map_while(Result::ok)
				{
					if data && line != "." {
						if let Some((_, code)) =
							line.split_once("Your code to sign in to OpenBudget is ")
						{
							let _ = tx.send(code.trim_end_matches('.').to_owned());
						}
						continue;
					}
					if line == "QUIT" {
						break;
					}
					data = line == "DATA";
					let _ = out.write_all(if data { b"354 send\r\n" } else { b"250 OK\r\n" });
				}
			});
		}
	});
	(port, rx)
}
struct App {
	base: String,
	client: reqwest::Client,
}
impl App {
	async fn call(&self, token: &str, path: &str, args: V, status: u16) -> V {
		let mut r = self
			.client
			.post(format!("{}/{path}", self.base))
			.json(&args);
		if !token.is_empty() {
			r = r.bearer_auth(token)
		}
		let reply = r.send().await.unwrap();
		assert_eq!(reply.status().as_u16(), status, "{path}");
		reply.json().await.unwrap_or_default()
	}
	async fn register(&self, mail: &mpsc::Receiver<String>) -> V {
		let email = format!("user-{}@example.com", Uuid::new_v4());
		let request = self
			.call(
				"",
				"emailIdp/startRegistration",
				json!({"email":email}),
				200,
			)
			.await;
		let code = mail
			.recv_timeout(Duration::from_secs(5))
			.expect("email code");
		let proof = self
			.call(
				"",
				"emailIdp/verifyRegistrationCode",
				json!({"accountRequestId":request,"verificationCode":code}),
				200,
			)
			.await;
		let password = Uuid::new_v4().to_string();
		let first = self
			.call(
				"",
				"emailIdp/finishRegistration",
				json!({"registrationToken":proof,"password":password}),
				200,
			)
			.await;
		self.call(
			first["token"].as_str().unwrap(),
			"session/signOutDevice",
			json!({}),
			200,
		)
		.await;
		self.call(
			first["token"].as_str().unwrap(),
			"entity/list",
			json!({}),
			401,
		)
		.await;
		let login = self
			.call(
				"",
				"emailIdp/login",
				json!({"email":email,"password":password}),
				200,
			)
			.await;
		self.call(
			"",
			"session/refreshAccessToken",
			json!({"refreshToken":login["refreshToken"]}),
			200,
		)
		.await
	}
}
#[tokio::test]
#[ignore = "requires a disposable local Postgres database and the built binary"]
async fn synthetic_release() {
	let db = std::env::var("SYNTHETIC_DATABASE_URL").unwrap();
	assert!(db.starts_with("postgres://synthetic@127.0.0.1:"));
	let (port, mail) = mailbox();
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let address = listener.local_addr().unwrap();
	drop(listener);
	let base = format!("http://{address}");
	let bin = std::env::var("OPENBUDGET_TEST_BINARY").unwrap();
	let mut server = Process(
		Command::new(&bin)
			.env_clear()
			.env("DATABASE_URL", db)
			.env("LEPTOS_SITE_ADDR", address.to_string())
			.env(
				"LEPTOS_SITE_ROOT",
				concat!(env!("CARGO_MANIFEST_DIR"), "/../dist"),
			)
			.env(
				"AUTH_ENCRYPTION_KEYS",
				format!(
					"synthetic:{}",
					base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([42; 32])
				),
			)
			.env("OPENBUDGET_SMTP_URL", format!("smtp://127.0.0.1:{port}"))
			.env("OPENBUDGET_API_URL", &base)
			.env("OPENBUDGET_MCP_PUBLIC_URL", format!("{base}/mcp"))
			.spawn()
			.unwrap(),
	);
	let app = App {
		base: base.clone(),
		client: reqwest::Client::builder()
			.no_proxy()
			.timeout(Duration::from_secs(10))
			.build()
			.unwrap(),
	};
	for _ in 0..100 {
		if app
			.client
			.get(format!("{base}/readyz"))
			.send()
			.await
			.is_ok_and(|r| r.status() == 200)
		{
			break;
		}
		assert!(server.0.try_wait().unwrap().is_none());
		thread::sleep(Duration::from_millis(100));
	}
	assert!(
		app.client
			.get(format!("{base}/login"))
			.send()
			.await
			.unwrap()
			.status()
			.is_success()
	);
	for page in ["privacy", "terms", "support", "delete-account"] {
		let html = app
			.client
			.get(format!("{base}/{page}"))
			.send()
			.await
			.unwrap()
			.error_for_status()
			.unwrap()
			.text()
			.await
			.unwrap();
		assert!(html.contains("18 November 2026"), "{page}");
	}
	let owner = app.register(&mail).await;
	let other = app.register(&mail).await;
	let t = owner["token"].as_str().unwrap();
	let u = other["token"].as_str().unwrap();
	let call = |path, data| app.call(t, path, data, 200);
	let book=call("entity/create",json!({"name":"Garden Studio","kind":"company","baseCurrencyCode":"GBP","countryCode":"GB","timeZone":"Europe/London"})).await;
	let b = &book["id"];
	let scope = json!({"entityId":b});
	app.call(u, "entity/get", scope.clone(), 404).await;
	let category = call("category/create", json!({"entityId":b,"name":"Studio"})).await;
	let env = call(
		"envelope/create",
		json!({"categoryId":category["id"],"name":"Supplies"}),
	)
	.await;
	let e = &env["id"];
	let account=call("account/create",json!({"entityId":b,"name":"Current","kind":"checking","currencyCode":"GBP","openingBalanceMinor":100000,"openingDate":"2026-01-01"})).await;
	let bank = &account["id"];
	app.call(u, "account/get", json!({"accountId":bank}), 404)
		.await;
	let plan = call(
		"budget/setAllocations",
		json!({"entityId":b,"month":202601,"allocations":[{"envelopeId":e,"allocatedMinor":5000}]}),
	)
	.await;
	assert_eq!(plan["summary"]["readyToAssignMinor"], 95000);
	let template = call(
		"budget/saveTemplate",
		json!({"entityId":b,"month":202601,"name":"Normal"}),
	)
	.await;
	let target = call(
		"budget/applyTemplate",
		json!({"templateId":template["id"],"month":202602}),
	)
	.await;
	assert_eq!(target["summary"]["allocatedMinor"], 5000);
	call(
		"budget/copyMonth",
		json!({"entityId":b,"fromMonth":202512,"toMonth":202602}),
	)
	.await;
	let foreign=app.call(u,"entity/create",json!({"name":"Separate","kind":"individual","baseCurrencyCode":"GBP","countryCode":"GB","timeZone":"Europe/London"}),200).await;
	let cat = app
		.call(
			u,
			"category/create",
			json!({"entityId":foreign["id"],"name":"Other"}),
			200,
		)
		.await;
	let another = app
		.call(
			u,
			"envelope/create",
			json!({"categoryId":cat["id"],"name":"Private"}),
			200,
		)
		.await;
	app.call(t,"transaction/create",json!({"input":{"accountId":bank,"date":"2026-01-04","amountMinor":-20,"lines":[{"envelopeId":another["id"],"amountMinor":-20}]}}),404).await;
	app.call(
		t,
		"transaction/create",
		json!({"input":{"accountId":bank,"date":"2026-01-04","amountMinor":i64::MAX}}),
		400,
	)
	.await;
	let movement = json!({"input":{"accountId":bank,"date":"2026-01-10","amountMinor":-6200,"lines":[{"envelopeId":e,"amountMinor":-6200}]}});
	let entry = call("transaction/create", movement.clone()).await;
	assert_eq!(entry["transaction"]["baseAmountMinor"], -6200);
	let next = call("budget/getMonth", json!({"entityId":b,"month":202602})).await;
	assert_eq!(next["summary"]["overspentLastMonthMinor"], 1200);
	assert_eq!(next["summary"]["readyToAssignMinor"], 93800);
	let invite = call("member/invite", json!({"entityId":b,"role":"viewer"})).await;
	app.call(
		u,
		"member/acceptInvite",
		json!({"token":invite["token"]}),
		200,
	)
	.await;
	app.call(u, "entity/get", scope.clone(), 200).await;
	app.call(u, "transaction/create", movement, 403).await;
	app.call(
		u,
		"member/changeRole",
		json!({"entityId":b,"userId":other["authUserId"],"role":"admin"}),
		403,
	)
	.await;
	app.call(
		u,
		"member/acceptInvite",
		json!({"token":invite["token"]}),
		404,
	)
	.await;
	let history = call(
		"report/netWorthHistory",
		json!({"entityIds":[b],"fromDate":"2025-12-01","toDate":"2026-01-15","granularity":"month"}),
	)
	.await;
	assert_eq!(history["points"][0]["netWorthMinor"], 0);
	assert_eq!(history["points"][1]["netWorthMinor"], 93800);
	let batch = json!({"accountId":bank,"rows":[{"date":"2026-01-20","amountMinor":111,"description":"Seed","externalId":"example1"}]});
	assert_eq!(
		call("transaction/importRows", batch.clone()).await["insertedCount"],
		1
	);
	assert_eq!(
		call("transaction/importRows", batch).await["skippedDuplicateCount"],
		1
	);
	let import = call(
		"dataImport/start",
		json!({"entityId":b,"source":"otherCsv"}),
	)
	.await;
	let job = json!({"importId":import["id"]});
	call("dataImport/addFilePart",json!({"importId":import["id"],"fileName":"example.csv","partIndex":0,"base64Part":STANDARD.encode(b"Account,Date,Description,Amount\nCurrent,2026-01-21,Lunch,-5.00\n")})).await;
	assert_eq!(
		call("dataImport/preview", job.clone()).await["summary"]["transactionCount"],
		1
	);
	for _ in 0..2 {
		assert_eq!(
			call("dataImport/applyStep", job.clone()).await["status"],
			"applied"
		)
	}
	assert_eq!(
		call("account/get", json!({"accountId":bank})).await["balanceMinor"],
		93411
	);
	call("ledger/enableLedger", scope.clone()).await;
	let accounts = call("ledger/listAccounts", scope.clone()).await;
	let line = |i: usize, d: i64, c: i64| json!({"ledgerAccountId":accounts[i]["id"],"debitMinor":d,"creditMinor":c,"baseDebitMinor":d,"baseCreditMinor":c,"currencyCode":"GBP","fxRate":"1","fxRateSource":"identity"});
	let draft = |credit| json!({"entityId":b,"date":"2026-01-22","reference":"Example","lines":[line(0,300,0),line(1,0,credit)]});
	app.call(t, "ledger/saveDraftJournal", draft(299), 400)
		.await;
	let journal = call("ledger/saveDraftJournal", draft(300)).await;
	let id = json!({"journalId":journal["id"]});
	call("ledger/postJournal", id.clone()).await;
	app.call(t, "ledger/deleteDraftJournal", id, 409).await;
	let trial = call(
		"ledger/trialBalance",
		json!({"entityId":b,"asOf":"2026-01-31"}),
	)
	.await;
	assert_eq!(trial["totalDebitMinor"], 300);
	assert_eq!(trial["totalCreditMinor"], 300);
	let bank_page = call(
		"ledger/listBankTransactions",
		json!({"entityId":b,"accountId":bank}),
	)
	.await;
	assert_eq!(bank_page["items"].as_array().unwrap().len(), 2);
	let imported_record = &bank_page["items"][0]["transaction"];
	let expense = accounts
		.as_array()
		.unwrap()
		.iter()
		.find(|v| v["type"] == "expense" && v["systemRole"].is_null())
		.unwrap();
	let mut selection = json!({"entityId":b,"accountId":bank,"transactionId":imported_record["id"],"revision":999,"categoryId":expense["id"]});
	app.call(t, "ledger/bankJournal", selection.clone(), 409)
		.await;
	selection["revision"] = imported_record["revision"].clone();
	app.call(u, "ledger/bankJournal", selection.clone(), 403)
		.await;
	let bank_entry = call("ledger/bankJournal", selection.clone()).await;
	assert_eq!(
		bank_entry["id"],
		call("ledger/bankJournal", selection).await["id"]
	);
	assert_eq!(bank_entry["baseTotalMinor"], 500);
	assert_eq!(
		call("account/get", json!({"accountId":bank})).await["balanceMinor"],
		93411
	);
	app.call(
		t,
		"transaction/delete",
		json!({"transactionId":imported_record["id"]}),
		409,
	)
	.await;
	call(
		"ledger/setLockDate",
		json!({"entityId":b,"lockDate":"2026-01-31"}),
	)
	.await;
	app.call(
		t,
		"transaction/delete",
		json!({"transactionId":entry["transaction"]["id"]}),
		409,
	)
	.await;
	app.call(t,"transaction/update",json!({"transactionId":entry["transaction"]["id"],"input":{"accountId":bank,"date":"2026-02-01","amountMinor":-10}}),409).await;
	app.call(t,"transaction/importRows",json!({"accountId":bank,"rows":[{"date":"2026-02-03","amountMinor":12},{"date":"2026-01-12","amountMinor":12}]}),409).await;
	assert_eq!(
		call("account/get", json!({"accountId":bank})).await["balanceMinor"],
		93411
	);
	let grant = call(
		"agentToken/createAccessTokenWithLevel",
		json!({"name":"Local reader","accessLevel":"read"}),
	)
	.await;
	let pat = grant["token"].as_str().unwrap();
	let tool = |n: &str, a: V| json!({"jsonrpc":"2.0","method":"tools/call","id":1,"params":{"name":n,"arguments":a}});
	let read = tool("list_accounts", scope.clone());
	let result = app.call(pat, "mcp", read.clone(), 200).await;
	assert_eq!(
		result["result"]["structuredContent"]["items"][0]["balanceMinor"], 93411,
		"{result}"
	);
	let denied = app
		.call(
			pat,
			"mcp",
			tool(
				"delete_transaction",
				json!({"transactionId":entry["transaction"]["id"]}),
			),
			200,
		)
		.await;
	assert_eq!(denied["result"]["isError"], true);
	assert!(
		denied["result"]["_meta"]["mcp/www_authenticate"][0]
			.as_str()
			.unwrap()
			.contains("insufficient_scope")
	);
	assert_eq!(
		call("account/get", json!({"accountId":bank})).await["balanceMinor"],
		93411
	);

	// The MCP caller and app share one owner-private, versioned draft.
	let baseline = app
		.call(pat, "mcp", tool("project_baseline", scope.clone()), 200)
		.await;
	assert_eq!(
		baseline["result"]["structuredContent"]["openingMinor"],
		93411
	);
	let project = json!({"title":"Moving","currency":"GBP","scenario":"With extras","start":"2027-01-01",
        "openingMinor":90000,"bufferMinor":0,"flows":[{"phase":"Move","label":"Furniture","date":"2027-01-15",
        "kind":"stage","amountMinor":100000,"months":1,"optional":false}],
        "deferred":{"due":"2027-01-15","clear":"2027-01-25","feeMinor":500,"lateBps":3650}});
	let save = tool("save_project", json!({"entityId":b,"plan":project}));
	assert_eq!(
		app.call(pat, "mcp", save.clone(), 200).await["result"]["isError"],
		true
	);
	let suggest = call(
		"agentToken/createAccessTokenWithLevel",
		json!({"name":"Project writer","accessLevel":"propose"}),
	)
	.await;
	let saved = app
		.call(suggest["token"].as_str().unwrap(), "mcp", save, 200)
		.await;
	let saved = &saved["result"]["structuredContent"];
	assert_eq!(saved["revision"], 1);
	let project_id = &saved["projectId"];
	let open = json!({"projectId":project_id});
	let args = json!({"entityId":b,"operation":"open","request":open.to_string()});
	app.call(u, "project/forecast", args.clone(), 404).await;
	let opened = call("project/forecast", args).await;
	let draft: V = serde_json::from_str(opened.as_str().unwrap()).unwrap();
	assert_eq!(draft["plan"], project);
	let shown = app
		.call(
			pat,
			"mcp",
			tool(
				"forecast_project",
				json!({"entityId":b,"projectId":project_id}),
			),
			200,
		)
		.await;
	let content = &shown["result"]["structuredContent"];
	assert_eq!(content["report"]["deferred"]["payoffMinor"], 101500);
	assert_eq!(content["report"]["staged"]["gapMinor"], 10000);
	assert!(
		content["viewProblems"].is_null(),
		"{}",
		content["viewProblems"]
	);
	assert!(
		shown["result"]["_meta"]["leptoskit/agentUi"]["html"]
			.as_str()
			.unwrap()
			.contains("<svg")
	);
	let link = json!({"viewId":content["viewId"]});
	assert_eq!(call("agentView/get", link.clone()).await["title"], "Moving");
	app.call(u, "agentView/get", link, 404).await;
	assert_eq!(
		call("account/get", json!({"accountId":bank})).await["balanceMinor"],
		93411
	);

	let result=app.call(pat,"mcp",tool("show_view",json!({"entityId":b,"title":"Garden","document":"# Garden\n\n{label}","data":{"label":"Supplies"}})),200).await;
	let view = json!({"viewId":result["result"]["structuredContent"]["viewId"]});
	assert_eq!(call("agentView/get", view.clone()).await["title"], "Garden");
	app.call(u, "agentView/get", view, 404).await;
	call(
		"agentOAuth/disconnect",
		json!({"id":grant["view"]["id"],"kind":"token"}),
	)
	.await;
	let revoked = app
		.client
		.post(format!("{base}/mcp"))
		.bearer_auth(pat)
		.json(&read)
		.send()
		.await
		.unwrap();
	assert_eq!(revoked.status(), 401);
	let chat = call(
		"agent/chatComplete",
		json!({"entityId":b,"message":"How much in Supplies?"}),
	)
	.await;
	let query = json!({"conversationId":chat});
	assert!(
		call("agent/getMessages", query.clone()).await[1]["content"]
			.as_str()
			.unwrap()
			.contains("Supplies")
	);
	app.call(u, "agent/getMessages", query, 404).await;
	let templates = call("goal/start", scope.clone()).await;
	assert_eq!(templates["templates"].as_array().unwrap().len(), 7);
	let ideas = call("goal/incomeIdeas", scope.clone()).await;
	assert_eq!(ideas["ideas"].as_array().unwrap().len(), 10);
	assert!(
		ideas["payBenchmarks"]
			.as_array()
			.unwrap()
			.iter()
			.all(|x| x["countryCode"] == "GB")
	);
	call(
		"goal/answer",
		json!({"entityId":b,"questionKey":"income.new-role","yes":true}),
	)
	.await;
	assert_eq!(
		call("goal/incomeIdeas", scope.clone()).await["ideas"][0]["id"],
		"new-role"
	);
	let request = json!({"entityId":b,"request":{"kind":"travel","title":"Spring trip","answers":{"trips":2,"costPerTrip":12000},"months":6}});
	let projection = call("goal/plan", request.clone()).await;
	assert_eq!(projection["monthlyNeededMinor"], 4000);
	app.call(u, "goal/save", request.clone(), 403).await;
	let saved = call("goal/save", request.clone()).await;
	let goal = &saved["goal"]["id"];
	let bucket = &saved["goal"]["envelopeId"];
	let separate=call("entity/create",json!({"name":"Other book","kind":"individual","baseCurrencyCode":"GBP","countryCode":"GB","timeZone":"Europe/London"})).await;
	let mut forged = request.clone();
	forged["entityId"] = separate["id"].clone();
	forged["id"] = goal.clone();
	app.call(t, "goal/save", forged, 404).await;
	let this_month = call("entity/listSummaries", json!({}))
		.await
		.as_array()
		.unwrap()
		.iter()
		.find(|v| v["entity"]["id"] == *b)
		.unwrap()["month"]
		.clone();
	call("budget/setAllocations",json!({"entityId":b,"month":this_month,"allocations":[{"envelopeId":bucket,"allocatedMinor":6000}]})).await;
	let list = call("goal/list", scope.clone()).await;
	assert_eq!(list[0]["savedMinor"], 6000);
	assert_eq!(list[0]["monthlyNeededMinor"], 3000);
	call("goal/delete", json!({"entityId":b,"id":goal})).await;
	assert!(
		call("goal/list", scope.clone())
			.await
			.as_array()
			.unwrap()
			.is_empty()
	);
	let funded = call("budget/getMonth", json!({"entityId":b,"month":this_month})).await;
	let row = funded["envelopes"]
		.as_array()
		.unwrap()
		.iter()
		.find(|v| v["envelope"]["id"] == *bucket)
		.unwrap();
	assert_eq!(row["availableMinor"], 6000);
	assert!(row["goal"].is_null());
	call(
		"member/remove",
		json!({"entityId":b,"userId":other["authUserId"]}),
	)
	.await;
	app.call(u, "entity/get", scope, 404).await;
}

// The same config resolution step used by the 0.5.0 deploy command before
// packing and uploading. Keep this test offline and independent of account state.
#[test]
fn cloud_configuration_resolves_without_a_live_target() {
	let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
		.parent()
		.unwrap();
	let app =
		leptoskit_config::LeptoskitConfig::from_toml(include_str!("../../leptoskit.toml"), root)
			.unwrap();
	let cloud = app.cloud.as_ref().unwrap().resolved(&app).unwrap();
	assert!(cloud.project.is_none());
	assert!(!cloud.environments.is_empty());
	for env in cloud.environments.values() {
		assert_eq!(
			env.database.dialect(),
			Some(leptoskit_config::DbDialect::Postgres)
		);
		assert!(env.domains.is_empty());
	}
}
