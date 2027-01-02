use super::*;
use crate::api::budget;

pub(super) struct Register {
	pub(super) f: F,
	headers: HeaderMap,
}
impl Register {
	async fn new() -> Self {
		Self::in_db(openbudget_db::open_in_memory().await.unwrap()).await
	}
	pub(super) async fn in_db(db: Db) -> Self {
		let state = BackendState::new(
			db,
			"https://example.org",
			b"synthetic-register-books-key",
			None,
		)
		.unwrap();
		let login = Box::pin(crate::api::auth::register_email_password(
			&state,
			&format!("test-{}@customer.example", Uuid::new_v4()),
			"Example-password-ForTests-47!",
			&Default::default(),
		))
		.await
		.unwrap();
		let user = parse_id(&login.auth_user_id, "userId").unwrap();
		let k = entity(&state.db, user, "GBP").await;
		let a = bank(&state.db, k, "GBP", true).await;
		let mut headers = HeaderMap::new();
		headers.insert(
			header::AUTHORIZATION,
			HeaderValue::from_str(&format!("Bearer {}", login.token)).unwrap(),
		);
		let f = F { state, user, k, a };
		Self { f, headers }
	}
	async fn rpc(&self, ep: &str, m: &str, v: Value) -> Outcome<Value> {
		let resp = Box::pin(budget::dispatch(
			&self.f.state,
			ep,
			m,
			&self.headers,
			&Bytes::from(v.to_string()),
		))
		.await?
		.unwrap();
		let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
			.await
			.unwrap();
		Ok(serde_json::from_slice(&bytes).unwrap())
	}
	async fn tx(&self, m: &str, v: Value) -> Value {
		self.rpc("transaction", m, v).await.unwrap()
	}
	pub(super) async fn imported(&self, n: i64) -> Value {
		let result=self.tx("importRows",json!({"accountId":self.f.a,"rows":[{"date":D,"description":"Synthetic reference","payeeName":"Synthetic merchant","amountMinor":n,"externalId":"fixture-bank-1"}]})).await;
		assert_eq!(result["insertedCount"], 1);
		self.list().await
	}
	async fn list(&self) -> Value {
		let page = self
			.f
			.ok("listBankTransactions", json!({"accountId":self.f.a}))
			.await;
		serde_json::from_value::<openbudget_api::TransactionPage>(page.clone()).unwrap();
		assert_eq!(page["items"].as_array().unwrap().len(), 1);
		page["items"][0].clone()
	}
}

#[test]
fn repeated_selections_book_once_preserve_register_and_reversal_clears_hint() {
	with_register_stack(
		repeated_selections_book_once_preserve_register_and_reversal_clears_hint_body,
	);
}
async fn repeated_selections_book_once_preserve_register_and_reversal_clears_hint_body() {
	let r = Register::new().await;
	let f = &r.f;
	let chart = f.chart().await;
	r.tx(
		"create",
		json!({"input":{"accountId":f.a,"date":D,"amountMinor":4000,"lines":[]}}),
	)
	.await;
	let item = r.imported(-1250).await;
	assert!(item["bookedJournalId"].is_null());
	assert_eq!(item["payeeName"], "Synthetic merchant");
	assert_eq!(item["accountName"], "GBP");
	assert_eq!(item["accountCurrencyCode"], "GBP");
	let t = &item["transaction"];
	assert_eq!(t["externalId"], "fixture-bank-1");
	assert_eq!(f.acc().await.balance_minor, 2750);
	let input = json!({"accountId":f.a,"transactionId":t["id"],"revision":t["revision"]});
	assert!(f.ok("bankJournal", input.clone()).await.is_null());
	assert_eq!(f.trial(D).await["totalDebitMinor"], 0);
	let v = merge(input.clone(), json!({"categoryId":account(&chart,"5600")}));
	let j = f.ok("bankJournal", v.clone()).await;
	let k = f.ok("bankJournal", v).await;
	assert_eq!(j, k);
	let retry = merge(input.clone(), json!({"categoryId":Uuid::new_v4()}));
	assert_eq!(f.ok("bankJournal", retry.clone()).await, j);
	let mut e = Entity::query().one(f.db()).await.unwrap();
	e.archived_at = Some(stamp());
	e.save(f.db()).await.unwrap();
	assert_eq!(f.ok("bankJournal", retry).await, j);
	e.archived_at = None;
	e.save(f.db()).await.unwrap();
	assert_eq!(j["source"], "transaction");
	assert_eq!(j["status"], "posted");
	assert_eq!(j["sourceTransactionId"], t["id"]);
	assert_eq!(j["sourceRevision"], t["revision"]);
	assert_eq!(j["postedBy"], json!(f.user));
	assert_eq!(j["date"], t["date"]);
	assert_eq!(f.ok("bankJournal", input).await, j);
	assert_eq!(r.list().await["bookedJournalId"], j["id"]);
	assert_eq!(
		f.ok("listJournals", json!({}))
			.await
			.as_array()
			.unwrap()
			.len(),
		1
	);
	let after = f.trial(D).await;
	assert_eq!(after["totalDebitMinor"], 1250);
	assert_eq!(after["totalCreditMinor"], 1250);
	for (code, key) in [("5600", "debitMinor"), ("1001", "creditMinor")] {
		assert_eq!(
			after["rows"]
				.as_array()
				.unwrap()
				.iter()
				.find(|row| row["accountCode"] == code)
				.unwrap()[key],
			1250
		);
	}
	let get = json!({"transactionId":t["id"]});
	let stored = r.tx("get", get.clone()).await;
	for k in ["externalId", "amountMinor", "revision"] {
		assert_eq!(stored["transaction"][k], t[k]);
	}
	assert_eq!(f.acc().await.balance_minor, 2750);
	assert_eq!(
		r.rpc("transaction", "delete", get.clone())
			.await
			.unwrap_err()
			.code,
		BAD
	);
	assert_eq!(
		r.rpc(
			"transaction",
			"update",
			merge(
				get,
				json!({"input":{"accountId":f.a,"date":D,"amountMinor":-1400,"lines":[]}})
			)
		)
		.await
		.unwrap_err()
		.code,
		BAD
	);
	f.ok("reverseJournal", json!({"journalId":j["id"],"date":D}))
		.await;
	assert!(r.list().await["bookedJournalId"].is_null());
}

#[test]
fn exact_manual_match_within_week_excludes_reversed_and_wrong_amount() {
	with_register_stack(exact_manual_match_within_week_excludes_reversed_and_wrong_amount_body);
}
async fn exact_manual_match_within_week_excludes_reversed_and_wrong_amount_body() {
	let r = Register::new().await;
	let f = &r.f;
	let chart = f.chart().await;
	let mut j = Value::Null;
	for (n, d, reference) in [
		(999, "2026-03-12", "WRONG-1"),
		(1250, "2026-03-30", "LATE-1"),
		(1250, "2026-03-12", "HALE-22"),
	] {
		j = f
			.post(&merge(
				entry(&account(&chart, "5600"), &account(&chart, "1001"), n),
				json!({"date":d,"reference":reference}),
			))
			.await;
	}
	let view = r.imported(-1250).await;
	assert!(view["bookedJournalId"].is_null());
	assert_eq!(view["suggestedJournalId"], j["id"]);
	assert_eq!(view["suggestedJournalReference"], "HALE-22");
	f.ok("reverseJournal", json!({"journalId":j["id"],"date":D}))
		.await;
	assert!(r.list().await["suggestedJournalId"].is_null());
}

#[test]
fn rejects_wrong_owner_account_category_revision_and_manual_movement() {
	with_register_stack(rejects_wrong_owner_account_category_revision_and_manual_movement_body);
}
async fn rejects_wrong_owner_account_category_revision_and_manual_movement_body() {
	let r = Register::new().await;
	let f = &r.f;
	let chart = f.chart().await;
	let t = r.imported(2000).await["transaction"].clone();
	let other = F::in_db(f.db().clone(), "GBP").await;
	let foreign = other.chart().await;
	let manual = r
		.tx(
			"create",
			json!({"input":{"accountId":f.a,"date":D,"amountMinor":3000,"lines":[]}}),
		)
		.await;
	let wrong = bank(f.db(), f.k, "GBP", true).await;
	let input = json!({"entityId":f.k,"accountId":f.a,"transactionId":t["id"],"revision":t["revision"],"categoryId":account(&chart,"5600")});
	for m in ["bankJournal", "listBankTransactions"] {
		assert_eq!(
			Box::pin(journal::dispatch(&f.state, other.user, m, &input))
				.await
				.unwrap_err()
				.code,
			DENIED
		);
	}
	for (patch, err) in [
		(json!({"accountId":wrong}), GONE),
		(json!({"revision":t["revision"].as_i64().unwrap()+1}), BAD),
		(json!({"categoryId":account(&foreign,"5600")}), BAD),
		(
			json!({"transactionId":manual["transaction"]["id"],"revision":manual["transaction"]["revision"]}),
			BAD,
		),
	] {
		f.err("bankJournal", merge(input.clone(), patch), err).await;
	}
	assert_eq!(f.ok("listJournals", json!({})).await, json!([]));
	assert_eq!(f.acc().await.balance_minor, 5000);
}
#[test]
fn bank_page_is_stable_under_date_ties() {
	with_register_stack(bank_page_is_stable_under_date_ties_body);
}
async fn bank_page_is_stable_under_date_ties_body() {
	let r = Register::new().await;
	let f = &r.f;
	f.chart().await;
	let rows = (0..51)
		.map(
			|n| json!({"date":D,"amountMinor":100,"description":"Same day","externalId":format!("row-{n}")}),
		)
		.collect::<Vec<_>>();
	assert_eq!(
		r.tx("importRows", json!({"accountId":f.a,"rows":rows}))
			.await["insertedCount"],
		51
	);
	let first = f.ok("listBankTransactions", json!({"accountId":f.a})).await;
	let last = f
		.ok(
			"listBankTransactions",
			json!({"accountId":f.a,"cursor":first["nextCursor"]}),
		)
		.await;
	assert_eq!(first["items"].as_array().unwrap().len(), 50);
	assert_eq!(last["items"].as_array().unwrap().len(), 1);
	assert!(last["nextCursor"].is_null());
	assert!(
		first["items"][49]["transaction"]["id"].as_str()
			> last["items"][0]["transaction"]["id"].as_str()
	);
	f.err(
		"listBankTransactions",
		json!({"accountId":f.a,"cursor":"invalid"}),
		BAD,
	)
	.await;
}

impl Register {
	async fn rows(&self) -> Vec<Value> {
		self.tx(
			"list",
			json!({"query":{"entityId":self.f.k,"accountId":self.f.a}}),
		)
		.await["items"]
			.as_array()
			.unwrap()
			.clone()
	}
	async fn tie(&self, balance: i64, difference: i64, count: i64) {
		let result=self.tx("reconcile",json!({"accountId":self.f.a,"statementDate":"2026-03-11","statementBalanceMinor":65000,"createAdjustment":false})).await;
		assert_eq!(result["clearedBalanceMinor"], balance);
		assert_eq!(result["differenceMinor"], difference);
		assert_eq!(result["reconciledCount"], count);
		assert!(result["adjustmentTransactionId"].is_null());
	}
}

#[test]
fn statement_ties_out_after_missing_line_and_duplicate_resolved() {
	with_register_stack(statement_ties_out_after_missing_line_and_duplicate_resolved_body);
}
async fn statement_ties_out_after_missing_line_and_duplicate_resolved_body() {
	let r = Register::new().await;
	let f = &r.f;
	let savings = bank(f.db(), f.k, "GBP", true).await;
	let opening=r.tx("create",json!({"input":{"accountId":f.a,"date":D,"amountMinor":100000,"description":"Opening deposit","status":"cleared","lines":[]}})).await;
	let pair=r.tx("createTransfer",json!({"input":{"fromAccountId":f.a,"toAccountId":savings,"date":D,"fromAmountMinor":20000,"status":"cleared"}})).await;
	let pending=r.tx("create",json!({"input":{"accountId":f.a,"date":D,"amountMinor":-1800,"description":"Pending card purchase","lines":[]}})).await;
	let known = json!({"date":D,"amountMinor":-12500,"description":"Workshop supplies","externalId":"statement-01"});
	let first = r
		.tx("importRows", json!({"accountId":f.a,"rows":[known]}))
		.await;
	assert_eq!(first["insertedCount"], 1);
	assert_eq!(first["skippedDuplicateCount"], 0);
	assert_eq!(first["errors"], json!([]));
	assert_eq!(first["inserted"].as_array().unwrap().len(), 1);
	let find = |rows: Vec<Value>, external: &str| {
		rows.into_iter()
			.find(|row| row["transaction"]["externalId"] == external)
			.unwrap()["transaction"]
			.clone()
	};
	let imported = find(r.rows().await, "statement-01");
	assert_eq!(imported["status"], "uncleared");
	assert_eq!(
		r.tx(
			"setStatus",
			json!({"transactionIds":[imported["id"]],"status":"cleared"})
		)
		.await,
		1
	);
	assert_eq!(f.acc().await.balance_minor, 65700);
	r.tie(67500, -2500, 0).await;
	assert_eq!(
		r.tx("get", json!({"transactionId":opening["transaction"]["id"]}))
			.await["transaction"]["status"],
		"cleared"
	);
	assert!(f.acc().await.reconciled_through_date.is_none());
	let missing = json!({"date":"2026-03-11","amountMinor":-2500,"description":"Missing service fee","externalId":"statement-02"});
	let duplicate = merge(known.clone(), json!({"externalId":"overlap-01"}));
	let retry = r
		.tx(
			"importRows",
			json!({"accountId":f.a,"rows":[known,missing,duplicate]}),
		)
		.await;
	assert_eq!(retry["insertedCount"], 2);
	assert_eq!(retry["skippedDuplicateCount"], 1);
	assert_eq!(retry["errors"], json!([]));
	assert_eq!(retry["inserted"].as_array().unwrap().len(), 2);
	let fee = find(r.rows().await, "statement-02");
	let double = find(r.rows().await, "overlap-01");
	assert_eq!(
		r.tx(
			"setStatus",
			json!({"transactionIds":[fee["id"],double["id"]],"status":"cleared"})
		)
		.await,
		2
	);
	r.tie(52500, 12500, 0).await;
	assert_eq!(f.acc().await.balance_minor, 50700);
	let dup = r
		.tx(
			"findDuplicates",
			json!({"accountId":f.a,"date":D,"amountMinor":-12500}),
		)
		.await;
	assert_eq!(dup.as_array().unwrap().len(), 2);
	for t in [&imported, &double] {
		assert!(
			dup.as_array()
				.unwrap()
				.iter()
				.any(|r| r["transaction"]["id"] == t["id"])
		);
	}
	r.tx("delete", json!({"transactionId":double["id"]})).await;
	r.tie(65000, 0, 4).await;
	let rows = r.rows().await;
	assert_eq!(rows.len(), 5);
	for t in [
		&opening["transaction"],
		&imported,
		&fee,
		&pair[0]["transaction"],
		&pending["transaction"],
	] {
		assert_eq!(
			rows.iter()
				.find(|r| r["transaction"]["id"] == t["id"])
				.unwrap()["transaction"]["status"],
			if t == &pending["transaction"] {
				"uncleared"
			} else {
				"reconciled"
			}
		);
	}
	assert_eq!(
		f.acc()
			.await
			.reconciled_through_date
			.unwrap()
			.date_naive()
			.to_string(),
		"2026-03-11"
	);
	assert_eq!(f.acc().await.balance_minor, 63200);
	let peer = r
		.tx("get", json!({"transactionId":pair[1]["transaction"]["id"]}))
		.await;
	assert_eq!(peer["transaction"]["amountMinor"], 20000);
	assert_eq!(peer["transaction"]["status"], "cleared");
	assert_eq!(
		peer["transferPeer"]["transactionId"],
		pair[0]["transaction"]["id"]
	);
	assert_eq!(peer["transferPeer"]["amountMinor"], -20000);
	let a = Account::query()
		.filter(|a| a.id.eq(savings))
		.one(f.db())
		.await
		.unwrap();
	assert!(a.reconciled_through_date.is_none());
	assert_eq!(a.balance_minor, 20000);
	r.tie(65000, 0, 0).await;
}
#[test]
fn explicit_payee_feedback_changes_next_import_without_rewriting_history() {
	with_register_stack(explicit_payee_feedback_changes_next_import_without_rewriting_history_body);
}
async fn explicit_payee_feedback_changes_next_import_without_rewriting_history_body() {
	let r = Register::new().await;
	let f = &r.f;
	let p = r
		.rpc(
			"payee",
			"create",
			json!({"entityId":f.k,"name":"Fixture Stationery"}),
		)
		.await
		.unwrap();
	let category = openbudget_db::NewCategory {
		entity_id: f.k,
		name: "Purchases".into(),
		sort_order: 0,
		is_hidden: false,
	}
	.insert(f.db())
	.await
	.unwrap();
	let mut choices = vec![];
	for name in ["General expenses", "Office supplies"] {
		let envelope = openbudget_db::NewEnvelope {
			entity_id: f.k,
			category_id: category.id,
			name: name.into(),
			sort_order: 0,
			note: None,
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden: false,
		}
		.insert(f.db())
		.await
		.unwrap();
		choices.push(json!(envelope.id));
	}
	let rule = r
		.rpc(
			"transactionRule",
			"create",
			json!({"entityId":f.k,"payeeId":p["id"],"envelopeId":choices[0]}),
		)
		.await
		.unwrap();
	let mut keys = vec![];
	for n in [-500, -1200] {
		let created=r.tx("create",json!({"input":{"accountId":f.a,"date":D,"payeeId":p["id"],"amountMinor":n,"description":"Receipt","lines":[]}})).await;
		assert_eq!(created["lines"][0]["envelopeId"], choices[0]);
		keys.push(created["transaction"]["id"].clone());
	}
	assert_eq!(f.acc().await.balance_minor, -1700);
	r.tx("update",json!({"transactionId":keys[1],"input":{"accountId":f.a,"date":D,"payeeId":p["id"],"amountMinor":-1200,"description":"Receipt","lines":[{"amountMinor":-1200,"envelopeId":choices[1]}]}})).await;
	r.rpc(
		"transactionRule",
		"update",
		json!({"ruleId":rule["id"],"envelopeId":choices[1]}),
	)
	.await
	.unwrap();
	let saved = r
		.rpc("transactionRule", "list", json!({"entityId":f.k}))
		.await
		.unwrap();
	assert_eq!(saved.as_array().unwrap().len(), 1);
	assert_eq!(saved[0]["id"], rule["id"]);
	assert_eq!(saved[0]["envelopeId"], choices[1]);
	assert_eq!(saved[0]["enabled"], true);
	for (k, expected) in keys.iter().zip(&choices) {
		assert_eq!(
			&r.tx("get", json!({"transactionId":k})).await["lines"][0]["envelopeId"],
			expected
		);
	}
	assert_eq!(f.acc().await.balance_minor, -1700);
	let repeat=r.tx("importRows",json!({"accountId":f.a,"rows":[{"date":"2026-03-11","amountMinor":-800,"description":"New receipt from same payee","payeeName":p["name"],"externalId":"repeat-receipt"}]})).await;
	assert_eq!(repeat["insertedCount"], 1);
	assert_eq!(repeat["errors"], json!([]));
	let rows = r.rows().await;
	assert_eq!(rows.len(), 3);
	let next = rows
		.iter()
		.find(|row| row["transaction"]["externalId"] == "repeat-receipt")
		.unwrap();
	assert_eq!(next["transaction"]["payeeId"], p["id"]);
	assert_eq!(next["lines"][0]["envelopeId"], choices[1]);
	assert_eq!(next["lines"][0]["amountMinor"], -800);
	assert_eq!(f.acc().await.balance_minor, -2500);
}

// The register router and the books workflow both retain large debug futures.
fn with_register_stack<F, Fut>(body: F)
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

impl Register {
	async fn agent(&self, m: &str, v: Value) -> Outcome<Value> {
		let response = Box::pin(crate::api::agent::handle_agent_domain(
			&self.f.state,
			"agent",
			m,
			&self.headers,
			&Bytes::from(v.to_string()),
		))
		.await?;
		let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		Ok(serde_json::from_slice(&bytes).unwrap())
	}
	async fn allocations(&self, ids: &[Value], expected: [i64; 2]) {
		let view = self
			.rpc(
				"budget",
				"getMonth",
				json!({"entityId":self.f.k,"month":202606}),
			)
			.await
			.unwrap();
		assert_eq!(view["summary"]["totalAllocatedMinor"], 11000);
		assert_eq!(view["summary"]["readyToAssignMinor"], 2000);
		for (id, amount) in ids.iter().zip(expected) {
			let env = view["envelopes"]
				.as_array()
				.unwrap()
				.iter()
				.find(|r| &r["envelope"]["id"] == id)
				.unwrap();
			assert_eq!(env["allocatedMinor"], amount);
		}
	}
}
async fn proposal_workflow(apply: bool) {
	let r = Register::new().await;
	let f = &r.f;
	let category = r
		.rpc(
			"category",
			"create",
			json!({"entityId":f.k,"name":"Office costs"}),
		)
		.await
		.unwrap();
	let mut ids = vec![];
	for name in ["Office", "Reserve"] {
		let e = r
			.rpc(
				"envelope",
				"create",
				json!({"entityId":f.k,"categoryId":category["id"],"name":name}),
			)
			.await
			.unwrap();
		ids.push(e["id"].clone());
	}
	r.tx("create",json!({"input":{"accountId":f.a,"date":"2026-06-12","description":"Synthetic plan funding","amountMinor":13000,"lines":[]}})).await;
	r.rpc("budget","setAllocations",json!({"entityId":f.k,"month":202606,"allocations":[{"envelopeId":ids[0],"allocatedMinor":10000},{"envelopeId":ids[1],"allocatedMinor":1000}]})).await.unwrap();
	let original = [10000, 1000];
	r.allocations(&ids, original).await;
	let proposed=crate::mcp::native::run_native_tool(&f.state,f.user,crate::mcp::AccessLevel::Propose,None,"propose_move_money",json!({"entityId":f.k,"fromEnvelopeId":ids[0],"toEnvelopeId":ids[1],"amountMinor":2500,"month":202606,"reason":"Set aside more of the existing office funding."})).await.unwrap();
	let key = &proposed["proposalId"];
	assert_eq!(proposed["status"], "pending");
	let pending = r
		.agent("listProposals", json!({"entityId":f.k}))
		.await
		.unwrap();
	assert_eq!(pending.as_array().unwrap().len(), 1);
	assert_eq!(&pending[0]["id"], key);
	assert_eq!(pending[0]["kind"], "moveMoney");
	assert_eq!(pending[0]["status"], "pending");
	assert!(pending[0]["resolvedAt"].is_null());
	r.allocations(&ids, original).await;
	let arg = json!({"proposalId":key});
	let (method, status, expected) = if apply {
		("applyProposal", "applied", [7500, 3500])
	} else {
		("dismissProposal", "dismissed", original)
	};
	let resolved = r.agent(method, arg.clone()).await.unwrap();
	assert_eq!(&resolved["id"], key);
	assert_eq!(resolved["status"], status);
	assert_eq!(
		r.agent("listProposals", json!({"entityId":f.k}))
			.await
			.unwrap(),
		json!([])
	);
	r.allocations(&ids, expected).await;
	assert_eq!(r.agent("applyProposal", arg).await.unwrap_err().code, BAD);
	let stored = r
		.agent("listProposals", json!({"entityId":f.k,"pendingOnly":false}))
		.await
		.unwrap();
	assert_eq!(stored.as_array().unwrap().len(), 1);
	assert_eq!(stored[0]["status"], status);
	let stamp = |v: &Value| {
		budget::parse_timestamp(v["resolvedAt"].as_str().unwrap())
			.unwrap()
			.timestamp_millis()
	};
	assert_eq!(stamp(&stored[0]), stamp(&resolved));
	r.allocations(&ids, expected).await;
	assert_eq!(f.acc().await.balance_minor, 13000);
	assert_eq!(r.rows().await.len(), 1);
}
#[test]
fn approval_moves_assigned_money_exactly_once() {
	with_register_stack(|| proposal_workflow(true));
}
#[test]
fn dismissal_keeps_allocations_and_rejects_later_approval() {
	with_register_stack(|| proposal_workflow(false));
}
