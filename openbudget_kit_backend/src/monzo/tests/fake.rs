//! A Monzo of our own, spoken to over HTTP as the real one is. It follows
//! docs.monzo.com where that says something: a token may do nothing until
//! the person approves, a refresh token works once, only one access token of
//! a client works at a time, everything can be listed for five minutes after
//! the approval and only 90 days after that, and a page is at most 100,
//! oldest first.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

use axum::Form;
use axum::Json;
use axum::Router;
use axum::extract::Path;
use axum::extract::Query;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::Redirect;
use axum::response::Response;
use axum::routing::delete;
use axum::routing::get;
use axum::routing::post;
use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use serde_json::Value;
use serde_json::json;

pub(super) const CLIENT: &str = "oauth2client_example";
pub(super) const SECRET: &str = "mnzconf.example-client-secret";

#[derive(Default)]
pub(super) struct Account {
	pub(super) kind: &'static str,
	/// Every transaction, oldest first, as Monzo writes it.
	pub(super) transactions: Vec<Value>,
	pub(super) pots: Vec<Value>,
}

#[derive(Default)]
pub(super) struct Bank {
	pub(super) accounts: Vec<(String, Account)>,
	/// Whether the client is confidential, and so is given refresh tokens.
	pub(super) confidential: bool,
	/// Whether the person has approved the sign-in in the Monzo app.
	pub(super) approved: bool,
	/// Whether five minutes have passed since they did.
	pub(super) late: bool,
	/// Fails this many pages of transactions from now, after letting some
	/// through.
	pub(super) let_through: Option<usize>,
	/// Everything answers as if it were broken.
	pub(super) down: bool,
	/// How long a refresh takes, so that two can be made to overlap.
	pub(super) slow: std::time::Duration,
	/// Lists the newest first.
	pub(super) newest_first: bool,
	/// Something to do between two requests, once.
	pub(super) meanwhile: Option<(&'static str, Box<dyn FnOnce(&mut Bank) + Send>)>,
	codes: HashMap<String, String>,
	pub(super) access: Option<String>,
	pub(super) refresh: Option<String>,
	made: usize,
	/// Refresh tokens given twice, which ends a real connection.
	pub(super) spent_twice: usize,
	pub(super) logged_out: Vec<String>,
	pub(super) hooks: Vec<(String, String, String)>,
	/// What was asked for, without tokens.
	pub(super) asked: Vec<String>,
}

#[derive(Clone)]
pub(super) struct Monzo {
	bank: Arc<Mutex<Bank>>,
	pub(super) address: String,
}

pub(super) fn iso(at: DateTime<Utc>) -> String {
	at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// A settled card payment, or money in, made `ago` days before this very
/// moment: one made today is never from before anything the test did earlier,
/// also just after midnight.
pub(super) fn paid(id: &str, ago: i64, amount: i64, name: &str) -> Value {
	let at = Utc::now() - Duration::days(ago);
	json!({
		"id": id,
		"amount": amount,
		"currency": "GBP",
		"local_amount": amount,
		"local_currency": "GBP",
		"created": iso(at),
		"settled": iso(at + Duration::hours(20)),
		"description": format!("{} LONDON GBR", name.to_uppercase()),
		"merchant": {"id": format!("merch_{id}"), "name": name, "category": "eating_out"},
		"category": "eating_out",
		"counterparty": {},
		"scheme": "mastercard",
		"notes": "",
		"metadata": {},
		"is_load": false,
	})
}

/// `transaction` with some of its fields changed.
pub(super) fn with(mut transaction: Value, fields: Value) -> Value {
	for (key, value) in fields.as_object().unwrap() {
		transaction[key] = value.clone();
	}
	transaction
}

impl Bank {
	/// The first account, which most tests have only one of.
	pub(super) fn current(&mut self) -> &mut Account {
		&mut self.accounts[0].1
	}

	pub(super) fn says(&mut self, transaction: Value) {
		self.current().transactions.push(transaction);
	}

	/// What the real one would answer to `GET /balance`.
	fn balance(&self, id: &str) -> Option<Value> {
		let (_, account) = self.accounts.iter().find(|(account, _)| account == id)?;
		let sum = |rows: &[Value], key: &str| {
			rows.iter().filter_map(|row| row[key].as_i64()).sum::<i64>()
		};
		let moved = account
			.transactions
			.iter()
			.filter(|t| t.get("decline_reason").is_none())
			.cloned()
			.collect::<Vec<_>>();
		let balance = sum(&moved, "amount");
		let everyones: i64 = self
			.accounts
			.iter()
			.map(|(_, a)| sum(&a.pots, "balance"))
			.sum();
		Some(
			json!({"balance": balance, "total_balance": balance + everyones, "currency": "GBP", "spend_today": 0}),
		)
	}

	fn grant(&mut self) -> Json<Value> {
		self.made += 1;
		let (access, refresh) = (
			format!("access-secret-{}", self.made),
			format!("refresh-secret-{}", self.made),
		);
		self.access = Some(access.clone());
		self.refresh = self.confidential.then(|| refresh.clone());
		let mut granted = json!({
			"access_token": access, "client_id": CLIENT, "expires_in": 21600, "token_type": "Bearer", "user_id": "user_1",
		});
		if self.confidential {
			granted["refresh_token"] = json!(refresh);
		}
		Json(granted)
	}

	/// Which transactions `query` asks for.
	fn page(&self, query: &HashMap<String, String>) -> std::result::Result<Vec<Value>, Response> {
		let no =
			|status: StatusCode, code: &str| (status, Json(json!({"code": code}))).into_response();
		let account = self
			.accounts
			.iter()
			.find(|(id, _)| Some(id) == query.get("account_id"))
			.ok_or_else(|| no(StatusCode::NOT_FOUND, "not_found"))?;
		let made = |t: &Value| {
			DateTime::parse_from_rfc3339(t["created"].as_str().unwrap())
				.unwrap()
				.to_utc()
		};
		let mut found = account.1.transactions.clone();
		found.sort_by_key(made);
		let since = query.get("since");
		let from = match since {
			Some(id) if id.starts_with("tx_") => {
				let at = found
					.iter()
					.position(|t| t["id"] == json!(id))
					.ok_or_else(|| no(StatusCode::BAD_REQUEST, "bad"))?;
				let from = made(&found[at]);
				found.drain(..=at);
				Some(from)
			}
			Some(at) => {
				let from = DateTime::parse_from_rfc3339(at).unwrap().to_utc();
				found.retain(|t| made(t) >= from);
				Some(from)
			}
			None => None,
		};
		if self.late && from.is_none_or(|from| from < Utc::now() - Duration::days(90)) {
			return Err(no(StatusCode::FORBIDDEN, "forbidden.verification_required"));
		}
		if let Some(before) = query.get("before") {
			let before = DateTime::parse_from_rfc3339(before).unwrap().to_utc();
			found.retain(|t| made(t) < before);
		}
		if self.newest_first {
			found.reverse();
		}
		found.truncate(
			query
				.get("limit")
				.map_or(30, |limit| limit.parse::<usize>().unwrap().min(100)),
		);
		Ok(found)
	}
}

impl Monzo {
	pub(super) async fn new() -> Self {
		Self::at("127.0.0.1:0").await
	}

	/// Listens on `address`, which a browser can be sent to.
	pub(super) async fn at(address: &str) -> Self {
		let bank = Arc::new(Mutex::new(Bank {
			accounts: vec![(
				"acc_current".into(),
				Account {
					kind: "uk_retail",
					..Account::default()
				},
			)],
			confidential: true,
			..Bank::default()
		}));
		let app = Router::new()
			.route("/", get(sign_in))
			.route("/oauth2/token", post(token))
			.route("/oauth2/logout", post(log_out))
			.route("/accounts", get(accounts))
			.route("/balance", get(balance))
			.route("/pots", get(pots))
			.route("/transactions", get(transactions))
			.route("/webhooks", get(hooks).post(hook))
			.route("/webhooks/{id}", delete(unhook))
			.with_state(bank.clone());
		let listener = tokio::net::TcpListener::bind(address).await.unwrap();
		let address = format!("http://{}", listener.local_addr().unwrap());
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		Self { bank, address }
	}

	pub(super) fn set<T>(&self, change: impl FnOnce(&mut Bank) -> T) -> T {
		change(&mut self.bank.lock().unwrap())
	}

	/// Signs the person in at the address the server gave, and answers what
	/// their browser is sent back with: the state and the code.
	pub(super) fn sign_in(&self, url: &str) -> (String, String) {
		let query: HashMap<String, String> = url::Url::parse(url)
			.unwrap()
			.query_pairs()
			.into_owned()
			.collect();
		assert_eq!(query["response_type"], "code");
		let code = self.set(|bank| bank.code(&query["redirect_uri"]));
		(query["state"].clone(), code)
	}

	/// The requests made since the last call, such as `GET /accounts`.
	pub(super) fn asked(&self) -> Vec<String> {
		self.set(|bank| std::mem::take(&mut bank.asked))
	}
}

impl Bank {
	fn code(&mut self, redirect: &str) -> String {
		self.made += 1;
		let code = format!("code-secret-{}", self.made);
		self.codes.insert(code.clone(), redirect.to_owned());
		self.approved = false;
		self.late = false;
		code
	}
}

type Shared = State<Arc<Mutex<Bank>>>;

fn refused(status: StatusCode, code: &str) -> Response {
	// As the real one can, it repeats what it was given.
	(
		status,
		Json(json!({"code": code, "message": "secret-in-an-error"})),
	)
		.into_response()
}

/// Notes a request, and refuses it when its token may not make it.
fn check(bank: &mut Bank, headers: &HeaderMap, asked: String) -> std::result::Result<(), Response> {
	let path = asked
		.split(['?', ' '])
		.nth(1)
		.unwrap_or_default()
		.to_owned();
	bank.asked.push(asked);
	if bank.meanwhile.as_ref().is_some_and(|(at, _)| *at == path) {
		let (_, change) = bank.meanwhile.take().unwrap();
		change(bank);
	}
	if bank.down {
		return Err(refused(
			StatusCode::INTERNAL_SERVER_ERROR,
			"internal_service",
		));
	}
	let given = headers
		.get("authorization")
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.strip_prefix("Bearer "));
	if given.is_none() || given != bank.access.as_deref() {
		return Err(refused(
			StatusCode::UNAUTHORIZED,
			"unauthorized.bad_access_token",
		));
	}
	if !bank.approved {
		return Err(refused(
			StatusCode::FORBIDDEN,
			"forbidden.insufficient_permissions",
		));
	}
	Ok(())
}

/// The page where the person signs in. This one takes them straight back.
async fn sign_in(State(bank): Shared, Query(query): Query<HashMap<String, String>>) -> Response {
	let (Some(back), Some(state)) = (query.get("redirect_uri"), query.get("state")) else {
		return refused(StatusCode::BAD_REQUEST, "bad_request");
	};
	let code = bank.lock().unwrap().code(back);
	Redirect::to(
		url::Url::parse_with_params(back, [("code", code.as_str()), ("state", state)])
			.unwrap()
			.as_str(),
	)
	.into_response()
}

async fn token(State(bank): Shared, Form(form): Form<HashMap<String, String>>) -> Response {
	let slow = {
		let mut bank = bank.lock().unwrap();
		bank.asked
			.push(format!("POST /oauth2/token {}", form["grant_type"]));
		if bank.down {
			return refused(StatusCode::INTERNAL_SERVER_ERROR, "internal_service");
		}
		bank.slow
	};
	if form.get("client_id").map(String::as_str) != Some(CLIENT)
		|| form.get("client_secret").map(String::as_str) != Some(SECRET)
	{
		return refused(StatusCode::UNAUTHORIZED, "unauthorized.bad_client");
	}
	if form["grant_type"] == "authorization_code" {
		let mut bank = bank.lock().unwrap();
		if bank.codes.remove(&form["code"]).as_ref() != form.get("redirect_uri") {
			return refused(StatusCode::BAD_REQUEST, "bad_request.invalid_code");
		}
		return bank.grant().into_response();
	}
	// It is spent the moment it arrives, whatever becomes of the answer.
	{
		let mut bank = bank.lock().unwrap();
		if bank.refresh.is_none() || bank.refresh.as_ref() != form.get("refresh_token") {
			bank.spent_twice += 1;
			return refused(
				StatusCode::UNAUTHORIZED,
				"unauthorized.bad_refresh_token.evicted",
			);
		}
		bank.refresh = None;
	}
	tokio::time::sleep(slow).await;
	bank.lock().unwrap().grant().into_response()
}

async fn log_out(State(bank): Shared, headers: HeaderMap) -> Response {
	let mut bank = bank.lock().unwrap();
	bank.approved = true;
	if let Err(no) = check(&mut bank, &headers, "POST /oauth2/logout".into()) {
		return no;
	}
	let ended = bank.access.take().unwrap();
	bank.refresh = None;
	bank.logged_out.push(ended);
	StatusCode::OK.into_response()
}

async fn accounts(State(bank): Shared, headers: HeaderMap) -> Response {
	let mut bank = bank.lock().unwrap();
	if let Err(no) = check(&mut bank, &headers, "GET /accounts".into()) {
		return no;
	}
	let accounts = bank
		.accounts
		.iter()
		.map(|(id, account)| {
			let created = account.transactions.first().map_or_else(|| iso(Utc::now()), |t| t["created"].as_str().unwrap().into());
			json!({"id": id, "type": account.kind, "description": "user_1", "created": created, "closed": false})
		})
		.collect::<Vec<_>>();
	Json(json!({"accounts": accounts})).into_response()
}

async fn balance(
	State(bank): Shared,
	headers: HeaderMap,
	Query(query): Query<HashMap<String, String>>,
) -> Response {
	let mut bank = bank.lock().unwrap();
	if let Err(no) = check(&mut bank, &headers, "GET /balance".into()) {
		return no;
	}
	bank.balance(&query["account_id"]).map_or_else(
		|| refused(StatusCode::NOT_FOUND, "not_found"),
		|balance| Json(balance).into_response(),
	)
}

async fn pots(
	State(bank): Shared,
	headers: HeaderMap,
	Query(query): Query<HashMap<String, String>>,
) -> Response {
	let mut bank = bank.lock().unwrap();
	if let Err(no) = check(&mut bank, &headers, "GET /pots".into()) {
		return no;
	}
	let account = bank
		.accounts
		.iter()
		.find(|(id, _)| *id == query["current_account_id"]);
	Json(json!({"pots": account.map(|(_, a)| a.pots.clone()).unwrap_or_default()})).into_response()
}

async fn transactions(
	State(bank): Shared,
	headers: HeaderMap,
	Query(query): Query<HashMap<String, String>>,
) -> Response {
	let mut bank = bank.lock().unwrap();
	let since = query.get("since").cloned().unwrap_or_default();
	if let Err(no) = check(
		&mut bank,
		&headers,
		format!("GET /transactions since={since}"),
	) {
		return no;
	}
	assert_eq!(query["expand[]"], "merchant");
	if let Some(left) = bank.let_through {
		if left == 0 {
			return refused(StatusCode::INTERNAL_SERVER_ERROR, "internal_service");
		}
		bank.let_through = Some(left - 1);
	}
	match bank.page(&query) {
		Ok(page) => Json(json!({"transactions": page})).into_response(),
		Err(no) => no,
	}
}

async fn hooks(
	State(bank): Shared,
	headers: HeaderMap,
	Query(query): Query<HashMap<String, String>>,
) -> Response {
	let mut bank = bank.lock().unwrap();
	if let Err(no) = check(&mut bank, &headers, "GET /webhooks".into()) {
		return no;
	}
	let hooks = bank
		.hooks
		.iter()
		.filter(|(_, account, _)| *account == query["account_id"])
		.map(|(id, account, url)| json!({"id": id, "account_id": account, "url": url}))
		.collect::<Vec<_>>();
	Json(json!({"webhooks": hooks})).into_response()
}

async fn hook(
	State(bank): Shared,
	headers: HeaderMap,
	Form(form): Form<HashMap<String, String>>,
) -> Response {
	let mut bank = bank.lock().unwrap();
	if let Err(no) = check(&mut bank, &headers, "POST /webhooks".into()) {
		return no;
	}
	bank.made += 1;
	let id = format!("webhook_{}", bank.made);
	bank.hooks
		.push((id.clone(), form["account_id"].clone(), form["url"].clone()));
	Json(json!({"webhook": {"id": id, "account_id": form["account_id"], "url": form["url"]}}))
		.into_response()
}

async fn unhook(State(bank): Shared, headers: HeaderMap, Path(id): Path<String>) -> Response {
	let mut bank = bank.lock().unwrap();
	if let Err(no) = check(&mut bank, &headers, "DELETE /webhooks".into()) {
		return no;
	}
	bank.hooks.retain(|(hook, _, _)| *hook != id);
	Json(json!({})).into_response()
}
