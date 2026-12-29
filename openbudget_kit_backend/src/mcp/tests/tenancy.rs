//! Two owners, two budgets: every id one owner copies from the other's budget
//! is refused, through the real `/mcp` tools and the real RPC routes, and the
//! other budget's rows stay exactly as they were.

use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use openbudget_db::DocumentLink;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewDocumentLink;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use openbudget_db::ReceiptAttachment;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;
use tower::ServiceExt;

use super::Mcp;
use super::post;
use super::rpc;

/// The smallest file a kept PDF accepts.
const BILL: &[u8] = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n%%EOF\n";

struct Owner {
	session: String,
	token: String,
	user: String,
	entity: String,
}

/// One budget's seeded rows, as the ids a client would see.
struct Book {
	account: String,
	category: String,
	envelope: String,
	transaction: String,
	line: String,
	journal: String,
	document: String,
	contact: String,
}

struct World {
	db: openbudget_db::Db,
	state: crate::BackendState,
	api: Router,
	mcp: Router,
	alice: Owner,
	bob: Owner,
	alices: Book,
	bobs: Book,
}

async fn api(router: &Router, token: &str, path: &str, args: Value) -> (StatusCode, Value) {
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

async fn ok(router: &Router, token: &str, path: &str, args: Value) -> Value {
	let (status, data) = api(router, token, path, args).await;
	assert_eq!(status, StatusCode::OK, "{path}: {data}");
	data
}

async fn tool(router: &Router, token: &str, name: &str, args: Value) -> Value {
	let router = router.clone();
	let token = token.to_owned();
	let body = rpc("tools/call", json!({"name":name,"arguments":args}));
	tokio::spawn(async move { post(&router, Some(&token), body, &[]).await.2 })
		.await
		.unwrap()
}

fn refused(res: &Value) -> bool {
	res["error"].is_object() || res["result"]["isError"] == true
}

fn accepted(res: &Value) -> bool {
	res["error"].is_null() && res["result"]["isError"] != true
}

async fn owner(state: &crate::BackendState, api_router: &Router, email: &str, name: &str) -> Owner {
	let registered = {
		let state = state.clone();
		let email = email.to_owned();
		tokio::spawn(async move {
			crate::api::auth::register_email_password(
				&state,
				&email,
				"Example-password-ForTests-47!",
				&leptoskit_auth::RequestInfo::default(),
			)
			.await
			.unwrap()
		})
		.await
		.unwrap()
	};
	let user_id = Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).unwrap());
	let entity = new_entity(&state.db, user_id, name).await;
	let token = ok(
		api_router,
		&registered.token,
		"/agentToken/create",
		json!({"name":"Write","canPropose":true,"canWrite":true}),
	)
	.await["token"]
		.as_str()
		.unwrap()
		.to_owned();
	Owner {
		session: registered.token,
		token,
		user: registered.auth_user_id,
		entity,
	}
}

async fn new_entity(
	db: &openbudget_db::Db,
	owner_id: Id<leptoskit_auth::Account>,
	name: &str,
) -> String {
	NewEntity {
		owner_id,
		name: name.into(),
		kind: "company".into(),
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
	.insert(db)
	.await
	.unwrap()
	.id
	.to_string()
}

async fn balanced_journal(router: &Router, session: &str, eid: &str) -> Value {
	let chart = ok(router, session, "/ledger/listAccounts", json!({"entityId":eid})).await;
	let account = |code: &str| chart.as_array().unwrap().iter().find(|a| a["code"] == code).unwrap()["id"].clone();
	json!({"entityId":eid,"reference":"J1","date":"2026-03-10","lines":[
		{"ledgerAccountId":account("1000"),"currencyCode":"GBP","debitMinor":1200,"baseDebitMinor":1200},
		{"ledgerAccountId":account("4000"),"currencyCode":"GBP","creditMinor":1200,"baseCreditMinor":1200}
	]})
}

async fn book(world_db: &openbudget_db::Db, router: &Router, who: &Owner) -> Book {
	let eid = who.entity.as_str();
	let s = who.session.as_str();
	let category = ok(router, s, "/category/create", json!({"entityId":eid,"name":"Bills"})).await;
	let category = category["id"].as_str().unwrap().to_owned();
	let envelope = ok(
		router,
		s,
		"/envelope/create",
		json!({"entityId":eid,"categoryId":category,"name":"Rent"}),
	)
	.await;
	let envelope = envelope["id"].as_str().unwrap().to_owned();
	let account = ok(
		router,
		s,
		"/account/create",
		json!({"entityId":eid,"name":"Current","kind":"checking","currencyCode":"GBP","onBudget":true}),
	)
	.await;
	let account = account["id"].as_str().unwrap().to_owned();
	ok(
		router,
		s,
		"/transaction/create",
		json!({"input":{
			"accountId":account,
			"date":chrono::Utc::now().date_naive().to_string(),
			"amountMinor":-1200,
			"description":"Rent",
			"lines":[{"amountMinor":-1200,"envelopeId":envelope}]
		}}),
	)
	.await;
	let tx = Transaction::query()
		.filter(|t| t.entity_id.eq(Id::from_uuid(uuid::Uuid::parse_str(eid).unwrap())))
		.first(world_db)
		.await
		.unwrap()
		.unwrap();
	let line = TransactionLine::query()
		.filter(|l| l.transaction_id.eq(tx.id))
		.first(world_db)
		.await
		.unwrap()
		.unwrap();
	ok(router, s, "/ledger/enableLedger", json!({"entityId":eid})).await;
	let journal = ok(
		router,
		s,
		"/ledger/saveDraftJournal",
		balanced_journal(router, s, eid).await,
	)
	.await;
	let journal = journal["id"].as_str().unwrap().to_owned();
	let upload = ok(
		router,
		s,
		"/receipt/beginInboxUpload",
		json!({"entityId":eid,"fileName":"bill.pdf","mimeType":"application/pdf","sizeBytes":BILL.len()}),
	)
	.await;
	let document = upload["receiptId"].as_str().unwrap().to_owned();
	// Keeping checks the stored bytes, so the bill is really uploaded.
	let described: Value = serde_json::from_str(upload["uploadDescription"].as_str().unwrap()).unwrap();
	let url = described["url"].as_str().unwrap();
	let path = &url[url.find("/api/").unwrap()..];
	let stored = router
		.clone()
		.oneshot(Request::post(path).body(Body::from(BILL)).unwrap())
		.await
		.unwrap();
	assert_eq!(stored.status(), StatusCode::OK);
	ok(
		router,
		s,
		"/receipt/keepInInbox",
		json!({"entityId":eid,"receiptId":document,"title":"Private bill"}),
	)
	.await;
	let contact = ok(router, s, "/invoice/saveContact", json!({"entityId":eid,"input":{"name":"Client"}})).await;
	let contact = contact["id"].as_str().unwrap().to_owned();
	Book {
		account,
		category,
		envelope,
		transaction: tx.id.to_string(),
		line: line.id.to_string(),
		journal,
		document,
		contact,
	}
}

async fn world() -> World {
	world_in(openbudget_db::open_in_memory().await.unwrap()).await
}

/// Alice and Bob, new to `db`, each with a budget.
async fn world_in(db: openbudget_db::Db) -> World {
	let tag = uuid::Uuid::new_v4().simple();
	// The guide's built-in provider key, so a subscribed person can run a
	// turn over the scripted transport the guide tests install.
	let state = crate::BackendState::new_with_providers(
		db.clone(),
		"https://example.org",
		b"synthetic-tenancy-test",
		None,
		|name| (name == "OPENCODE_ZEN_API_KEY").then(|| "zen-test-key".to_owned()),
	)
	.unwrap();
	let api_router: Router = crate::api::router(state.clone());
	let mcp: Router = Mcp::from_state(state.clone()).unwrap().router();
	let alice = owner(&state, &api_router, &format!("alice-{tag}@example.org"), "Alice").await;
	let bob = owner(&state, &api_router, &format!("bob-{tag}@example.org"), "Bob").await;
	let alices = book(&db, &api_router, &alice).await;
	let bobs = book(&db, &api_router, &bob).await;
	World {
		db,
		state,
		api: api_router,
		mcp,
		alice,
		bob,
		alices,
		bobs,
	}
}

/// Runs one test on its own runtime and a 16 MiB thread. Unoptimised builds
/// keep every arm of the budget and books dispatchers in one future, which
/// overflows a test thread's default stack once the real routes seed a budget.
fn big_stack<F, Fut>(body: F)
where
	F: FnOnce() -> Fut + Send,
	Fut: std::future::Future<Output = ()>,
{
	std::thread::scope(|scope| {
		std::thread::Builder::new()
			.stack_size(16 * 1024 * 1024)
			.spawn_scoped(scope, || {
				tokio::runtime::Builder::new_current_thread()
					.enable_all()
					.build()
					.unwrap()
					.block_on(body());
			})
			.unwrap()
			.join()
			.unwrap();
	});
}

fn uuid<T>(raw: &str) -> Id<T> {
	Id::from_uuid(uuid::Uuid::parse_str(raw).unwrap())
}

async fn line_code(db: &openbudget_db::Db, line: &str) -> Option<String> {
	let id = uuid::<TransactionLine>(line);
	TransactionLine::query()
		.filter(|l| l.id.eq(id))
		.first(db)
		.await
		.unwrap()
		.unwrap()
		.tax_category_code
}

/// Gives Alice's company the tax profile its codes need.
async fn tax_profile(w: &World) {
	ok(
		&w.api,
		&w.alice.session,
		"/tax/saveProfile",
		json!({
			"entityId":w.alice.entity,"jurisdiction":"GB","entityKind":"company",
			"profileJson":json!({"entityKind":"company"}).to_string(),
		}),
	)
	.await;
}

async fn transaction_count(db: &openbudget_db::Db) -> usize {
	Transaction::query().all(db).await.unwrap().len()
}

// Port of the earlier server's tax_line_coding_test "then another owner's
// line cannot be inspected or edited", through the MCP tool.
#[test]
fn mcp_set_transaction_tax_category_refuses_another_owners_line() {
	big_stack(mcp_set_transaction_tax_category_refuses_another_owners_line_body);
}

async fn mcp_set_transaction_tax_category_refuses_another_owners_line_body() {
	let w = world().await;
	tax_profile(&w).await;
	// Alice keeps company books: the tax writer accepts only a code of that pack.
	let args = json!({"transactionLineId":w.alices.line,"code":"gb.co.turnover"});
	assert!(refused(&tool(&w.mcp, &w.bob.token, "set_transaction_tax_category", args.clone()).await));
	assert_eq!(line_code(&w.db, &w.alices.line).await, None);

	let missing = json!({"transactionLineId":uuid::Uuid::new_v4().to_string(),"code":"gb.co.turnover"});
	assert!(refused(&tool(&w.mcp, &w.bob.token, "set_transaction_tax_category", missing).await));

	let own = tool(&w.mcp, &w.alice.token, "set_transaction_tax_category", args).await;
	assert!(accepted(&own), "{own}");
	assert_eq!(line_code(&w.db, &w.alices.line).await.as_deref(), Some("gb.co.turnover"));
}

// Port of the earlier server's tax_profile_test "then another user cannot read
// or write any tax data" for the two tax setters the MCP tools expose.
#[test]
fn mcp_set_envelope_tax_category_refuses_another_owners_envelope() {
	big_stack(mcp_set_envelope_tax_category_refuses_another_owners_envelope_body);
}

async fn mcp_set_envelope_tax_category_refuses_another_owners_envelope_body() {
	let w = world().await;
	let res = tool(
		&w.mcp,
		&w.bob.token,
		"set_envelope_tax_category",
		json!({"envelopeId":w.alices.envelope,"code":"gb.ind.employment"}),
	)
	.await;
	assert!(refused(&res), "{res}");
	let env = openbudget_db::Envelope::query()
		.filter(|e| e.id.eq(uuid(&w.alices.envelope)))
		.first(&w.db)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(env.tax_category_code, None);
}

#[test]
fn mcp_transaction_writes_refuse_accounts_and_envelopes_of_another_budget() {
	big_stack(mcp_transaction_writes_refuse_accounts_and_envelopes_of_another_budget_body);
}

async fn mcp_transaction_writes_refuse_accounts_and_envelopes_of_another_budget_body() {
	let w = world().await;
	let before = transaction_count(&w.db).await;
	let bob = &w.bob.entity;
	for (name, args) in [
		(
			"create_transaction",
			json!({"entityId":bob,"accountId":w.alices.account,"date":"2026-03-10","amountMinor":-1}),
		),
		(
			"create_transaction",
			json!({"entityId":bob,"accountId":w.bobs.account,"date":"2026-03-10","amountMinor":-1,"envelopeId":w.alices.envelope}),
		),
		(
			"create_transfer",
			json!({"entityId":bob,"fromAccountId":w.bobs.account,"toAccountId":w.alices.account,"date":"2026-03-10","amountMinor":500}),
		),
		(
			"create_transfer",
			json!({"entityId":bob,"fromAccountId":w.alices.account,"toAccountId":w.bobs.account,"date":"2026-03-10","amountMinor":500}),
		),
		(
			"create_recurring",
			json!({"entityId":bob,"accountId":w.alices.account,"description":"Rent","amountMinor":-1,"frequency":"monthly","nextDate":"2027-01-01"}),
		),
		(
			"create_recurring",
			json!({"entityId":bob,"accountId":w.bobs.account,"description":"Rent","amountMinor":-1,"frequency":"monthly","nextDate":"2027-01-01","envelopeId":w.alices.envelope}),
		),
	] {
		let res = tool(&w.mcp, &w.bob.token, name, args.clone()).await;
		assert!(refused(&res), "{name} {args}: {res}");
	}
	assert_eq!(transaction_count(&w.db).await, before);
	assert!(openbudget_db::RecurringTransaction::query().all(&w.db).await.unwrap().is_empty());

	let own = tool(
		&w.mcp,
		&w.bob.token,
		"create_transaction",
		json!({"entityId":bob,"accountId":w.bobs.account,"date":"2026-03-10","amountMinor":-1,"envelopeId":w.bobs.envelope}),
	)
	.await;
	assert!(accepted(&own), "{own}");
}

#[test]
fn mcp_create_envelope_refuses_a_category_of_another_budget() {
	big_stack(mcp_create_envelope_refuses_a_category_of_another_budget_body);
}

async fn mcp_create_envelope_refuses_a_category_of_another_budget_body() {
	let w = world().await;
	let res = tool(
		&w.mcp,
		&w.bob.token,
		"create_envelope",
		json!({"entityId":w.bob.entity,"categoryId":w.alices.category,"name":"Sneaky"}),
	)
	.await;
	assert!(refused(&res), "{res}");
	let envelopes = openbudget_db::Envelope::query().all(&w.db).await.unwrap();
	assert!(envelopes.iter().all(|e| e.name != "Sneaky"));
}

#[test]
fn mcp_allocations_refuse_envelopes_of_another_budget() {
	big_stack(mcp_allocations_refuse_envelopes_of_another_budget_body);
}

async fn mcp_allocations_refuse_envelopes_of_another_budget_body() {
	let w = world().await;
	let bob = &w.bob.entity;
	for (name, args) in [
		(
			"assign_money",
			json!({"entityId":bob,"month":202612,"allocations":[{"envelopeId":w.alices.envelope,"assignedMinor":100}]}),
		),
		(
			"move_money",
			json!({"entityId":bob,"fromEnvelopeId":w.bobs.envelope,"toEnvelopeId":w.alices.envelope,"month":202612,"amountMinor":100}),
		),
	] {
		let res = tool(&w.mcp, &w.bob.token, name, args.clone()).await;
		assert!(refused(&res), "{name}: {res}");
	}
	assert!(MonthlyAllocation::query().all(&w.db).await.unwrap().is_empty());
}

#[test]
fn mcp_set_envelope_goal_cannot_rewrite_another_owners_goal() {
	big_stack(mcp_set_envelope_goal_cannot_rewrite_another_owners_goal_body);
}

async fn mcp_set_envelope_goal_cannot_rewrite_another_owners_goal_body() {
	let w = world().await;
	let alice_goal = tool(
		&w.mcp,
		&w.alice.token,
		"set_envelope_goal",
		json!({"entityId":w.alice.entity,"envelopeId":w.alices.envelope,"kind":"targetBalance","amountMinor":5000}),
	)
	.await;
	assert!(accepted(&alice_goal), "{alice_goal}");
	let res = tool(
		&w.mcp,
		&w.bob.token,
		"set_envelope_goal",
		json!({"entityId":w.bob.entity,"envelopeId":w.alices.envelope,"kind":"targetBalance","amountMinor":1}),
	)
	.await;
	assert!(refused(&res), "{res}");
	let goals = EnvelopeGoal::query().all(&w.db).await.unwrap();
	assert_eq!(goals.len(), 1);
	assert_eq!(goals[0].amount_minor, 5000);
	assert_eq!(goals[0].entity_id, uuid(&w.alice.entity));
}

#[test]
fn mcp_show_view_refuses_another_owners_budget() {
	big_stack(mcp_show_view_refuses_another_owners_budget_body);
}

async fn mcp_show_view_refuses_another_owners_budget_body() {
	let w = world().await;
	let res = tool(
		&w.mcp,
		&w.bob.token,
		"show_view",
		json!({"entityId":w.alice.entity,"title":"Hers","document":"# Hers","data":{}}),
	)
	.await;
	assert!(refused(&res), "{res}");
	assert!(openbudget_db::AgentView::query().all(&w.db).await.unwrap().is_empty());
}

// Port of the earlier server's agent_endpoint_test "then another user cannot
// apply the proposal", plus the proposal payload naming another budget's rows.
#[test]
fn apply_proposal_refuses_rows_of_another_budget() {
	big_stack(apply_proposal_refuses_rows_of_another_budget_body);
}

/// A pending proposal of Bob's stored as it is, past the propose tools' own
/// checks, so applying it is what has to refuse.
async fn pending(w: &World, kind: &str, payload: Value) -> String {
	crate::api::agent::create_proposal(&w.state, uuid(&w.bob.user), uuid(&w.bob.entity), None, kind, &payload, "Stored")
		.await
		.unwrap()
		.id
		.to_string()
}

async fn apply_proposal_refuses_rows_of_another_budget_body() {
	let w = world().await;
	let bob = &w.bob.entity;
	let tax = tool(
		&w.mcp,
		&w.bob.token,
		"propose_transaction_tax_category",
		json!({"entityId":bob,"transactionLineId":w.alices.line,"code":"gb.ind.employment"}),
	)
	.await;
	assert!(refused(&tax), "{tax}");
	let tax_id = pending(
		&w,
		"setTransactionTaxCategory",
		json!({"transactionLineId":w.alices.line,"code":"gb.ind.employment"}),
	)
	.await;
	let (status, _) = api(&w.api, &w.bob.session, "/agent/applyProposal", json!({"proposalId":tax_id})).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert_eq!(line_code(&w.db, &w.alices.line).await, None);

	let moved = tool(
		&w.mcp,
		&w.bob.token,
		"propose_move_money",
		json!({"entityId":bob,"fromEnvelopeId":w.bobs.envelope,"toEnvelopeId":w.alices.envelope,"month":202612,"amountMinor":100}),
	)
	.await;
	assert!(refused(&moved), "{moved}");
	let move_id = pending(
		&w,
		"moveMoney",
		json!({"fromEnvelopeId":w.bobs.envelope,"toEnvelopeId":w.alices.envelope,"month":202612,"amountMinor":100}),
	)
	.await;
	let (status, _) = api(&w.api, &w.bob.session, "/agent/applyProposal", json!({"proposalId":move_id})).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert!(MonthlyAllocation::query().all(&w.db).await.unwrap().is_empty());

	// Alice cannot apply or dismiss Bob's proposal.
	for method in ["applyProposal", "dismissProposal"] {
		let (status, _) = api(
			&w.api,
			&w.alice.session,
			&format!("/agent/{method}"),
			json!({"proposalId":move_id}),
		)
		.await;
		assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
	}
	let (status, _) = api(&w.api, &w.alice.session, "/agent/listProposals", json!({"entityId":bob})).await;
	assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Gives `person` a Plus plan and the guide a scripted reply, because a
/// guide turn refuses to run without a provider.
async fn guide_ready(w: &World, person: &str) {
	crate::api::guide::tests::support::subscribe(&w.state, uuid(person), crate::billing::PLUS_PLAN_ID).await;
	let transport = crate::api::guide::testing::ScriptedTransport::new(vec![
		crate::api::guide::testing::text_response("Hello."),
		crate::api::guide::testing::text_response("Hello again."),
	]);
	crate::api::guide::tests::support::script(&w.state, &transport);
}

#[test]
fn chat_complete_refuses_a_conversation_from_another_budget() {
	big_stack(chat_complete_refuses_a_conversation_from_another_budget_body);
}

async fn chat_complete_refuses_a_conversation_from_another_budget_body() {
	let w = world().await;
	guide_ready(&w, &w.bob.user).await;
	let first = ok(
		&w.api,
		&w.bob.session,
		"/agent/chatComplete",
		json!({"entityId":w.bob.entity,"message":"Hello"}),
	)
	.await;
	// chatComplete answers with the conversation id itself.
	let conv = first.clone();
	let bob_id = uuid::<leptoskit_auth::Account>(&w.bob.user);
	let second = new_entity(&w.db, bob_id, "Bob side").await;
	let (status, _) = api(
		&w.api,
		&w.bob.session,
		"/agent/chatComplete",
		json!({"entityId":second,"conversationId":conv,"message":"Again"}),
	)
	.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn a_removed_member_no_longer_reads_guide_history() {
	big_stack(a_removed_member_no_longer_reads_guide_history_body);
}

async fn a_removed_member_no_longer_reads_guide_history_body() {
	let w = world().await;
	let alice_entity = uuid(&w.alice.entity);
	let member = NewEntityMember {
		entity_id: alice_entity,
		user_id: uuid(&w.bob.user),
		role: "viewer".into(),
		invited_by_id: None,
	}
	.insert(&w.db)
	.await
	.unwrap();
	guide_ready(&w, &w.bob.user).await;
	let chat = ok(
		&w.api,
		&w.bob.session,
		"/agent/chatComplete",
		json!({"entityId":w.alice.entity,"message":"Hello"}),
	)
	.await;
	let conv = json!({"conversationId":chat});
	ok(&w.api, &w.bob.session, "/agent/getMessages", conv.clone()).await;
	member.destroy(&w.db).await.unwrap();
	w.state.invalidate_entity(alice_entity);
	let (status, _) = api(&w.api, &w.bob.session, "/agent/getMessages", conv).await;
	assert_eq!(status, StatusCode::FORBIDDEN);
}

#[test]
fn receipt_attach_refuses_a_journal_of_another_budget() {
	big_stack(receipt_attach_refuses_a_journal_of_another_budget_body);
}

async fn receipt_attach_refuses_a_journal_of_another_budget_body() {
	let w = world().await;
	let (status, _) = api(
		&w.api,
		&w.bob.session,
		"/receipt/attach",
		json!({"entityId":w.bob.entity,"receiptId":w.bobs.document,"journalId":w.alices.journal}),
	)
	.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	let row = ReceiptAttachment::query()
		.filter(|r| r.id.eq(uuid(&w.bobs.document)))
		.first(&w.db)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(row.journal_id, None);

	// A receipt already pointing at a foreign journal is not listed there.
	let mut stray = row;
	stray.journal_id = Some(uuid(&w.alices.journal));
	stray.save(&w.db).await.unwrap();
	let listed = ok(
		&w.api,
		&w.alice.session,
		"/receipt/listForJournal",
		json!({"entityId":w.alice.entity,"journalId":w.alices.journal}),
	)
	.await;
	assert_eq!(listed, json!([]));
}

#[test]
fn document_link_refuses_documents_and_targets_of_another_budget() {
	big_stack(document_link_refuses_documents_and_targets_of_another_budget_body);
}

async fn document_link_refuses_documents_and_targets_of_another_budget_body() {
	let w = world().await;
	let bob = &w.bob.entity;
	for args in [
		json!({"entityId":bob,"documentId":w.alices.document,"transactionId":w.bobs.transaction}),
		json!({"entityId":bob,"documentId":w.bobs.document,"transactionId":w.alices.transaction}),
		json!({"entityId":bob,"documentId":w.bobs.document,"accountId":w.alices.account}),
	] {
		let (status, data) = api(&w.api, &w.bob.session, "/document/link", args.clone()).await;
		assert_eq!(status, StatusCode::NOT_FOUND, "{args}: {data}");
	}
	assert!(DocumentLink::query().all(&w.db).await.unwrap().is_empty());
	ok(
		&w.api,
		&w.bob.session,
		"/document/link",
		json!({"entityId":bob,"documentId":w.bobs.document,"transactionId":w.bobs.transaction}),
	)
	.await;

	// A link row naming a foreign document never reads that document.
	NewDocumentLink {
		entity_id: uuid(bob),
		document_id: uuid(&w.alices.document),
		transaction_id: Some(uuid(&w.bobs.transaction)),
		account_id: None,
		suggested: false,
	}
	.insert(&w.db)
	.await
	.unwrap();
	let listed = ok(
		&w.api,
		&w.bob.session,
		"/document/listForTransaction",
		json!({"entityId":bob,"transactionId":w.bobs.transaction}),
	)
	.await;
	let ids: Vec<&str> = listed
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|d| d["id"].as_str())
		.collect();
	assert_eq!(ids, vec![w.bobs.document.as_str()]);
}

#[test]
fn journal_source_transaction_must_be_in_the_same_budget() {
	big_stack(journal_source_transaction_must_be_in_the_same_budget_body);
}

async fn journal_source_transaction_must_be_in_the_same_budget_body() {
	let w = world().await;
	let mut input = balanced_journal(&w.api, &w.bob.session, &w.bob.entity).await;
	input["sourceTransactionId"] = json!(w.alices.transaction);
	let (status, _) = api(
		&w.api,
		&w.bob.session,
		"/ledger/saveDraftJournal",
		input.clone(),
	)
	.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	input["sourceTransactionId"] = json!(w.bobs.transaction);
	let draft = ok(&w.api, &w.bob.session, "/ledger/saveDraftJournal", input).await;
	assert_eq!(draft["source"], "manual");
	assert!(draft["sourceTransactionId"].is_null());
}

#[test]
fn invoice_contact_and_payment_must_be_in_the_same_budget() {
	big_stack(invoice_contact_and_payment_must_be_in_the_same_budget_body);
}

async fn invoice_contact_and_payment_must_be_in_the_same_budget_body() {
	let w = world().await;
	let (status, _) = api(
		&w.api,
		&w.bob.session,
		"/invoice/saveDraft",
		json!({"entityId":w.bob.entity,"input":{"contactId":w.alices.contact,"lines":[{"description":"Work","unitPriceMinor":100}]}}),
	)
	.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	let draft = ok(
		&w.api,
		&w.bob.session,
		"/invoice/saveDraft",
		json!({"entityId":w.bob.entity,"input":{"contactId":w.bobs.contact,"lines":[{"description":"Work","unitPriceMinor":100}]}}),
	)
	.await;
	ok(&w.api, &w.bob.session, "/invoice/saveProfile", json!({"entityId":w.bob.entity,"input":{"tradingName":"Test"}})).await;
	let invoice = &draft["invoice"]["id"];
	ok(&w.api, &w.bob.session, "/invoice/issue", json!({"invoiceId":invoice})).await;
	let (status, _) = api(
		&w.api,
		&w.bob.session,
		"/invoice/recordPayment",
		json!({"invoiceId":invoice,"amountMinor":100,"paidOn":"2026-03-10","transactionId":w.alices.transaction}),
	)
	.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert!(openbudget_db::InvoicePayment::query().all(&w.db).await.unwrap().is_empty());
	let own = ok(&w.api, &w.bob.session, "/transaction/create", json!({"input":{
		"accountId":w.bobs.account,"date":"2026-03-10","amountMinor":100,"description":"Payment","lines":[{"amountMinor":100}]
	}})).await;
	ok(&w.api, &w.bob.session, "/invoice/recordPayment", json!({"invoiceId":invoice,"amountMinor":100,
		"paidOn":"2026-03-10","transactionId":own["transaction"]["id"]})).await;
}

// Ports of the earlier server's member_endpoint_test "when roles decide what a
// member may do", through routes that exist natively.
#[test]
fn roles_decide_what_a_member_may_do() {
	big_stack(roles_decide_what_a_member_may_do_body);
}

async fn roles_decide_what_a_member_may_do_body() {
	let w = world().await;
	let eid = w.alice.entity.as_str();
	let entity = uuid(eid);
	let bob = uuid::<leptoskit_auth::Account>(&w.bob.user);
	let mut member = NewEntityMember {
		entity_id: entity,
		user_id: bob,
		role: "viewer".into(),
		invited_by_id: None,
	}
	.insert(&w.db)
	.await
	.unwrap();
	let s = w.bob.session.clone();
	let status = |path: &'static str, args: Value| {
		let api_router = w.api.clone();
		let s = s.clone();
		async move { api(&api_router, &s, path, args).await.0 }
	};
	let category = json!({"entityId":eid,"name":"Fun"});
	let journal = balanced_journal(&w.api, &w.alice.session, eid).await;
	let rename = json!({"entityId":eid,"name":"Mine now"});

	// A viewer reads but changes nothing.
	assert_eq!(status("/category/list", json!({"entityId":eid})).await, StatusCode::OK);
	assert_eq!(status("/entity/get", json!({"entityId":eid})).await, StatusCode::OK);
	assert_eq!(status("/category/create", category.clone()).await, StatusCode::FORBIDDEN);
	assert_eq!(status("/ledger/saveDraftJournal", journal.clone()).await, StatusCode::FORBIDDEN);

	// An editor moves money but cannot run the owner tasks or keep the books.
	member.role = "editor".into();
	member.save(&w.db).await.unwrap();
	w.state.invalidate_entity(entity);
	assert_eq!(status("/category/create", category.clone()).await, StatusCode::OK);
	assert_eq!(status("/entity/update", rename.clone()).await, StatusCode::FORBIDDEN);
	assert_eq!(status("/ledger/saveDraftJournal", journal.clone()).await, StatusCode::FORBIDDEN);

	// An accountant reads and keeps the books but cannot move envelope money.
	member.role = "accountant".into();
	member.save(&w.db).await.unwrap();
	w.state.invalidate_entity(entity);
	assert_eq!(status("/tax/getProfile", json!({"entityId":eid})).await, StatusCode::OK);
	assert_eq!(status("/category/create", category.clone()).await, StatusCode::FORBIDDEN);
	assert_eq!(status("/ledger/saveDraftJournal", journal.clone()).await, StatusCode::OK);
	assert_eq!(
		status("/ledger/setLockDate", json!({"entityId":eid,"lockDate":"2020-01-01"})).await,
		StatusCode::OK
	);

	// An admin does both but not the owner-only tasks.
	member.role = "admin".into();
	member.save(&w.db).await.unwrap();
	w.state.invalidate_entity(entity);
	assert_eq!(status("/category/create", category.clone()).await, StatusCode::OK);
	assert_eq!(status("/ledger/saveDraftJournal", journal.clone()).await, StatusCode::OK);
	assert_eq!(status("/entity/update", rename.clone()).await, StatusCode::FORBIDDEN);

	// A member row cannot claim the owner's authority.
	member.role = "owner".into();
	member.save(&w.db).await.unwrap();
	w.state.invalidate_entity(entity);
	assert_eq!(status("/entity/get", json!({"entityId":eid})).await, StatusCode::OK);
	assert_eq!(status("/category/create", category.clone()).await, StatusCode::FORBIDDEN);
	assert_eq!(status("/entity/update", rename).await, StatusCode::FORBIDDEN);
}

#[test]
fn a_stranger_cannot_see_the_people_list() {
	big_stack(a_stranger_cannot_see_the_people_list_body);
}

async fn a_stranger_cannot_see_the_people_list_body() {
	let w = world().await;
	let (status, _) = api(
		&w.api,
		&w.bob.session,
		"/member/list",
		json!({"entityId":w.alice.entity}),
	)
	.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
}

#[test]
fn mcp_create_account_follows_the_household_rules_and_defaults() {
	big_stack(mcp_create_account_follows_the_household_rules_and_defaults_body);
}

/// `create_account` goes through `account/create`: an omitted `onBudget`
/// is off budget, the opening balance is posted, a loan cannot go on
/// budget, a missing currency is refused, and another owner's budget is
/// refused, each leaving no row behind. The account it makes matches the
/// one the route makes from the same arguments.
async fn mcp_create_account_follows_the_household_rules_and_defaults_body() {
	let w = world().await;
	let args = json!({"entityId":w.alice.entity,"name":"Savings","kind":"savings","currencyCode":"GBP","openingBalanceMinor":50000});
	let res = tool(&w.mcp, &w.alice.token, "create_account", args.clone()).await;
	assert!(accepted(&res), "{res}");
	let routed = ok(&w.api, &w.alice.session, "/account/create", args).await;
	let made = openbudget_db::Account::query()
		.filter(|a| a.name.eq("Savings".to_owned()))
		.all(&w.db)
		.await
		.unwrap();
	assert_eq!(made.len(), 2);
	for account in &made {
		assert_eq!(account.entity_id, uuid(&w.alice.entity));
		assert_eq!(account.kind, "savings");
		assert_eq!(account.currency_code, "GBP");
		assert!(!account.on_budget, "an omitted onBudget is off budget");
		assert_eq!(account.balance_minor, 50000);
		assert_eq!(account.balance_source, "transactions");
		let opening = Transaction::query()
			.filter(|t| t.account_id.eq(account.id))
			.all(&w.db)
			.await
			.unwrap();
		assert_eq!(opening.len(), 1);
		assert_eq!(opening[0].amount_minor, 50000);
	}
	assert!(made.iter().any(|a| a.id.to_string() == routed["id"].as_str().unwrap()));

	let before = openbudget_db::Account::query().all(&w.db).await.unwrap().len();
	for (who, args) in [
		(&w.alice.token, json!({"entityId":w.alice.entity,"name":"Mortgage","kind":"loan","currencyCode":"GBP","onBudget":true})),
		(&w.alice.token, json!({"entityId":w.alice.entity,"name":"No currency","kind":"checking"})),
		(&w.bob.token, json!({"entityId":w.alice.entity,"name":"Sneaky","kind":"checking","currencyCode":"GBP"})),
	] {
		let res = tool(&w.mcp, who, "create_account", args.clone()).await;
		assert!(refused(&res), "{args}: {res}");
	}
	assert_eq!(openbudget_db::Account::query().all(&w.db).await.unwrap().len(), before);
}

mod confirmation;
mod figures;
mod writers;
