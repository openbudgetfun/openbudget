//! One in-memory database per scenario. Exercise the RPC and check the
//! balance cache against the persisted movements after every scenario.
use super::*;
use futures_util::future::join_all;
use openbudget_db::AuditEvent;
use openbudget_db::Db;
use openbudget_db::NewAccount;
use openbudget_db::NewCategory;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use openbudget_db::NewEnvelope;
use openbudget_db::NewFxRate;
use openbudget_db::NewLedgerPeriodLock;
use openbudget_db::NewRecurringTransaction;

const DATE: &str = "2026-03-10";
const MAX: i64 = MAX_SAFE_MINOR;
const BAD: &str = "ValidationException";
const DENIED: &str = "ForbiddenException";
const GONE: &str = "NotFoundException";
const FX: &str = "FxRateUnavailableException";
const T: &str = "transaction";
const P: &str = "payee";
const R: &str = "transactionRule";

struct Fixture {
	state: BackendState,
	user: User,
	k: Book,
	a: Bank,
	b: Bank,
	env: Id<Envelope>,
	events: std::sync::Mutex<broadcast::Receiver<Change>>,
}
async fn entity(db: &Db, user: User, currency: &str) -> Book {
	NewEntity {
		owner_id: user,
		name: "Test book".into(),
		kind: "individual".into(),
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
async fn envelope(db: &Db, k: Book) -> Id<Envelope> {
	let c = NewCategory {
		entity_id: k,
		name: "Everyday".into(),
		sort_order: 0,
		is_hidden: false,
	}
	.insert(db)
	.await
	.unwrap();
	NewEnvelope {
		entity_id: k,
		category_id: c.id,
		name: "Groceries".into(),
		sort_order: 0,
		note: None,
		tax_category_code: None,
		default_ledger_account_id: None,
		is_hidden: false,
	}
	.insert(db)
	.await
	.unwrap()
	.id
}
async fn owner(db: &Db) -> User {
	let u = Uuid::new_v4();
	db.execute(Statement {
		sql: if db.dialect() == Dialect::Postgres {
			"INSERT INTO auth.accounts (id,created_at) VALUES ($1,$2)"
		} else {
			"INSERT INTO auth_accounts (id,created_at) VALUES (?1,?2)"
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
fn entry(a: Bank, n: i64) -> Value {
	json!({"accountId":a,"date":DATE,"amountMinor":n,"lines":[]})
}
fn movement(a: Bank, b: Bank, n: i64) -> Value {
	json!({"fromAccountId":a,"toAccountId":b,"date":DATE,"fromAmountMinor":n})
}
fn row(n: i64) -> Value {
	json!({"date":DATE,"amountMinor":n,"description":"Shop"})
}
fn with(mut v: Value, extra: Value) -> Value {
	v.as_object_mut()
		.unwrap()
		.extend(extra.as_object().unwrap().clone());
	v
}
fn tid(v: &Value) -> Tid {
	id(&v["transaction"], "id").unwrap()
}
fn transfer(v: &Value) -> Value {
	v[0]["transferPeer"]["transferId"].clone()
}
fn txid(k: Tid) -> Value {
	json!({"transactionId":k})
}
fn edit(k: Tid, v: Value) -> Value {
	json!({"transactionId":k,"input":v})
}
fn change(pair: &Value, v: Value) -> Value {
	json!({"transferId":transfer(pair),"input":v})
}
fn rec(a: Bank, n: i64, adjust: bool) -> Value {
	json!({"accountId":a,"statementDate":DATE,"statementBalanceMinor":n,"createAdjustment":adjust})
}
fn import(a: Bank, rows: Value) -> Value {
	json!({"accountId":a,"rows":rows})
}
fn dt(s: &str) -> Day {
	parse_timestamp(s).unwrap()
}
fn same_money(a: &Value, b: &Value) {
	for key in [
		"id",
		"amountMinor",
		"baseAmountMinor",
		"fxRate",
		"fxRateSource",
		"fxRateDate",
		"accountId",
		"date",
		"revision",
		"kind",
	] {
		assert_eq!(a["transaction"][key], b["transaction"][key], "{key}")
	}
	assert_eq!(a["lines"], b["lines"]);
}
impl Fixture {
	async fn new() -> Self {
		Self::in_db(openbudget_db::open_in_memory().await.unwrap()).await
	}
	async fn in_db(db: Db) -> Self {
		let user = owner(&db).await;
		let k = entity(&db, user, "GBP").await;
		let a = bank(&db, k, "GBP", true).await;
		let b = bank(&db, k, "GBP", true).await;
		let env = envelope(&db, k).await;
		let state = BackendState::new(
			db,
			"https://app.openbudget.test",
			b"synthetic-register-tests-key-only",
			None,
		)
		.unwrap();
		Self {
			state,
			user,
			k,
			a,
			b,
			env,
			events: std::sync::Mutex::new(CHANGES.subscribe()),
		}
	}
	fn db(&self) -> &Db {
		&self.state.db
	}
	async fn call_as(&self, u: User, ep: &str, m: &str, v: Value) -> Result<Value> {
		let resp = Box::pin(dispatch(&self.state, u, ep, m, WireFormat::Json, &v))
			.await?
			.expect("registered RPC");
		let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
			.await
			.unwrap();
		Ok(serde_json::from_slice(&bytes).unwrap())
	}
	async fn ok(&self, ep: &str, m: &str, v: Value) -> Value {
		self.call_as(self.user, ep, m, v).await.unwrap()
	}
	async fn err(&self, ep: &str, m: &str, v: Value, code: &str) {
		let e = self.call_as(self.user, ep, m, v).await.unwrap_err();
		assert_eq!(e.code, code, "{m} {e:?}");
	}
	async fn tx(&self, m: &str, v: Value) -> Value {
		self.ok(T, m, v).await
	}
	/// Imports and answers the counts and errors, after checking that every
	/// inserted row says which transaction it became.
	async fn import_counts(&self, v: Value) -> Value {
		let rows = v["rows"].as_array().unwrap().clone();
		let mut result = self.tx("importRows", v).await;
		let inserted = result.as_object_mut().unwrap().remove("inserted").unwrap();
		let inserted = inserted.as_array().unwrap();
		assert_eq!(json!(inserted.len()), result["insertedCount"]);
		for one in inserted {
			let row = &rows[one["row"].as_u64().unwrap() as usize];
			assert_eq!(
				one["transaction"]["transaction"]["amountMinor"],
				row["amountMinor"]
			);
			assert_eq!(one["transaction"], self.get(tid(&one["transaction"])).await);
		}
		result
	}
	async fn bad(&self, m: &str, v: Value) {
		self.err(T, m, v, BAD).await
	}
	async fn add(&self, v: Value) -> Value {
		self.tx("create", json!({"input":v})).await
	}
	async fn get(&self, k: Tid) -> Value {
		self.tx("get", txid(k)).await
	}
	async fn pair(&self, v: Value) -> Value {
		self.tx("createTransfer", json!({"input":v})).await
	}
	async fn posted(&self, a: Bank, n: i64) -> Tid {
		tid(&self
			.add(with(entry(a, n), json!({"status":"cleared"})))
			.await)
	}
	async fn rows(&self, a: Bank) -> Vec<Transaction> {
		Transaction::query()
			.filter(|t| t.account_id.eq(a))
			.all(self.db())
			.await
			.unwrap()
	}
	async fn acc(&self, a: Bank) -> Account {
		account(self.db(), a).await.unwrap()
	}
	async fn balance(&self, a: Bank, n: i64) {
		assert_eq!(self.acc(a).await.balance_minor, n);
		assert_eq!(
			self.rows(a)
				.await
				.iter()
				.map(|t| i128::from(t.amount_minor))
				.sum::<i128>(),
			i128::from(n)
		)
	}
	async fn check(&self) {
		for a in Account::query().all(self.db()).await.unwrap() {
			self.balance(a.id, a.balance_minor).await
		}
	}
	async fn account(&self, code: &str) -> Bank {
		bank(self.db(), self.k, code, true).await
	}
	async fn book(&self) -> Entity {
		Entity::query()
			.filter(|x| x.id.eq(self.k))
			.one(self.db())
			.await
			.unwrap()
	}
	async fn ledger(&self) {
		let mut e = self.book().await;
		e.accounting_mode = "ledger".into();
		e.save(self.db()).await.unwrap()
	}
	async fn archive(&self) {
		let mut e = self.book().await;
		e.archived_at = Some(dt(DATE));
		e.save(self.db()).await.unwrap()
	}
	async fn lock(&self) {
		self.lock_on(DATE).await
	}
	async fn lock_on(&self, d: &str) {
		self.ledger().await;
		NewLedgerPeriodLock {
			entity_id: self.k,
			lock_date: dt(d),
			set_by: self.user,
		}
		.insert(self.db())
		.await
		.unwrap();
	}
	/// The entity's own calendar day plus `days`, as a request date.
	async fn today_plus(&self, days: u64) -> String {
		let today = jiff::Timestamp::now()
			.in_tz(&self.book().await.time_zone)
			.unwrap()
			.date()
			.to_string();
		(dt(&today) + Days::new(days)).date_naive().to_string()
	}
	/// Archives another book of the same owner and returns it with an account.
	async fn archived_book(&self) -> (Book, Bank) {
		let k = entity(self.db(), self.user, "GBP").await;
		let a = bank(self.db(), k, "GBP", true).await;
		let mut e = Entity::query()
			.filter(|x| x.id.eq(k))
			.one(self.db())
			.await
			.unwrap();
		e.archived_at = Some(dt("2026-01-01"));
		e.save(self.db()).await.unwrap();
		self.state.invalidate_entity(k);
		(k, a)
	}
	async fn audits(&self) -> Vec<AuditEvent> {
		AuditEvent::query().all(self.db()).await.unwrap()
	}
	async fn rate(&self, c: &str, r: &str) {
		if c != "USD"
			&& FxRate::query()
				.filter(|x| x.currency_code.eq("USD".to_owned()))
				.first(self.db())
				.await
				.unwrap()
				.is_none()
		{
			rate(self.db(), "USD", "1").await;
		}
		rate(self.db(), c, r).await
	}
	async fn clear_rates(&self) {
		for r in FxRate::query().all(self.db()).await.unwrap() {
			r.destroy(self.db()).await.unwrap();
		}
	}
	fn events(&self) -> Vec<Change> {
		let mut rx = self.events.lock().unwrap();
		let mut changes = vec![];
		while let Ok(c) = rx.try_recv() {
			if c.0 == self.k {
				changes.push(c)
			}
		}
		changes
	}
	async fn rollback(&self, m: &str, v: Value) {
		self.events();
		let mut r = Register::start(&self.state, self.user, T, m, &v)
			.await
			.unwrap();
		Box::pin(r.run(T, m, &v)).await.unwrap();
		// Apply the balance changes inside the transaction first: a balance
		// write that escaped it would survive the rollback and fail `check`.
		r.apply_balances().await.unwrap();
		assert!(self.events().is_empty());
		r.tx.rollback().await.unwrap();
		assert!(self.events().is_empty());
	}
	async fn page(&self, filters: Value) -> Value {
		self.tx(
			"list",
			json!({"query":with(json!({"entityId":self.k}),filters)}),
		)
		.await
	}
	async fn payee(&self, name: &str) -> Value {
		self.ok(P, "create", json!({"entityId":self.k,"name":name}))
			.await["id"]
			.clone()
	}
	async fn payees(&self) -> Value {
		self.ok(P, "list", json!({"entityId":self.k})).await
	}
	fn rule_args(&self, p: &Value) -> Value {
		json!({"entityId":self.k,"payeeId":p,"envelopeId":self.env})
	}
	async fn rule(&self, p: &Value) -> Value {
		self.ok(R, "create", self.rule_args(p)).await["id"].clone()
	}
	async fn rules(&self) -> Value {
		self.ok(R, "list", json!({"entityId":self.k})).await
	}
	async fn recurring(&self, p: &Value) -> Id<RecurringTransaction> {
		NewRecurringTransaction {
			entity_id: self.k,
			account_id: self.a,
			payee_id: Some(parse_id(p.as_str().unwrap(), "pid").unwrap()),
			envelope_id: Some(self.env),
			description: "Rent".into(),
			memo: None,
			amount_minor: -1000,
			frequency: "monthly".into(),
			next_date: dt(DATE),
			end_date: None,
			is_active: true,
		}
		.insert(self.db())
		.await
		.unwrap()
		.id
	}
	async fn schedule(&self, k: Id<RecurringTransaction>) -> Value {
		let r = RecurringTransaction::query()
			.filter(|r| r.id.eq(k))
			.one(self.db())
			.await
			.unwrap();
		assert_eq!(r.envelope_id, Some(self.env));
		json!(r.payee_id)
	}
}
async fn rate(db: &impl Connection, c: &str, r: &str) {
	NewFxRate {
		rate_date: dt(DATE),
		currency_code: c.into(),
		rate: r.into(),
		provider: "currencyapi".into(),
		fetched_at: dt(DATE),
	}
	.insert(db)
	.await
	.unwrap();
}
async fn anonymous(ep: &str, methods: &[&str]) {
	let f = Fixture::new().await;
	for m in methods {
		// The name must be a routed method, or the refusal below would hold
		// for any name: authentication runs before routing.
		let routed = Box::pin(dispatch(
			&f.state,
			f.user,
			ep,
			m,
			WireFormat::Json,
			&json!({}),
		))
		.await;
		assert!(!matches!(routed, Ok(None)), "{ep}/{m} is not routed");
		let err = Box::pin(super::super::dispatch(
			&f.state,
			ep,
			m,
			&HeaderMap::new(),
			&Bytes::new(),
		))
		.await
		.unwrap_err();
		assert_eq!(err.code, "AuthenticationRequiredException");
	}
}
mod transaction_endpoint;
mod transaction_rule;
fn merge(p: &Value, q: &Value) -> Value {
	json!({"sourcePayeeId":p,"targetPayeeId":q})
}
fn paid(a: Bank, p: &Value, n: i64) -> Value {
	with(entry(a, n), json!({"payeeId":p}))
}
fn coded(n: i64, env: Id<Envelope>) -> Value {
	json!({"amountMinor":n,"envelopeId":env})
}
mod payee;
mod reconcile;
mod review;
mod sorting;
mod transaction_import;
mod transaction_service;
fn zero_sum(v: &Value) {
	assert_eq!(v.as_array().unwrap().len(), 2);
	for i in 0..2 {
		assert_eq!(
			v[i]["transaction"]["baseAmountMinor"],
			v[i]["lines"][0]["baseAmountMinor"]
		);
		assert_eq!(
			v[i]["transferPeer"]["transactionId"],
			v[1 - i]["transaction"]["id"]
		)
	}
	assert_eq!(
		v[0]["transaction"]["baseAmountMinor"].as_i64().unwrap()
			+ v[1]["transaction"]["baseAmountMinor"].as_i64().unwrap(),
		0
	)
}
fn receipt(a: Bank, b: Bank, n: i64, m: i64) -> Value {
	with(movement(a, b, n), json!({"toAmountMinor":m}))
}
mod transfer_writer;
fn split(a: Bank, n: i64, amounts: &[i64]) -> Value {
	with(
		entry(a, n),
		json!({"lines":amounts.iter().map(|n|json!({"amountMinor":n})).collect::<Vec<_>>()}),
	)
}
fn bases(v: &Value) -> Vec<i64> {
	v["lines"]
		.as_array()
		.unwrap()
		.iter()
		.map(|l| l["baseAmountMinor"].as_i64().unwrap())
		.collect()
}
fn priced(a: Bank, n: i64, r: &str) -> Value {
	with(entry(a, n), json!({"fxRate":r}))
}
async fn ledger_account(f: &Fixture, k: Book, code: &str, archived: bool) -> Uuid {
	openbudget_db::NewLedgerAccount {
		entity_id: k,
		code: code.into(),
		name: "Office".into(),
		kind: "expense".into(),
		system_role: None,
		currency_code: None,
		tax_category_code: None,
		archived_at: archived.then(|| dt(DATE)),
	}
	.insert(f.db())
	.await
	.unwrap()
	.id
	.uuid()
}
mod transaction_writer;
#[cfg(feature = "history-rehearsal")]
mod postgres;

#[tokio::test]
async fn market_uses_latest_usable_side_and_records_older_day() {
	let f = Fixture::new().await;
	let eur = f.account("EUR").await;
	for (ccy, d, r) in [
		("EUR", "2026-03-09", "0.8"),
		("EUR", DATE, "bad"),
		("GBP", "2026-03-05", "1"),
	] {
		NewFxRate {
			rate_date: dt(d),
			currency_code: ccy.into(),
			rate: r.into(),
			provider: "currencyapi".into(),
			fetched_at: dt(d),
		}
		.insert(f.db())
		.await
		.unwrap();
	}
	let v = f.add(entry(eur, 1000)).await;
	assert_eq!(v["transaction"]["baseAmountMinor"], 1250);
	assert_eq!(
		v["transaction"]["fxRateDate"],
		dt("2026-03-05").to_rfc3339()
	);
	f.err(
		T,
		"create",
		with(entry(eur, 1000), json!({"date":"2026-03-12"})),
		FX,
	)
	.await;
	f.balance(eur, 1000).await;
}

#[tokio::test]
async fn register_updates_envelope_activity_in_base_units() {
	let f = Fixture::new().await;
	let e = f.book().await;
	let usd = f.account("USD").await;
	let t = f
		.add(with(
			priced(usd, -1000, "0.8"),
			json!({"lines":[coded(-1000,f.env)]}),
		))
		.await;
	let month = month_for(&f.state, &e, 202603).await.unwrap();
	assert_eq!(month.envelopes[0].activity_minor, -800);
	f.tx(
		"update",
		edit(
			tid(&t),
			with(
				entry(usd, -1000),
				json!({"lines":[coded(-250,f.env),{"amountMinor":-750}]}),
			),
		),
	)
	.await;
	let month = month_for(&f.state, &e, 202603).await.unwrap();
	assert_eq!(month.envelopes[0].activity_minor, -200);
	f.tx("delete", txid(tid(&t))).await;
	let month = month_for(&f.state, &e, 202603).await.unwrap();
	assert_eq!(month.envelopes[0].activity_minor, 0);
	f.balance(usd, 0).await;
}

#[tokio::test]
async fn binary_transfer_and_import_responses_decode_as_client_types() {
	use openbudget_api::TransferInput;
	use openbudget_api::TransferReceipt;
	let f = Fixture::new().await;
	let input = TransferInput::new(
		f.a.to_string(),
		f.b.to_string(),
		DATE.into(),
		700,
		TransferReceipt::SameCurrency,
	);
	let args = json!({"input":input});
	let response = dispatch(
		&f.state,
		f.user,
		T,
		"createTransfer",
		WireFormat::Lkw,
		&args,
	)
	.await
	.unwrap()
	.unwrap();
	let (parts, body) = response.into_parts();
	let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
	let pair: [openbudget_api::TransactionView; 2] = decode_body(&parts.headers, &bytes).unwrap();
	assert_eq!(pair[0].transaction.amount_minor, -700);
	assert_eq!(
		pair[1].transfer_peer.as_ref().unwrap().amount_minor,
		Some(-700)
	);
	let args = import(f.a, json!([row(200)]));
	let response = dispatch(&f.state, f.user, T, "importRows", WireFormat::Lkw, &args)
		.await
		.unwrap()
		.unwrap();
	let (parts, body) = response.into_parts();
	let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
	let result: openbudget_api::ImportResult = decode_body(&parts.headers, &bytes).unwrap();
	assert_eq!(result.inserted_count, 1);
	assert_eq!(result.inserted[0].row, 0);
	assert_eq!(result.inserted[0].transaction.transaction.amount_minor, 200);
	let args = json!({"accountId":f.a,"rows":[row(200)],"payeeIds":[]});
	let response = dispatch(&f.state, f.user, T, "reviewImport", WireFormat::Lkw, &args)
		.await
		.unwrap()
		.unwrap();
	let (parts, body) = response.into_parts();
	let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
	let review: openbudget_api::ImportReview = decode_body(&parts.headers, &bytes).unwrap();
	assert_eq!(review.duplicates, [0]);
	f.balance(f.a, -500).await;
}

#[tokio::test]
async fn cross_book_transfer_hides_private_peer_and_blocks_one_sided_delete() {
	let f = Fixture::new().await;
	let other = entity(f.db(), f.user, "GBP").await;
	let peer = bank(f.db(), other, "GBP", true).await;
	let pair = f.pair(movement(f.a, peer, 1000)).await;
	let mut e = Entity::query()
		.filter(|e| e.id.eq(other))
		.one(f.db())
		.await
		.unwrap();
	e.owner_id = owner(f.db()).await;
	e.save(f.db()).await.unwrap();
	f.state.invalidate_entity(other);
	let key = tid(&pair[0]);
	assert!(f.get(key).await["transferPeer"].is_null());
	f.err(T, "delete", txid(key), DENIED).await;
	f.err(
		T,
		"updateTransfer",
		change(&pair, movement(f.a, f.b, 100)),
		DENIED,
	)
	.await;
	f.balance(f.a, -1000).await;
	f.balance(peer, 1000).await;
}

#[tokio::test]
async fn a_transfer_between_two_budgets_of_one_owner_shows_its_peer_on_reads() {
	let f = Fixture::new().await;
	let other = entity(f.db(), f.user, "GBP").await;
	let peer = bank(f.db(), other, "GBP", true).await;
	let pair = f.pair(movement(f.a, peer, 1000)).await;
	let key = tid(&pair[0]);
	let want = &pair[0]["transferPeer"];
	assert_eq!(want["transactionId"], pair[1]["transaction"]["id"]);
	assert_eq!(want["accountId"], json!(peer));
	assert_eq!(want["entityId"], json!(other));
	assert_eq!(&f.get(key).await["transferPeer"], want);
	assert_eq!(&f.page(json!({})).await["items"][0]["transferPeer"], want);
	let dupes = f
		.tx(
			"findDuplicates",
			json!({"accountId":f.a,"date":DATE,"amountMinor":-1000}),
		)
		.await;
	assert_eq!(&dupes[0]["transferPeer"], want);
	// A viewer of this budget who cannot read the other one sees no peer.
	let u = owner(f.db()).await;
	NewEntityMember {
		entity_id: f.k,
		user_id: u,
		invited_by_id: Some(f.user),
		role: "viewer".into(),
	}
	.insert(f.db())
	.await
	.unwrap();
	let seen = f.call_as(u, T, "get", txid(key)).await.unwrap();
	assert!(seen["transferPeer"].is_null());
	f.check().await;
}

#[tokio::test]
async fn full_import_batch_keeps_each_line_with_its_header() {
	let f = Fixture::new().await;
	let args = import(f.a, json!((1..=1000).map(row).collect::<Vec<_>>()));
	assert_eq!(
		f.tx("importRows", args.clone()).await["insertedCount"],
		1000
	);
	assert_eq!(
		f.tx("importRows", args).await["skippedDuplicateCount"],
		1000
	);
	let amounts = f
		.rows(f.a)
		.await
		.into_iter()
		.map(|t| (t.id, t.amount_minor))
		.collect::<HashMap<_, _>>();
	let lines = TransactionLine::query().all(f.db()).await.unwrap();
	assert_eq!(lines.len(), 1000);
	for l in lines {
		assert_eq!(amounts[&l.transaction_id], l.amount_minor)
	}
	f.balance(f.a, 500500).await;
}

#[tokio::test]
async fn a_posted_import_requires_reversal_before_material_changes() {
	let f = Fixture::new().await;
	f.ledger().await;
	f.tx("importRows", import(f.a, json!([row(-100)]))).await;
	let t = f.rows(f.a).await.remove(0);
	openbudget_db::NewJournal {
		entity_id: f.k,
		date: t.date,
		reference: "Test".into(),
		narration: None,
		status: "posted".into(),
		source: "manual".into(),
		source_transaction_id: Some(t.id),
		source_revision: Some(0),
		posted_at: Some(dt(DATE)),
		posted_by: Some(f.user),
		reversal_of_journal_id: None,
	}
	.insert(f.db())
	.await
	.unwrap();
	f.bad("delete", txid(t.id)).await;
	f.bad("update", edit(t.id, entry(f.a, -200))).await;
	f.bad("update", edit(t.id, split(f.a, -100, &[-50, -50])))
		.await;
	assert_eq!(
		f.tx(
			"setStatus",
			json!({"transactionIds":[t.id],"status":"cleared"})
		)
		.await,
		1
	);
	f.balance(f.a, -100).await;
	assert!(f.audits().await.is_empty());
}

#[tokio::test]
async fn viewer_can_read_but_cannot_change_register_data() {
	let f = Fixture::new().await;
	let u = owner(f.db()).await;
	NewEntityMember {
		entity_id: f.k,
		user_id: u,
		invited_by_id: Some(f.user),
		role: "viewer".into(),
	}
	.insert(f.db())
	.await
	.unwrap();
	let t = f.add(entry(f.a, 100)).await;
	assert_eq!(f.call_as(u, T, "get", txid(tid(&t))).await.unwrap(), t);
	let p = f.payee("Test").await;
	for (ep, m, v) in [
		(P, "delete", json!({"payeeId":p})),
		(R, "create", f.rule_args(&p)),
		(T, "delete", txid(tid(&t))),
		(
			T,
			"setFlag",
			json!({"transactionIds":[tid(&t)],"flag":"red"}),
		),
		(T, "deleteMany", json!({"transactionIds":[tid(&t)]})),
		(T, "importRows", import(f.a, json!([]))),
		(T, "reconcile", rec(f.a, 0, false)),
	] {
		assert_eq!(f.call_as(u, ep, m, v).await.unwrap_err().code, DENIED)
	}
	assert_eq!(f.get(tid(&t)).await, t);
}

#[tokio::test]
async fn register_writes_follow_the_role_table() {
	let f = Fixture::new().await;
	let t = f.add(entry(f.a, 100)).await;
	for (role, writes) in [
		("admin", true),
		("editor", true),
		("accountant", false),
		// Only the entity's owner is the owner; a member row cannot claim it.
		("owner", false),
		("unknown", false),
	] {
		let u = owner(f.db()).await;
		NewEntityMember {
			entity_id: f.k,
			user_id: u,
			invited_by_id: Some(f.user),
			role: role.into(),
		}
		.insert(f.db())
		.await
		.unwrap();
		let read = f.call_as(u, T, "get", txid(tid(&t))).await;
		assert_eq!(read.is_ok(), role != "unknown", "{role} read");
		let wrote = f
			.call_as(u, T, "create", json!({"input":entry(f.a, 5)}))
			.await;
		assert_eq!(wrote.is_ok(), writes, "{role} write");
		if !writes {
			assert_eq!(wrote.unwrap_err().code, DENIED, "{role}");
		}
	}
}

#[tokio::test]
async fn native_rule_upsert_and_bulk_status_keep_their_response_shapes() {
	let f = Fixture::new().await;
	let payee = f.payee("Example").await;
	let args = f.rule_args(&payee);
	let created = f.ok(R, "upsert", args.clone()).await;
	assert_eq!(created["enabled"], true);
	let disabled = f
		.ok(R, "upsert", with(args, json!({"enabled":false})))
		.await;
	assert_eq!(disabled["id"], created["id"]);
	assert_eq!(disabled["enabled"], false);
	let key = tid(&f.add(entry(f.a, 123)).await);
	let bulk = json!({"transactionIds":[key],"status":"cleared"});
	assert_eq!(
		f.tx("bulkSetStatus", bulk.clone()).await,
		json!({"updatedCount":1})
	);
	assert_eq!(f.tx("bulkSetStatus", bulk).await, json!({"updatedCount":0}));
}
