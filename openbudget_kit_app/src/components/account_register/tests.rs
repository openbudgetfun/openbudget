use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use leptoskit::native::KeyPress;
use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_api::Client;
use openbudget_api::Environment;
use leptoskit::reactive::Owner;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::net::TcpListener;

use super::TEST_WIDTH;
use crate::components::intake;
use crate::routes::Accounts;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session;

const TRANSACTION_DATE: &str = "2026-12-02T00:00:00.000Z";
type Requests = Arc<Mutex<Vec<(String, Value)>>>;

thread_local! {
	/// The category a payee rule files Corner Fresh under, for the test
	/// running on this thread; none by default.
	static RULE: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
	/// The category Corner Fresh was last used with.
	static LAST_USED: std::cell::Cell<&'static str> = const { std::cell::Cell::new("food") };
	/// How many more imports succeed before the server fails; all by default.
	static IMPORTS_LEFT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
	/// An imported transaction that cannot be deleted; none by default.
	static LOCKED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
	/// Whether both accounts are in pounds, with long names, so the overview
	/// adds them up.
	static ALL_IN_POUNDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
	/// Whether the payee list also has an employer that only ever pays in.
	static PAYER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
	/// The documents each list answers with, by path; none by default.
	static LINKED: std::cell::RefCell<std::collections::HashMap<String, Value>> =
		std::cell::RefCell::new(std::collections::HashMap::new());
}

#[path = "depth_tests.rs"]
mod depth;
#[path = "import_tests.rs"]
mod import;

fn account(id: &str, name: &str, currency: &str) -> Value {
	json!({
		"id":id,"name":name,"currencyCode":currency,"entityId":"budget",
		"kind":"checking","balanceSource":"transactions","balanceMinor":12_000,"onBudget":true,
	})
}

fn entity(id: &str, name: &str) -> Value {
	json!({"id":id,"ownerId":"user","name":name,"kind":"individual","countryCode":"GB",
		"baseCurrencyCode":"GBP","timeZone":"UTC","accountingMode":"cash",
		"fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,
		"sortOrder":0,"createdAt":TRANSACTION_DATE,"updatedAt":TRANSACTION_DATE})
}

#[tokio::test(flavor = "current_thread")]
async fn transfer_uses_market_receipt_until_the_amount_is_overridden() {
	tokio::task::LocalSet::new().run_until(async {
		let (session, requests) = fixture(false).await;
		let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
		appeared(&mut tester, &Finder::test_id("register-row-first")).await;
		tap(&mut tester, "Transfer");
		let target = Finder::test_id("register-transfer-To-usd");
		appeared(&mut tester, &target).await;
		tester.tap(&target).unwrap();
		crate::components::calendar::select_date_for_test(
			&mut tester, "Date", crate::services::entity_today("UTC"),
			chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
		);
		enter(&mut tester, "Amount sent · GBP", "12");
		appeared(&mut tester, &Finder::text("Market rate: 27 Nov 2026")).await;
		enter(&mut tester, "Amount sent · GBP", "20");
		assert_eq!(tester.find(&Finder::label("Amount received · USD")).unwrap().props.value.as_deref(), Some("25.00"));
			tap(&mut tester, "Transfer £20.00 to Dollars");
		notice(&mut tester, "Transferred £20.00 to Dollars. Everyday has £100.00.").await;
		assert_eq!(requests_for(&requests, "/transaction/createTransfer"), [json!({"input":{
			"fromAccountId":"bank","toAccountId":"usd","date":TRANSACTION_DATE,
			"fromAmountMinor":2000,"useMarketRate":true,"status":"uncleared"
		}})]);
	}).await;
}

fn row(id: &str, description: &str, minor: i64) -> Value {
	json!({
		"transaction":{"id":id,"accountId":"bank","date":TRANSACTION_DATE,
			"description":description,"amountMinor":minor,"payeeId":"market","status":"uncleared"},
		"accountCurrencyCode":"GBP","accountName":"Everyday","payeeName":description,
		"lines":[{"amountMinor":minor,"envelopeId":"food"}],
	})
}

fn month() -> Value {
	json!({
		"entityId":"budget","month":202612,"currencyCode":"GBP",
		"summary":{"month":202612,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,
			"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,
			"assignedInFutureMinor":0,"readyToAssignMinor":0,"availableMinor":2000},
		"categories":[],
		"envelopes":[{"envelope":{"id":"food","entityId":"budget","categoryId":"living",
			"name":"Groceries","sortOrder":0,"isHidden":false,"createdAt":"2026-12-01","updatedAt":"2026-12-01"},
			"carryoverMinor":0,"allocatedMinor":2000,"activityMinor":0,"availableMinor":2000,"goalUnderfundedMinor":0}]
	})
}

async fn fixture(reject_first_create: bool) -> (session::Session, Requests) {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}", listener.local_addr().unwrap());
	let requests: Requests = Arc::default();
	let capture = requests.clone();
	tokio::spawn(async move {
		let mut creates = 0;
		// Rows a batch import added, which later lists return, as the
		// server's would.
		let mut imported: Vec<Value> = Vec::new();
		loop {
			let (mut socket, _) = listener.accept().await.unwrap();
			let mut reader = BufReader::new(&mut socket);
			let mut request = String::new();
			reader.read_line(&mut request).await.unwrap();
			let path = request
				.split_whitespace()
				.nth(1)
				.unwrap_or_default()
				.to_owned();
			let mut length = 0;
			loop {
				let mut header = String::new();
				if reader.read_line(&mut header).await.unwrap() == 0 || header == "\r\n" {
					break;
				}
				if let Some((name, value)) = header.split_once(':')
					&& name.eq_ignore_ascii_case("content-length")
				{
					length = value.trim().parse().unwrap();
				}
			}
			let mut body = vec![0; length];
			reader.read_exact(&mut body).await.unwrap();
			let body: Value = serde_json::from_slice(&body).unwrap();
			capture.lock().unwrap().push((path.clone(), body.clone()));
			let mut status = "200 OK";
			let response = match path.as_str() {
				// A budget with no accounts yet.
				"/account/list" if body["entityId"] == json!("empty") => json!([]),
				"/account/list" if ALL_IN_POUNDS.get() => {
					let mut card = account("card", "Everyday credit card", "GBP");
					card["kind"] = json!("creditCard");
					card["balanceMinor"] = json!(-34_210);
					let mut savings = account("savings", "Rainy day savings account", "GBP");
					savings["balanceMinor"] = json!(1_234_567);
					json!([account("bank", "Current account", "GBP"), savings, card])
				}
				"/account/list" => {
					json!([
						account("bank", "Everyday", "GBP"),
						account("usd", "Dollars", "USD")
					])
				}
				"/entity/list" => {
					json!([entity("budget", "Household"), entity("travel", "Travel")])
				}
				"/account/listAll" => {
					let mut dollars = account("usd", "Dollars", "USD");
					dollars["entityId"] = json!("travel");
					let mut second = account("travel-gbp", "Travel cash", "GBP");
					second["entityId"] = json!("travel");
					let mut closed = account("closed", "Closed", "USD");
					closed["closedAt"] = json!(TRANSACTION_DATE);
					let mut valuation = account("valued", "Valuation", "GBP");
					valuation["balanceSource"] = json!("valuations");
					let mut unauthorised = account("unowned", "Unowned", "USD");
					unauthorised["entityId"] = json!("outside");
					json!([
						account("bank", "Everyday", "GBP"),
						dollars,
						second,
						closed,
						valuation,
						unauthorised
					])
				}
				"/account/update" => {
					let mut result = account("bank", body["name"].as_str().unwrap(), "GBP");
					result["sortOrder"] = json!(0);
					result["createdAt"] = json!(TRANSACTION_DATE);
					result["updatedAt"] = json!(TRANSACTION_DATE);
					result
				}
				"/account/create" => {
					let mut result = account("new", body["name"].as_str().unwrap(), "GBP");
					result["sortOrder"] = json!(1);
					result["createdAt"] = json!(TRANSACTION_DATE);
					result["updatedAt"] = json!(TRANSACTION_DATE);
					result
				}
				"/fxRate/quote" => {
					json!({
						"fromCurrencyCode":"GBP", "toCurrencyCode":"USD",
						"rate":"1.25","rateDate":"2026-11-27T00:00:00.000Z","source":"market","isStale":true,
					})
				}
				"/account/getBalances" => {
					if body["accountId"] == json!("usd") {
						json!({"accountId":"usd","currencyCode":"USD","balanceMinor":-12000,
							"clearedMinor":-10000,"unclearedMinor":-2000})
					} else {
						json!({"accountId":body["accountId"], "currencyCode":"GBP",
					"balanceMinor":12000,"clearedMinor":10000,"unclearedMinor":2000})
					}
				}
				"/transaction/list" => {
					let mut long = row(
						"second",
						"Bookshop and stationers near the railway station",
						-500,
					);
					long["transaction"]["memo"] =
						json!("This long memo must always end before the spent column begins.");
					let mut items = vec![row("first", "Corner Fresh", -400), long];
					items.extend(imported.iter().take(50).cloned());
					json!({"items":items,"nextCursor":null})
				}
				"/transaction/importRows" if IMPORTS_LEFT.get() == Some(0) => {
					status = "500 Internal Server Error";
					Value::Null
				}
				"/transaction/importRows" => {
					IMPORTS_LEFT.set(IMPORTS_LEFT.get().map(|left| left - 1));
					let rows = body["rows"].as_array().unwrap();
					let mut inserted = Vec::new();
					for (place, input) in rows.iter().enumerate() {
						creates += 1;
						let mut saved = row(
							&format!("created-{creates}"),
							input["description"].as_str().unwrap(),
							input["amountMinor"].as_i64().unwrap(),
						);
						saved["transaction"]["date"] = input["date"].clone();
						saved["transaction"]["accountId"] = body["accountId"].clone();
						saved["transaction"]["externalId"] = input
							.get("externalId")
							.cloned()
							.unwrap_or(json!("csv:derived"));
						saved["lines"] = json!([{
							"amountMinor":input["amountMinor"],"envelopeId":input.get("envelopeId")
						}]);
						inserted.push(json!({"row":place,"transaction":saved}));
						imported.push(saved);
					}
					json!({"insertedCount":rows.len(),
						"skippedDuplicateCount":0,"errors":[],"inserted":inserted})
				}
				"/transaction/get" => row("first", "Corner Fresh", -400),
				"/document/listForTransaction" | "/document/listForAccount" => {
					LINKED.with_borrow(|linked| linked.get(&path).cloned()).unwrap_or_else(|| json!([]))
				}
				"/envelope/list" => {
					json!([
						{"id":"food","entityId":"budget","name":"Groceries"},
						{"id":"transport","entityId":"budget","name":"Transport"}
					])
				}
				"/payee/list" if PAYER.get() => json!([
					{"id":"market","entityId":"budget","name":"Corner Fresh"},
					{"id":"work","entityId":"budget","name":"Acme payroll"}
				]),
				"/payee/list" => json!([{"id":"market","entityId":"budget","name":"Corner Fresh"}]),
				"/payee/stats" => json!([
					{"payeeId":"market","count":4,"outMinor":-2400,"inMinor":0,"lastDate":"2026-12-01"},
					{"payeeId":"work","count":2,"outMinor":0,"inMinor":500000,"lastDate":"2026-11-28"}
				]),
				"/payee/lastUsedEnvelopeId" => json!(LAST_USED.get()),
				"/budget/getMonth" => month(),
				// Nothing held in the first month, then two months of money.
				"/report/netWorthHistory" => json!({
					"currencyCode": "GBP", "granularity": "month",
					"points": [
						{"date": "2025-12-31T00:00:00.000Z", "assetsMinor": 0, "liabilitiesMinor": 0,
							"netWorthMinor": 0, "isComplete": true},
						{"date": "2026-01-31T00:00:00.000Z", "assetsMinor": 100000, "liabilitiesMinor": 0,
							"netWorthMinor": 100000, "isComplete": true},
						{"date": "2026-02-14T00:00:00.000Z", "assetsMinor": 150000, "liabilitiesMinor": -20000,
							"netWorthMinor": 130000, "isComplete": true}
					]
				}),
				"/transaction/create" => {
					creates += 1;
					if reject_first_create && creates == 1 {
						status = "422 Unprocessable Entity";
						Value::Null
					} else {
						let mut saved = row(
							&format!("created-{creates}"),
							body["input"]["description"].as_str().unwrap(),
							body["input"]["amountMinor"].as_i64().unwrap(),
						);
						saved["transaction"]["date"] = body["input"]["date"].clone();
						saved["transaction"]["accountId"] = body["input"]["accountId"].clone();
						saved["lines"] = body["input"]["lines"].clone();
						saved
					}
				}
				"/transaction/update" => {
					if body["transactionId"] == json!("created-2")
						&& body["input"]["lines"][0]["envelopeId"] == json!("transport")
					{
						status = "422 Unprocessable Entity";
						Value::Null
					} else {
						let mut updated = row(
							body["transactionId"].as_str().unwrap(),
							body["input"]["description"].as_str().unwrap(),
							body["input"]["amountMinor"].as_i64().unwrap(),
						);
						updated["lines"] = body["input"]["lines"].clone();
						for saved in imported
							.iter_mut()
							.filter(|saved| saved["transaction"]["id"] == body["transactionId"])
						{
							saved["lines"] = body["input"]["lines"].clone();
						}
						updated
					}
				}
				"/transaction/delete"
					if LOCKED
						.get()
						.is_some_and(|locked| body["transactionId"] == json!(locked)) =>
				{
					status = "400 Bad Request";
					Value::Null
				}
				"/transaction/delete" => Value::Null,
				"/transaction/deleteMany"
					if LOCKED.get().is_some_and(|locked| {
						body["transactionIds"]
							.as_array()
							.unwrap()
							.contains(&json!(locked))
					}) =>
				{
					status = "400 Bad Request";
					Value::Null
				}
				"/transaction/deleteMany" => {
					json!(body["transactionIds"].as_array().unwrap().len())
				}
				"/transaction/setStatus" => json!(body["transactionIds"].as_array().unwrap().len()),
				"/transaction/setFlag" => json!(body["transactionIds"].as_array().unwrap().len()),
				"/transactionRule/findMatchingEnvelope" => {
					RULE.get().map_or(Value::Null, |id| json!(id))
				}
				"/transaction/createTransfer" => {
					json!([
						row("from", "Transfer to Dollars", -1200),
						row("to", "Transfer from Everyday", 1400)
					])
				}
				"/transaction/reconcile" => {
					json!({"clearedBalanceMinor": 10_000, "differenceMinor":
					body["statementBalanceMinor"].as_i64().unwrap() - 10_000,
					"reconciledCount": if body["statementBalanceMinor"] == json!(10_000) { 2 } else { 0 }})
				}
				"/transaction/reviewImport" => {
					// The account has one movement of -£4.00, and every payee
					// files under its rule or was last filed under one.
					let duplicates: Vec<_> = body["rows"]
						.as_array()
						.unwrap()
						.iter()
						.enumerate()
						.filter(|(_, row)| row["amountMinor"] == json!(-400))
						.map(|(place, _)| place)
						.collect();
					let categories: serde_json::Map<_, _> = body["payeeIds"]
						.as_array()
						.unwrap()
						.iter()
						.map(|id| {
							let category = RULE.get().unwrap_or(LAST_USED.get());
							(id.as_str().unwrap().to_owned(), json!(category))
						})
						.collect();
					json!({"duplicates":duplicates,"categories":categories})
				}
				"/transaction/findDuplicates" => {
					if body["amountMinor"] == json!(-400) {
						json!([row("first", "Corner Fresh", -400)])
					} else {
						json!([])
					}
				}
				_ => {
					status = "404 Not Found";
					Value::Null
				}
			};
			let response = response.to_string();
			let header = format!(
				"HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
				response.len()
			);
			socket.write_all(header.as_bytes()).await.unwrap();
		}
	});
	let session = session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
	session.sign_in(
		serde_json::from_value(
			json!({"authStrategy":"jwt","token":"fixture","authUserId":"user","scopeNames":[]}),
		)
		.unwrap(),
	);
	(session, requests)
}

fn mount(
	route: Accounts,
	session: session::Session,
	width: f32,
	height: f32,
) -> (Navigation, WidgetTester) {
	let navigation = Navigation::new(route.clone());
	let nav = navigation.clone();
	let owner = Owner::new();
	let screen = owner.with(ScreenState::new);
	let tester = WidgetTester::new(
		move || {
			owner.with(|| {
				TEST_WIDTH.set(width);
				screen.provide();
				session::install(Ok(session.clone()));
				screen.build(|| crate::navigation::render(&nav))
			})
		},
		width,
		height,
	)
	.unwrap();
	(navigation, tester)
}

fn button(name: &str) -> Finder {
	Finder::aria_role(Role::Button, name)
}

async fn appeared(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(Duration::from_secs(3), async {
		while tester.query(finder).unwrap().is_none() {
			tokio::time::sleep(Duration::from_millis(8)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} missing\n{}", tester.describe()));
}

async fn notice(tester: &mut WidgetTester, message: &str) {
	tokio::time::timeout(Duration::from_secs(3), async {
		while tester.find_all(&Finder::text(message)).len() < 2 {
			tokio::time::sleep(Duration::from_millis(8)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("Announcement missing: {message}"));
	tester.get(&Finder::test_id("plan-toast")).unwrap();
	assert_eq!(
		tester.find_all(&Finder::text(message)).len(),
		2,
		"one spoken and one visual instance"
	);
}

fn requests_for(requests: &Requests, path: &str) -> Vec<Value> {
	requests
		.lock()
		.unwrap()
		.iter()
		.filter(|(seen, _)| seen == path)
		.map(|(_, body)| body.clone())
		.collect()
}

fn path() -> Accounts {
	Accounts::for_account("budget", Some("bank".into()))
}

fn tap(tester: &mut WidgetTester, name: &str) {
	tester.tap(&button(name)).unwrap();
}

fn enter(tester: &mut WidgetTester, label: &str, value: &str) {
	crate::test_api::type_into(tester, label, value);
}

fn expected_create(date: &str, value: i64, payee_id: Option<&str>) -> Value {
	let mut body = json!({
		"input":{"accountId":"bank","date":date,
			"amountMinor":-value,"description":"Corner Fresh","status":"uncleared",
			"lines":[{"amountMinor":-value,"envelopeId":"food"}]}
	});
	if let Some(id) = payee_id {
		body["input"]["payeeId"] = json!(id);
	} else {
		body["input"]["payeeName"] = json!("Corner Fresh");
	}
	body
}

/// Money spent suggests the shops it usually goes to, not the employer that
/// pays in; money received suggests the employer.
#[tokio::test(flavor = "current_thread")]
async fn suggested_payees_follow_which_way_the_money_goes() {
	tokio::task::LocalSet::new()
		.run_until(async {
			PAYER.set(true);
			super::entry::READS_PAYEE_SIDES.set(true);
			let (session, _requests) = fixture(false).await;
			let (_nav, mut tester) = mount(path(), session, 390.0, 844.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Add transaction");
			appeared(&mut tester, &button("Corner Fresh")).await;
			for _ in 0..50 {
				tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				tester.pump();
			}
			assert!(tester.query(&button("Acme payroll")).unwrap().is_none());
			tester.tap(&Finder::aria_role(Role::Radio, "Received")).unwrap();
			appeared(&mut tester, &button("Acme payroll")).await;
			assert!(tester.query(&button("Corner Fresh")).unwrap().is_none());
			super::entry::READS_PAYEE_SIDES.set(false);
			PAYER.set(false);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn keypad_remembers_payee_category_and_posts_exact_minor_units() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (nav, mut tester) = mount(path(), session, 390.0, 844.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Add transaction");
			appeared(&mut tester, &button("Corner Fresh")).await;
			for key in ["1", "2", "Decimal point", "4", "0"] {
				tap(&mut tester, key);
			}
			tap(&mut tester, "Corner Fresh");
			appeared(&mut tester, &button("Category: Groceries")).await;
			assert!(
				matches!(nav.current(), Route::Accounts(route) if route.sheet.as_deref() == Some("add"))
			);
			tap(&mut tester, "Save £12.40");
			notice(
				&mut tester,
				"Saved £12.40 at Corner Fresh. Groceries has £7.60 left.",
			)
			.await;
			assert_eq!(
				requests_for(&requests, "/payee/lastUsedEnvelopeId"),
				[json!({"entityId":"budget","payeeId":"market"})]
			);
			let day = super::table::wire_day(crate::services::entity_today("UTC").unwrap());
			assert_eq!(
				requests_for(&requests, "/transaction/create"),
				[expected_create(&day, 1240, Some("market"))]
			);
			assert!(
				tester
					.query(&Finder::test_id("register-add-sheet"))
					.unwrap()
					.is_none()
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn phone_save_stays_in_the_viewport_when_the_keypad_opens_and_closes() {
	tokio::task::LocalSet::new()
		.run_until(async {
			// Drawn by the browser and drawn in the app as native hosts do.
			for (in_app, width, height) in [
				(false, 320.0, 568.0),
				(false, 390.0, 844.0),
				(true, 320.0, 568.0),
				(true, 390.0, 844.0),
				(true, 834.0, 1194.0),
			] {
				crate::components::ledger_layout::IN_APP_SHEETS.set(in_app);
				let (session, _) = fixture(false).await;
				let (_, mut tester) = mount(path(), session, width, height);
				appeared(&mut tester, &button("Add transaction")).await;
				tap(&mut tester, "Add transaction");
				let keypad = Finder::test_id("register-keypad");
				appeared(&mut tester, &keypad).await;
				// A bottom sheet as tall as the screen less a strip at the top,
				// its close control at the top and Save on its bottom edge.
				let panel = tester
					.get(&Finder::test_id("register-add-sheet-panel"))
					.unwrap()
					.frame;
				assert!((panel.y + panel.height - height).abs() < 0.5, "{panel:?}");
				assert!((panel.y - 40.0).abs() < 0.5, "{panel:?}");
				assert_eq!(panel.width, width.min(560.0));
				let close = tester.get(&button("Close add transaction")).unwrap().frame;
				assert!(close.y < panel.y + 64.0, "{close:?}");
				let footer = tester.get(&Finder::test_id("sheet-footer")).unwrap().frame;
				assert!(
					(footer.y + footer.height - height).abs() < 0.5,
					"{footer:?}"
				);
				// Save waits for an amount, and says so.
				crate::components::calm::assert_disabled_controls_say_why(&tester);
				tap(&mut tester, "1");
				let save = button("Save £1.00");
				let assert_save = |tester: &WidgetTester| {
					let frame = tester.find(&save).unwrap().frame;
					assert!(
						frame.y >= 0.0 && frame.y + frame.height <= height + 1.0,
						"{frame:?}"
					);
					assert!(
						frame.x >= 0.0 && frame.x + frame.width <= width + 1.0,
						"{frame:?}"
					);
					assert!(frame.height >= 44.0);
				};
				assert_save(&tester);
				// Done puts the keypad away once the amount is in, and the
				// amount brings it back.
				tap(&mut tester, "Done");
				assert!(tester.query(&keypad).unwrap().is_none());
				assert_save(&tester);
				tester
					.tap(&Finder::test_id("register-draft-amount"))
					.unwrap();
				appeared(&mut tester, &keypad).await;
				tap(&mut tester, "Payee: Choose or type");
				let payee = tester.find(&Finder::label("Payee")).unwrap();
				assert!(tester.query(&keypad).unwrap().is_none());
				assert_save(&tester);
				// A text field sits in the top third of the sheet, above the
				// system keyboard.
				assert!(payee.frame.y < height / 3.0, "{:?}", payee.frame);
				// The field's focus brings up a Done bar on a native phone,
				// which puts the system keyboard away.
				let parts = |tester: &WidgetTester| {
					let surface = tester.surface();
					let mut pending: Vec<_> = surface.root().into_iter().collect();
					while let Some(id) = pending.pop() {
						if surface.props(id).test_id() == Some("register-add-sheet-panel") {
							return surface.children(id).to_vec();
						}
						pending.extend(surface.children(id).iter().copied());
					}
					panic!("no sheet");
				};
				let before = parts(&tester);
				let surface = tester.surface();
				let mut pending: Vec<_> = surface.root().into_iter().collect();
				while let Some(id) = pending.pop() {
					if surface.kind(id) == leptoskit::native::NativeKind::TextInput
						&& surface.props(id).accessibility_label.as_deref() == Some("Payee")
					{
						surface.dispatch_event(id, &leptoskit::native::NativeEvent::Focus);
						break;
					}
					pending.extend(surface.children(id).iter().copied());
				}
				tester.pump();
				// Nothing in the sheet moves for it: a field that moves loses
				// the keyboard it just opened.
				assert_eq!(parts(&tester), before);
				let done = Finder::test_id("sheet-done");
				assert_eq!(
					tester.query(&done).unwrap().is_some(),
					in_app && width < 900.0,
					"{width}"
				);
				if in_app && width < 900.0 {
					let done_frame = tester.get(&done).unwrap().frame;
					assert!(done_frame.y < height / 3.0, "{done_frame:?}");
					tester.tap(&done).unwrap();
					assert!(tester.query(&done).unwrap().is_none());
				}
			}
			crate::components::ledger_layout::IN_APP_SHEETS.set(false);
		})
		.await;
}

/// Every widget asked for focus, by its label or text, with the serial of
/// the latest request.
fn focus_requests(tester: &WidgetTester) -> Vec<(String, u64)> {
	let surface = tester.surface();
	let mut found = Vec::new();
	let mut pending: Vec<_> = surface.root().into_iter().collect();
	while let Some(id) = pending.pop() {
		let props = surface.props(id);
		if let Some(serial) = props.focus_request {
			let name = props
				.accessibility_label
				.clone()
				.or_else(|| props.text.clone())
				.unwrap_or_default();
			found.push((name, serial));
		}
		pending.extend(surface.children(id).iter().copied());
	}
	found.sort();
	found
}

#[tokio::test(flavor = "current_thread")]
async fn a_phone_sheet_over_a_page_takes_focus_once_and_lets_it_go() {
	tokio::task::LocalSet::new()
		.run_until(async {
			for in_app in [false, true] {
				crate::components::ledger_layout::IN_APP_SHEETS.set(in_app);
				let (session, _) = fixture(false).await;
				let (_, mut tester) = mount(path(), session, 390.0, 844.0);
				appeared(&mut tester, &button("Add transaction")).await;
				tap(&mut tester, "Add transaction");
				appeared(&mut tester, &Finder::test_id("register-keypad")).await;
				// The sheet's title takes focus as the sheet opens.
				let opened = focus_requests(&tester);
				let title = opened
					.iter()
					.find(|(name, _)| name == "Add transaction")
					.map(|(_, serial)| *serial);
				assert!(title.is_some(), "{opened:?}");
				// Then the screen settles: the page's title and the sheet's
				// do not take focus back from each other on every build,
				// which held Tab on the sheet's title.
				for _ in 0..3 {
					tester.pump();
				}
				assert_eq!(focus_requests(&tester), opened, "in app: {in_app}");
				// Focus moving to another control in the sheet, as Tab does,
				// stays there.
				let surface = tester.surface();
				let mut pending: Vec<_> = surface.root().into_iter().collect();
				while let Some(id) = pending.pop() {
					if surface.props(id).accessibility_label.as_deref()
						== Some("Close add transaction")
					{
						surface.dispatch_event(id, &leptoskit::native::NativeEvent::Focus);
						break;
					}
					pending.extend(surface.children(id).iter().copied());
				}
				tester.pump();
				tester.pump();
				assert_eq!(focus_requests(&tester), opened, "in app: {in_app}");

				// Opened from the tab bar's Add, Escape closes the sheet and
				// gives focus back to Add.
				let (session, _) = fixture(false).await;
				let (navigation, mut tester) =
					mount(path().with_sheet("add"), session, 390.0, 844.0);
				let panel = Finder::test_id("register-add-sheet-panel");
				appeared(&mut tester, &panel).await;
				tester.press_key(&panel, KeyPress::new("Escape")).unwrap();
				for _ in 0..3 {
					tester.pump();
				}
				assert!(tester.query(&panel).unwrap().is_none());
				let Route::Accounts(route) = navigation.current() else {
					panic!("left the register");
				};
				assert_eq!(route.sheet, None);
				let latest = focus_requests(&tester)
					.into_iter()
					.max_by_key(|(_, serial)| *serial)
					.map(|(name, _)| name);
				assert_eq!(latest.as_deref(), Some("Jot"), "in app: {in_app}");
			}
			crate::components::ledger_layout::IN_APP_SHEETS.set(false);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_long_sheet_title_wraps_beside_its_close_control_on_a_phone() {
	tokio::task::LocalSet::new()
		.run_until(async {
			// A budget with no accounts opens Add on a new account. Drawn by
			// the browser and drawn in the app as native hosts do.
			for (in_app, width) in [
				(false, 320.0),
				(false, 390.0),
				(false, 430.0),
				(true, 320.0),
				(true, 390.0),
			] {
				crate::components::ledger_layout::IN_APP_SHEETS.set(in_app);
				let (session, _) = fixture(false).await;
				let (_, mut tester) = mount(
					Accounts::new("empty").with_sheet("add"),
					session,
					width,
					844.0,
				);
				let title = Finder::text("Add a spending account");
				appeared(&mut tester, &title).await;
				let title = tester.get(&title).unwrap().frame;
				let close = tester.get(&button("Close account settings")).unwrap().frame;
				// The title wraps instead of pushing past the sheet's edge,
				// and the close control stays beside it, on screen.
				let case =
					format!("in app: {in_app}, width: {width}, title: {title:?}, close: {close:?}");
				assert!(title.x >= 0.0, "{case}");
				assert!(title.x + title.width <= close.x + 0.5, "{case}");
				assert!(close.x + close.width <= width + 0.5, "{case}");
			}
			crate::components::ledger_layout::IN_APP_SHEETS.set(false);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn inline_entry_warns_then_keeps_a_refused_row_for_try_again() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(true).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			let headings = |tester: &WidgetTester| -> Vec<f32> {
				tester
					.find_all(&Finder::text("Cleared"))
					.iter()
					.map(|found| found.frame.x)
					.collect()
			};
			let before = headings(&tester);
			tap(&mut tester, "Add transaction");
			// Opening the add row moves no column: its memo and actions sit
			// on a line of their own.
			assert_eq!(headings(&tester), before);
			// The row's actions stay on screen and clear of the last amount.
			let received = tester.get(&Finder::label("Received")).unwrap().frame;
			let save = tester.get(&button("Save")).unwrap().frame;
			let close = tester.get(&button("Close add transaction")).unwrap().frame;
			assert!(
				save.x >= received.x + received.width + 8.0,
				"{received:?} {save:?}"
			);
			assert!(close.x + close.width <= 1440.0, "{close:?}");
			crate::components::calendar::select_date_for_test(
				&mut tester,
				"Date",
				crate::services::entity_today("UTC"),
				chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
			);
			enter(&mut tester, "Spent", "30.25");
			enter(&mut tester, "Payee", "cor");
			appeared(&mut tester, &button("Corner Fresh")).await;
			tester
				.press_key(&Finder::label("Payee"), KeyPress::new("Enter"))
				.unwrap();
			appeared(
				&mut tester,
				&Finder::text(
					"This puts Groceries £10.25 over. You can save it and cover it straight after.",
				),
			)
			.await;
			let mut enter_key = KeyPress::new("Enter");
			enter_key.shift = true;
			tester
				.press_key(&Finder::label("Spent"), enter_key)
				.unwrap();
			appeared(&mut tester, &Finder::text("Not saved.")).await;
			tester
				.get(&Finder::test_id("register-row-new-entry"))
				.unwrap();
			tap(&mut tester, "Try again");
			notice(
				&mut tester,
				"Saved £30.25 at Corner Fresh. Groceries is £10.25 over.",
			)
			.await;
			assert_eq!(
				requests_for(&requests, "/transaction/create"),
				[
					expected_create(TRANSACTION_DATE, 3025, Some("market")),
					expected_create(TRANSACTION_DATE, 3025, Some("market"))
				]
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn sign_keys_switch_the_money_fields_and_escape_keeps_the_draft() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Add transaction");
			let out = Finder::label("Spent");
			let into = Finder::label("Received");
			// A sign typed first says which way the money went.
			let focused = |tester: &WidgetTester, field: &Finder| {
				tester.find(field).unwrap().props.focus_request
			};
			tester.press_key(&out, KeyPress::new("+")).unwrap();
			assert!(focused(&tester, &into) > focused(&tester, &out));
			tester.press_key(&into, KeyPress::new("-")).unwrap();
			assert!(focused(&tester, &out) > focused(&tester, &into));
			// After a figure it is left to the field, to carry on a sum.
			enter(&mut tester, "Spent", "12.34");
			assert!(tester.press_key(&out, KeyPress::new("+")).is_err());
			enter(&mut tester, "Received", "12.34");
			assert!(tester.press_key(&into, KeyPress::new("-")).is_err());
			enter(&mut tester, "Spent", "12.34");
			// In the empty field beside a figure, it switches sides and takes
			// the figure along rather than typing over it.
			let holds = |tester: &WidgetTester, field: &Finder| {
				tester.find(field).unwrap().props.value.clone().unwrap_or_default()
			};
			for (from, key, to) in [(&into, "+", &into), (&out, "-", &out), (&into, "-", &out)] {
				tester.press_key(from, KeyPress::new(key)).unwrap();
				assert_eq!(holds(&tester, to), "12.34", "{key}");
				let other = if std::ptr::eq(to, &out) { &into } else { &out };
				assert_eq!(holds(&tester, other), "", "{key}");
			}
			tester.press_key(&out, KeyPress::new("Escape")).unwrap();
			assert!(
				tester
					.query(&Finder::test_id("register-add-row"))
					.unwrap()
					.is_none()
			);
			tap(&mut tester, "Add transaction");
			tester.get_by_text("Draft kept for you.").unwrap();
			assert_eq!(
				tester.find(&out).unwrap().props.value.as_deref(),
				Some("12.34")
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn shortcuts_open_and_close_on_the_register_address() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _) = fixture(false).await;
			let (nav, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &button("Keyboard shortcuts")).await;
			tap(&mut tester, "Keyboard shortcuts");
			assert!(
				matches!(nav.current(), Route::Accounts(route) if route.sheet.as_deref() == Some("shortcuts"))
			);
			tester.get_by_text("Change selected categories").unwrap();
			tap(&mut tester, "Close keyboard shortcuts");
			assert_eq!(nav.current(), path().into());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn edit_delete_restore_and_bulk_clear_use_the_register_methods() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			let selection = Finder::test_id("register-row-first");
			appeared(&mut tester, &selection).await;
			tester.tap(&selection).unwrap();
			appeared(&mut tester, &Finder::test_id("register-inspector")).await;
			tap(&mut tester, "Edit");
			enter(&mut tester, "Memo", "Weekly shop");
			enter(&mut tester, "Spent", "12.40");
			tap(&mut tester, "Save changes");
			notice(&mut tester, "Saved £12.40 at Corner Fresh.").await;
			let mut edit = expected_create(TRANSACTION_DATE, 1240, Some("market"));
			edit["input"]["memo"] = json!("Weekly shop");
			edit["transactionId"] = json!("first");
			assert_eq!(requests_for(&requests, "/transaction/update"), [edit]);
			tap(&mut tester, "Delete");
			notice(
				&mut tester,
				"Deleted £12.40 at Corner Fresh. Everyday has £132.40.",
			)
			.await;
			assert_eq!(
				requests_for(&requests, "/transaction/delete"),
				[json!({"transactionId":"first"})]
			);
			tap(&mut tester, "Undo");
			notice(&mut tester, "Restored as a new transaction.").await;
			assert_eq!(
				requests_for(&requests, "/transaction/create"),
				[expected_create(TRANSACTION_DATE, 1240, Some("market"))]
			);
			let boxes = tester.find_all(&Finder::aria_role(Role::Checkbox, "Select transaction"));
			assert_eq!(boxes.len(), 2);
			for id in ["register-row-created-1", "register-row-second"] {
				tester.tap(&Finder::test_id(id)).unwrap();
				tester
					.press_key(&Finder::test_id(id), KeyPress::new("x"))
					.unwrap();
			}
			tap(&mut tester, "Clear");
			notice(&mut tester, "Cleared 2 transactions.").await;
			assert_eq!(
				requests_for(&requests, "/transaction/setStatus"),
				[json!({"transactionIds":["second","created-1"],"status":"cleared"})]
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn transfer_posts_both_amounts_and_reconcile_checks_the_statement() {
	tokio::task::LocalSet::new().run_until(async {
		let (session, requests) = fixture(false).await;
		let (nav, mut tester) = mount(path(), session, 1440.0, 1400.0);
		appeared(&mut tester, &Finder::test_id("register-row-first")).await;
		tap(&mut tester, "Transfer");
		appeared(&mut tester, &Finder::test_id("register-transfer-To-usd")).await;
		for unavailable in ["closed", "valued", "unowned"] {
			assert!(tester.tap(&Finder::test_id(format!("register-transfer-To-{unavailable}"))).is_err());
		}
		assert!(tester.tap(&Finder::test_id("register-transfer-To-bank")).is_err());
		tester.tap(&Finder::test_id("register-transfer-To-usd")).unwrap();
		crate::components::calendar::select_date_for_test(
			&mut tester, "Date", crate::services::entity_today("UTC"),
			chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
		);
		enter(&mut tester, "Amount sent · GBP", "12");
		appeared(&mut tester, &Finder::text("Market rate: 27 Nov 2026")).await;
		assert_eq!(tester.find(&Finder::label("Amount received · USD")).unwrap().props.value.as_deref(), Some("15.00"));
		tester.get_by_text("1 GBP = 1.25 USD").unwrap();
		tester.get_by_text("Stale").unwrap();
		enter(&mut tester, "Amount received · USD", "14.00");
		enter(&mut tester, "Amount sent · GBP", "11");
		assert_eq!(tester.find(&Finder::label("Amount received · USD")).unwrap().props.value.as_deref(), Some("14.00"));
		enter(&mut tester, "Amount sent · GBP", "12");
		tester.get_by_text("Implied rate · 1 GBP = 1.166667 USD").unwrap();
		tap(&mut tester, "Choose an envelope (optional)");
		let envelope = Finder::aria_role(Role::Radio, "Groceries");
		appeared(&mut tester, &envelope).await;
		tester.tap(&envelope).unwrap();
		assert_eq!(requests_for(&requests, "/account/listAll"), [json!({})]);
		assert_eq!(requests_for(&requests, "/entity/list"), [json!({"includeArchived":false})]);
		assert_eq!(requests_for(&requests, "/fxRate/quote"), [json!({
			"fromCurrencyCode":"GBP","toCurrencyCode":"USD","date":TRANSACTION_DATE,
		})]);
		tap(&mut tester, "Transfer £12.00 to Dollars");
		notice(&mut tester, "Transferred £12.00 to Dollars. Everyday has £108.00.").await;
		appeared(&mut tester, &button("Undo")).await;
		assert_eq!(requests_for(&requests, "/transaction/createTransfer"), [json!({"input":{
			"fromAccountId":"bank","toAccountId":"usd","date":TRANSACTION_DATE,
			"fromAmountMinor":1200,"toAmountMinor":1400,"useMarketRate":false,"status":"uncleared","envelopeId":"food"
		}})]);
		tap(&mut tester, "Reconcile");
		enter(&mut tester, "Statement date", "2026-12-02");
		enter(&mut tester, "Statement balance · GBP", "100-4");
		tap(&mut tester, "Check balance");
		appeared(&mut tester, &button("Add an adjustment of -£4.00")).await;
		enter(&mut tester, "Statement balance · GBP", "100");
		tap(&mut tester, "Check balance");
		appeared(&mut tester, &button("Done")).await;
		let requests = requests_for(&requests, "/transaction/reconcile");
		assert_eq!(requests, [json!({"accountId":"bank","statementDate":TRANSACTION_DATE,"statementBalanceMinor":9600,"createAdjustment":false}),
			json!({"accountId":"bank","statementDate":TRANSACTION_DATE,"statementBalanceMinor":10000,"createAdjustment":false})]);
		tap(&mut tester, "Done");
		assert!(matches!(nav.current(), Route::Accounts(route) if route.sheet.is_none()));
		notice(&mut tester, "Reconciled. 2 cleared transactions are now locked.").await;
		assert!(tester.query(&button("Undo")).unwrap().is_none());
	}).await;
}

#[tokio::test(flavor = "current_thread")]
async fn import_can_change_its_target_without_losing_the_csv() {
	tokio::task::LocalSet::new().run_until(async {
		let (session, _) = fixture(false).await;
		let (nav, mut tester) = mount(path(), session, 1440.0, 900.0);
		appeared(&mut tester, &Finder::test_id("register-row-first")).await;
		tap(&mut tester, "Import");
		let source = "Date,Description,Amount\n2026-12-02,Station,-7.00";
		enter(&mut tester, "Paste CSV", source);
		tap(&mut tester, "Target account: Everyday · GBP");
		tester.tap(&Finder::aria_role(Role::Radio, "Dollars")).unwrap();
		assert!(matches!(nav.current(), Route::Accounts(route) if route.initial_account_id.as_deref() == Some("usd") && route.sheet.as_deref() == Some("import")));
		appeared(&mut tester, &Finder::label("Paste CSV")).await;
		assert_eq!(tester.find(&Finder::label("Paste CSV")).unwrap().props.value.as_deref(), Some(source));
		tap(&mut tester, "Review import");
		appeared(&mut tester, &button("Import 1")).await;
	}).await;
}

#[tokio::test(flavor = "current_thread")]
async fn import_can_set_one_payees_category_and_bulk_change_the_posted_rows() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Import");
			enter(
				&mut tester,
				"Paste CSV",
				"Date,Description,Amount\n2026-12-02,Train,-7.00\n2026-12-01,Train,-8.00",
			);
			tap(&mut tester, "Review import");
			let category = button("Category for Train, 2 Dec: Uncategorised");
			appeared(&mut tester, &category).await;
			tester.tap(&category).unwrap();
			enter(&mut tester, "Search categories", "gro");
			tester
				.press_key(&Finder::label("Search categories"), KeyPress::new("Enter"))
				.unwrap();
			tap(&mut tester, "Apply to all rows with payee Train");
			tester
				.get(&button("Category for Train, 1 Dec: Groceries"))
				.unwrap();
			tap(&mut tester, "Import 2");
			appeared(&mut tester, &button("Remove these 2 transactions")).await;
			// One batch keeps each row's import marker and carries the chosen
			// category with it.
			assert!(requests_for(&requests, "/transaction/create").is_empty());
			let batches = requests_for(&requests, "/transaction/importRows");
			assert_eq!(batches.len(), 1);
			assert_eq!(batches[0]["accountId"], "bank");
			let rows = batches[0]["rows"].as_array().unwrap();
			assert_eq!(rows.len(), 2);
			assert!(
				rows.iter().all(|row| row["envelopeId"] == "food"),
				"{rows:?}"
			);
			assert!(requests_for(&requests, "/transaction/update").is_empty());
			tap(&mut tester, "Done");
			appeared(&mut tester, &Finder::text("2 selected")).await;
			tap(&mut tester, "Recategorise");
			enter(&mut tester, "Search categories", "trans");
			tester
				.press_key(&Finder::label("Search categories"), KeyPress::new("Enter"))
				.unwrap();
			notice(
				&mut tester,
				"Recategorised 1 of 2 transactions, £7.00, to Transport. Could not change 1.",
			)
			.await;
			let updates = requests_for(&requests, "/transaction/update");
			assert_eq!(updates.len(), 2);
			for (update, (id, minor)) in updates
				.iter()
				.zip([("created-1", -700), ("created-2", -800)])
			{
				assert_eq!(update["transactionId"], id);
				assert_eq!(
					update["input"]["lines"],
					json!([
						{"amountMinor":minor,"envelopeId":"transport"}
					])
				);
			}
			tap(&mut tester, "Undo");
			notice(&mut tester, "Restored categories for 1 of 1 transactions.").await;
			let writes = requests_for(&requests, "/transaction/update");
			assert_eq!(writes.len(), 3);
			assert_eq!(writes[2]["transactionId"], "created-1");
			assert_eq!(writes[2]["input"]["lines"][0]["envelopeId"], "food");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn import_skips_duplicate_and_deselected_rows_then_removes_only_its_creates() {
	tokio::task::LocalSet::new().run_until(async {
		let (session, requests) = fixture(false).await;
		let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
		appeared(&mut tester, &Finder::test_id("register-row-first")).await;
		tap(&mut tester, "Import");
		enter(&mut tester, "Paste CSV", "Date,Description,Amount\n2026-12-02,Corner Fresh,-4\n2026-12-02,Café,-7.50\n2026-12-02,Books,-8.10\n");
		tap(&mut tester, "Review import");
		appeared(&mut tester, &Finder::text("Already here: 2 Dec, -£4.00")).await;
		tester.tap(&Finder::label("Include Books, 2 Dec, -£8.10")).unwrap();
		tap(&mut tester, "Import 1");
		appeared(&mut tester, &button("Remove these 1 transactions")).await;
		assert!(requests_for(&requests, "/transaction/create").is_empty());
		assert_eq!(requests_for(&requests, "/transaction/importRows"), [json!({"accountId":"bank","rows":[{
			"date":TRANSACTION_DATE,"amountMinor":-750,
			"description":"Café","payeeName":"Café"
		}]})]);
		tap(&mut tester, "Remove these 1 transactions");
		appeared(&mut tester, &button("Done")).await;
		assert_eq!(requests_for(&requests, "/transaction/deleteMany"), [json!({"transactionIds":["created-1"]})]);
	}).await;
}

#[tokio::test(flavor = "current_thread")]
async fn register_restores_address_and_fits_supported_frame_widths() {
	tokio::task::LocalSet::new().run_until(async {
		for (width, height) in [(390.0, 844.0), (700.0, 1000.0), (1024.0, 768.0), (1440.0, 900.0), (1920.0, 1080.0)] {
			let (session, requests) = fixture(false).await;
			let route = Accounts { f: Some("uncleared".into()), q: Some("corner".into()), ..path() };
			let (nav, mut tester) = mount(route.clone(), session, width, height);
			let row = Finder::test_id("register-row-first");
			appeared(&mut tester, &row).await;
			let found = tester.get_by_label("Search transactions").unwrap();
			assert_eq!(found.props.value.as_deref(), Some("corner"));
			assert_eq!(requests_for(&requests, "/transaction/list")[0]["query"], json!({
				"entityId":"budget","accountId":"bank","status":"uncleared",
				"search":"corner","uncategorizedOnly":false,"limit":50
			}));
			// The table's columns and data row use the same width, including
			// the selection gutter. The header stays outside the scroll view.
			if width >= 900.0 {
				let header = tester.get(&Finder::test_id("register-columns")).unwrap().frame;
				let data = tester.get(&row).unwrap().frame;
				assert!((header.x - data.x).abs() < 1.0 && (header.width - data.width).abs() < 1.0);
			}
			tester.tap(&row).unwrap();
			let docked = crate::components::widths::docks(width.into());
			let detail = if docked { "register-inspector" } else { "register-detail-sheet" };
			appeared(&mut tester, &Finder::test_id(detail)).await;
			let frame = tester.get(&Finder::test_id(detail)).unwrap().frame;
			assert!(frame.x >= 0.0 && frame.x + frame.width <= width + 1.0);
			assert!(frame.y >= 0.0 && frame.y + frame.height <= height + 1.0);
			assert!(nav.current().href().as_str().contains("txn=first"));
			assert_eq!(Route::parse(nav.current().href().as_str()).unwrap(), nav.current());
			if !docked {
				assert!(crate::navigation::handle_system_back());
				tester.pump();
				assert_eq!(nav.current(), route.into());
			}
		}
	}).await;
}

#[tokio::test(flavor = "current_thread")]
async fn negative_working_balance_names_the_overdraft() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _) = fixture(false).await;
			let route = Accounts::for_account("budget", Some("usd".into()));
			let (_, mut tester) = mount(route, session, 390.0, 844.0);
			appeared(&mut tester, &Finder::text("overdrawn by $120.00")).await;
			for figure in ["-$120.00", "-$100.00", "-$20.00"] {
				assert!(
					!tester.find_all(&Finder::text(figure)).is_empty(),
					"{figure}"
				);
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_wide_transaction_pane_reads_the_spending_against_its_category() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			let transaction = Finder::test_id("register-row-first");
			appeared(&mut tester, &transaction).await;
			tester.tap(&transaction).unwrap();
			appeared(&mut tester, &Finder::test_id("transaction-category-month")).await;
			tester
				.get_by_text("£20.00 left in December, after £0.00 spent of £20.00")
				.unwrap();
			tester.get_by_text("Groceries in December").unwrap();
			// Another row in the same month reads nothing again.
			let months = requests_for(&requests, "/budget/getMonth").len();
			tester.tap(&Finder::test_id("register-row-second")).unwrap();
			appeared(&mut tester, &Finder::test_id("transaction-category-month")).await;
			assert_eq!(requests_for(&requests, "/budget/getMonth").len(), months);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_account_keeps_save_on_a_phone_screen() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _requests) = fixture(false).await;
			let (_, mut tester) = mount(
				Accounts::new("budget").with_sheet("new-account"),
				session,
				390.0,
				844.0,
			);
			appeared(&mut tester, &Finder::test_id("register-account-sheet")).await;
			// The form is taller than the phone; Save stays pinned at its foot.
			let save = tester.get(&Finder::aria_role(Role::Button, "Save")).unwrap().frame;
			assert!(save.y + save.height <= 844.5, "{save:?}");
			assert!(save.y > 600.0, "{save:?}");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_account_opens_on_a_date_from_the_calendar() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(
				Accounts::new("budget").with_sheet("new-account"),
				session,
				1440.0,
				1400.0,
			);
			appeared(&mut tester, &Finder::test_id("register-account-sheet")).await;
			// Before a name, Save says what it needs rather than what is wrong.
			tester.get_by_text("Name the account to save it.").unwrap();
			enter(&mut tester, "Account name", "Holiday pot");
			enter(&mut tester, "Currency code", "GBP");
			crate::components::calendar::select_date_for_test(
				&mut tester,
				"Opening date",
				crate::services::entity_today("UTC"),
				chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
			);
			tester.get_by_label("Opening date: 2 Dec 2026").unwrap();
			tap(&mut tester, "Save");
			tokio::time::timeout(Duration::from_secs(5), async {
				while requests_for(&requests, "/account/create").is_empty() {
					tokio::time::sleep(Duration::from_millis(5)).await;
					tester.pump();
				}
			})
			.await
			.unwrap();
			let created = requests_for(&requests, "/account/create");
			assert_eq!(created.len(), 1, "{created:?}");
			assert_eq!(created[0]["openingDate"], json!(TRANSACTION_DATE), "{created:?}");
			assert_eq!(created[0]["name"], json!("Holiday pot"));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn renaming_an_account_can_be_undone_with_the_previous_name() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Account settings");
			enter(&mut tester, "Account name", "Pocket");
			tap(&mut tester, "Rename account");
			notice(&mut tester, "Renamed the account to Pocket.").await;
			tap(&mut tester, "Undo");
			notice(&mut tester, "Restored the account name Everyday.").await;
			let expected = ["Pocket", "Everyday"].map(|name| {
				json!({
					"accountId": "bank",
					"clearInstitution": null,
					"institutionId": null,
					"kind": null,
					"name": name,
					"note": null,
					"onBudget": null,
					"sortOrder": null
				})
			});
			assert_eq!(requests_for(&requests, "/account/update"), expected);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn desktop_register_text_stays_in_its_column_with_or_without_selection() {
	tokio::task::LocalSet::new()
		.run_until(async {
			for width in [1024.0, 1200.0, 1440.0, 1920.0] {
				let (session, _) = fixture(false).await;
				let (_, mut tester) = mount(path(), session, width, 900.0);
				let transaction = Finder::test_id("register-row-second");
				appeared(&mut tester, &transaction).await;
				for selected in [false, true] {
					if selected {
						tester.tap(&transaction).unwrap();
						let detail = if crate::components::widths::docks(width.into()) {
							"register-inspector"
						} else {
							"register-detail-sheet"
						};
						appeared(&mut tester, &Finder::test_id(detail)).await;
					}
					let surface = tester.surface();
					let mut nodes = vec![surface.root().unwrap()];
					let row = loop {
						let id = nodes.pop().expect("register row");
						if surface.props(id).test_id() == Some("register-row-second") {
							break id;
						}
						nodes.extend(surface.children(id));
					};
					let cells = surface
						.children(row)
						.iter()
						.copied()
						.filter(|&id| {
							surface.props(id).aria().effective_role(surface.kind(id))
								== Some(Role::Cell)
						})
						.collect::<Vec<_>>();
					assert_eq!(cells.len(), 7);
					let mut tested = 0;
					for cell in cells {
						let cell_frame = surface.frame(cell).unwrap();
						let mut contents = surface
							.children(cell)
							.iter()
							.map(|&id| (id, cell_frame.x))
							.collect::<Vec<_>>();
						while let Some((id, base)) = contents.pop() {
							let Some(frame) = surface.frame(id) else {
								continue;
							};
							let start = frame.x + base;
							contents
								.extend(surface.children(id).iter().map(|&child| (child, start)));
							if surface.props(id).test_id() == Some("register-cell-text")
								&& frame.width > 0.0
							{
								tested += 1;
								assert!(
									start >= cell_frame.x - 1.0
										&& start + frame.width
											<= cell_frame.x + cell_frame.width + 1.0,
									"at {width}, selection {selected}, text starts {start} with {}, cell {cell_frame:?}",
									frame.width,
								);
							}
						}
					}
					assert!(
						tested >= 5,
						"at {width}, selection {selected}, only {tested} text frames checked"
					);
				}
			}
		})
		.await;
}

/// The payee column keeps its minimum and no cell wraps, at every tablet
/// and desktop width, with a transaction selected and the inspector docked
/// where the width model docks it.
#[tokio::test(flavor = "current_thread")]
async fn register_keeps_its_payee_column_at_every_tablet_and_desktop_width() {
	use crate::components::widths;
	use crate::components::widths::testing::nodes;

	tokio::task::LocalSet::new()
		.run_until(async {
			for width in [
				1024.0, 1112.0, 1210.0, 1280.0, 1366.0, 1440.0, 1600.0, 1920.0_f32,
			] {
				let (session, _) = fixture(false).await;
				let (_, mut tester) = mount(path(), session, width, 900.0);
				let transaction = Finder::test_id("register-row-second");
				appeared(&mut tester, &transaction).await;
				tester.tap(&transaction).unwrap();
				let layout = widths::Layout::at(width.into(), true);
				let detail = if layout.docked {
					"register-inspector"
				} else {
					"register-detail-sheet"
				};
				appeared(&mut tester, &Finder::test_id(detail)).await;
				assert_eq!(
					!nodes(&tester, "budget-sidebar").is_empty(),
					layout.navigation == widths::Navigation::Sidebar,
					"{width}"
				);
				let payees = nodes(&tester, "register-cell-payee");
				assert!(payees.len() >= 2, "{width}");
				for (_, cell, _) in &payees {
					assert!(cell.size.width >= 144.0, "{width}: payee {cell:?}");
				}
				for (id, row, texts) in nodes(&tester, "register-row-") {
					assert!(
						row.x + row.size.width <= width + 0.5,
						"{width}: {id} {row:?}"
					);
					for text in texts {
						assert!(!text.wraps(), "{width}: {id} wraps {text:?}");
					}
				}
			}
		})
		.await;
}

/// A browser sizes a tax field's parts by their longest line before wrapping
/// them, so without a limit the category descriptions, or a long code, stretch
/// the pane. The tester's own layout wraps them either way, so this reads the
/// limits themselves.
#[test]
fn a_transactions_tax_details_are_no_wider_than_their_row() {
	use leptoskit::native::NativeProps;
	use leptoskit::native::StyleContext;
	use leptoskit::prelude::View;
	use leptoskit::yoga::Dimension;
	use leptoskit::yoga::Size;
	use leptoskit::yoga::Style;

	let code = "universal.out_of_scope.owner_capital_and_drawings";
	let field = super::selection::tax_field("Tax", Some(code), View().test_id("control"));
	let row = &field.children[1].children[0];
	assert_eq!(row.children.len(), 2, "the category and its control");
	for (held, part) in row.children.iter().zip(["category", "control"]) {
		assert_eq!(held.children.len(), 1, "the {part}'s own box");
		for width in [390.0, 1440.0] {
			let context = StyleContext {
				viewport: Size::new(width, 900.0),
				..StyleContext::default()
			};
			let (mut style, mut props) = (Style::default(), NativeProps::default());
			held.classes().apply(&mut style, &mut props, &context);
			assert_eq!(style.max_width, Dimension::Percent(1.0), "{part} at {width}");
			assert_eq!(style.min_width, Dimension::Points(0.0), "{part} at {width}");
		}
	}
	let shown = &row.children[0].children[0];
	assert_eq!(
		shown.text_content().split('\u{200b}').collect::<Vec<_>>(),
		["universal.", "out_of_scope.", "owner_capital_and_drawings"],
		"a code can break after its dots"
	);
}

#[tokio::test(flavor = "current_thread")]
async fn failed_account_load_does_not_present_an_empty_register() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
			let url = format!("http://{}", listener.local_addr().unwrap());
			drop(listener);
			let session = session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
			session.sign_in(
				serde_json::from_value(json!({
					"authStrategy":"jwt","token":"fixture","authUserId":"user","scopeNames":[]
				}))
				.unwrap(),
			);
			let (_, mut tester) = mount(Accounts::new("budget"), session, 390.0, 844.0);
			appeared(
				&mut tester,
				&Finder::text("Could not load accounts. Your entries are safe."),
			)
			.await;
			tester.get(&button("Retry")).unwrap();
			assert!(
				tester
					.query(&Finder::text("No transactions yet."))
					.unwrap()
					.is_none()
			);
		})
		.await;
}

fn dropped_csv(name: &str, csv: &str) -> crate::services::intake::Incoming {
	crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
		name: name.into(),
		mime: Some("text/csv".into()),
		size: csv.len() as u64,
		bytes: Some(Arc::new(csv.as_bytes().to_vec())),
		staged: None,
		receipt_qr_codes: Default::default(),
	})
}

const DROPPED: &str = "Date,Description,Amount,External ID\n2026-12-02,Station,-7.00,FX-9\n";

#[tokio::test(flavor = "current_thread")]
async fn a_csv_dropped_on_the_register_is_reviewed_and_imported_with_its_external_id() {
	tokio::task::LocalSet::new().run_until(async {
		let (session, requests) = fixture(false).await;
		let (nav, mut tester) = mount(path(), session.clone(), 1440.0, 900.0);
		appeared(&mut tester, &Finder::test_id("register-row-first")).await;
		intake::arrive(&session, &nav, dropped_csv("Everyday December.csv", DROPPED), 2, None);
		appeared(&mut tester, &Finder::text("This looks like a bank statement with 1 row, on 2 December.")).await;
		assert!(tester.query(&Finder::text("2 other files left out. Add them one at a time.")).unwrap().is_some());
		// The register's account is the default, and nothing is sent yet.
		assert!(requests_for(&requests, "/transaction/importRows").is_empty());
		tap(&mut tester, "Review and add to Everyday");
		// The import opens on its review, not on the CSV.
		appeared(&mut tester, &button("Import 1")).await;
		assert!(matches!(nav.current(), Route::Accounts(route) if route.initial_account_id.as_deref() == Some("bank") && route.sheet.as_deref() == Some("import")));
		tap(&mut tester, "Import 1");
		appeared(&mut tester, &button("Done")).await;
		assert_eq!(requests_for(&requests, "/transaction/importRows"), [json!({"accountId":"bank","rows":[{
			"date":TRANSACTION_DATE,"amountMinor":-700,
			"description":"Station","payeeName":"Station","externalId":"FX-9"
		}]})]);
		// Done lands on the register, where the row is.
		tap(&mut tester, "Done");
		assert_eq!(nav.current(), Route::Accounts(path()));
	}).await;
}

#[tokio::test(flavor = "current_thread")]
async fn closing_the_door_leaves_no_trace_of_the_file() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (nav, mut tester) = mount(path(), session.clone(), 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			intake::arrive(
				&session,
				&nav,
				dropped_csv("Everyday.csv", DROPPED),
				0,
				None,
			);
			appeared(&mut tester, &button("Review and add to Everyday")).await;
			tap(&mut tester, "Close");
			tester.pump();
			assert!(tester.query(&Finder::test_id("intake")).unwrap().is_none());
			assert!(session.door().offer().is_none());
			assert_eq!(nav.current(), Route::Accounts(path()));
			tap(&mut tester, "Import");
			appeared(&mut tester, &Finder::label("Paste CSV")).await;
			assert_eq!(
				tester
					.find(&Finder::label("Paste CSV"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("")
			);
			assert!(requests_for(&requests, "/transaction/importRows").is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_open_import_takes_a_dropped_csv_straight_to_its_review() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _) = fixture(false).await;
			let (nav, mut tester) = mount(path(), session.clone(), 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Import");
			appeared(&mut tester, &Finder::label("Paste CSV")).await;
			// While files are held over the window, the overlay says where they go.
			session.door().set_drag(intake::Drag::Over);
			tester.pump();
			let overlays = tester.find_all(&Finder::text("Drop to import into Everyday"));
			// Web also draws the overlay inside the top-layer import sheet.
			assert_eq!(overlays.len(), if cfg!(feature = "web") { 2 } else { 1 });
			intake::arrive(
				&session,
				&nav,
				dropped_csv("Everyday.csv", DROPPED),
				0,
				None,
			);
			appeared(&mut tester, &button("Import 1")).await;
			assert!(
				tester
					.query(&Finder::test_id(intake::OVERLAY))
					.unwrap()
					.is_none()
			);
			assert!(session.door().offer().is_none(), "no door over the import");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn with_no_register_open_the_door_asks_which_account_or_a_new_one() {
	tokio::task::LocalSet::new().run_until(async {
		let (session, _) = fixture(false).await;
		session.remember_entities([serde_json::from_value(entity("budget", "Household")).unwrap()]);
		let (nav, mut tester) = mount(Accounts::new("budget"), session.clone(), 390.0, 844.0);
		appeared(&mut tester, &Finder::text("Everyday")).await;
		session.door().set_drag(intake::Drag::Over);
		appeared(&mut tester, &Finder::test_id(intake::OVERLAY)).await;
		assert!(tester.query(&Finder::text("Drop to add it to Household")).unwrap().is_some(), "{}", tester.describe());
		intake::arrive(&session, &nav, dropped_csv("Everyday.csv", DROPPED), 0, None);
		appeared(&mut tester, &Finder::aria_role(Role::Radio, "A new account")).await;
		// The primary waits for a choice, and says why.
		crate::components::calm::assert_disabled_controls_say_why(&tester);
		tester.tap(&Finder::aria_role(Role::Radio, "A new account")).unwrap();
		appeared(&mut tester, &button("Review and add to a new account")).await;
		tap(&mut tester, "Choose another account");
		tester.tap(&Finder::aria_role(Role::Radio, "Dollars")).unwrap();
		tap(&mut tester, "Review and add to Dollars");
		appeared(&mut tester, &button("Import 1")).await;
		assert!(matches!(nav.current(), Route::Accounts(route) if route.initial_account_id.as_deref() == Some("usd") && route.sheet.as_deref() == Some("import")));
	}).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_account_for_a_dropped_csv_is_cancelled_without_a_trace() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _) = fixture(false).await;
			let (nav, mut tester) = mount(Accounts::new("budget"), session.clone(), 390.0, 844.0);
			appeared(&mut tester, &Finder::text("Everyday")).await;
			intake::arrive(
				&session,
				&nav,
				dropped_csv("Everyday.csv", DROPPED),
				0,
				None,
			);
			appeared(
				&mut tester,
				&Finder::aria_role(Role::Radio, "A new account"),
			)
			.await;
			tester
				.tap(&Finder::aria_role(Role::Radio, "A new account"))
				.unwrap();
			tap(&mut tester, "Review and add to a new account");
			assert_eq!(
				nav.current(),
				Route::Accounts(Accounts::new("budget").with_sheet("new-account"))
			);
			nav.back();
			tester.pump();
			// Closing the account sheet from its own control drops the CSV too.
			intake::arrive(
				&session,
				&nav,
				dropped_csv("Everyday.csv", DROPPED),
				0,
				None,
			);
			appeared(
				&mut tester,
				&Finder::aria_role(Role::Radio, "A new account"),
			)
			.await;
			tester
				.tap(&Finder::aria_role(Role::Radio, "A new account"))
				.unwrap();
			tap(&mut tester, "Review and add to a new account");
			appeared(&mut tester, &Finder::test_id("register-account-sheet")).await;
			tap(&mut tester, "Close account settings");
			tester.pump();
			assert!(
				!matches!(nav.current(), Route::Accounts(route) if route.sheet.is_some()),
				"{:?}",
				nav.current()
			);
			nav.navigate(Accounts::for_account("budget", Some("bank".into())).with_sheet("import"));
			appeared(&mut tester, &Finder::label("Paste CSV")).await;
			assert_eq!(
				tester
					.find(&Finder::label("Paste CSV"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("")
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_receipt_in_a_personal_budget_is_added_by_hand() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			session.remember_entities([
				serde_json::from_value(entity("budget", "Household")).unwrap()
			]);
			let (nav, mut tester) = mount(path(), session.clone(), 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF synthetic".to_vec();
			intake::arrive(
				&session,
				&nav,
				crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
					name: "lunch.jpg".into(),
					mime: Some("image/jpeg".into()),
					size: jpeg.len() as u64,
					bytes: Some(Arc::new(jpeg)),
					staged: None,
					receipt_qr_codes: Default::default(),
				}),
				0,
				None,
			);
			appeared(
				&mut tester,
				&Finder::text("Keep this original in your budget’s Documents."),
			)
			.await;
			tap(&mut tester, "Add it by hand");
			assert_eq!(nav.current(), Route::Accounts(path().with_sheet("add")));
			assert!(session.door().offer().is_none());
			assert!(requests_for(&requests, "/receipt/beginInboxUpload").is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn files_that_cannot_be_read_stay_out_of_the_budget() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (nav, mut tester) = mount(path(), session.clone(), 390.0, 844.0);
			appeared(&mut tester, &Finder::text("Everyday")).await;
			intake::arrive(
				&session,
				&nav,
				crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
					name: "Statement March.pdf".into(),
					mime: Some("application/pdf".into()),
					size: 18,
					bytes: Some(Arc::new(b"%PDF-1.7\nsynthetic".to_vec())),
					staged: None,
					receipt_qr_codes: Default::default(),
				}),
				0,
				None,
			);
			// The device cannot read a statement PDF; the model may, and only
			// when the person asks.
			appeared(
				&mut tester,
				&Finder::text(
					"This looks like a bank statement. OpenBudget can read it with AI, or you can \
					 export a CSV from your bank.",
				),
			)
			.await;
			assert!(
				tester
					.query(&button("Choose another file"))
					.unwrap()
					.is_some()
			);
			tester.get(&button("Read it with AI")).unwrap();
			intake::arrive(
				&session,
				&nav,
				crate::services::intake::Incoming::Text("Lunch with Sam, about £12".into()),
				0,
				None,
			);
			appeared(
				&mut tester,
				&Finder::text(
					"That text isn't a bank CSV or a wallet address. OpenBudget can read it with AI \
					 and show you what it finds.",
				),
			)
			.await;
			tester.get(&button("Read it with AI")).unwrap();
			for write in [
				"/transaction/importRows",
				"/transaction/create",
				"/transaction/update",
			] {
				assert!(requests_for(&requests, write).is_empty(), "{write}");
			}
			assert_eq!(nav.current(), Route::Accounts(path()));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_desktop_overview_draws_net_worth_from_the_first_month_with_money() {
	tokio::task::LocalSet::new()
		.run_until(async {
			super::READS_NET_WORTH.set(true);
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(Accounts::new("budget"), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("accounts-net-worth")).await;
			super::READS_NET_WORTH.set(false);
			// The empty month before any money is left out of the line.
			tester.get_by_text("Net worth since Jan").unwrap();
			tester
				.get_by_text("Net worth was £1,000.00 at the end of Jan and is £1,300.00 today, up £300.00 since then.")
				.unwrap();
			let read = requests_for(&requests, "/report/netWorthHistory");
			assert_eq!(read.len(), 1);
			assert_eq!(read[0]["granularity"], json!("month"));
			assert_eq!(read[0]["entityIds"], json!(["budget"]));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_phone_overview_pictures_the_money_too() {
	tokio::task::LocalSet::new()
		.run_until(async {
			super::READS_NET_WORTH.set(true);
			let (session, _) = fixture(false).await;
			let (_, mut tester) = mount(Accounts::new("budget"), session, 390.0, 844.0);
			appeared(&mut tester, &Finder::test_id("accounts-net-worth")).await;
			super::READS_NET_WORTH.set(false);
			// The phone draws the same line as a desk, under the accounts.
			tester.get_by_text("Net worth since Jan").unwrap();
		})
		.await;
}

/// Larger text wraps or takes another line in the list of accounts.
#[tokio::test(flavor = "current_thread")]
async fn the_accounts_hold_larger_text() {
	tokio::task::LocalSet::new()
		.run_until(async {
			ALL_IN_POUNDS.set(true);
			let (session, _) = fixture(false).await;
			let (_, mut tester) = mount(Accounts::new("budget"), session, 390.0, 844.0);
			appeared(&mut tester, &Finder::test_id("accounts-total")).await;
			crate::test_api::assert_words_fit(&mut tester, "Accounts");
		})
		.await;
}

/// A transaction's details and an account's header list the kept documents
/// linked to them, each with a named way to open its original; an account
/// whose list cannot be read says so beside a retry and keeps the register.
#[tokio::test(flavor = "current_thread")]
async fn linked_documents_show_on_the_transaction_and_the_account() {
	let document = |id: &str, name: &str| {
		json!({"id":id,"fileName":name,"mimeType":"application/pdf","sizeBytes":4096,
			"keptAt":"2026-12-06T09:00:00.000Z","title":null,"pageCount":2,"linkCount":1})
	};
	for (width, height) in [(390.0, 2200.0), (1440.0, 900.0)] {
		tokio::task::LocalSet::new()
			.run_until(async {
				LINKED.with_borrow_mut(|linked| {
					linked.clear();
					linked.insert(
						"/document/listForTransaction".into(),
						json!([document("receipt", "Corner Fresh.pdf")]),
					);
				});
				let (session, requests) = fixture(false).await;
				let (_, mut tester) = mount(path(), session, width, height);
				let selection = Finder::test_id("register-row-first");
				appeared(&mut tester, &selection).await;
				// Nothing is linked to the account, so its header adds nothing.
				assert!(tester.query(&Finder::test_id("linked-documents")).unwrap().is_none());
				tester.tap(&selection).unwrap();
				let open = Finder::aria_role(Role::Button, "Open Corner Fresh.pdf");
				appeared(&mut tester, &open).await;
				assert!(tester.query(&Finder::text("6 Dec 2026 · 2 pages")).unwrap().is_some());
				assert_eq!(
					requests_for(&requests, "/document/listForTransaction"),
					[json!({"entityId":"budget","transactionId":"first"})]
				);
				assert_eq!(
					requests_for(&requests, "/document/listForAccount"),
					[json!({"entityId":"budget","accountId":"bank"})]
				);
			})
			.await;
	}

	tokio::task::LocalSet::new()
		.run_until(async {
			LINKED.with_borrow_mut(|linked| {
				linked.clear();
				linked.insert(
					"/document/listForAccount".into(),
					json!([document("statement", "Loan agreement.pdf")]),
				);
			});
			let (session, _) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::aria_role(Role::Button, "Open Loan agreement.pdf")).await;
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
		})
		.await;

	tokio::task::LocalSet::new()
		.run_until(async {
			LINKED.with_borrow_mut(|linked| {
				linked.clear();
				// Not a list: the read fails on its own.
				linked.insert("/document/listForAccount".into(), json!({"broken":true}));
			});
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(
				&mut tester,
				&Finder::text("Could not load the documents attached to this account."),
			)
			.await;
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			LINKED.with_borrow_mut(|linked| {
				linked.insert(
					"/document/listForAccount".into(),
					json!([document("statement", "Loan agreement.pdf")]),
				);
			});
			tap(&mut tester, "Retry");
			appeared(&mut tester, &Finder::aria_role(Role::Button, "Open Loan agreement.pdf")).await;
			assert_eq!(requests_for(&requests, "/document/listForAccount").len(), 2);
		})
		.await;
	LINKED.with_borrow_mut(std::collections::HashMap::clear);
}
