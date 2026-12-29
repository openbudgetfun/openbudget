use std::io::Cursor;
use std::io::Write;
use std::sync::Mutex;

use openbudget_db::Db;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewEntity;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;

use super::*;
#[cfg(feature = "history-rehearsal")]
mod postgres;

struct Fake {
	requests: Mutex<Vec<String>>,
	plan: Mutex<Value>,
}
impl ynab::Transport for Fake {
	async fn get(&self, url: String, authorization: String) -> Result<(u16, Vec<u8>), String> {
		self.requests.lock().unwrap().push(url.clone());
		if authorization != "Bearer good-token" {
			return Ok((401, vec![]));
		}
		let response = if url == "https://api.ynab.com/v1/plans" {
			json!({"data":{"plans":[{"id":"plan-1","name":"Household","last_modified_on":"2026-12-01T10:00:00Z"}]}})
		} else {
			assert_eq!(url, "https://api.ynab.com/v1/plans/plan-1");
			self.plan.lock().unwrap().clone()
		};
		Ok((200, serde_json::to_vec(&response).unwrap()))
	}
}
struct F {
	state: BackendState,
	user: User,
	k: Id<Entity>,
	http: Fake,
}
async fn entity(db: &Db, user: User) -> Id<Entity> {
	NewEntity {
		owner_id: user,
		name: "Test book".into(),
		kind: "individual".into(),
		country_code: "US".into(),
		base_currency_code: "USD".into(),
		time_zone: "America/New_York".into(),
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
}
impl F {
	async fn new() -> Self {
		Self::in_db(openbudget_db::open_in_memory().await.unwrap()).await
	}

	async fn in_db(db: Db) -> Self {
		let email = leptoskit_db::Email::parse(&format!("{}@example.com", Uuid::new_v4())).unwrap();
		let user =
			leptoskit_auth::ensure_verified_email_account(&db.system("openbudget-auth"), &email)
				.await
				.unwrap();
		let k = entity(&db, user).await;
		let state = BackendState::new_with_providers(
			db,
			"https://example.org",
			b"synthetic-test-key-import",
			None,
			|name| (name == "YNAB_IMPORT_ENABLED").then(|| "true".into()),
		)
		.unwrap();
		Self {
			state,
			user,
			k,
			http: Fake {
				requests: Default::default(),
				plan: Mutex::new(serde_json::from_str(include_str!("fixtures/plan.json")).unwrap()),
			},
		}
	}

	fn db(&self) -> &Db {
		&self.state.db
	}

	async fn call(&self, m: &str, v: Value) -> Outcome<Value> {
		Box::pin(dispatch(&self.state, self.user, m, &v, &self.http)).await
	}

	async fn ok(&self, m: &str, v: Value) -> Value {
		let r = self.call(m, v).await.unwrap();
		if !matches!(m, "ynabPlans" | "list") {
			serde_json::from_value::<openbudget_api::DataImport>(r.clone()).unwrap();
		}
		r
	}

	async fn start(&self, source: &str) -> Value {
		self.ok("start", json!({"entityId":self.k,"source":source}))
			.await["id"]
			.clone()
	}

	async fn upload(&self, source: &str, files: &[(&str, &[u8])], size: usize) -> Value {
		let id = self.start(source).await;
		for (name, data) in files {
			for (i, part) in data.chunks(size).enumerate() {
				self.ok(
					"addFilePart",
					json!({"importId":id,"fileName":name,"partIndex":i,"base64Part":BASE64.encode(part)}),
				)
				.await;
			}
		}
		id
	}

	async fn ynab(&self) -> Value {
		let id = self.start("ynabApi").await;
		self.ok(
			"previewYnab",
			json!({"importId":id,"token":"good-token","planId":"plan-1"}),
		)
		.await
	}

	async fn apply(&self, id: &Value) -> Value {
		for _ in 0..50 {
			let r = self.ok("applyStep", json!({"importId":id})).await;
			self.balances().await;
			if r["status"] == "applied" {
				return r;
			}
			assert_eq!(r["status"], "applying");
			assert_eq!(self.ok("get", json!({"importId":id})).await, r);
		}
		panic!("an import must finish")
	}

	async fn banks(&self) -> Vec<Account> {
		Account::query()
			.filter(|r| r.entity_id.eq(self.k))
			.all(self.db())
			.await
			.unwrap()
	}

	async fn bank(&self, name: &str) -> Account {
		self.banks()
			.await
			.into_iter()
			.find(|a| a.name == name)
			.unwrap()
	}

	async fn rows(&self) -> Vec<Transaction> {
		Transaction::query()
			.filter(|r| r.entity_id.eq(self.k))
			.all(self.db())
			.await
			.unwrap()
	}

	async fn balances(&self) {
		let rows = self.rows().await;
		for a in self.banks().await {
			assert_eq!(
				a.balance_minor,
				rows.iter()
					.filter(|r| r.account_id == a.id)
					.map(|r| r.amount_minor)
					.sum::<i64>()
			)
		}
	}

	async fn lines(&self, r: &Transaction) -> Vec<TransactionLine> {
		TransactionLine::query()
			.filter(|l| l.transaction_id.eq(r.id))
			.order_by(|l| l.sort_order.asc())
			.all(self.db())
			.await
			.unwrap()
	}

	async fn stored(&self) -> Vec<DataImportBlob> {
		DataImportBlob::query().all(self.db()).await.unwrap()
	}
}
fn single<T>(items: &[T]) -> &T {
	assert_eq!(items.len(), 1);
	&items[0]
}
#[tokio::test]
async fn lists_plans_with_token_and_never_stores_it() {
	let f = F::new().await;
	let plans = f.ok("ynabPlans", json!({"token":"good-token"})).await;
	assert!(plans["error"].is_null());
	assert_eq!(
		single(plans["plans"].as_array().unwrap())["name"],
		"Household"
	);
	assert_eq!(
		single(&f.http.requests.lock().unwrap()),
		"https://api.ynab.com/v1/plans"
	);
	let refused = f.ok("ynabPlans", json!({"token":"wrong-token"})).await;
	assert_eq!(refused["plans"], json!([]));
	assert!(
		refused["error"]
			.as_str()
			.unwrap()
			.contains("didn’t accept that token")
	);
	f.balances().await;
}
#[tokio::test]
async fn previews_without_writing_then_applies_in_steps() {
	let f = F::new().await;
	let r = f.ynab().await;
	assert_eq!(r["status"], "previewed");
	let s = &r["summary"];
	assert_eq!(s["title"], "Household");
	assert_eq!(
		s["accounts"]
			.as_array()
			.unwrap()
			.iter()
			.map(|a| a["name"].as_str().unwrap())
			.collect::<Vec<_>>(),
		["Checking", "Visa", "Car loan", "Old savings"]
	);
	for (k, n) in [
		("transactionCount", 3),
		("transferCount", 1),
		("allocationCount", 2),
		("goalCount", 1),
		("alreadyImportedCount", 0),
	] {
		assert_eq!(s[k], n)
	}
	assert!(f.rows().await.is_empty());
	assert!(!r.to_string().contains("good-token"));
	assert!(
		!f.stored()
			.await
			.into_iter()
			.map(|b| b.content)
			.collect::<String>()
			.contains("good-token")
	);
	let applied = f.apply(&r["id"]).await;
	assert_eq!(applied["status"], "applied");
	let p = &applied["progress"];
	for (k, n) in [
		("accountsCreated", 4),
		("transactionsCreated", 3),
		("transfersCreated", 1),
		("allocationsCreated", 2),
		("goalsCreated", 1),
		("errorCount", 0),
	] {
		assert_eq!(p[k], n, "{p}")
	}
	assert_eq!(p["done"], p["total"]);
	let chk = f.bank("Checking").await;
	assert!(chk.on_budget);
	assert_eq!(chk.balance_minor, 300000 - 7500 - 15000);
	let loan = f.bank("Car loan").await;
	assert_eq!(loan.kind, "loan");
	assert!(!loan.on_budget);
	assert_eq!(loan.balance_minor, 15000);
	assert!(f.bank("Old savings").await.closed_at.is_some());
	let grocery = Envelope::query()
		.filter(|e| e.entity_id.eq(f.k) & e.name.eq("Groceries".to_owned()))
		.one(f.db())
		.await
		.unwrap();
	let visa = f.bank("Visa").await;
	let rows = f.rows().await;
	let shop = rows.iter().find(|r| r.account_id == visa.id).unwrap();
	assert_eq!(single(&f.lines(shop).await).envelope_id, Some(grocery.id));
	assert_eq!(shop.status, "cleared");
	let split = rows
		.iter()
		.find(|r| r.account_id == chk.id && r.amount_minor == -7500)
		.unwrap();
	let lines = f.lines(split).await;
	assert_eq!(
		lines.iter().map(|l| l.amount_minor).collect::<Vec<_>>(),
		[-5000, -2500]
	);
	assert_eq!(
		lines.iter().map(|l| l.envelope_id).collect::<Vec<_>>(),
		[Some(grocery.id), None]
	);
	let goal = EnvelopeGoal::query()
		.filter(|g| g.envelope_id.eq(grocery.id))
		.one(f.db())
		.await
		.unwrap();
	assert_eq!(goal.kind, "monthlyFunding");
	assert_eq!(goal.amount_minor, 40000);
	let a = MonthlyAllocation::query()
		.filter(|a| a.envelope_id.eq(grocery.id))
		.one(f.db())
		.await
		.unwrap();
	assert_eq!(a.month, 202611);
	assert_eq!(a.allocated_minor, 40000);
	let leg = rows
		.iter()
		.find(|r| r.account_id == chk.id && r.amount_minor == -15000)
		.unwrap();
	assert_eq!(
		Transfer::query()
			.filter(|t| t.from_transaction_id.eq(leg.id) | t.to_transaction_id.eq(leg.id))
			.all(f.db())
			.await
			.unwrap()
			.len(),
		1
	);
	assert_eq!(leg.account_id, chk.id);
	assert!(single(&f.lines(leg).await).envelope_id.is_some());
	assert!(f.stored().await.is_empty());
	assert_eq!(
		f.ok("applyStep", json!({"importId":r["id"]})).await,
		applied
	);
}
#[tokio::test]
async fn same_plan_again_adds_only_what_is_new() {
	let f = F::new().await;
	f.apply(&f.ynab().await["id"]).await;
	let n = f.rows().await.len();
	f.http.plan.lock().unwrap()["data"]["plan"]["transactions"].as_array_mut().unwrap().push(json!({"id":"t-new","date":"2026-12-01","amount":-1000,"account_id":"chk","category_id":"c-food","cleared":"uncleared","deleted":false}));
	let r = f.ynab().await;
	assert_eq!(r["summary"]["alreadyImportedCount"], 4);
	assert!(
		r["summary"]["accounts"]
			.as_array()
			.unwrap()
			.iter()
			.all(|a| a["alreadyImported"] == true)
	);
	let p = &f.apply(&r["id"]).await["progress"];
	assert_eq!(p["accountsCreated"], 0);
	assert_eq!(p["transactionsCreated"], 1);
	assert_eq!(p["envelopesCreated"], 0);
	assert_eq!(f.rows().await.len(), n + 1);
	assert_eq!(f.banks().await.len(), 4);
}
#[tokio::test]
async fn monarch_parts_pair_card_payments() {
	let f = F::new().await;
	let id = f
		.upload(
			"monarch",
			&[("Transactions.csv", include_bytes!("fixtures/monarch.csv"))],
			50,
		)
		.await;
	assert!(
		f.stored()
			.await
			.iter()
			.filter(|b| json!(b.data_import_id) == id)
			.count()
			> 1
	);
	let s = &f.ok("preview", json!({"importId":id})).await["summary"];
	assert_eq!(s["transactionCount"], 2);
	assert_eq!(s["transferCount"], 1);
	assert_eq!(f.apply(&id).await["progress"]["errorCount"], 0);
	assert_eq!(f.bank("Sapphire Card").await.balance_minor, 0);
	assert_eq!(f.bank("Chase Checking").await.balance_minor, 250000 - 8423);
	assert_eq!(
		single(
			&Envelope::query()
				.filter(|e| e.entity_id.eq(f.k))
				.all(f.db())
				.await
				.unwrap()
		)
		.name,
		"Groceries"
	);
	assert!(f.stored().await.is_empty());
}
fn zip_file(files: &[(&str, &[u8])]) -> Vec<u8> {
	let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
	for (name, data) in files {
		zip.start_file(*name, zip::write::SimpleFileOptions::default())
			.unwrap();
		zip.write_all(data).unwrap()
	}
	zip.finish().unwrap().into_inner()
}
#[tokio::test]
async fn ynab_export_zip_with_register_and_plan() {
	let f = F::new().await;
	let zip = zip_file(&[
		(
			"Household as of 2026-12-01 Register.csv",
			include_bytes!("fixtures/register.csv"),
		),
		(
			"Household as of 2026-12-01 Plan.csv",
			include_bytes!("fixtures/planCsv.csv"),
		),
	]);
	let id = f
		.upload(
			"ynabExport",
			&[("YNAB Export - Household.zip", &zip)],
			307200,
		)
		.await;
	assert_eq!(
		f.ok("preview", json!({"importId":id})).await["summary"]["allocationCount"],
		1
	);
	let p = &f.apply(&id).await["progress"];
	assert_eq!(p["allocationsCreated"], 1);
	assert_eq!(p["transactionsCreated"], 2);
	assert_eq!(f.bank("Checking").await.balance_minor, 100000 - 1250);
}
#[tokio::test]
async fn bad_file_refused_with_columns_and_discard_deletes_it() {
	let f = F::new().await;
	let id = f
		.upload(
			"monarch",
			&[("wrong.csv", b"Date,Merchant\n2026-11-01,Bus\n")],
			307200,
		)
		.await;
	let v = json!({"importId":id});
	let r = f.ok("preview", v.clone()).await;
	assert_eq!(r["status"], "collecting");
	assert!(
		r["error"]
			.as_str()
			.unwrap()
			.contains("It has: Date, Merchant")
	);
	assert_eq!(f.ok("discard", v.clone()).await["status"], "discarded");
	assert!(f.stored().await.is_empty());
	assert_eq!(
		f.call("applyStep", v).await.unwrap_err().code,
		"ValidationException"
	);
	f.balances().await;
}
#[tokio::test]
async fn xero_contacts_and_sales_invoices_go_to_invoicing() {
	let f = F::new().await;
	let id = f
		.upload(
			"xero",
			&[
				("Contacts.csv", include_bytes!("fixtures/contacts.csv")),
				("Invoices.csv", include_bytes!("fixtures/invoices.csv")),
				("Bills.csv", include_bytes!("fixtures/bills.csv")),
			],
			307200,
		)
		.await;
	let r = f
		.ok("preview", json!({"importId":id,"dayFirst":true}))
		.await;
	assert!(r["error"].is_null(), "{r}");
	assert_eq!(r["summary"]["invoiceCount"], 4);
	let p = &f.apply(&id).await["progress"];
	assert_eq!(p["contactsCreated"], 1);
	assert_eq!(p["invoicesCreated"], 2);
	assert!(
		single(p["errors"].as_array().unwrap())
			.as_str()
			.unwrap()
			.contains("2 supplier bills")
	);
	let contacts = Contact::query()
		.filter(|c| c.entity_id.eq(f.k))
		.all(f.db())
		.await
		.unwrap();
	let acme = single(&contacts);
	assert_eq!(acme.name, "Acme Ltd");
	assert_eq!(acme.email.as_deref(), Some("accounts@acme.example"));
	assert_eq!(
		acme.address_lines.as_deref(),
		Some("1 High Street\nUnited Kingdom")
	);
	assert_eq!(acme.tax_number.as_deref(), Some("GB123456789"));
	assert!(!contacts.iter().any(|c| c.name == "Paper Co"));
	let rows = Invoice::query()
		.filter(|i| i.entity_id.eq(f.k))
		.order_by(|i| i.number.asc())
		.all(f.db())
		.await
		.unwrap();
	assert_eq!(
		rows.iter()
			.map(|r| r.number.as_deref().unwrap())
			.collect::<Vec<_>>(),
		["INV-0041", "INV-0042"]
	);
	assert_eq!(rows[0].contact_id, Some(acme.id));
	assert_eq!(rows[0].total_minor, 12000);
	assert_eq!(rows[0].paid_minor, 12000);
	assert!(rows[1].tax_inclusive);
	assert_eq!(rows[1].total_minor, 6000);
	let lines = InvoiceLine::query()
		.filter(|l| l.invoice_id.eq(rows[1].id))
		.all(f.db())
		.await
		.unwrap();
	assert_eq!(single(&lines).net_minor, 5000);
	assert_eq!(single(&lines).tax_minor, 1000);
}
#[tokio::test]
async fn another_owner_cannot_see_or_apply_an_import() {
	let f = F::new().await;
	let k=f.upload("monarch",&[("a.csv",b"Date,Merchant,Category,Account,Original Statement,Notes,Amount,Tags\n2026-11-01,Bus,Transport,Card,,,-2.00,\n")],307200).await;
	let before = f.ok("get", json!({"importId":k})).await;
	let auth = crate::api::auth::register_email_password(
		&f.state,
		"other@example.com",
		"example-test-password-42",
		&Default::default(),
	)
	.await
	.unwrap();
	let mut headers = HeaderMap::new();
	headers.insert(
		header::AUTHORIZATION,
		format!("Bearer {}", auth.token).parse().unwrap(),
	);
	let other = f.state.authenticate(&headers).await.unwrap();
	entity(f.db(), other).await;
	for m in [
		"get",
		"applyStep",
		"preview",
		"previewYnab",
		"discard",
		"addFilePart",
		"start",
		"list",
	] {
		let body=Bytes::from(json!({"importId":k,"entityId":f.k,"source":"monarch","fileName":"x","base64Part":"YQ==","partIndex":0}).to_string());
		let err = Box::pin(handle_data_import(&f.state, m, &headers, &body))
			.await
			.unwrap_err();
		assert_eq!(
			err.code,
			if matches!(m, "start" | "list") {
				"ForbiddenException"
			} else {
				"NotFoundException"
			},
			"{m}"
		);
	}
	assert_eq!(f.ok("get", json!({"importId":k})).await, before);
	assert_eq!(f.ok("list", json!({"entityId":f.k})).await, json!([before]));
	assert_eq!(f.stored().await.len(), 1);
	assert!(f.rows().await.is_empty());
	f.balances().await;
}
#[tokio::test]
async fn retries_replace_parts_gaps_and_unsafe_archives_are_refused() {
	let f = F::new().await;
	let k = f.start("monarch").await;
	let args =
		|i: i32, s: &str| json!({"importId":k,"fileName":"a.csv","partIndex":i,"base64Part":s});
	for bad in [
		args(-1, "YQ=="),
		args(1000, "YQ=="),
		args(1, "!"),
		args(1, &BASE64.encode(vec![0; 307201])),
	] {
		assert_eq!(
			f.call("addFilePart", bad).await.unwrap_err().code,
			"ValidationException"
		)
	}
	let v = json!({"importId":k});
	f.ok("addFilePart", args(1, "YQ==")).await;
	assert!(
		f.ok("preview", v.clone()).await["error"]
			.as_str()
			.unwrap()
			.contains("missing a part")
	);
	let csv = "Date,Merchant,Amount\n01/02/2026,Café,-2.00\n".as_bytes();
	let at = csv.iter().position(|&b| b == 0xc3).unwrap() + 1;
	for (i, data) in [(0, &csv[..at]), (1, &csv[at..]), (1, &csv[at..])] {
		f.ok("addFilePart", args(i, &BASE64.encode(data))).await;
	}
	assert_eq!(f.stored().await.len(), 2);
	assert_eq!(
		f.ok("preview", json!({"importId":k,"dayFirst":true})).await["summary"]["firstDate"],
		"2026-02-01"
	);
	f.ok("applyStep", v.clone()).await;
	assert_eq!(
		f.call("discard", v.clone()).await.unwrap_err().code,
		"ValidationException"
	);
	f.apply(&k).await;
	assert_eq!(
		single(&f.rows().await).date.date_naive().to_string(),
		"2026-02-01"
	);
	assert_eq!(
		f.call("discard", v).await.unwrap_err().code,
		"ValidationException"
	);
	let zip = zip_file(&[("../bad.csv", csv)]);
	let id = f.upload("otherCsv", &[("bad.zip", &zip)], 307200).await;
	assert_eq!(
		f.ok("preview", json!({"importId":id})).await["error"],
		"Unsafe ZIP path"
	);
}
#[tokio::test]
async fn missing_setting_never_contacts_ynab() {
	let mut f = F::new().await;
	f.state = BackendState::new(f.db().clone(), "https://example.org", b"test-only", None).unwrap();
	let k = f.start("ynabApi").await;
	for m in ["previewYnab", "ynabPlans"] {
		assert_eq!(
			f.call(
				m,
				json!({"importId":k,"planId":"plan-1","token":"good-token"})
			)
			.await
			.unwrap_err()
			.code,
			"ValidationException"
		)
	}
	assert!(f.http.requests.lock().unwrap().is_empty());
	assert!(f.stored().await.is_empty());
}
#[tokio::test]
async fn duplicate_invoice_number_rolls_back_contact_and_invoice() {
	let f = F::new().await;
	let id = f
		.upload(
			"xero",
			&[("one.csv", include_bytes!("fixtures/invoices.csv"))],
			307200,
		)
		.await;
	f.ok("preview", json!({"importId":id})).await;
	f.apply(&id).await;
	let saved = Invoice::query()
		.filter(|i| i.entity_id.eq(f.k))
		.all(f.db())
		.await
		.unwrap();
	let mut other = saved[0].clone();
	other.source_id = None;
	other.save(f.db()).await.unwrap();
	let id = f
		.upload(
			"xero",
			&[
				("one.csv", include_bytes!("fixtures/invoices.csv")),
				(
					"contacts.csv",
					b"ContactName,EmailAddress\nNew,new@example.com\n",
				),
			],
			307200,
		)
		.await;
	let args = json!({"importId":id});
	let preview = f.ok("preview", args.clone()).await;
	assert_eq!(
		f.call("applyStep", args.clone()).await.unwrap_err().code,
		"ValidationException"
	);
	assert_eq!(f.ok("get", args).await, preview);
	assert_eq!(Contact::query().all(f.db()).await.unwrap().len(), 1);
	assert_eq!(Invoice::query().all(f.db()).await.unwrap().len(), 2);
}

#[tokio::test]
async fn chart_and_opening_are_atomic_and_balanced() {
	let f = F::new().await;
	let mut e = Entity::query()
		.filter(|r| r.id.eq(f.k))
		.one(f.db())
		.await
		.unwrap();
	e.kind = "company".into();
	e.accounting_mode = "ledger".into();
	e.save(f.db()).await.unwrap();
	let chart = b"Code,Name,Type\n001,Deposit,Asset\n002,Capital,Equity\n";
	for (code, ok) in [("missing", false), ("002", true), ("002", true)] {
		let balance = format!(
			"Account Code,Debit,Credit,As Of\n001,20.15,,2026-10-31\n{code},,20.15,2026-10-31\n"
		);
		let k = f
			.upload(
				"xero",
				&[
					("Chart.csv", chart),
					("Trial balance.csv", balance.as_bytes()),
				],
				307200,
			)
			.await;
		let v = json!({"importId":k});
		assert_eq!(f.ok("preview", v.clone()).await["status"], "previewed");
		if !ok {
			assert_eq!(
				f.call("applyStep", v).await.unwrap_err().code,
				"ValidationException"
			);
			assert!(LedgerAccount::query().all(f.db()).await.unwrap().is_empty());
			assert!(Journal::query().all(f.db()).await.unwrap().is_empty());
			continue;
		}
		f.apply(&k).await;
		assert_eq!(LedgerAccount::query().all(f.db()).await.unwrap().len(), 2);
		assert_eq!(
			single(&Journal::query().all(f.db()).await.unwrap()).status,
			"posted"
		);
		let lines = JournalLine::query().all(f.db()).await.unwrap();
		assert_eq!(lines.len(), 2);
		assert_eq!(lines.iter().map(|l| l.debit_minor).sum::<i64>(), 2015);
		assert_eq!(lines.iter().map(|l| l.credit_minor).sum::<i64>(), 2015);
		assert_eq!(
			single(&LedgerPeriodLock::query().all(f.db()).await.unwrap())
				.lock_date
				.date_naive()
				.to_string(),
			"2026-10-31"
		);
	}
}

#[tokio::test]
async fn retry_after_a_blocked_batch_writes_each_movement_once() {
	let f = F::new().await;
	let id = f.ynab().await["id"].clone();
	let v = json!({"importId":id});
	f.ok("applyStep", v.clone()).await;
	let plan = f.ok("applyStep", v.clone()).await;
	let mut card = f.bank("Visa").await;
	card.closed_at = Some(stamp());
	card.save(f.db()).await.unwrap();
	assert_eq!(
		f.call("applyStep", v.clone()).await.unwrap_err().code,
		"ValidationException"
	);
	assert!(f.rows().await.is_empty());
	assert_eq!(f.ok("get", v.clone()).await, plan);
	f.balances().await;
	card.closed_at = None;
	card.save(f.db()).await.unwrap();
	assert_eq!(f.apply(&id).await["progress"]["transactionsCreated"], 3);
	assert_eq!(f.rows().await.len(), 5);
	assert_eq!(f.apply(&id).await["progress"]["transfersCreated"], 1);
	assert_eq!(f.rows().await.len(), 5);
}

#[tokio::test]
async fn editors_can_move_money_but_cannot_post_documents() {
	let f = F::new().await;
	let editor = F::in_db(f.db().clone()).await;
	openbudget_db::NewEntityMember {
		entity_id: f.k,
		user_id: editor.user,
		invited_by_id: Some(f.user),
		role: "editor".into(),
	}
	.insert(f.db())
	.await
	.unwrap();
	let id = f
		.upload(
			"xero",
			&[("Contacts.csv", include_bytes!("fixtures/contacts.csv"))],
			307200,
		)
		.await;
	let args = json!({"importId":id});
	let preview = editor.ok("preview", args.clone()).await;
	assert_eq!(preview["status"], "previewed");
	assert_eq!(
		editor
			.call("applyStep", args.clone())
			.await
			.unwrap_err()
			.code,
		"ForbiddenException"
	);
	assert_eq!(f.ok("get", args).await, preview);
	assert!(Contact::query().all(f.db()).await.unwrap().is_empty());
	let id = f
		.upload(
			"monarch",
			&[("Transactions.csv", include_bytes!("fixtures/monarch.csv"))],
			307200,
		)
		.await;
	editor.ok("preview", json!({"importId":id})).await;
	assert_eq!(
		editor.apply(&id).await["progress"]["transactionsCreated"],
		2
	);
	f.balances().await;
}

#[tokio::test]
async fn invalid_amount_or_currency_never_creates_an_account() {
	let f = F::new().await;
	for amount in ["", "nonsense", "1.001", "4.2.3"] {
		let data = format!("Date,Amount,Account\n2026-11-01,{amount},Checking\n");
		let k = f
			.upload("otherCsv", &[("a.csv", data.as_bytes())], 307200)
			.await;
		let a = json!({"importId":k});
		let r = f.ok("preview", a.clone()).await;
		assert_eq!(r["status"], "collecting");
		assert!(r["error"].as_str().unwrap().contains("Row 2"));
		assert_eq!(
			f.call("applyStep", a).await.unwrap_err().code,
			"ValidationException"
		);
	}
	let k=f.upload("otherCsv",&[("a.csv",b"Date,Amount,Account,Currency\n2026-11-01,-1,Checking,USD\n2026-11-02,-5,Other,EUR\n")],307200).await;
	let a = json!({"importId":k});
	assert_eq!(f.ok("preview", a.clone()).await["status"], "previewed");
	assert_eq!(
		f.call("applyStep", a).await.unwrap_err().code,
		"ValidationException"
	);
	assert!(f.banks().await.is_empty());
}

#[tokio::test]
async fn limits_names_parts_files_and_archive_entries() {
	let f = F::new().await;
	let k = f.start("otherCsv").await;
	let a = |name: &str| json!({"importId":k,"fileName":name,"base64Part":"YQ==","partIndex":0});
	for name in ["", "bundle", "path/bundle", &"a".repeat(201)] {
		assert_eq!(
			f.call("addFilePart", a(name)).await.unwrap_err().code,
			"ValidationException"
		);
	}
	for i in 0..12 {
		f.ok("addFilePart", a(&format!("{i}.csv"))).await;
	}
	assert_eq!(
		f.call("addFilePart", a("13.csv")).await.unwrap_err().code,
		"ValidationException"
	);
	assert_eq!(f.stored().await.len(), 12);
	let names = (0..129).map(|i| format!("{i}.csv")).collect::<Vec<_>>();
	let files = names
		.iter()
		.map(|name| (name.as_str(), b"abc".as_slice()))
		.collect::<Vec<_>>();
	let zip = zip_file(&files);
	let k = f.upload("otherCsv", &[("archive.zip", &zip)], 307200).await;
	assert_eq!(
		f.ok("preview", json!({"importId":k})).await["error"],
		"Too many ZIP entries"
	);
}

#[tokio::test]
async fn failed_write_preserves_the_preview_for_an_exact_retry() {
	use openbudget_db::Connection;
	use openbudget_db::Statement;
	let f = F::new().await;
	let r = f.ynab().await;
	let v = json!({"importId":r["id"]});
	f.db().execute(Statement{
		sql:"CREATE TRIGGER fail_accounts BEFORE INSERT ON account BEGIN SELECT RAISE(ABORT,'synthetic database failure'); END".into(),
		args:vec![]
	}).await.unwrap();
	assert_eq!(
		f.call("applyStep", v.clone()).await.unwrap_err().code,
		"InternalError"
	);
	let failed = f.ok("get", v.clone()).await;
	assert_eq!(failed["status"], "failed");
	assert_eq!(failed["summary"], r["summary"]);
	assert!(failed["progress"].is_null());
	assert!(!failed["error"].as_str().unwrap().contains("synthetic"));
	assert!(f.banks().await.is_empty());
	f.db()
		.execute(Statement {
			sql: "DROP TRIGGER fail_accounts".into(),
			args: vec![],
		})
		.await
		.unwrap();
	assert_eq!(f.apply(&r["id"]).await["progress"]["accountsCreated"], 4);
	assert_eq!(f.rows().await.len(), 5);
}
