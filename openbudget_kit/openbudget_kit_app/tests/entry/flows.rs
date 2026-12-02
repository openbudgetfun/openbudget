use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::time::Duration;

use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Environment;
use reactive_graph::owner::Owner;
use serde_json::Value;
use serde_json::json;

use crate::routes::Budgets;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Route;
use crate::services::session;

fn credentials() -> Value {
	json!({"authStrategy":"jwt", "token":"fixture-token", "authUserId":"user", "scopeNames":[]})
}

fn entity(id: &str, name: &str) -> Value {
	json!({
		"id": id, "name": name, "ownerId":"user", "kind":"individual",
		"countryCode":"GB", "baseCurrencyCode":"GBP", "timeZone":"Europe/London",
		"accountingMode":"envelope", "fiscalYearEndMonth":12, "fiscalYearEndDay":31,
		"includeInNetWorth":true, "sortOrder":0, "createdAt":"now", "updatedAt":"now"
	})
}

fn company(id: &str, name: &str) -> Value {
	let mut company = entity(id, name);
	company["kind"] = json!("company");
	company["accountingMode"] = json!("ledger");
	company
}

/// A loopback fixture that checks what the route actually submits.
fn fixture(
	exchanges: Vec<(&'static str, Value, &'static str, Value)>,
) -> (session::Session, std::thread::JoinHandle<()>) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let url = format!("http://{}/api", listener.local_addr().unwrap());
	let session = session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
	let server = std::thread::spawn(move || {
		for (path, expected, status, response) in exchanges {
			let (mut socket, _) = listener.accept().unwrap();
			socket
				.set_read_timeout(Some(Duration::from_secs(5)))
				.unwrap();
			let mut reader = BufReader::new(&socket);
			let mut request = String::new();
			reader.read_line(&mut request).unwrap();
			assert_eq!(request.trim_end(), format!("POST /api/{path} HTTP/1.1"));

			let mut length = 0;
			loop {
				let mut header = String::new();
				assert!(reader.read_line(&mut header).unwrap() > 0);
				if header == "\r\n" {
					break;
				}
				if let Some((name, value)) = header.split_once(':')
					&& name.eq_ignore_ascii_case("content-length")
				{
					length = value.trim().parse().unwrap();
				}
			}
			let mut body = vec![0; length];
			reader.read_exact(&mut body).unwrap();
			assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);

			let response = response.to_string();
			write!(
				socket,
				"HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
				response.len()
			)
			.unwrap();
		}
	});
	(session, server)
}

fn mount(navigation: Navigation, session: session::Session) -> WidgetTester {
	let owner = Owner::new();
	let screen = owner.with(ScreenState::new);
	WidgetTester::new(
		move || {
			owner.with(|| {
				screen.provide();
				session::install(Ok(session.clone()));
				screen.build(|| crate::navigation::render(&navigation))
			})
		},
		390.0,
		844.0,
	)
	.unwrap()
}

fn button(name: &str) -> Finder {
	Finder::aria_role(Role::Button, name)
}

fn assert_pending(tester: &mut WidgetTester, name: &str) {
	let pending = button(name);
	tester.get(&pending).unwrap();
	assert!(tester.tap(&pending).is_err(), "{name} must be disabled");
}

/// Gives the loopback response time to settle, then checks the committed frame.
async fn wait_for(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(Duration::from_secs(5), async {
		while tester.query(finder).unwrap().is_none() {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} did not appear\n{}", tester.describe()));
}

#[tokio::test(flavor = "current_thread")]
async fn login_reports_failure_and_accepts_retry() {
	let details = json!({"email":"kit@example.test", "password":"fixture-password"});
	let (session, server) = fixture(vec![
		(
			"emailIdp/login",
			details.clone(),
			"400 Bad Request",
			Value::Null,
		),
		("emailIdp/login", details, "200 OK", credentials()),
		(
			"entity/list",
			json!({"includeArchived":null}),
			"200 OK",
			json!([]),
		),
	]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(Navigation::new(Route::Login), session);
			tester
				.enter_text(&Finder::label("Email"), "kit@example.test")
				.unwrap();
			tester
				.enter_text(&Finder::label("Password"), "fixture-password")
				.unwrap();
			tester.tap(&button("Sign in")).unwrap();
			assert_pending(&mut tester, "Signing in…");
			wait_for(
				&mut tester,
				&Finder::text("Could not sign in. Check your details and try again."),
			)
			.await;
			tester.tap(&button("Sign in")).unwrap();
			wait_for(
				&mut tester,
				&Finder::text("You don’t have a personal budget yet."),
			)
			.await;
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn enter_in_the_password_field_signs_in() {
	let (session, server) = fixture(vec![
		login_request(),
		(
			"entity/list",
			json!({"includeArchived":null}),
			"200 OK",
			json!([]),
		),
	]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(Navigation::new(Route::Login), session);
			tester
				.enter_text(&Finder::label("Email"), "kit@example.test")
				.unwrap();
			tester
				.enter_text(&Finder::label("Password"), "fixture-password")
				.unwrap();
			assert_eq!(
				crate::components::calm_forms::press_enter_in(&mut tester, "Password"),
				leptoskit::native::EventOutcome::Handled
			);
			assert_pending(&mut tester, "Signing in…");
			wait_for(
				&mut tester,
				&Finder::text("You don’t have a personal budget yet."),
			)
			.await;
		})
		.await;
	server.join().unwrap();
}

fn ok(
	path: &'static str,
	request: Value,
	response: Value,
) -> (&'static str, Value, &'static str, Value) {
	(path, request, "200 OK", response)
}

fn today() -> NaiveDate {
	crate::services::entity_today("Europe/London").unwrap()
}

fn month_key() -> i32 {
	let today = today();
	today.year() * 100 + today.month() as i32
}

fn wire_date() -> String {
	format!("{}T00:00:00.000Z", today())
}

fn summary(budget: &Value) -> Value {
	json!([{ "entity": budget, "month": month_key() }])
}

fn month(id: &str, available: Option<i64>, uncategorized: i64) -> Value {
	let rows: Vec<_> = available
		.into_iter()
		.map(|balance| {
			json!({
				"envelope": {
					"id": "groceries", "name": "Groceries", "entityId": id, "categoryId": "daily",
					"sortOrder": 0, "isHidden": false, "createdAt": "now", "updatedAt": "now"
				},
				"carryoverMinor": 0, "allocatedMinor": 6000, "activityMinor": balance - 6000,
				"availableMinor": balance, "goalUnderfundedMinor": 0
			})
		})
		.collect();
	json!({
		"entityId": id, "month": month_key(), "currencyCode": "GBP",
		"summary": {
			"month": month_key(), "incomeMinor": 0, "uncategorizedMinor": uncategorized,
			"fxDifferenceMinor": 0, "allocatedMinor": 0, "activityMinor": 0, "overspentLastMonthMinor": 0,
			"assignedInFutureMinor": 0, "readyToAssignMinor": 0, "availableMinor": 0
		},
		"categories": [{
			"id": "daily", "entityId": id, "name": "Everyday", "sortOrder": 0, "isHidden": false,
			"createdAt": "now", "updatedAt": "now"
		}],
		"envelopes": rows
	})
}

fn month_request(id: &str, response: Value) -> (&'static str, Value, &'static str, Value) {
	ok(
		"budget/getMonth",
		json!({"entityId": id, "month": month_key()}),
		response,
	)
}

fn detail_requests(
	company: &Value,
	status: &str,
) -> Vec<(&'static str, Value, &'static str, Value)> {
	vec![
		ok(
			"ledger/listJournals",
			json!({"entityId":"company","limit":100,"cursor":null}),
			json!([{"id":"entry","entityId":"company","date":wire_date(),"reference":"", "status":status,"source":"manual"}]),
		),
		ok(
			"ledger/listAccounts",
			json!({"entityId":"company","includeArchived":true}),
			json!([]),
		),
		ok(
			"ledger/getLockDate",
			json!({"entityId":"company"}),
			Value::Null,
		),
		ok(
			"entity/list",
			json!({"includeArchived":true}),
			json!([company]),
		),
		ok(
			"ledger/listJournalLines",
			json!({"journalId":"entry"}),
			json!([]),
		),
		ok(
			"receipt/listForJournal",
			json!({"entityId":"company","journalId":"entry"}),
			json!([{"id":"receipt","fileName":"fixture.pdf","mimeType":"application/pdf","sizeBytes":1}]),
		),
	]
}

#[tokio::test]
async fn resting_routes_keep_actions_quiet() {
	use leptoskit::native::NativeKind;

	let company = company("company", "Studio");
	let as_of = wire_date();
	let cases = [
		(
			"/budgets",
			"Household",
			None,
			vec![ok(
				"entity/list",
				json!({"includeArchived":null}),
				json!([entity("home", "Household")]),
			)],
		),
		(
			"/budgets/company/plan",
			"Groceries",
			None,
			vec![
				ok("entity/listSummaries", json!({}), summary(&company)),
				month_request("company", month("company", Some(5000), 0)),
			],
		),
		(
			"/budgets/company/more",
			"Books",
			None,
			vec![ok(
				"entity/get",
				json!({"entityId":"company"}),
				company.clone(),
			)],
		),
		(
			"/budgets/company/tax",
			"Studio · GB",
			Some("‹ More"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok("tax/getProfile", json!({"entityId":"company"}), Value::Null),
			],
		),
		(
			"/budgets/company/import",
			"There are no open transaction accounts for this entity.",
			Some("Back to accounts"),
			vec![ok("account/list", json!({"entityId":"company"}), json!([]))],
		),
		(
			"/budgets/company/transfer",
			"You need two eligible accounts, including one from this entity.",
			Some("Back to accounts"),
			vec![
				ok(
					"entity/list",
					json!({"includeArchived":false}),
					json!([company.clone()]),
				),
				ok("account/listAll", json!({}), json!([])),
			],
		),
		(
			"/budgets/company/assistant",
			"Fixture conversation",
			Some("‹ More"),
			vec![
				ok(
					"entity/list",
					json!({"includeArchived":null}),
					json!([company.clone()]),
				),
				ok(
					"agent/listConversations",
					json!({"entityId":"company"}),
					json!([{"id":"conversation", "entityId":"company", "title":"Fixture conversation"}]),
				),
			],
		),
		(
			"/budgets/company/accounts",
			"Everyday card",
			None,
			vec![ok(
				"account/list",
				json!({"entityId":"company"}),
				json!([account("bank", "company", "Everyday card", "GBP")]),
			)],
		),
		(
			"/budgets/company/accounts",
			"No transactions yet",
			None,
			vec![
				ok(
					"account/list",
					json!({"entityId":"company"}),
					json!([account("bank", "company", "Everyday card", "GBP")]),
				),
				ok(
					"transaction/list",
					json!({"query":{"__className__":"TransactionQuery","entityId":"company","accountId":"bank","uncategorizedOnly":false,"limit":50}}),
					json!({"items":[],"nextCursor":null}),
				),
			],
		),
		(
			"/budgets/company/spending",
			"Add a spending account",
			Some("‹ Plan"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				month_request("company", month("company", None, 0)),
				ok("account/list", json!({"entityId":"company"}), json!([])),
			],
		),
		(
			"/budgets/company/more/recurring",
			"No recurring transactions yet",
			Some("‹ More"),
			vec![
				ok(
					"recurringTransaction/list",
					json!({"entityId":"company"}),
					json!([]),
				),
				ok(
					"recurringTransaction/countDue",
					json!({"entityId":"company"}),
					json!(0),
				),
				ok("account/list", json!({"entityId":"company"}), json!([])),
			],
		),
		(
			"/budgets/company/more/recurring/calendar",
			"Select a day to see its projections.",
			Some("Back to recurring transactions"),
			vec![
				ok("entity/listSummaries", json!({}), summary(&company)),
				ok(
					"recurringTransaction/list",
					json!({"entityId":"company"}),
					json!([]),
				),
				ok("account/list", json!({"entityId":"company"}), json!([])),
			],
		),
		(
			"/budgets/company/tax/profile",
			"United Kingdom",
			Some("‹ Taxes"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok("tax/getProfile", json!({"entityId":"company"}), Value::Null),
			],
		),
		(
			"/budgets/company/books",
			"No posted balances for this period.",
			Some("‹ More"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok(
					"ledger/listAccounts",
					json!({"entityId":"company", "includeArchived":false}),
					json!([]),
				),
				ok(
					"ledger/trialBalance",
					json!({"entityId":"company", "asOf":as_of}),
					json!({
						"entityId":"company", "currencyCode":"GBP", "asOf":as_of,
						"rows":[], "totalDebitMinor":0, "totalCreditMinor":0
					}),
				),
			],
		),
		(
			"/budgets/company/books/journals",
			"No book entries yet.",
			Some("‹ Books"),
			vec![ok(
				"ledger/listJournals",
				json!({"entityId":"company","limit":100,"cursor":null}),
				json!([]),
			)],
		),
		(
			"/budgets/company/books/journals/new",
			"Start with a receipt.",
			Some("‹ Book entries"),
			vec![],
		),
		(
			"/budgets/company/books/journals/new/bank",
			"Add a checking, savings or credit card account before importing bank transactions.",
			Some("‹ Add entry"),
			vec![ok("account/list", json!({"entityId":"company"}), json!([]))],
		),
		(
			"/budgets/company/books/journals/new/manual",
			"There are no active accounts that accept manual entries.",
			Some("‹ Add entry"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok(
					"ledger/getLockDate",
					json!({"entityId":"company"}),
					Value::Null,
				),
				ok(
					"ledger/listAccounts",
					json!({"entityId":"company","includeArchived":true}),
					json!([]),
				),
			],
		),
		(
			"/budgets/company/books/journals/new/receipt",
			"Choose a JPEG, PNG or PDF up to 4 MB.",
			Some("‹ Add entry"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok(
					"ledger/listAccounts",
					json!({"entityId":"company","includeArchived":false}),
					json!([]),
				),
			],
		),
		(
			"/budgets/company/books/journals/entry",
			"fixture.pdf",
			Some("‹ Book entries"),
			detail_requests(&company, "draft"),
		),
		(
			"/budgets/company/books/journals/entry",
			"fixture.pdf",
			Some("‹ Book entries"),
			detail_requests(&company, "posted"),
		),
	];
	tokio::task::LocalSet::new()
		.run_until(async {
			for (path, loaded, back, exchanges) in cases {
				let (session, server) = fixture(exchanges);
				session.sign_in(serde_json::from_value(credentials()).unwrap());
				let navigation = Navigation::new(Route::parse(path).unwrap());
				let mut tester = mount(navigation, session);
				if loaded == "No transactions yet" {
					wait_for(&mut tester, &button("Everyday card")).await;
					tester.tap(&button("Everyday card")).unwrap();
				}
				wait_for(&mut tester, &Finder::text(loaded)).await;
				for width in [390.0, 700.0, 1440.0] {
					tester.resize(width, 844.0).unwrap();
					let surface = tester.surface();
					let mut root = surface.root().unwrap();
					if path.starts_with("/budgets/") {
						let shell = surface.children(root)[0];
						let row = surface.children(shell)[1];
						root = *surface
							.children(row)
							.iter()
							.find(|&&id| surface.props(id).test_id() == Some("budget-main"))
							.expect("the budget's main region");
					}
					let mut pending = vec![root];
					let mut buttons = Vec::new();
					while let Some(id) = pending.pop() {
						let kind = surface.kind(id);
						let props = surface.props(id);
						if surface
							.frame(id)
							.is_some_and(|frame| frame.width > 0.0 && frame.height > 0.0)
							&& props.aria().effective_role(kind) == Some(Role::Button)
						{
							let name = props.accessible_name().unwrap_or_default().to_owned();
							assert!(
								!["retry", "refresh", "reload"]
									.iter()
									.any(|word| name.to_lowercase().contains(word)),
								"{path}: {name}"
							);
							let mut descendants = surface.children(id).to_vec();
							let mut framed = false;
							let mut filled = false;
							while let Some(child) = descendants.pop() {
								if surface.kind(child) == NativeKind::Vector {
									framed = true;
									filled |= surface.props(child).drawing.as_ref().is_some_and(
										|drawing| {
											drawing
												.paths()
												.iter()
												.any(|path| path.fill_color().is_some())
										},
									);
								}
								descendants.extend_from_slice(surface.children(child));
							}
							buttons.push((name, framed, filled));
						}
						pending.extend(surface.children(id).iter().rev().copied());
					}
					let expected_back = back.filter(|label| *label != "‹ More" || width < 600.0);
					if let Some(expected) = expected_back {
						assert_eq!(
							buttons.first().map(|button| button.0.as_str()),
							Some(expected),
							"{path} at {width}"
						);
					} else {
						assert!(
							tester.query(&button("‹ More")).unwrap().is_none()
								&& tester.query(&button("‹ Budget")).unwrap().is_none(),
							"{path} at {width}"
						);
					}
					if path.ends_with("/plan") {
						assert!(
							buttons.iter().any(|(name, framed, filled)| {
								name == "Add spending" && *framed && *filled
							}),
							"{path}: {buttons:?}"
						);
						assert!(
							buttons.iter().any(|(name, framed, filled)| {
								name == "Move money" && *framed && !*filled
							}),
							"{path}: {buttons:?}"
						);
					}
					assert!(
						buttons
							.iter()
							.filter(|(_, framed, filled)| *framed && *filled)
							.count()
							<= 1,
						"{path}: {buttons:?}"
					);
					assert!(
						buttons
							.iter()
							.filter(|(_, framed, filled)| *framed && !*filled)
							.count()
							<= 2,
						"{path}: {buttons:?}"
					);
				}
				server.join().unwrap();
			}
		})
		.await;
}

fn account(id: &str, entity_id: &str, name: &str, code: &str) -> Value {
	json!({
		"id": id, "entityId": entity_id, "name": name, "kind": "checking",
		"currencyCode": code, "balanceSource": "transactions", "balanceMinor": 10000, "onBudget": true
	})
}

fn posted(account_id: &str, name: &str, code: &str, amount: i64, description: &str) -> Value {
	json!({
		"transaction": {
			"id":"purchase", "accountId":account_id, "date":wire_date(),
			"amountMinor":amount, "description":description
		},
		"accountCurrencyCode":code, "accountName":name
	})
}

fn transaction_request(account: &str, amount: i64, description: &str, lines: Value) -> Value {
	json!({"input": {
		"__className__": "TransactionInput", "accountId": account, "date": wire_date(),
		"amountMinor": amount, "description": description, "status": "uncleared", "lines": lines
	}})
}

fn duplicates(account: &str, amount: i64) -> (&'static str, Value, &'static str, Value) {
	ok(
		"transaction/findDuplicates",
		json!({
			"accountId": account, "date": wire_date(), "amountMinor": amount
		}),
		json!([]),
	)
}

fn login_request() -> (&'static str, Value, &'static str, Value) {
	ok(
		"emailIdp/login",
		json!({"email":"kit@example.test", "password":"fixture-password"}),
		credentials(),
	)
}

fn log_in(tester: &mut WidgetTester) {
	tester
		.enter_text(&Finder::label("Email"), "kit@example.test")
		.unwrap();
	tester
		.enter_text(&Finder::label("Password"), "fixture-password")
		.unwrap();
	tester.tap(&button("Sign in")).unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn fresh_company_book_links_resume_only_for_the_authorized_entity() {
	const DETAIL: &str = "/budgets/studio/books/journals/draft-1";
	const BANK: &str = "/budgets/studio/books/journals/new/bank";
	const MANUAL: &str = "/budgets/studio/books/journals/new/manual";

	for (path, entity_response, expected_request, destination, message) in [
		(
			DETAIL,
			company("studio", "Studio"),
			(
				"ledger/listJournals",
				json!({"entityId":"studio","limit":100,"cursor":null}),
			),
			DETAIL,
			"Journal not found in this entity.",
		),
		(
			BANK,
			company("studio", "Studio"),
			("account/list", json!({"entityId":"studio"})),
			BANK,
			"Add a checking, savings or credit card account before importing bank transactions.",
		),
		(
			DETAIL,
			entity("household", "Household"),
			("entity/list", json!({"includeArchived":null})),
			"/",
			"You don’t have a personal budget yet.",
		),
		(
			MANUAL,
			entity("household", "Household"),
			("entity/list", json!({"includeArchived":null})),
			"/",
			"You don’t have a personal budget yet.",
		),
	] {
		let (session, server) = fixture(vec![
			login_request(),
			(
				"entity/get",
				json!({"entityId":"studio"}),
				"200 OK",
				entity_response,
			),
			(expected_request.0, expected_request.1, "200 OK", json!([])),
		]);
		let navigation = Navigation::new(Route::parse(path).unwrap());

		tokio::task::LocalSet::new()
			.run_until(async {
				let mut tester = mount(navigation.clone(), session);
				tester.get_by_role(Role::Heading, "Sign in").unwrap();
				assert_eq!(navigation.current().href().as_str(), path);
				log_in(&mut tester);
				wait_for(&mut tester, &Finder::text(message)).await;
				assert_eq!(navigation.current().href().as_str(), destination);
				assert!(!navigation.back());

				if path == BANK {
					tester.tap(&button("‹ Add entry")).unwrap();
					assert_eq!(
						navigation.current().href().as_str(),
						"/budgets/studio/books/journals/new"
					);
					assert!(!navigation.back());
				}
			})
			.await;
		server.join().unwrap();
	}
}

#[tokio::test(flavor = "current_thread")]
async fn first_budget_can_record_spending_without_bookkeeping() {
	let home = entity("home", "My personal budget");
	let bank = account("bank", "home", "Everyday card", "GBP");
	let (session, server) = fixture(vec![
		login_request(),
		ok("entity/list", json!({"includeArchived":null}), json!([])),
		ok(
			"entity/create",
			json!({"name":"My personal budget", "kind":"individual", "countryCode":"GB", "baseCurrencyCode":"GBP", "timeZone":"Europe/London", "fiscalYearEndMonth":null, "fiscalYearEndDay":null, "linkedPersonalEntityId":null}),
			home.clone(),
		),
		ok("entity/listSummaries", json!({}), summary(&home)),
		month_request("home", month("home", None, 0)),
		ok("entity/get", json!({"entityId":"home"}), home.clone()),
		month_request("home", month("home", None, 0)),
		ok("account/list", json!({"entityId":"home"}), json!([])),
		ok(
			"account/create",
			json!({
				"entityId":"home", "name":"Everyday card", "kind":"checking", "currencyCode":"GBP",
				"balanceSource":"transactions", "onBudget":true, "openingBalanceMinor":null,
				"openingDate":null, "institutionId":null, "note":null
			}),
			bank,
		),
		duplicates("bank", -120),
		ok(
			"transaction/create",
			transaction_request("bank", -120, "Spending", json!([])),
			posted("bank", "Everyday card", "GBP", -120, "Spending"),
		),
		ok("entity/listSummaries", json!({}), summary(&home)),
		month_request("home", month("home", None, -120)),
	]);

	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(Navigation::new(Route::Login), session);
			log_in(&mut tester);
			wait_for(&mut tester, &button("Create a personal budget")).await;
			tester.tap(&button("Create a personal budget")).unwrap();
			assert!(tester.find_all(&Finder::label("Country code")).is_empty());
			assert!(tester.find_all(&Finder::label("Time zone")).is_empty());
			tester.tap(&button("Create budget")).unwrap();
			tester.get_by_text("Enter a name for your budget.").unwrap();
			tester
				.enter_text(&Finder::label("Budget name"), "My personal budget")
				.unwrap();
			tester.tap(&button("Create budget")).unwrap();
			assert_pending(&mut tester, "Creating…");
			wait_for(&mut tester, &Finder::text("No categories yet.")).await;
			tester.tap(&button("Add spending")).unwrap();
			wait_for(&mut tester, &Finder::label("Account name")).await;
			tester
				.enter_text(&Finder::label("Account name"), "Everyday card")
				.unwrap();
			tester.tap(&button("Add account")).unwrap();
			wait_for(&mut tester, &Finder::label("Amount (GBP)")).await;
			tester
				.enter_text(&Finder::label("Amount (GBP)"), "1.20")
				.unwrap();
			tester.tap(&button("Save spending")).unwrap();
			wait_for(
				&mut tester,
				&Finder::text("Spending without a category: -£1.20"),
			)
			.await;
		})
		.await;

	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn mixed_budgets_keep_their_names_and_record_exact_yen_spending() {
	let home = entity("home", "Household budget");
	let other = entity("other", "Personal budget");
	let company = company("company", "Studio Ltd");
	let mixed = json!([home, other, company]);
	let list = json!({"includeArchived":null});
	let accounts = json!([
		account("bank", "home", "Everyday card", "GBP"),
		account("travel", "home", "Travel card", "JPY"),
		account("other", "another-budget", "Unrelated", "JPY")
	]);
	let before = month("home", Some(5000), 0);
	let after = month("home", Some(4380), 0);
	let trial_day = wire_date();
	let today = today();
	let recent = today.with_day(1).unwrap().pred_opt().unwrap();
	let older = recent.with_day(1).unwrap().pred_opt().unwrap();
	let older_wire = format!("{older}T00:00:00.000Z");
	let mut duplicate_check = duplicates("travel", -1200);
	duplicate_check.1["date"] = json!(older_wire);
	let mut purchase = transaction_request(
		"travel",
		-1200,
		"Market",
		json!([{"__className__":"TransactionLineInput", "amountMinor":-1200, "envelopeId":"groceries"}]),
	);
	purchase["input"]["date"] = json!(older_wire);
	let mut posted_purchase = posted("travel", "Travel card", "JPY", -1200, "Market");
	posted_purchase["transaction"]["date"] = json!(older_wire);
	let (session, server) = fixture(vec![
		login_request(),
		ok("entity/list", list.clone(), mixed.clone()),
		ok("entity/listSummaries", json!({}), summary(&home)),
		month_request("home", before.clone()),
		ok("entity/get", json!({"entityId":"home"}), home.clone()),
		month_request("home", before),
		ok("account/list", json!({"entityId":"home"}), accounts),
		duplicate_check,
		ok("transaction/create", purchase, posted_purchase),
		ok("entity/listSummaries", json!({}), summary(&home)),
		month_request("home", after),
		ok("entity/get", json!({"entityId":"home"}), home),
		ok("entity/list", list.clone(), mixed),
		ok("entity/listSummaries", json!({}), summary(&company)),
		month_request("company", month("company", None, 0)),
		ok("entity/get", json!({"entityId":"company"}), company.clone()),
		ok("entity/get", json!({"entityId":"company"}), company.clone()),
		ok(
			"ledger/listAccounts",
			json!({"entityId":"company", "includeArchived":false}),
			json!([]),
		),
		ok(
			"ledger/trialBalance",
			json!({"entityId":"company", "asOf":trial_day}),
			json!({
				"entityId":"company", "currencyCode":"GBP", "asOf":trial_day,
				"rows":[], "totalDebitMinor":0, "totalCreditMinor":0
			}),
		),
		ok("entity/get", json!({"entityId":"company"}), company),
		ok(
			"serverpod_auth_core.status/signOutDevice",
			json!({}),
			json!(null),
		),
		login_request(),
		ok("entity/list", list, json!([])),
	]);

	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::parse("/").unwrap());
			let mut tester = mount(navigation.clone(), session);
			tester
				.get_by_role(Role::Heading, "Give your money a job.")
				.unwrap();
			tester.get_by_text("OpenBudget").unwrap();
			tester.tap(&button("I already have an account")).unwrap();
			log_in(&mut tester);
			wait_for(
				&mut tester,
				&Finder::aria_role(Role::Link, "Household budget"),
			)
			.await;
			tester
				.get(&Finder::aria_role(Role::Link, "Personal budget"))
				.unwrap();
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Link, "Studio Ltd"))
					.is_empty()
			);
			assert_eq!(navigation.current(), Route::Home);
			tester
				.tap(&Finder::aria_role(Role::Link, "Household budget"))
				.unwrap();
			wait_for(&mut tester, &Finder::text("£50.00")).await;
			tester
				.get_by_role(Role::Heading, &today.format("%B %Y").to_string())
				.unwrap();
			tester
				.get_by_role(Role::Heading, "Available by category")
				.unwrap();
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Link, "Books"))
					.is_empty()
			);
			tester.tap(&button("Add spending")).unwrap();
			let travel = Finder::aria_role(Role::Radio, "Travel card");
			wait_for(&mut tester, &travel).await;
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Radio, "Unrelated"))
					.is_empty()
			);
			tester.tap(&travel).unwrap();
			// The chooser closes and focus lands on the row that now names
			// the choice, not at the top of the page.
			let chosen = tester.find(&button("Account: Travel card (JPY)")).unwrap();
			assert!(
				chosen.props.focus_request.is_some_and(|serial| serial > 0),
				"{:?}",
				chosen.props.focus_request
			);
			let date_button =
				|date: NaiveDate| button(&format!("Date: {}", date.format("%-d %b %Y")));
			let use_date = |date: NaiveDate| button(&format!("Use {}", date.format("%-d %b %Y")));
			tester.get(&date_button(today)).unwrap();
			assert!(
				tester
					.find_all(&Finder::label("Date (YYYY-MM-DD)"))
					.is_empty()
			);
			for (width, height) in [(320.0, 620.0), (390.0, 844.0), (320.0, 350.0)] {
				tester.resize(width, height).unwrap();
				let amount = tester.get_by_label("Amount (JPY)").unwrap().frame;
				assert!(
					amount.x >= 0.0 && amount.x + amount.width <= width && amount.height >= 44.0
				);
				let surface = tester.surface();
				let [viewport] = surface.children(surface.root().unwrap()) else {
					panic!("expected a single scrolling viewport");
				};
				assert_eq!(surface.frame(*viewport).unwrap().height, height);
			}
			tester.resize(390.0, 844.0).unwrap();
			tester
				.enter_text(&Finder::label("Amount (JPY)"), "1200.5")
				.unwrap();
			tester.tap(&button("Save spending")).unwrap();
			tester.get_by_text("Enter a valid amount in JPY.").unwrap();
			tester
				.enter_text(&Finder::label("Amount (JPY)"), "1200")
				.unwrap();
			tester.tap(&button("More details")).unwrap();
			tester
				.enter_text(&Finder::label("Description (optional)"), "Market")
				.unwrap();
			tester
				.tap(&button("Category (optional): Choose a category"))
				.unwrap();
			tester.tap(&button("Groceries")).unwrap();

			let pick_previous_month = |tester: &mut WidgetTester, current, target: NaiveDate| {
				tester.tap(&date_button(current)).unwrap();
				assert!(
					tester
						.find_all(&Finder::label("Date (YYYY-MM-DD)"))
						.is_empty()
				);
				tester.tap(&button("Previous month")).unwrap();
				tester
					.get_by_role(Role::Heading, &target.format("%B %Y").to_string())
					.unwrap();
				tester
					.tap(&button(&target.format("%A, %-d %B %Y").to_string()))
					.unwrap();
			};
			pick_previous_month(&mut tester, today, recent);
			assert!(crate::navigation::handle_system_back());
			tester.pump();
			tester.get(&date_button(today)).unwrap();
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets/home/spending"
			);
			assert!(!crate::navigation::handle_system_back());
			pick_previous_month(&mut tester, today, recent);
			tester.tap(&use_date(recent)).unwrap();
			tester.get(&date_button(recent)).unwrap();
			pick_previous_month(&mut tester, recent, older);
			tester.tap(&button("Cancel")).unwrap();
			tester.get(&date_button(recent)).unwrap();
			pick_previous_month(&mut tester, recent, older);
			tester.tap(&use_date(older)).unwrap();
			tester.get(&date_button(older)).unwrap();
			tester.get(&button("Account: Travel card (JPY)")).unwrap();
			tester
				.get(&button("Category (optional): Groceries"))
				.unwrap();
			assert_eq!(
				tester
					.get_by_label("Amount (JPY)")
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("1200")
			);
			assert_eq!(
				tester
					.get_by_label("Description (optional)")
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("Market")
			);
			tester.tap(&button("Save spending")).unwrap();
			wait_for(&mut tester, &Finder::text("£43.80")).await;
			assert_eq!(
				navigation.current(),
				Plan {
					entity_id: "home".into()
				}
				.into()
			);
			tester.tap(&Finder::aria_role(Role::Link, "More")).unwrap();
			assert!(
				tester
					.find_all(&Finder::test_id("primary-action"))
					.is_empty()
			);
			tester.get(&Finder::aria_role(Role::Link, "Taxes")).unwrap();
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Link, "Books"))
					.is_empty()
			);
			tester
				.tap(&Finder::aria_role(Role::Link, "Switch budget"))
				.unwrap();
			assert_eq!(navigation.current(), Budgets.into());
			wait_for(&mut tester, &button("Business budgets")).await;
			tester.tap(&button("Business budgets")).unwrap();
			tester
				.tap(&Finder::aria_role(Role::Link, "Studio Ltd"))
				.unwrap();
			wait_for(&mut tester, &Finder::text("No categories yet.")).await;
			tester.tap(&Finder::aria_role(Role::Link, "More")).unwrap();
			wait_for(&mut tester, &Finder::aria_role(Role::Link, "Books")).await;
			tester.tap(&Finder::aria_role(Role::Link, "Books")).unwrap();
			wait_for(
				&mut tester,
				&Finder::text("No posted balances for this period."),
			)
			.await;
			tester.get(&button("Book entries")).unwrap();
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets/company/books"
			);
			tester.tap(&button("‹ More")).unwrap();
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets/company/more"
			);
			assert_eq!(
				navigation.previous().unwrap().href().as_str(),
				"/budgets/company/plan"
			);
			wait_for(&mut tester, &Finder::aria_role(Role::Link, "Books")).await;
			tester.tap(&button("Sign out")).unwrap();
			wait_for(&mut tester, &button("Sign in")).await;
			log_in(&mut tester);
			wait_for(
				&mut tester,
				&Finder::text("You don’t have a personal budget yet."),
			)
			.await;
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Link, "Personal budget"))
					.is_empty()
			);
			assert!(tester.find_all(&button("Business budgets")).is_empty());
		})
		.await;

	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn sole_personal_budget_opens_even_with_a_business_budget() {
	let home = entity("home", "Household budget");
	let company = company("company", "Studio Ltd");
	let (session, server) = fixture(vec![
		login_request(),
		ok(
			"entity/list",
			json!({"includeArchived":null}),
			json!([home, company]),
		),
		ok("entity/listSummaries", json!({}), summary(&home)),
		month_request("home", month("home", Some(5000), 0)),
	]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::parse("/").unwrap());
			let mut tester = mount(navigation.clone(), session);
			tester.tap(&button("I already have an account")).unwrap();
			log_in(&mut tester);
			wait_for(&mut tester, &button("Add spending")).await;
			tester.get_by_text("Household budget").unwrap();
			tester.get_by_text("£50.00").unwrap();
			assert_eq!(navigation.current().href().as_str(), "/budgets/home/plan");
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn expired_spending_session_signs_in_again_on_the_same_route() {
	let path = "/budgets/home/spending";
	let (session, server) = fixture(vec![(
		"entity/get",
		json!({"entityId":"home"}),
		"401 Unauthorized",
		Value::Null,
	)]);
	session.sign_in(serde_json::from_value(credentials()).unwrap());
	let navigation = Navigation::new(Route::parse(path).unwrap());

	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(navigation.clone(), session);
			wait_for(&mut tester, &Finder::aria_role(Role::Heading, "Sign in")).await;
			assert_eq!(navigation.current().href().as_str(), path);
			assert!(!navigation.back());
		})
		.await;

	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn registration_opens_the_personal_budget_entry() {
	let (session, server) = fixture(vec![
		ok(
			"emailIdp/startRegistration",
			json!({"email":"kit@example.test"}),
			json!("request"),
		),
		ok(
			"emailIdp/verifyRegistrationCode",
			json!({
				"accountRequestId":"request", "verificationCode":"004321"
			}),
			json!("registration"),
		),
		ok(
			"emailIdp/finishRegistration",
			json!({
				"registrationToken":"registration", "password":"fixture-password"
			}),
			credentials(),
		),
		ok("entity/list", json!({"includeArchived":null}), json!([])),
	]);

	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(Navigation::new(Route::Register), session);
			for (label, value) in [
				("Email", "kit@example.test"),
				("Verification code", "004321"),
				("Password", "fixture-password"),
			] {
				let field = Finder::label(label);
				wait_for(&mut tester, &field).await;
				assert_eq!(tester.get(&field).unwrap().frame.height, 44.0);
				tester.enter_text(&field, value).unwrap();
				tester.tap(&button("Continue")).unwrap();
				assert_pending(&mut tester, "Please wait…");
			}
			wait_for(&mut tester, &button("Create a personal budget")).await;
		})
		.await;

	server.join().unwrap();
}
