use super::*;
use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::NewEntity;
use openbudget_db::Statement;
use std::sync::Arc;

use axum::http::StatusCode;

type Book = Id<Entity>;
type Bank = Id<Account>;
const D: &str = "2026-03-10";
const BAD: &str = "ValidationException";
const DENIED: &str = "ForbiddenException";
const GONE: &str = "NotFoundException";
const METHODS: &[&str] = &[
	"enableLedger",
	"listAccounts",
	"createAccount",
	"archiveAccount",
	"saveDraftJournal",
	"deleteDraftJournal",
	"postJournal",
	"postReviewedJournal",
	"reverseJournal",
	"listJournals",
	"listJournalLines",
	"getLockDate",
	"setLockDate",
	"trialBalance",
	"listAuditEvents",
	"listBankTransactions",
	"bankJournal",
];
const INVOICES: &[&str] = &[
	"profile",
	"saveProfile",
	"setLogo",
	"clearLogo",
	"contacts",
	"saveContact",
	"archiveContact",
	"list",
	"get",
	"saveDraft",
	"deleteDraft",
	"issue",
	"send",
	"markSent",
	"setReminders",
	"recordPayment",
	"removePayment",
	"voidInvoice",
	"expectedIncome",
];

#[derive(Clone)]
struct F {
	state: BackendState,
	user: User,
	k: Book,
	a: Bank,
}
async fn entity(db: &Db, user: User, currency: &str) -> Book {
	NewEntity {
		owner_id: user,
		name: "Test book".into(),
		kind: "company".into(),
		country_code: "GB".into(),
		base_currency_code: currency.into(),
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
}
async fn bank(db: &Db, k: Book, currency: &str, on_budget: bool) -> Bank {
	NewAccount {
		entity_id: k,
		name: currency.into(),
		kind: "checking".into(),
		currency_code: currency.into(),
		balance_source: "transactions".into(),
		balance_minor: 0,
		on_budget,
		institution_id: None,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: None,
		sort_order: 0,
		closed_at: None,
	}
	.insert(db)
	.await
	.unwrap()
	.id
}
async fn owner(db: &Db) -> User {
	let u = Uuid::new_v4();
	db.execute(Statement {
		sql: if db.dialect() == openbudget_db::Dialect::Postgres {
			"INSERT INTO auth.accounts (id,created_at) VALUES ($1,$2)"
		} else {
			"INSERT INTO auth_accounts (id,created_at) VALUES ($1,$2)"
		}
		.into(),
		args: vec![
			openbudget_db::Value::Uuid(u),
			openbudget_db::Value::Timestamp(Utc::now()),
		],
	})
	.await
	.unwrap();
	Id::from_uuid(u)
}
impl F {
	async fn new() -> Self {
		Self::in_db(openbudget_db::open_in_memory().await.unwrap(), "GBP").await
	}
	async fn in_db(db: Db, currency: &str) -> Self {
		let user = owner(&db).await;
		let k = entity(&db, user, currency).await;
		let a = bank(&db, k, currency, true).await;
		let state = BackendState::new(
			db,
			"https://example.org",
			b"synthetic-test-key-books-only",
			None,
		)
		.unwrap();
		Self { state, user, k, a }
	}
	fn db(&self) -> &Db {
		&self.state.db
	}
	async fn call(&self, m: &str, mut v: Value) -> Outcome<Value> {
		v["entityId"] = json!(self.k);
		if INVOICES.contains(&m) {
			Box::pin(invoice::dispatch(&self.state, self.user, m, &v)).await
		} else {
			Box::pin(journal::dispatch(&self.state, self.user, m, &v)).await
		}
	}
	async fn ok(&self, m: &str, v: Value) -> Value {
		self.call(m, v)
			.await
			.unwrap_or_else(|e| panic!("{m} {} {}", e.code, e.message))
	}
	async fn err(&self, m: &str, v: Value, code: &str) {
		let e = self.call(m, v).await.unwrap_err();
		assert_eq!(e.code, code, "{m} {}", e.message);
	}
	async fn chart(&self) -> Value {
		self.ok("enableLedger", json!({})).await;
		self.ok("listAccounts", json!({})).await
	}
	async fn acc(&self) -> Account {
		Account::query()
			.filter(|r| r.id.eq(self.a))
			.one(self.db())
			.await
			.unwrap()
	}
	async fn draft(&self, body: &Value) -> Value {
		self.ok("saveDraftJournal", body.clone()).await
	}
	async fn post(&self, body: &Value) -> Value {
		let j = self.draft(body).await;
		self.ok("postJournal", json!({"journalId":j["id"]})).await
	}
	async fn lines(&self, j: &Value) -> Value {
		self.ok("listJournalLines", json!({"journalId":j["id"]}))
			.await
	}
	async fn trial(&self, d: &str) -> Value {
		self.ok("trialBalance", json!({"asOf":d})).await
	}
	async fn events(&self) -> Vec<Value> {
		self.ok("listAuditEvents", json!({}))
			.await
			.as_array()
			.unwrap()
			.clone()
	}
	async fn journal(&self) -> Value {
		let chart = self.chart().await;
		entry(&account(&chart, "1001"), &account(&chart, "3200"), 50000)
	}
}
fn account(chart: &Value, code: &str) -> Value {
	chart
		.as_array()
		.unwrap()
		.iter()
		.find(|a| a["code"] == code)
		.unwrap()["id"]
		.clone()
}
fn utc(value: &Value) -> Day {
	let t = DateTime::parse_from_rfc3339(value.as_str().unwrap()).unwrap();
	assert_eq!(t.offset().local_minus_utc(), 0);
	t.to_utc()
}
fn line(a: &Value, n: i64) -> Value {
	json!({"ledgerAccountId":a,"currencyCode":"GBP","debitMinor":n.max(0),"creditMinor":(-n).max(0),"baseDebitMinor":n.max(0),"baseCreditMinor":(-n).max(0),"fxRate":"1","fxRateSource":"identity"})
}
fn entry(a: &Value, b: &Value, n: i64) -> Value {
	json!({"date":D,"source":"manual","reference":"JB","lines":[line(a,n),line(b,-n)]})
}
fn merge(mut a: Value, b: Value) -> Value {
	a.as_object_mut()
		.unwrap()
		.extend(b.as_object().unwrap().clone());
	a
}

#[tokio::test]
async fn every_method_requires_login_and_rejects_anonymous_sessions() {
	let f = F::new().await;
	for (methods, ledger) in [(METHODS, true), (INVOICES, false)] {
		for m in methods {
			let h = HeaderMap::new();
			let b = Bytes::new();
			let result = if ledger {
				handle_ledger(&f.state, m, &h, &b).await
			} else {
				handle_invoice(&f.state, m, &h, &b).await
			};
			assert_eq!(result.unwrap_err().code, "AuthenticationRequiredException");
		}
	}
}

#[tokio::test]
async fn every_method_rejects_a_foreign_entity_or_row() {
	let f = F::new().await;
	let other = F::in_db(f.db().clone(), "GBP").await;
	let body = f.journal().await;
	let j = f.post(&body).await;
	let c = f
		.ok("saveContact", json!({"input":{"name":"Customer"}}))
		.await;
	f.ok("saveProfile", json!({"input":{"tradingName":"Synthetic"}}))
		.await;
	let draft = f
		.ok(
			"saveDraft",
			json!({"input":{"contactId":c["id"],"lines":[{"description":"Work","unitPriceMinor":1250}]}}),
		)
		.await;
	let key = &draft["invoice"]["id"];
	f.ok("issue", json!({"invoiceId":key})).await;
	let paid = f
		.ok(
			"recordPayment",
			json!({"invoiceId":key,"amountMinor":100,"paidOn":D}),
		)
		.await;
	let v = json!({"entityId":f.k,"accountId":body["lines"][0]["ledgerAccountId"],"journalId":j["id"],"contactId":c["id"],"invoiceId":key,"paymentId":paid["payments"][0]["id"]});
	for m in METHODS {
		let err = Box::pin(journal::dispatch(&f.state, other.user, m, &v))
			.await
			.unwrap_err();
		assert_eq!(err.code, DENIED, "{m}");
	}
	for m in INVOICES {
		let err = Box::pin(invoice::dispatch(&f.state, other.user, m, &v))
			.await
			.unwrap_err();
		assert_eq!(err.code, DENIED, "{m}");
	}
	other
		.err(
			"saveDraft",
			json!({"input":{"invoiceId":key,"lines":[]}}),
			GONE,
		)
		.await;
	other
		.err(
			"saveContact",
			json!({"input":{"contactId":c["id"],"name":"Replace"}}),
			GONE,
		)
		.await;
	let missing = json!({"journalId":Uuid::new_v4(),"accountId":Uuid::new_v4(),"invoiceId":Uuid::new_v4(),"paymentId":Uuid::new_v4(),"contactId":Uuid::new_v4()});
	for method in [
		"archiveAccount",
		"listJournalLines",
		"postJournal",
		"postReviewedJournal",
		"deleteDraftJournal",
		"reverseJournal",
		"archiveContact",
		"get",
		"deleteDraft",
		"issue",
		"send",
		"markSent",
		"setReminders",
		"recordPayment",
		"removePayment",
		"voidInvoice",
	] {
		other.err(method, missing.clone(), GONE).await;
	}
}

#[tokio::test]
async fn repeated_enables_seed_one_chart_link_money_accounts_and_skip_valuations() {
	let f = F::new().await;
	f.err("listAccounts", json!({}), BAD).await;
	let card = bank(f.db(), f.k, "GBP", true).await;
	let usd = bank(f.db(), f.k, "USD", true).await;
	let broker = bank(f.db(), f.k, "GBP", false).await;
	for (id, kind, source) in [
		(card, "creditCard", "transactions"),
		(broker, "investment", "valuations"),
	] {
		let mut row = Account::query()
			.filter(|r| r.id.eq(id))
			.one(f.db())
			.await
			.unwrap();
		row.kind = kind.into();
		row.balance_source = source.into();
		row.save(f.db()).await.unwrap();
	}
	let a = f.ok("enableLedger", json!({})).await;
	let b = f.ok("enableLedger", json!({})).await;
	assert_eq!(a["accountingMode"], "ledger");
	assert_eq!(b["accountingMode"], "ledger");
	let chart = f.chart().await;
	let template = openbudget_core::ledger::chart_for_books("GB", "company").unwrap();
	assert_eq!(chart.as_array().unwrap().len(), template.len() + 3);
	let codes = chart
		.as_array()
		.unwrap()
		.iter()
		.map(|a| a["code"].as_str().unwrap())
		.collect::<std::collections::HashSet<_>>();
	assert_eq!(codes.len(), template.len() + 3);
	for item in template {
		let matches = chart
			.as_array()
			.unwrap()
			.iter()
			.filter(|a| a["code"] == item.code)
			.collect::<Vec<_>>();
		assert_eq!(matches.len(), 1);
		let a = matches[0];
		assert_eq!(a["name"], item.name);
		assert_eq!(a["type"], item.kind);
		assert_eq!(a["systemRole"], json!(item.system_role));
	}
	let current = f.acc().await.ledger_account_id.unwrap();
	let card = Account::query()
		.filter(|r| r.id.eq(card))
		.one(f.db())
		.await
		.unwrap()
		.ledger_account_id
		.unwrap();
	assert_ne!(current, card);
	let usd = Account::query()
		.filter(|r| r.id.eq(usd))
		.one(f.db())
		.await
		.unwrap()
		.ledger_account_id
		.unwrap();
	for (key, kind, cc) in [
		(current, "asset", Value::Null),
		(card, "liability", Value::Null),
		(usd, "asset", json!("USD")),
	] {
		let a = chart
			.as_array()
			.unwrap()
			.iter()
			.find(|a| a["id"] == json!(key))
			.unwrap();
		assert_eq!(a["type"], kind);
		assert_eq!(a["currencyCode"], cc);
		assert!(a["systemRole"].is_null());
		f.err("archiveAccount", json!({"accountId":key}), BAD).await;
	}
	assert!(
		Account::query()
			.filter(|r| r.id.eq(broker))
			.one(f.db())
			.await
			.unwrap()
			.ledger_account_id
			.is_none()
	);
	assert_eq!(chart, f.chart().await);
	assert_eq!(f.acc().await.ledger_account_id, Some(current));
	assert_eq!(
		f.events()
			.await
			.iter()
			.filter(|r| r["action"] == "ledgerEnabled")
			.count(),
		1
	);
}

#[tokio::test]
async fn new_money_account_links_once_and_posting_never_creates_fake_cash() {
	let f = F::new().await;
	let chart = f.chart().await;
	let id = bank(f.db(), f.k, "GBP", true).await;
	let (tx, e) = write(&f.state, f.user, f.k, RoleLevel::Books, Operation::Ledger)
		.await
		.unwrap();
	let mut a = Account::query()
		.filter(|r| r.id.eq(id))
		.one(&tx)
		.await
		.unwrap();
	for _ in 0..2 {
		attach_money_account(&tx, &e, &mut a, f.user).await.unwrap();
	}
	tx.commit().await.unwrap();
	let linked = a.ledger_account_id.unwrap();
	let chart2 = f.ok("listAccounts", json!({})).await;
	assert_eq!(
		chart2.as_array().unwrap().len(),
		chart.as_array().unwrap().len() + 1
	);
	let l = chart2
		.as_array()
		.unwrap()
		.iter()
		.find(|r| r["id"] == json!(linked))
		.unwrap();
	assert_eq!(l["name"], a.name);
	assert_eq!(l["entityId"], json!(f.k));
	assert_eq!(l["type"], "asset");
	assert!(l["systemRole"].is_null());
	let j = f
		.post(&entry(&json!(linked), &account(&chart, "3200"), 2500))
		.await;
	assert_eq!(j["status"], "posted");
	assert_eq!(
		Account::query()
			.filter(|r| r.id.eq(id))
			.one(f.db())
			.await
			.unwrap()
			.balance_minor,
		0
	);
	assert!(Transaction::query().all(f.db()).await.unwrap().is_empty());
}

#[tokio::test]
async fn individuals_unsupported_countries_and_archived_entities_fail_without_audit() {
	let f = F::new().await;
	let mut e = Entity::query()
		.filter(|e| e.id.eq(f.k))
		.one(f.db())
		.await
		.unwrap();
	for (kind, country, archived) in [
		("individual", "GB", false),
		("company", "ZZ", false),
		("company", "GB", true),
	] {
		e.kind = kind.into();
		e.country_code = country.into();
		e.archived_at = archived.then(Utc::now);
		e.save(f.db()).await.unwrap();
		f.err("enableLedger", json!({}), BAD).await;
		assert!(
			openbudget_db::AuditEvent::query()
				.all(f.db())
				.await
				.unwrap()
				.is_empty()
		);
		assert!(LedgerAccount::query().all(f.db()).await.unwrap().is_empty());
	}
	f.err("saveContact", json!({"input":{"name":"Test"}}), BAD)
		.await;
}

#[tokio::test]
async fn structural_roles_codes_currencies_and_archived_accounts() {
	let f = F::new().await;
	let chart = f.chart().await;
	let a = account(&chart, "1000");
	let before = f.events().await;
	f.err("archiveAccount", json!({"accountId":a}), BAD).await;
	let new = json!({"code":"6100","name":"Marketing","type":"expense"});
	for change in [
		json!({"systemRole":"bank"}),
		json!({"code":"1000"}),
		json!({"currencyCode":"ZZZ"}),
		json!({"code":"  "}),
		json!({"type":"bad"}),
	] {
		f.err("createAccount", merge(new.clone(), change), BAD)
			.await;
	}
	assert_eq!(before, f.events().await);
	let usd = f
		.ok(
			"createAccount",
			json!({"code":"9002","name":"USD","type":"asset","currencyCode":"usd"}),
		)
		.await;
	assert_eq!(usd["currencyCode"], "USD");
	let c = f.ok("createAccount", new).await;
	let body = entry(&c["id"], &a, 100);
	let j = f.draft(&body).await;
	let arg = json!({"accountId":c["id"]});
	let archived = f.ok("archiveAccount", arg.clone()).await;
	assert!(archived["archivedAt"].is_string());
	assert_eq!(archived, f.ok("archiveAccount", arg).await);
	for include in [false, true] {
		let list = f
			.ok("listAccounts", json!({"includeArchived":include}))
			.await;
		assert_eq!(list.as_array().unwrap().contains(&archived), include);
	}
	f.err("saveDraftJournal", body, BAD).await;
	f.err("postJournal", json!({"journalId":j["id"]}), BAD)
		.await;
	assert_eq!(f.ok("listJournals", json!({})).await[0]["status"], "draft");
}

#[tokio::test]
async fn rejects_single_unbalanced_both_sides_zero_negative_unsafe_and_invalid_exchange_facts() {
	let f = F::new().await;
	let chart = f.chart().await;
	let body = entry(&account(&chart, "1001"), &account(&chart, "4000"), 100);
	f.err(
		"saveDraftJournal",
		json!({"date":D,"lines":[body["lines"][0]]}),
		BAD,
	)
	.await;
	for patch in [
		json!({"debitMinor":99,"baseDebitMinor":99}),
		json!({"creditMinor":100}),
		json!({"debitMinor":0,"baseDebitMinor":0}),
		json!({"debitMinor":-100,"baseDebitMinor":-100}),
		json!({"baseDebitMinor":9007199254740992i64}),
		json!({"baseDebitMinor":101}),
		json!({"currencyCode":"ZZZ"}),
		json!({"currencyCode":"USD","fxRate":"zero","fxRateSource":"manual"}),
		json!({"currencyCode":"USD","fxRate":"0.8","fxRateDate":"2026-03-11","fxRateSource":"manual"}),
		json!({"currencyCode":"USD"}),
		json!({"fxRateSource":"manual"}),
		json!({"ledgerAccountId":account(&chart,"1100")}),
	] {
		let mut v = body.clone();
		v["lines"][0] = merge(v["lines"][0].clone(), patch);
		f.err("saveDraftJournal", v, BAD).await;
	}
	let mut contradiction = entry(&account(&chart, "1001"), &account(&chart, "4000"), 76923);
	contradiction["lines"][0] = merge(
		contradiction["lines"][0].clone(),
		json!({"currencyCode":"USD","fxRate":"0.8","fxRateSource":"manual","debitMinor":100000}),
	);
	let error = f.call("saveDraftJournal", contradiction).await.unwrap_err();
	assert_eq!(error.code, BAD);
	assert!(
		error
			.message
			.contains("converts 100000 USD at 0.8 to 80000 minor, not 76923 minor.")
	);
	let mut unsafe_line = body.clone();
	unsafe_line["lines"][0]["baseDebitMinor"] = json!(9007199254740992i64);
	let error = f.call("saveDraftJournal", unsafe_line).await.unwrap_err();
	assert_eq!(
		error.message,
		"Line 1 (1001) baseDebitMinor exceeds the safe minor-unit range."
	);
	let mut mixed = body.clone();
	for (l, n, r) in [(0, 10000, "0.8"), (1, -9900, "0.808081")] {
		mixed["lines"][l] = merge(
			line(&body["lines"][l]["ledgerAccountId"], n),
			json!({"baseDebitMinor":if n>0{8000}else{0},"baseCreditMinor":if n<0{8000}else{0},"fxRate":r,"currencyCode":"USD","fxRateSource":"manual"}),
		);
	}
	f.err("saveDraftJournal", mixed, BAD).await;
	for source in ["reversal", "transaction", "revaluation"] {
		f.err(
			"saveDraftJournal",
			merge(body.clone(), json!({"source":source})),
			BAD,
		)
		.await;
	}
	let other = F::in_db(f.db().clone(), "GBP").await;
	f.err(
		"saveDraftJournal",
		entry(
			&account(&other.chart().await, "1000"),
			&account(&chart, "4000"),
			100,
		),
		BAD,
	)
	.await;
	assert_eq!(f.ok("listJournals", json!({})).await, json!([]));
}

/// Earlier server: "then an unbalanced draft is rejected", with the message
/// naming the currency and each side's total.
#[tokio::test]
async fn an_unbalanced_draft_is_rejected_naming_each_side_per_currency() {
	let f = F::new().await;
	let chart = f.chart().await;
	let (bank, income) = (account(&chart, "1001"), account(&chart, "4000"));
	let short = json!({"date":D,"source":"manual","lines":[line(&bank,10000),line(&income,-9999)]});
	let error = f.call("saveDraftJournal", short).await.unwrap_err();
	assert_eq!(error.code, BAD);
	assert_eq!(
		error.message,
		"unbalancedFunctional: Journal does not balance in GBP: 10000 Dr vs 9999 Cr.; \
		 unbalancedTransactionCurrency: Lines in GBP do not balance: 10000 Dr vs 9999 Cr."
	);
	let usd = |n: i64, base: i64| {
		merge(
			line(if n > 0 { &bank } else { &income }, n),
			json!({"currencyCode":"USD","fxRate":"0.8","fxRateSource":"manual","baseDebitMinor":if n>0{base}else{0},"baseCreditMinor":if n<0{base}else{0}}),
		)
	};
	let foreign = json!({"date":D,"source":"manual","lines":[usd(5000,4000),usd(-4000,3200)]});
	let error = f.call("saveDraftJournal", foreign).await.unwrap_err();
	assert_eq!(error.code, BAD);
	assert_eq!(
		error.message,
		"unbalancedTransactionCurrency: Lines in USD do not balance: 5000 Dr vs 4000 Cr.; \
		 unbalancedFunctional: Journal does not balance in GBP: 4000 Dr vs 3200 Cr."
	);
	assert_eq!(f.ok("listJournals", json!({})).await, json!([]));
}

/// A write a restored unique key refuses is answered as a validation error
/// the person can act on, never as a server error; other database errors
/// keep their general answer.
#[tokio::test]
async fn a_taken_unique_key_is_a_validation_error_not_a_server_error() {
	let f = F::new().await;
	let contact = || NewContact {
		entity_id: f.k,
		name: "Imported customer".into(),
		email: None,
		phone: None,
		tax_number: None,
		address_lines: None,
		city: None,
		region: None,
		postal_code: None,
		country_code: None,
		is_customer: true,
		is_supplier: false,
		source_id: Some("xero-contact-1".into()),
		archived_at: None,
	};
	contact().insert(f.db()).await.unwrap();
	let conflict = contact().insert(f.db()).await.unwrap_err();
	assert!(conflict.is_conflict());
	let answer = taken("A customer in this file is already imported.")(conflict);
	assert_eq!(answer.code, BAD);
	assert_eq!(answer.message, "A customer in this file is already imported.");
	let other = taken("unused")(openbudget_db::DbError::Stale {
		table: "contact".into(),
	});
	assert_eq!(other.status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn lines_keep_input_order_over_twenty_saves() {
	let f = F::new().await;
	let chart = f.chart().await;
	let ids = ["1001", "4000", "4100", "5000", "5100", "5200"].map(|code| account(&chart, code));
	let lines = ids
		.iter()
		.zip([300, -100, 50, -250, 100, -100])
		.map(|(id, n)| line(id, n))
		.collect::<Vec<_>>();
	for _ in 0..20 {
		let j = f.draft(&json!({"date":D,"lines":lines})).await;
		let stored = f.lines(&j).await;
		assert_eq!(stored.as_array().unwrap().len(), 6);
		for n in 0..6 {
			assert_eq!(stored[n]["lineNumber"], n);
			assert_eq!(stored[n]["ledgerAccountId"], ids[n]);
		}
		assert_eq!(stored[0]["debitMinor"], 300);
	}
}

#[tokio::test]
async fn draft_edits_in_place_and_review_detects_changed_lines_or_header() {
	let f = F::new().await;
	let chart = f.chart().await;
	let a = account(&chart, "1001");
	let b = account(&chart, "3200");
	let old = f.post(&entry(&a, &b, 1000)).await;
	let body = entry(&a, &b, 5000);
	let j = f.draft(&body).await;
	let content = merge(entry(&a, &b, 7500), json!({"date":"2026-03-09"}));
	let save = merge(content.clone(), json!({"journalId":j["id"]}));
	let updated = f.draft(&save).await;
	assert_eq!(j["id"], updated["id"]);
	assert_eq!(updated["date"], "2026-03-09T00:00:00+00:00");
	let latest = merge(save.clone(), json!({"reference":"New reference"}));
	for reviewed in [&body, &content] {
		if reviewed == &content {
			f.draft(&latest).await;
		}
		f.err(
			"postReviewedJournal",
			json!({"journalId":j["id"],"confirmation":reviewed}),
			"JournalDraftChangedException",
		)
		.await;
	}
	let rows = f.lines(&j).await;
	assert_eq!(rows.as_array().unwrap().len(), 2);
	assert_eq!(rows[0]["debitMinor"], 7500);
	assert_eq!(rows[1]["creditMinor"], 7500);
	let before = f.trial(D).await;
	assert_eq!(before["totalDebitMinor"], 1000);
	assert_eq!(before["totalCreditMinor"], 1000);
	let events = f.events().await;
	assert_eq!(
		events
			.iter()
			.filter(|r| r["action"] == "journalPosted")
			.map(|r| &r["subjectId"])
			.collect::<Vec<_>>(),
		vec![&old["id"]]
	);
	let posted = f
		.ok(
			"postReviewedJournal",
			json!({"journalId":j["id"],"confirmation":latest}),
		)
		.await;
	assert_eq!(posted["reference"], "New reference");
	assert_eq!(posted["status"], "posted");
	f.err(
		"postReviewedJournal",
		json!({"journalId":j["id"],"confirmation":latest}),
		"JournalDraftChangedException",
	)
	.await;
	assert_eq!(f.trial(D).await["totalDebitMinor"], 8500);
}

#[tokio::test]
async fn draft_deletion_repeated_post_and_reversal_preserve_facts_and_audit() {
	let f = F::new().await;
	let body = merge(
		f.journal().await,
		json!({"source":"opening","narration":"Cash"}),
	);
	let j = f.draft(&body).await;
	f.ok("deleteDraftJournal", json!({"journalId":j["id"]}))
		.await;
	assert_eq!(f.ok("listJournals", json!({})).await, json!([]));
	assert!(JournalLine::query().all(f.db()).await.unwrap().is_empty());
	let j = f.draft(&body).await;
	assert_eq!(j["status"], "draft");
	assert_eq!(j["source"], "opening");
	assert!(j["postedBy"].is_null() && j["postedAt"].is_null());
	let rows = f.lines(&j).await;
	assert_eq!(rows.as_array().unwrap().len(), 2);
	assert_eq!(rows[0]["baseDebitMinor"], 50000);
	assert_eq!(rows[0]["fxRate"], "1");
	assert_eq!(rows[0]["fxRateSource"], "identity");
	assert_eq!(rows[0]["fxRateDate"], j["date"]);
	let arg = json!({"journalId":j["id"],"date":"2026-03-11"});
	for m in ["postJournal", "reverseJournal"] {
		let a = f.call(m, arg.clone()).await;
		let b = f.call(m, arg.clone()).await;
		assert_ne!(a.is_ok(), b.is_ok());
		let (ok, err) = if a.is_ok() { (a, b) } else { (b, a) };
		assert_eq!(err.unwrap_err().code, BAD);
		let posted = ok.unwrap();
		assert_eq!(posted["status"], "posted");
		utc(&posted["postedAt"]);
		assert_eq!(posted["postedBy"], json!(f.user));
		if m == "postJournal" {
			let events = f.events().await;
			let posted = events
				.iter()
				.filter(|r| r["action"] == "journalPosted")
				.collect::<Vec<_>>();
			assert_eq!(posted.len(), 1);
			assert_eq!(posted[0]["subjectId"], j["id"]);
			assert_eq!(posted[0]["actorId"], json!(f.user));
			assert_eq!(posted[0]["subjectType"], "journal");
			assert!(
				posted[0]["payloadJson"]
					.as_str()
					.unwrap()
					.contains("\"status\":\"draft\"")
			);
			f.err("postJournal", arg.clone(), BAD).await;
			f.err("deleteDraftJournal", arg.clone(), BAD).await;
			f.err("saveDraftJournal", merge(body.clone(), arg.clone()), BAD)
				.await;
		} else {
			assert_eq!(posted["source"], "reversal");
			assert_eq!(posted["reversalOfJournalId"], j["id"]);
		}
	}
	assert_eq!(rows, f.lines(&j).await);
	let all = f.ok("listJournals", json!({})).await;
	assert_eq!(all.as_array().unwrap().len(), 2);
	assert_eq!(all[1]["status"], "reversed");
	let report = f.trial("2026-03-12").await;
	assert_eq!(report["totalDebitMinor"], 100000);
	assert_eq!(report["totalCreditMinor"], 100000);
	assert!(
		report["rows"]
			.as_array()
			.unwrap()
			.iter()
			.all(|r| r["netMinor"] == 0)
	);
}

#[tokio::test]
async fn trial_honors_as_of_excludes_drafts_and_rejects_corruption() {
	let f = F::new().await;
	let body = f.journal().await;
	let chart = f.chart().await;
	f.post(&body).await;
	f.draft(&body).await;
	let j = f
		.post(&merge(
			entry(&account(&chart, "5600"), &account(&chart, "1001"), 1250),
			json!({"date":"2026-03-11"}),
		))
		.await;
	let early = f.trial(D).await;
	assert_eq!(early["currencyCode"], "GBP");
	assert_eq!(early["rows"].as_array().unwrap().len(), 2);
	assert_eq!(early["totalDebitMinor"], 50000);
	f.err("trialBalance", json!({"asOf":"2026-03-10T01:00:00Z"}), BAD)
		.await;
	f.err(
		"trialBalance",
		json!({"asOf":"2026-03-10T01:00:00+01:00"}),
		BAD,
	)
	.await;
	let before = f.trial("2026-03-11").await;
	assert_eq!(before["totalDebitMinor"], 51250);
	assert_eq!(before["totalCreditMinor"], 51250);
	f.ok(
		"reverseJournal",
		json!({"journalId":j["id"],"date":"2026-03-20"}),
	)
	.await;
	let after = f.trial("2026-03-20").await;
	for (code, n) in [("1001", 50000), ("3200", -50000), ("5600", 0)] {
		assert_eq!(
			after["rows"]
				.as_array()
				.unwrap()
				.iter()
				.find(|r| r["accountCode"] == code)
				.unwrap()["netMinor"],
			n
		);
	}
	assert_eq!(after["totalDebitMinor"], 52500);
	assert_eq!(after["totalCreditMinor"], 52500);
	let posted = id::<Journal>(&j, "id").unwrap();
	let mut l = JournalLine::query()
		.filter(|l| l.journal_id.eq(posted))
		.first(f.db())
		.await
		.unwrap()
		.unwrap();
	l.base_debit_minor += 1;
	l.save(f.db()).await.unwrap();
	f.err("trialBalance", json!({"asOf":"2026-03-20"}), BAD)
		.await;
}

#[tokio::test]
async fn fx_reversal_keeps_rate_date_and_currency_exponents() {
	for (cc, rate, amount, base) in [
		("GBP", "0.8", 100000, 80000),
		("JPY", "150", 10000, 15000),
		("KWD", "0.307", 10000, 30700),
	] {
		mixed_post_and_reverse(cc, rate, amount, base).await;
	}
}
#[tokio::test]
async fn usd_bank_debit_against_gbp_equity_saves_posts_and_reverses() {
	mixed_post_and_reverse("GBP", "0.8", 10000, 8000).await;
}
async fn mixed_post_and_reverse(cc: &str, rate: &str, amount: i64, base: i64) {
	let f = F::in_db(openbudget_db::open_in_memory().await.unwrap(), cc).await;
	let money = if cc == "GBP" {
		bank(f.db(), f.k, "USD", true).await
	} else {
		f.a
	};
	let chart = f.chart().await;
	let linked = Account::query()
		.filter(|a| a.id.eq(money))
		.one(f.db())
		.await
		.unwrap()
		.ledger_account_id
		.unwrap();
	let mut v = entry(&json!(linked), &account(&chart, "3200"), base);
	v["date"] = json!("2026-11-01");
	v["lines"][0] = merge(
		line(&json!(linked), amount),
		json!({"currencyCode":"USD","baseDebitMinor":base,"fxRate":rate,"fxRateSource":"manual","fxRateDate":"2026-10-31"}),
	);
	v["lines"][1]["currencyCode"] = json!(cc);
	let j = f.post(&v).await;
	let before = f.lines(&j).await;
	assert_eq!(f.trial("2026-11-01").await["totalDebitMinor"], base);
	let rev = f
		.ok(
			"reverseJournal",
			json!({"journalId":j["id"],"date":"2026-11-20"}),
		)
		.await;
	let after = f.lines(&rev).await;
	assert_eq!(before[0]["fxRate"], rate);
	assert_eq!(before[0]["fxRateSource"], "manual");
	assert_eq!(before[0]["fxRateDate"], "2026-10-31T00:00:00+00:00");
	assert_eq!(after[1]["currencyCode"], cc);
	assert_eq!(after[1]["debitMinor"], base);
	for k in ["fxRate", "fxRateDate", "fxRateSource"] {
		assert_eq!(before[0][k], after[0][k])
	}
	assert_eq!(after[0]["creditMinor"], amount);
	assert_eq!(after[0]["baseCreditMinor"], base);
	assert_eq!(after[0]["debitMinor"], 0);
	assert_eq!(after[0]["baseDebitMinor"], 0);
	assert_eq!(before, f.lines(&j).await);
}

#[tokio::test]
async fn locked_dates_protect_post_draft_edits_deletes_and_reversals() {
	let f = F::new().await;
	let v = f.journal().await;
	let j = f.draft(&v).await;
	let posted = f.post(&v).await;
	f.ok("setLockDate", json!({"lockDate":D})).await;
	assert_eq!(f.ok("getLockDate", json!({})).await["lockDate"], j["date"]);
	f.err(
		"setLockDate",
		json!({"lockDate":"2026-03-10T00:00:00"}),
		BAD,
	)
	.await;
	f.err("saveDraftJournal", v.clone(), BAD).await;
	f.err(
		"saveDraftJournal",
		merge(v.clone(), json!({"journalId":j["id"],"date":"2026-03-11"})),
		BAD,
	)
	.await;
	for m in ["postJournal", "deleteDraftJournal"] {
		f.err(m, json!({"journalId":j["id"]}), BAD).await;
	}
	f.err(
		"reverseJournal",
		json!({"journalId":posted["id"],"date":D}),
		BAD,
	)
	.await;
	assert_eq!(
		f.ok(
			"reverseJournal",
			json!({"journalId":posted["id"],"date":"2026-03-11"})
		)
		.await["status"],
		"posted"
	);
	assert_eq!(
		f.post(&merge(v, json!({"date":"2026-03-11"}))).await["status"],
		"posted"
	);
	f.ok("setLockDate", json!({"lockDate":"2026-03-08"})).await;
	let events = f.events().await;
	let locks = events
		.iter()
		.filter(|e| e["action"] == "lockSet")
		.collect::<Vec<_>>();
	assert_eq!(locks.len(), 2);
	let payload = locks[0]["payloadJson"].as_str().unwrap();
	assert!(payload.contains(D) && payload.contains("2026-03-08"));
	assert_eq!(locks[0]["actorId"], json!(f.user));
}
#[tokio::test]
async fn successive_lock_writers_keep_one_lock_row() {
	let f = F::new().await;
	f.chart().await;
	f.ok("setLockDate", json!({"lockDate":D})).await;
	f.ok("setLockDate", json!({"lockDate":"2026-03-11"})).await;
	assert_eq!(
		LedgerPeriodLock::query().all(f.db()).await.unwrap().len(),
		1
	);
	assert_eq!(
		f.events()
			.await
			.iter()
			.filter(|e| e["action"] == "lockSet")
			.count(),
		2
	);
}
#[tokio::test]
async fn journal_and_audit_pages_are_bounded_and_stable_and_show_sizes_and_receipt_hints() {
	let f = F::new().await;
	let chart = f.chart().await;
	let a = account(&chart, "1001");
	let b = account(&chart, "4000");
	let asset = f
		.ok(
			"createAccount",
			json!({"code":"9820","name":"Printer","type":"asset"}),
		)
		.await;
	let mut entries = vec![];
	for (from, to, n, wanted) in [
		(&a, &b, 9000, false),
		(&account(&chart, "5600"), &a, 2000, true),
		(&asset["id"], &a, 30000, true),
	] {
		let j = if n == 2000 {
			f.draft(&entry(from, to, n)).await
		} else {
			f.post(&entry(from, to, n)).await
		};
		entries.push((j["id"].as_str().unwrap().to_owned(), n, wanted));
	}
	entries.sort_by(|a, b| b.0.cmp(&a.0));
	let first = f.ok("listJournals", json!({"limit":2})).await;
	let cursor =
		base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!("{D}|{}", entries[1].0));
	let second = f
		.ok("listJournals", json!({"limit":2,"cursor":cursor}))
		.await;
	assert_eq!(first.as_array().unwrap().len(), 2);
	assert_eq!(second.as_array().unwrap().len(), 1);
	for (j, (key, n, wants)) in [&first[0], &first[1], &second[0]].into_iter().zip(entries) {
		assert_eq!(j["id"], key);
		assert_eq!(j["baseTotalMinor"], n);
		if n == 2000 {
			assert_eq!(j["status"], "draft");
		}
		assert_eq!(j["receiptExpected"], wants);
		if n == 9000 {
			assert_eq!(j["debitAccountNames"], json!(["GBP"]));
			assert_eq!(j["creditAccountNames"], json!(["Sales"]));
		}
	}
	for v in [
		json!({"limit":0}),
		json!({"limit":201}),
		json!({"cursor":"not a cursor"}),
		json!({"fromDate":"2026-03-11","toDate":D}),
	] {
		f.err("listJournals", v, BAD).await;
	}
	f.ok("setLockDate", json!({"lockDate":D})).await;
	let page = f.ok("listAuditEvents", json!({"limit":1})).await;
	assert_eq!(page.as_array().unwrap().len(), 1);
	let events = f.events().await;
	for event in &events {
		utc(&event["createdAt"]);
	}
	for action in ["ledgerEnabled", "journalPosted", "lockSet"] {
		assert!(events.iter().any(|r| r["action"] == action));
	}
	let before = f
		.ok("listAuditEvents", json!({"before":page[0]["createdAt"]}))
		.await;
	assert!(
		before
			.as_array()
			.unwrap()
			.iter()
			.all(|r| utc(&r["createdAt"]) < utc(&page[0]["createdAt"]))
	);
	f.err("listAuditEvents", json!({"limit":201}), BAD).await;
	let mut ids = vec![];
	for _ in 0..2 {
		let mut r = openbudget_db::NewAuditEvent {
			entity_id: f.k,
			actor_id: f.user,
			action: "balanceRepaired".into(),
			subject_id: None,
			subject_type: None,
			payload_json: "{}".into(),
		}
		.into_row();
		r.created_at = date(&json!({"day":"2020-01-01"}), "day").unwrap();
		ids.push(r.id.to_string());
		insert_many_fast(f.db(), vec![r]).await.unwrap();
	}
	ids.sort();
	ids.reverse();
	let ties = f
		.ok("listAuditEvents", json!({"before":"2020-01-02"}))
		.await;
	assert_eq!(ties[0]["id"], ids[0]);
	assert_eq!(ties[1]["id"], ids[1]);
}
mod register;
mod sales;

#[tokio::test]
async fn account_creation_then_enable_leave_one_link() {
	let f = F::new().await;
	let create = async {
		let (tx, e) = write(&f.state, f.user, f.k, RoleLevel::Books, Operation::Ledger)
			.await
			.unwrap();
		let mut a = NewAccount {
			entity_id: f.k,
			name: "Current".into(),
			kind: "checking".into(),
			currency_code: "GBP".into(),
			balance_source: "transactions".into(),
			balance_minor: 0,
			on_budget: true,
			institution_id: None,
			plaid_connection_id: None,
			plaid_account_id: None,
			reported_balance_minor: None,
			reported_balance_at: None,
			ledger_account_id: None,
			reconciled_through_date: None,
			note: None,
			sort_order: 1,
			closed_at: None,
		}
		.insert(&tx)
		.await
		.unwrap();
		if e.accounting_mode == "ledger" {
			attach_money_account(&tx, &e, &mut a, f.user).await.unwrap();
		}
		tx.commit().await.unwrap();
		a.id
	};
	let id = create.await;
	f.chart().await;
	let key = Account::query()
		.filter(|a| a.id.eq(id))
		.one(f.db())
		.await
		.unwrap()
		.ledger_account_id
		.unwrap();
	let chart = f.ok("listAccounts", json!({})).await;
	let links: Vec<_> = chart
		.as_array()
		.unwrap()
		.iter()
		.filter(|a| a["name"] == "Current")
		.collect();
	assert_eq!(links.len(), 1);
	assert_eq!(links[0]["id"], json!(key));
}

// These need the disposable PostgreSQL that `recovery/rehearse.py` starts.
#[cfg(feature = "history-rehearsal")]
mod postgres;
