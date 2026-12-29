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
use openbudget_api::Client;
use openbudget_api::Environment;
use leptoskit::reactive::Owner;
use serde_json::Value;
use serde_json::json;

use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session;

fn credentials() -> Value {
	json!({"authStrategy":"jwt", "token":"fixture-token", "authUserId":"user", "scopeNames":[]})
}

fn entity(id: &str, name: &str) -> Value {
	json!({
		"id": id, "name": name, "ownerId":"user", "kind":"individual",
		"countryCode":"GB", "taxCountryCode":"GB", "baseCurrencyCode":"GBP",
		"timeZone":"Europe/London", "accountingMode":"envelope", "fiscalYearEndMonth":12, "fiscalYearEndDay":31,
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
	fixture_requests(exchanges, true)
}

fn fixture_requests(
	mut exchanges: Vec<(&'static str, Value, &'static str, Value)>,
	ordered: bool,
) -> (session::Session, std::thread::JoinHandle<()>) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	listener.set_nonblocking(!ordered).unwrap();
	let url = format!("http://{}/api", listener.local_addr().unwrap());
	let session = session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
	let server = std::thread::spawn(move || {
		while !exchanges.is_empty() {
			let deadline = std::time::Instant::now() + Duration::from_secs(8);
			let (mut socket, _) = loop {
				match listener.accept() {
					Ok(connection) => break connection,
					Err(error)
						if error.kind() == std::io::ErrorKind::WouldBlock
							&& std::time::Instant::now() < deadline =>
					{
						std::thread::sleep(Duration::from_millis(10));
					}
					Err(error) => {
						let paths: Vec<_> = exchanges.iter().map(|(path, ..)| *path).collect();
						panic!("fixture still expected {paths:?}: {error}");
					}
				}
			};
			socket.set_nonblocking(false).unwrap();
			socket
				.set_read_timeout(Some(Duration::from_secs(5)))
				.unwrap();
			let mut reader = BufReader::new(&socket);
			let mut request = String::new();
			reader.read_line(&mut request).unwrap();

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
			let actual = serde_json::from_slice::<Value>(&body).unwrap();
			let index = if ordered {
				0
			} else {
				exchanges
					.iter()
					.position(|(path, body, ..)| {
						request.trim_end() == format!("POST /api/{path} HTTP/1.1")
							&& &actual == body
					})
					.unwrap_or_else(|| {
						panic!("unexpected request: {} {actual}", request.trim_end())
					})
			};
			let (path, expected, status, response) = exchanges.remove(index);
			assert_eq!(request.trim_end(), format!("POST /api/{path} HTTP/1.1"));
			assert_eq!(actual, expected);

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

/// Whether `rgba` is the paper tone Skribble fills secondary buttons with.
fn is_paper(rgba: u32) -> bool {
	use leptoskit_skribble::colorway::Rgba;

	rgba & 0xff == 0xff
		&& [crate::theme::PAPER.light, crate::theme::PAPER.dark].contains(&Rgba::hex(rgba >> 8))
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
			// The refusal sits beside the password and says what to do next;
			// signing in again is the same button, not a separate Retry.
			wait_for(
				&mut tester,
				&Finder::text(
					"That email and password do not match. Check both, or reset your password.",
				),
			)
			.await;
			assert!(tester.find_all(&button("Retry")).is_empty());
			tester.tap(&button("Sign in")).unwrap();
			// Someone with no budget is set up rather than shown an empty list.
			wait_for(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Set up your budget"),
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
			// Someone with no budget is set up rather than shown an empty list.
			wait_for(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Set up your budget"),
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

const RECURRING_EMPTY: &str = "Nothing repeats yet. Add rent, pay or a subscription once and \
                               OpenBudget adds it on each date.";

/// The five reads Recurring sends at once. This month's categories are
/// extra, so an empty reply leaves them out.
fn recurring_reads() -> Vec<(&'static str, Value, &'static str, Value)> {
	let today = crate::services::entity_today("UTC").unwrap();
	let entity = json!({"entityId":"company"});
	vec![
		ok("recurringTransaction/list", entity.clone(), json!([])),
		ok("recurringTransaction/countDue", entity.clone(), json!(0)),
		ok("account/list", entity.clone(), json!([])),
		ok(
			"budget/getMonth",
			json!({"entityId":"company", "month": today.year() * 100 + today.month() as i32}),
			Value::Null,
		),
		ok("payee/list", entity, json!([])),
	]
}

fn wire_date() -> String {
	format!("{}T00:00:00.000Z", today())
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

/// The one read the Plan screen opens with.
fn open_request(budget: &Value, plan: Value) -> (&'static str, Value, &'static str, Value) {
	ok(
		"budget/open",
		json!({"entityId": budget["id"], "month": null}),
		json!({"entity": budget, "currentMonth": month_key(), "plan": plan}),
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
				open_request(&company, plan_month("company")),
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
			"United Kingdom",
			Some("Back to More"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok("tax/getProfile", json!({"entityId":"company"}), Value::Null),
				ok(
					"entity/listTaxCountries",
					json!({"entityId":"company"}),
					json!({"entity":company, "countries":[{"id":"gb", "countryCode":"GB",
						"basis":null, "startsOn":null, "endsOn":null, "isMain":true}]}),
				),
			],
		),
		(
			"/budgets/company/import",
			"There are no open transaction accounts for this budget.",
			Some("Back to accounts"),
			vec![ok("account/list", json!({"entityId":"company"}), json!([]))],
		),
		(
			"/budgets/company/transfer",
			"You need two open transaction accounts to transfer money.",
			Some("Back to accounts"),
			vec![ok("account/list", json!({"entityId":"company"}), json!([]))],
		),
		(
			"/budgets/company/assistant",
			"Hi, I'm your Money Guide. Ask about your money, pick a question below, or come back to an earlier conversation.",
			Some("Back to More"),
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
				ok(
					"agent/listProposals",
					json!({"entityId":"company","pendingOnly":true}),
					json!([]),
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
			"No transactions yet.",
			None,
			vec![
				ok(
					"account/list",
					json!({"entityId":"company"}),
					json!([account("bank", "company", "Everyday card", "GBP")]),
				),
				ok(
					"transaction/list",
					json!({"query":{"entityId":"company","accountId":"bank","uncategorizedOnly":false,"limit":50}}),
					json!({"items":[],"nextCursor":null}),
				),
				register_balance("bank", "GBP"),
				ok("envelope/list", json!({"entityId":"company"}), json!([])),
				ok(
					"document/listForAccount",
					json!({"entityId":"company","accountId":"bank"}),
					json!([]),
				),
			],
		),
		(
			"/budgets/company/spending",
			"Add a spending account",
			None,
			vec![ok("account/list", json!({"entityId":"company"}), json!([]))],
		),
		(
			"/budgets/company/more/recurring",
			RECURRING_EMPTY,
			Some("Back to More"),
			recurring_reads(),
		),
		// The calendar is part of Recurring now; its old address opens it.
		(
			"/budgets/company/more/recurring/calendar",
			RECURRING_EMPTY,
			Some("Back to More"),
			recurring_reads(),
		),
		(
			"/budgets/company/tax/profile",
			"United Kingdom",
			Some("Back to Taxes"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok("tax/getProfile", json!({"entityId":"company"}), Value::Null),
			],
		),
		(
			"/budgets/company/books",
			"No posted balances for this period.",
			Some("Back to More"),
			vec![
				ok("entity/get", json!({"entityId":"company"}), company.clone()),
				ok(
					"ledger/listAccounts",
					json!({"entityId":"company", "includeArchived":true}),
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
				ok("ledger/getLockDate", json!({"entityId":"company"}), Value::Null),
			],
		),
		(
			"/budgets/company/books/journals",
			"No book entries yet.",
			Some("Back to More"),
			vec![ok(
				"ledger/listJournals",
				json!({"entityId":"company","limit":100,"cursor":null}),
				json!([]),
			)],
		),
		(
			"/budgets/company/books/receipts",
			"No receipts are kept with the book entries read so far.",
			Some("Back to More"),
			vec![ok(
				"ledger/listJournals",
				json!({"entityId":"company","limit":100,"cursor":null}),
				json!([]),
			)],
		),
		(
			"/budgets/company/books/receipts",
			"fixture.pdf",
			Some("Back to More"),
			vec![
				ok(
					"ledger/listJournals",
					json!({"entityId":"company","limit":100,"cursor":null}),
					json!([{"id":"entry","entityId":"company","date":wire_date(),"reference":"", "status":"posted","source":"manual"}]),
				),
				ok(
					"receipt/listForJournal",
					json!({"entityId":"company","journalId":"entry"}),
					json!([{"id":"receipt","fileName":"fixture.pdf","mimeType":"application/pdf","sizeBytes":1}]),
				),
			],
		),
		(
			"/budgets/company/books/journals/new",
			"A photo or PDF, read for you.",
			Some("Back to Entries"),
			vec![],
		),
		(
			"/budgets/company/books/journals/new/bank",
			"Add a checking, savings or credit card account before importing bank transactions.",
			Some("Back to New entry"),
			vec![ok("account/list", json!({"entityId":"company"}), json!([]))],
		),
		(
			"/budgets/company/books/journals/new/manual",
			"There are no active accounts that accept manual entries.",
			Some("Back to New entry"),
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
			if cfg!(feature = "web") {
				"Choose a JPEG, PNG or PDF up to 12 MB, or drop one here."
			} else {
				"Choose a JPEG, PNG or PDF up to 12 MB."
			},
			Some("Back to New entry"),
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
			Some("Back to Entries"),
			detail_requests(&company, "draft"),
		),
		(
			"/budgets/company/books/journals/entry",
			"fixture.pdf",
			Some("Back to Entries"),
			detail_requests(&company, "posted"),
		),
	];
	tokio::task::LocalSet::new()
		.run_until(async {
			for (path, loaded, back, exchanges) in cases {
				// These screens read several things at once, in any order.
				let concurrent = [
					"/accounts",
					"/import",
					"/transfer",
					"/spending",
					"/recurring",
					"/recurring/calendar",
				]
				.iter()
				.any(|suffix| path.ends_with(suffix));
				let (session, server) = fixture_requests(exchanges, !concurrent);
				session.sign_in(serde_json::from_value(credentials()).unwrap());
				if path.starts_with("/budgets/company/books") {
					session.remember_entities([serde_json::from_value(company.clone()).unwrap()]);
				}
				let navigation = Navigation::new(Route::parse(path).unwrap());
				let mut tester = mount(navigation, session);
				if path.ends_with("/more") {
					// Books is further down More than a phone shows at once.
					tester.resize(390.0, 1100.0).unwrap();
				}
				if loaded == "No transactions yet." {
					wait_for(&mut tester, &button("Everyday card")).await;
					tester.tap(&button("Everyday card")).unwrap();
				}
				wait_for(&mut tester, &Finder::text(loaded)).await;
				if path.ends_with("/books") {
					// The lock request starts when the overview first renders.
					wait_for(&mut tester, &Finder::text("No lock date set")).await;
				}
				for width in crate::test_api::WIDTHS {
					tester.resize(width, 844.0).unwrap();
					// The business screens name every control and say why one
					// is disabled, at every width.
					if ["/books", "/tax", "/assistant"]
						.iter()
						.any(|part| path.contains(part))
					{
						crate::test_api::assert_accessible(&tester, &format!("{path} at {width}"));
					}
					let surface = tester.surface();
					let root = surface.root().unwrap();
					let mut pending = vec![root];
					if path.starts_with("/budgets/") {
						let shell = surface.children(root)[0];
						let row = surface.children(shell)[1];
						pending = vec![
							*surface
								.children(row)
								.iter()
								.find(|&&id| surface.props(id).test_id() == Some("budget-main"))
								.expect("the budget's main region"),
						];
						// The shell lifts an open sheet above its header and tab
						// bar; its buttons come first.
						pending.extend(surface.children(shell).iter().copied().filter(|&id| {
							surface.kind(id) == NativeKind::Modal
								|| surface.props(id).aria().modal == Some(true)
						}));
					}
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
								// Plan glyphs and monetary highlighters are not button boxes.
								if matches!(
									surface.props(child).test_id(),
									Some("plan-button-icon" | "plan-button-marker")
								) {
									continue;
								}
								if surface.kind(child) == NativeKind::Vector {
									framed = true;
									// A secondary button is filled with paper; that
									// outline is not the filled primary action.
									filled |= surface.props(child).drawing.as_ref().is_some_and(
										|drawing| {
											drawing.paths().iter().any(|path| {
												path.fill_color().is_some_and(|color| {
													color.0 & 0xff != 0 && !is_paper(color.0)
												})
											})
										},
									);
								}
								descendants.extend_from_slice(surface.children(child));
							}
							buttons.push((name, framed, filled));
						}
						pending.extend(surface.children(id).iter().rev().copied());
					}
					// A wide window opens an entry beside Book entries, closed
					// rather than left by a back button.
					let beside = path.ends_with("/journals/entry") && width >= 900.0;
					let expected_back =
						back.filter(|label| (*label != "Back to More" || width < 600.0) && !beside);
					if let Some(expected) = expected_back {
						assert_eq!(
							buttons.first().map(|button| button.0.as_str()),
							Some(expected),
							"{path} at {width}"
						);
					} else {
						assert!(
							tester.query(&button("Back to More")).unwrap().is_none()
								&& tester.query(&button("Back to Budget")).unwrap().is_none(),
							"{path} at {width}"
						);
					}
					if path.ends_with("/plan") {
						assert!(
							buttons.iter().any(|(name, framed, filled)| {
								name == "Fill what's needed" && *framed && *filled
							}),
							"{path}: {buttons:?}"
						);
						assert!(
							!buttons.iter().any(|(name, ..)| name == "Move money"),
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
		"accountId": account, "date": wire_date(),
		"amountMinor": amount, "description": description, "status": "uncleared", "lines": lines
	}})
}

fn register_balance(id: &str, currency: &str) -> (&'static str, Value, &'static str, Value) {
	ok(
		"account/getBalances",
		json!({"accountId":id}),
		json!({"accountId":id,"currencyCode":currency,"balanceMinor":0,"clearedMinor":0,"unclearedMinor":0}),
	)
}

fn register_list(entity: &str, id: &str) -> (&'static str, Value, &'static str, Value) {
	ok(
		"transaction/list",
		json!({"query":{"entityId":entity,
		"accountId":id,"uncategorizedOnly":false,"limit":50}}),
		json!({"items":[],"nextCursor":null}),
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
			"/entities/create",
			"Set up your budget",
		),
		(
			MANUAL,
			entity("household", "Household"),
			("entity/list", json!({"includeArchived":null})),
			"/entities/create",
			"Set up your budget",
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
					tester.tap(&button("Back to New entry")).unwrap();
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

fn group(id: &str, name: &str) -> Value {
	json!({
		"id": id, "entityId": "home", "name": name, "sortOrder": 0, "isHidden": false,
		"createdAt": "now", "updatedAt": "now"
	})
}

fn category(id: &str, group: &str, name: &str) -> Value {
	json!({
		"id": id, "entityId": "home", "categoryId": group, "name": name, "sortOrder": 0,
		"isHidden": false, "createdAt": "now", "updatedAt": "now"
	})
}

fn create_group(name: &str, id: &str) -> (&'static str, Value, &'static str, Value) {
	ok(
		"category/create",
		json!({"entityId":"home","name":name}),
		group(id, name),
	)
}

fn create_category(
	group: &str,
	name: &str,
	id: &str,
) -> (&'static str, Value, &'static str, Value) {
	ok(
		"envelope/create",
		json!({"categoryId":group,"name":name,"note":null,"taxCategoryCode":null}),
		category(id, group, name),
	)
}

fn create_budget(name: &str) -> (&'static str, Value, &'static str, Value) {
	create_budget_in(name, "GBP")
}

fn create_budget_in(name: &str, currency: &str) -> (&'static str, Value, &'static str, Value) {
	ok(
		"entity/create",
		json!({
			"name":name, "kind":"individual", "countryCode":"GB", "baseCurrencyCode":currency,
			"timeZone":"Europe/London", "fiscalYearEndMonth":4, "fiscalYearEndDay":5,
			"linkedPersonalEntityId":null, "taxCountries":[{"countryCode":"GB"}]
		}),
		entity("home", name),
	)
}

/// The money step asks whether banks in the budget's country can be linked.
fn no_bank_linking() -> (&'static str, Value, &'static str, Value) {
	ok(
		"plaid/configured",
		json!({"countryCode":"GB"}),
		json!(false),
	)
}

/// Waits until the address is `href`.
async fn wait_for_address(tester: &mut WidgetTester, navigation: &Navigation, href: &str) {
	tokio::time::timeout(Duration::from_secs(5), async {
		while navigation.current().href().as_str() != href {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| {
		panic!(
			"the address stayed {} instead of {href}",
			navigation.current().href()
		)
	});
}

/// Setup ends on "Set a new goal", which offers the plan.
async fn wait_for_goals(tester: &mut WidgetTester, navigation: &Navigation) {
	tokio::time::timeout(Duration::from_secs(5), async {
		while navigation.current().href().as_str() != "/budgets/home/more/goals?welcome=1" {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("Goals did not open from {}", navigation.current().href()));
}

#[tokio::test(flavor = "current_thread")]
async fn first_run_sets_up_a_budget_with_an_account_and_categories() {
	let mut bank = account("bank", "home", "Current account", "GBP");
	bank["sortOrder"] = json!(0);
	bank["createdAt"] = json!("now");
	bank["updatedAt"] = json!("now");
	// Only the creates are listed: the test ends as Goals opens, so its own
	// reads find the fixture closed.
	let (session, server) = fixture(vec![
		login_request(),
		ok("entity/list", json!({"includeArchived":null}), json!([])),
		no_bank_linking(),
		create_budget("Kit household"),
		ok(
			"account/create",
			json!({
				"entityId":"home", "name":"Current account", "kind":"checking",
				"currencyCode":"GBP", "balanceSource":"transactions", "onBudget":true,
				"openingBalanceMinor":240_000, "openingDate":null, "institutionId":null, "note":null
			}),
			bank,
		),
		create_group("Bills", "bills"),
		create_category("bills", "Rent", "rent"),
		ok(
			"envelopeGoal/upsert",
			json!({"envelopeId":"rent","kind":"monthlyFunding","amountMinor":90_000,"targetDate":null}),
			json!({
				"id":"goal", "entityId":"home", "envelopeId":"rent", "kind":"monthlyFunding",
				"amountMinor":90_000, "targetDate":null, "createdAt":"now", "updatedAt":"now"
			}),
		),
		create_group("Everyday", "everyday"),
		create_category("everyday", "Food", "food"),
		create_category("everyday", "Transport", "transport"),
		create_category("everyday", "Fun", "fun"),
		create_group("Saving", "saving"),
		create_category("saving", "Rainy day fund", "rainy"),
	]);

	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::Login);
			let mut tester = mount(navigation.clone(), session);
			log_in(&mut tester);
			let heading = Finder::aria_role(Role::Heading, "Set up your budget");
			wait_for(&mut tester, &heading).await;
			assert_eq!(navigation.current().href().as_str(), "/entities/create");
			tester.get(&Finder::label("Step 1 of 3: Budget")).unwrap();
			// Each step keeps one primary and fits, at every width.
			let every_width = |tester: &mut WidgetTester, step: &str| {
				crate::test_api::guard(tester, step);
				crate::test_api::resize(tester, 390.0, 844.0);
			};
			every_width(&mut tester, "setup: the budget");
			let marks = |tester: &mut WidgetTester, groups: &[&str]| {
				for width in [320.0, 390.0, 1440.0] {
					crate::test_api::resize(tester, width, 1700.0);
					for group in groups {
						crate::test_api::marks_line_up(tester, group);
					}
				}
				crate::test_api::resize(tester, 390.0, 844.0);
			};
			marks(&mut tester, &["Main currency"]);
			tester
				.enter_text(&Finder::label("Budget name"), "Kit household")
				.unwrap();
			tester
				.get(&Finder::aria_role(
					Role::Radio,
					"British Pound (GBP), selected",
				))
				.unwrap();
			// The option shows its symbol; its spoken name stays the full name.
			// The tax question comes first, so a phone this size scrolls to the
			// last of the currencies.
			tall_phone(&mut tester);
			tester.get_by_text("GBP (£)").unwrap();
			tester.get_by_text("CAD (CA$)").unwrap();
			tester
				.get_by_text("Your totals show in this currency. Each account can have its own.")
				.unwrap();
			crate::test_api::resize(&mut tester, 390.0, 844.0);
			// Nothing is chosen for them; the browser's country is one tap away.
			tester.tap(&button("United Kingdom")).unwrap();
			tester.tap(&button("Continue")).unwrap();
			wait_for_address(&mut tester, &navigation, "/entities/create?step=money").await;
			tester
				.get(&Finder::aria_role(Role::Heading, "Your money today"))
				.unwrap();
			every_width(&mut tester, "setup: your money today");
			marks(&mut tester, &["Kind of account", "Currency"]);
			tall_phone(&mut tester);

			// The balance is typed on the app keypad on a phone, and a missing
			// one is named above it, where a phone still shows it.
			tester.tap(&button("Continue")).unwrap();
			let problem = tester
				.get_by_text("Type the balance, for example 2400.")
				.unwrap()
				.frame;
			let keypad = tester
				.get(&Finder::test_id("setup-balance-pad"))
				.unwrap()
				.frame;
			assert!(problem.y < keypad.y, "{problem:?} {keypad:?}");
			assert_eq!(
				navigation.current().href().as_str(),
				"/entities/create?step=money"
			);
			for key in ["2", "3", "0", "0", "Plus", "1", "0", "0"] {
				tester.tap(&button(key)).unwrap();
			}
			tester
				.get(&Finder::label("Balance right now £2300 + 100"))
				.unwrap();
			tester.get_by_text("= £2,400.00").unwrap();
			tester.tap(&button("Continue")).unwrap();
			wait_for_address(&mut tester, &navigation, "/entities/create?step=categories").await;

			// Going back keeps what was typed.
			tester.tap(&button("Back to money")).unwrap();
			wait_for_address(&mut tester, &navigation, "/entities/create?step=money").await;
			tester
				.get(&Finder::label("Balance right now £2400.00"))
				.unwrap();
			tester.tap(&button("Continue")).unwrap();
			wait_for_address(&mut tester, &navigation, "/entities/create?step=categories").await;
			every_width(&mut tester, "setup: categories");

			tester
				.tap(&Finder::aria_role(Role::Radio, "Just the basics"))
				.unwrap();
			tester
				.tap(&Finder::aria_role(Role::Checkbox, "Keep Bills"))
				.unwrap();
			crate::test_api::type_into(&mut tester, "Monthly target for Rent", "900");
			tester
				.tap(&button("Create budget with 5 categories"))
				.unwrap();
			wait_for_goals(&mut tester, &navigation).await;
			assert!(!navigation.back(), "setup is not a step back from Goals");
		})
		.await;

	server.join().unwrap();
}

/// A phone tall enough for the whole money step, which scrolls on a shorter
/// one: its keypad and Skip are under the currencies.
fn tall_phone(tester: &mut WidgetTester) {
	crate::test_api::resize(tester, 390.0, 1700.0);
}

/// The basics, made in order once the budget and any account are.
fn basics_requests() -> Vec<(&'static str, Value, &'static str, Value)> {
	vec![
		create_group("Bills", "bills"),
		create_category("bills", "Rent", "rent"),
		create_category("bills", "Bills", "bill"),
		create_group("Everyday", "everyday"),
		create_category("everyday", "Food", "food"),
		create_category("everyday", "Transport", "transport"),
		create_category("everyday", "Fun", "fun"),
		create_group("Saving", "saving"),
		create_category("saving", "Rainy day fund", "rainy"),
	]
}

fn create_dollar_account() -> (&'static str, Value, &'static str, Value) {
	let mut bank = account("bank", "home", "Current account", "USD");
	bank["sortOrder"] = json!(0);
	bank["createdAt"] = json!("now");
	bank["updatedAt"] = json!("now");
	ok(
		"account/create",
		json!({
			"entityId":"home", "name":"Current account", "kind":"checking",
			"currencyCode":"USD", "balanceSource":"transactions", "onBudget":true,
			"openingBalanceMinor":240_050, "openingDate":null, "institutionId":null, "note":null
		}),
		bank,
	)
}

/// Signs in for the first time and goes on to the money step, keeping the
/// main currency `main`.
async fn first_run_to_money(
	navigation: &Navigation,
	session: session::Session,
	main: Option<&str>,
) -> WidgetTester {
	let mut tester = mount(navigation.clone(), session);
	log_in(&mut tester);
	wait_for(&mut tester, &button("Continue")).await;
	if let Some(main) = main {
		tester.tap(&Finder::aria_role(Role::Radio, main)).unwrap();
	}
	tester.tap(&button("United Kingdom")).unwrap();
	tester.tap(&button("Continue")).unwrap();
	wait_for_address(&mut tester, navigation, "/entities/create?step=money").await;
	tall_phone(&mut tester);
	tester
}

async fn make_the_basics(tester: &mut WidgetTester, navigation: &Navigation) {
	wait_for_address(tester, navigation, "/entities/create?step=categories").await;
	tester
		.tap(&Finder::aria_role(Role::Radio, "Just the basics"))
		.unwrap();
	tester
		.tap(&button("Create budget with 6 categories"))
		.unwrap();
}

/// Chooses dollars for the account and types its balance.
fn dollars(tester: &mut WidgetTester) {
	tester
		.tap(&Finder::aria_role(Role::Radio, "US Dollar (USD)"))
		.unwrap();
	tester
		.get_by_text("Your totals still show in GBP (£).")
		.unwrap();
	for key in ["2", "4", "0", "0", "Decimal point", "5"] {
		tester.tap(&button(key)).unwrap();
	}
	tester
		.get(&Finder::label("Balance right now $2400.5"))
		.unwrap();
	tester.tap(&button("Continue")).unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn first_run_makes_a_dollar_account_in_a_pound_budget_once_there_is_a_rate() {
	let mut requests = vec![
		login_request(),
		ok("entity/list", json!({"includeArchived":null}), json!([])),
		no_bank_linking(),
		create_budget("Household"),
		// The server makes nothing without a rate, rather than a wrong total.
		(
			"account/create",
			create_dollar_account().1,
			"400 Bad Request",
			json!({"code":"FxRateUnavailableException", "message":"Exchange rate not available"}),
		),
		create_dollar_account(),
	];
	requests.extend(basics_requests());
	let (session, server) = fixture(requests);

	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::Login);
			let mut tester = first_run_to_money(&navigation, session, None).await;
			dollars(&mut tester);
			make_the_basics(&mut tester, &navigation).await;
			wait_for(
				&mut tester,
				&Finder::text(
					"There is no exchange rate from USD to GBP yet, so the account Current account was \
					 not made. Try again in a few minutes. Everything ticked is saved, and nothing you \
					 typed is lost.",
				),
			)
			.await;
			tester.tap(&button("Create the rest")).unwrap();
			wait_for_goals(&mut tester, &navigation).await;
		})
		.await;

	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn first_run_skipping_the_account_makes_the_budget_in_its_main_currency() {
	let mut requests = vec![
		login_request(),
		ok("entity/list", json!({"includeArchived":null}), json!([])),
		no_bank_linking(),
		create_budget_in("Household", "EUR"),
	];
	requests.extend(basics_requests());
	let (session, server) = fixture(requests);

	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::Login);
			let mut tester = first_run_to_money(&navigation, session, Some("Euro (EUR)")).await;
			// A currency chosen for an account that is then skipped is not used.
			tester
				.tap(&Finder::aria_role(Role::Radio, "US Dollar (USD)"))
				.unwrap();
			tester.tap(&button("Skip, add accounts later")).unwrap();
			make_the_basics(&mut tester, &navigation).await;
			wait_for_goals(&mut tester, &navigation).await;
		})
		.await;

	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn first_run_stops_at_a_failure_and_creates_only_the_rest() {
	let (session, server) = fixture(vec![
		login_request(),
		ok("entity/list", json!({"includeArchived":null}), json!([])),
		no_bank_linking(),
		create_budget("Household"),
		create_group("Bills", "bills"),
		create_category("bills", "Rent", "rent"),
		create_category("bills", "Bills", "bill"),
		create_group("Everyday", "everyday"),
		create_category("everyday", "Food", "food"),
		(
			"envelope/create",
			json!({"categoryId":"everyday","name":"Transport","note":null,"taxCategoryCode":null}),
			"400 Bad Request",
			Value::Null,
		),
		// Carrying on starts at what failed.
		create_category("everyday", "Transport", "transport"),
		create_category("everyday", "Fun", "fun"),
		// A lost reply may still have made the group: it is read back and
		// kept, not made twice.
		(
			"category/create",
			json!({"entityId":"home","name":"Saving"}),
			"503 Service Unavailable",
			Value::Null,
		),
		ok(
			"category/list",
			json!({"entityId":"home"}),
			json!([
				group("bills", "Bills"),
				group("everyday", "Everyday"),
				group("saving", "Saving")
			]),
		),
		create_category("saving", "Rainy day fund", "rainy"),
	]);

	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::Login);
			let mut tester = mount(navigation.clone(), session);
			log_in(&mut tester);
			wait_for(&mut tester, &button("Continue")).await;
			tester.tap(&button("United Kingdom")).unwrap();
			tester.tap(&button("Continue")).unwrap();
			wait_for_address(&mut tester, &navigation, "/entities/create?step=money").await;
			tall_phone(&mut tester);
			tester.tap(&button("Skip, add accounts later")).unwrap();
			wait_for_address(&mut tester, &navigation, "/entities/create?step=categories").await;
			tester
				.tap(&Finder::aria_role(Role::Radio, "Just the basics"))
				.unwrap();
			tester
				.tap(&button("Create budget with 6 categories"))
				.unwrap();

			let stopped = "Could not make the category Transport. Everything ticked is saved, and nothing \
				 you typed is lost.";
			wait_for(&mut tester, &Finder::text(stopped)).await;
			tester.get_by_text("3 of 6 categories made").unwrap();
			tester.get(&Finder::label("Category Food, made")).unwrap();
			tester
				.get(&Finder::label("Category Transport, not made"))
				.unwrap();
			tester.get(&button("Open the budget as it is")).unwrap();
			assert!(tester.find_all(&button("Retry")).is_empty());

			tester.tap(&button("Create the rest")).unwrap();
			wait_for(
				&mut tester,
				&Finder::text(
					"Could not make the group Saving. Everything ticked is saved, and nothing you \
					 typed is lost. If it was made after all, it is found and kept, not made twice.",
				),
			)
			.await;
			tester.get_by_text("5 of 6 categories made").unwrap();
			tester.tap(&button("Create the rest")).unwrap();
			wait_for_goals(&mut tester, &navigation).await;
		})
		.await;

	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn picker_lists_budgets_by_section_and_switching_keeps_the_screen() {
	let budgets = json!([
		entity("home", "Household budget"),
		entity("other", "Personal budget"),
		company("studio", "Studio Ltd")
	]);
	let list = json!({"includeArchived":null});
	let (session, server) = fixture(vec![ok("entity/list", list, budgets)]);
	session.sign_in(serde_json::from_value(credentials()).unwrap());

	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation =
				Navigation::new(Route::parse("/budgets?from=home&to=accounts").unwrap());
			let mut tester = mount(navigation.clone(), session);
			let open_now = Finder::aria_role(Role::Link, "Household budget, open now");
			wait_for(&mut tester, &open_now).await;
			tester
				.get_by_text("Choose a budget. You stay on the same screen.")
				.unwrap();
			crate::test_api::guard(&mut tester, "the budget picker");
			crate::test_api::resize(&mut tester, 390.0, 844.0);
			let href = |tester: &WidgetTester, name: &str| {
				tester
					.get(&Finder::aria_role(Role::Link, name))
					.unwrap()
					.props
					.href()
					.map(str::to_owned)
			};
			assert_eq!(
				href(&tester, "Personal budget").as_deref(),
				Some("/budgets/other/accounts")
			);
			assert_eq!(
				href(&tester, "Studio Ltd").as_deref(),
				Some("/budgets/studio/accounts")
			);
			let row = tester
				.get(&Finder::aria_role(Role::Link, "Studio Ltd"))
				.unwrap();
			assert_eq!(
				row.props.aria().description.as_deref(),
				Some("Company, counted in British Pound (GBP), Europe/London")
			);

			// Books is kept where the budget keeps books, and Plan stands in
			// where it does not.
			navigation.replace(Route::parse("/budgets?from=studio&to=books").unwrap());
			let studio = Finder::aria_role(Role::Link, "Studio Ltd, open now");
			wait_for(&mut tester, &studio).await;
			assert_eq!(
				href(&tester, "Studio Ltd, open now").as_deref(),
				Some("/budgets/studio/books")
			);
			assert_eq!(
				href(&tester, "Personal budget").as_deref(),
				Some("/budgets/other/plan")
			);

			// A new budget is set up in the same steps, with a way back.
			tester.tap(&button("New budget")).unwrap();
			wait_for(&mut tester, &Finder::aria_role(Role::Heading, "New budget")).await;
			assert_eq!(navigation.current().href().as_str(), "/entities/create");
			tester.get(&button("Back to Budgets")).unwrap();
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
	let mut purchase = transaction_request(
		"travel",
		-1200,
		"Market",
		json!([{"amountMinor":-1200, "envelopeId":"groceries"}]),
	);
	purchase["input"]["date"] = json!(older_wire);
	purchase["input"]["payeeName"] = json!("Market");
	let mut posted_purchase = posted("travel", "Travel card", "JPY", -1200, "Market");
	posted_purchase["transaction"]["date"] = json!(older_wire);
	posted_purchase["lines"] = purchase["input"]["lines"].clone();
	let (session, server) = fixture_requests(
		vec![
			login_request(),
			ok("entity/list", list.clone(), mixed.clone()),
			open_request(&home, before.clone()),
			month_request("home", before.clone()),
			// Jot reads the month and the payees as it opens.
			month_request("home", before),
			ok("payee/list", json!({"entityId":"home"}), json!([])),
			ok("account/list", json!({"entityId":"home"}), accounts),
			register_balance("bank", "GBP"),
			register_balance("travel", "JPY"),
			register_list("home", "bank"),
			register_list("home", "travel"),
			ok(
				"envelope/list",
				json!({"entityId":"home"}),
				json!([{"id":"groceries","entityId":"home","name":"Groceries"}]),
			),
			// Each account the register opens reads its documents.
			ok(
				"document/listForAccount",
				json!({"entityId":"home","accountId":"bank"}),
				json!([]),
			),
			ok(
				"document/listForAccount",
				json!({"entityId":"home","accountId":"travel"}),
				json!([]),
			),
			ok("payee/list", json!({"entityId":"home"}), json!([])),
			ok(
				"budget/getMonth",
				json!({"entityId":"home","month":older.year() * 100 + older.month() as i32}),
				{
					let mut previous = month("home", Some(5000), 0);
					previous["month"] = json!(older.year() * 100 + older.month() as i32);
					previous
				},
			),
			(
				"fxRate/quote",
				json!({"fromCurrencyCode":"JPY","toCurrencyCode":"GBP","date":wire_date()}),
				"404 Not Found",
				Value::Null,
			),
			(
				"fxRate/quote",
				json!({"fromCurrencyCode":"JPY","toCurrencyCode":"GBP","date":older_wire}),
				"404 Not Found",
				Value::Null,
			),
			// The possible-duplicate check, once the payee is in.
			ok(
				"transaction/findDuplicates",
				json!({"accountId":"travel","date":older_wire,"amountMinor":-1200}),
				json!([]),
			),
			ok("transaction/create", purchase, posted_purchase),
			open_request(&home, after),
			ok("entity/get", json!({"entityId":"home"}), home),
			// Switching from More opens the company's More, so its Plan is
			// never read.
			ok("entity/list", list.clone(), mixed),
			ok("entity/get", json!({"entityId":"company"}), company.clone()),
			ok("entity/get", json!({"entityId":"company"}), company.clone()),
			ok(
				"ledger/listAccounts",
				json!({"entityId":"company", "includeArchived":true}),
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
			ok("ledger/getLockDate", json!({"entityId":"company"}), Value::Null),
			ok("entity/get", json!({"entityId":"company"}), company),
			ok(
				"auth/signOut",
				json!({}),
				json!(null),
			),
			login_request(),
			ok("entity/list", list, json!([])),
		],
		false,
	);

	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::parse("/").unwrap());
			let mut tester = mount(navigation.clone(), session);
			tester
				.get_by_role(Role::Heading, "Give your money a job.")
				.unwrap();
			tester.get_by_label("OpenBudget").unwrap();
			tester.tap(&Finder::aria_role(Role::Link, "I already have an account")).unwrap();
			log_in(&mut tester);
			wait_for(
				&mut tester,
				&Finder::aria_role(Role::Link, "Household budget"),
			)
			.await;
			tester
				.get(&Finder::aria_role(Role::Link, "Personal budget"))
				.unwrap();
			// Business budgets are their own section of the same list.
			tester
				.get(&Finder::aria_role(Role::List, "Business budgets"))
				.unwrap();
			assert_eq!(navigation.current(), Route::Home);
			tester
				.tap(&Finder::aria_role(Role::Link, "Household budget"))
				.unwrap();
			wait_for(&mut tester, &Finder::test_id("plan-row-groceries")).await;
			assert_eq!(tester.query_all_by_text("£50.00").len(), 2);
			tester
				.get_by_role(Role::Heading, &today.format("%B %Y").to_string())
				.unwrap();
			tester
				.get_by_role(Role::Table, "Categories")
				.unwrap();
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Link, "Books"))
					.is_empty()
			);
			// The centre tab is Jot; writing nothing offers the form.
			tester.tap(&button("Jot")).unwrap();
			let by_hand = button("Add a transaction by hand");
			wait_for(&mut tester, &by_hand).await;
			tester.tap(&by_hand).unwrap();
			wait_for(&mut tester, &button("Account: Everyday card · GBP")).await;
			tester.tap(&button("Account: Everyday card · GBP")).unwrap();
			assert!(tester.query(&button("Unrelated · JPY")).unwrap().is_none());
			tester.tap(&button("Travel card · JPY")).unwrap();
			wait_for(&mut tester, &Finder::text("Entered in JPY. The conversion will use the rate recorded by the server.")).await;
			tester.tap(&Finder::test_id("register-draft-amount")).unwrap();
			assert!(tester.tap(&button("Decimal point")).is_err(), "JPY has no decimal places");
			for key in ["1", "2", "0", "0"] { tester.tap(&button(key)).unwrap(); }
			let date_button = |date: NaiveDate| button(&format!("Date: {}", date.format("%-d %b %Y")));
			tester.tap(&date_button(today)).unwrap();
			assert!(crate::navigation::handle_system_back());
			tester.pump();
			tester.get(&date_button(today)).unwrap();
			assert!(navigation.current().href().as_str().ends_with("sheet=add"));
			crate::components::calendar::select_date_for_test(&mut tester, "Date", Some(today), older);
			tester.get(&date_button(older)).unwrap();
			tester.tap(&button("Payee: Choose or type")).unwrap();
			tester.enter_text(&Finder::label("Payee"), "Market").unwrap();
			tester.tap(&button("Category: Choose category")).unwrap();
			let groceries = Finder::label("Groceries, £50.00 available");
			wait_for(&mut tester, &groceries).await;
			tester.tap(&groceries).unwrap();
			tester.get(&button("Account: Travel card · JPY")).unwrap();
			tester.get(&button("Category: Groceries")).unwrap();
			tester.get_by_text("¥1200").unwrap();
			tester.tap(&button("Save ¥1,200")).unwrap();
			wait_for_text_count(&mut tester, "Saved ¥1,200 at Market. Travel card has ¥8,800.", 2).await;
			tester.tap(&Finder::aria_role(Role::Link, "Plan")).unwrap();
			wait_for_text_count(&mut tester, "£43.80", 2).await;

			assert!(matches!(navigation.current(), Route::Plan(route) if route.entity_id == "home" && route.m.is_some()));
			// Tall enough for all of More, so what is missing is not just below.
			tester.resize(390.0, 1100.0).unwrap();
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
			// The list marks this budget, and choosing another keeps More.
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets?from=home&to=more"
			);
			// Personal and business budgets are listed together, by section.
			wait_for(&mut tester, &Finder::aria_role(Role::Link, "Studio Ltd")).await;
			tester
				.get(&Finder::aria_role(Role::List, "Personal budgets"))
				.unwrap();
			tester
				.get(&Finder::aria_role(Role::List, "Business budgets"))
				.unwrap();
			tester
				.tap(&Finder::aria_role(Role::Link, "Studio Ltd"))
				.unwrap();
			wait_for(&mut tester, &Finder::aria_role(Role::Link, "Books")).await;
			assert_eq!(navigation.current().href().as_str(), "/budgets/company/more");
			tester.tap(&Finder::aria_role(Role::Link, "Books")).unwrap();
			wait_for(
				&mut tester,
				&Finder::text("No posted balances for this period."),
			)
			.await;
			wait_for(&mut tester, &Finder::text("No lock date set")).await;
			tester.get(&button("Entries")).unwrap();
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets/company/books"
			);
			tester.tap(&button("Back to More")).unwrap();
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets/company/more"
			);
			// Switching went straight to More, so the list is what came before.
			assert_eq!(
				navigation.previous().unwrap().href().as_str(),
				"/budgets?from=home&to=more"
			);
			wait_for(&mut tester, &Finder::aria_role(Role::Link, "Books")).await;
			// Settings puts the budget and appearance above the account, so
			// Sign out is further down a phone's page.
			tester.resize(390.0, 2800.0).unwrap();
			tester.tap(&button("Sign out")).unwrap();
			tokio::time::timeout(Duration::from_secs(5), async {
				while navigation.current() != Route::Login {
					tokio::time::sleep(Duration::from_millis(10)).await;
					tester.pump();
				}
			})
			.await
			.expect("sign-out should reach the standalone sign-in route");
			wait_for(&mut tester, &button("Sign in")).await;
			log_in(&mut tester);
			// Someone with no budget is set up rather than shown an empty list.
			wait_for(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Set up your budget"),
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
		open_request(&home, month("home", Some(5000), 0)),
	]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::parse("/").unwrap());
			let mut tester = mount(navigation.clone(), session);
			tester
				.tap(&Finder::aria_role(Role::Link, "I already have an account"))
				.unwrap();
			log_in(&mut tester);
			wait_for(&mut tester, &Finder::aria_role(Role::Table, "Categories")).await;
			tester.get_by_text("Household budget").unwrap();
			assert_eq!(tester.query_all_by_text("£50.00").len(), 2);
			assert_eq!(
				navigation.current().href().as_str(),
				format!("/budgets/home/plan?m={}", month_day(1).get(..7).unwrap())
			);
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn expired_spending_session_signs_in_again_on_the_same_route() {
	let path = "/budgets/home/accounts?sheet=add";
	let (session, server) = fixture(vec![(
		"account/list",
		json!({"entityId":"home"}),
		"401 Unauthorized",
		Value::Null,
	)]);
	session.sign_in(serde_json::from_value(credentials()).unwrap());
	let navigation = Navigation::new(Route::parse("/budgets/home/spending").unwrap());

	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(navigation.clone(), session);
			wait_for(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Sign in again"),
			)
			.await;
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
			for (label, value, press, pending) in [
				("Email", "kit@example.test", "Send a code", "Sending…"),
				("Verification code", "004321", "Continue", "Checking…"),
				(
					"Password",
					"fixture-password",
					"Create account",
					"Creating your account…",
				),
			] {
				let field = Finder::label(label);
				wait_for(&mut tester, &field).await;
				assert_eq!(tester.get(&field).unwrap().frame.height, 44.0);
				tester.enter_text(&field, value).unwrap();
				tester.tap(&button(press)).unwrap();
				assert_pending(&mut tester, pending);
			}
			wait_for(
				&mut tester,
				&Finder::aria_role(Role::Heading, "Set up your budget"),
			)
			.await;
		})
		.await;

	server.join().unwrap();
}

fn plan_month(id: &str) -> Value {
	let mut out = month(id, Some(15_000), 0);
	out["summary"]["readyToAssignMinor"] = json!(100_000);
	out["summary"]["allocatedMinor"] = json!(27_000);
	let row = &mut out["envelopes"][0];
	row["allocatedMinor"] = json!(20_000);
	row["activityMinor"] = json!(-5000);
	row["goalUnderfundedMinor"] = json!(10_000);
	row["goal"] = json!({
		"id":"groceries-target", "entityId":id, "envelopeId":"groceries",
		"kind":"monthlyFunding", "amountMinor":30_000, "createdAt":"now", "updatedAt":"now"
	});
	let mut gifts = row.clone();
	gifts["envelope"]["id"] = json!("gifts");
	gifts["envelope"]["name"] = json!("Gifts");
	gifts["envelope"]["sortOrder"] = json!(1);
	gifts["goal"]["id"] = json!("gifts-target");
	gifts["goal"]["envelopeId"] = json!("gifts");
	gifts["allocatedMinor"] = json!(2000);
	gifts["activityMinor"] = json!(0);
	gifts["availableMinor"] = json!(2000);
	gifts["goalUnderfundedMinor"] = json!(28_000);
	let mut eating = gifts.clone();
	eating["envelope"]["id"] = json!("eating");
	eating["envelope"]["name"] = json!("Eating out");
	eating["envelope"]["sortOrder"] = json!(2);
	eating["goal"] = Value::Null;
	eating["allocatedMinor"] = json!(5000);
	eating["activityMinor"] = json!(-7650);
	eating["availableMinor"] = json!(-2650);
	eating["goalUnderfundedMinor"] = json!(0);
	out["envelopes"]
		.as_array_mut()
		.unwrap()
		.extend([gifts, eating]);
	out
}

fn move_request(from: Option<&str>, to: Option<&str>, minor: i64) -> Value {
	json!({"entityId":"home","month":month_key(),"fromEnvelopeId":from,"toEnvelopeId":to,"amountMinor":minor})
}

fn assign_snapshot(mut snapshot: Value, index: usize, delta: i64) -> Value {
	for key in ["allocatedMinor", "availableMinor"] {
		let previous = snapshot["envelopes"][index][key].as_i64().unwrap();
		snapshot["envelopes"][index][key] = json!(previous + delta);
	}
	if !snapshot["envelopes"][index]["goal"].is_null() {
		let short = snapshot["envelopes"][index]["goalUnderfundedMinor"]
			.as_i64()
			.unwrap();
		snapshot["envelopes"][index]["goalUnderfundedMinor"] = json!((short - delta).max(0));
	}
	let before = snapshot["summary"]["readyToAssignMinor"].as_i64().unwrap();
	snapshot["summary"]["readyToAssignMinor"] = json!(before - delta);
	snapshot
}

fn plan_fixture(
	initial: &Value,
	more: impl IntoIterator<Item = (&'static str, Value, &'static str, Value)>,
) -> (session::Session, std::thread::JoinHandle<()>) {
	let exchanges = [
		open_request(&entity("home", "Home"), initial.clone()),
	]
	.into_iter()
	.chain(more)
	.collect();
	let (session, server) = fixture(exchanges);
	session.sign_in(serde_json::from_value(credentials()).unwrap());
	(session, server)
}

async fn plan_save_settles(tester: &mut WidgetTester) {
	tokio::time::timeout(Duration::from_secs(5), async {
		while tester.tree().contains("Saving…") {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	})
	.await
	.unwrap();
}

fn plan_navigation() -> Navigation {
	Navigation::new(Route::parse("/budgets/home/plan").unwrap())
}

#[tokio::test(flavor = "current_thread")]
async fn plan_typing_sends_a_delta_and_undo_reverses_only_that_delta() {
	let initial = plan_month("home");
	let assigned = assign_snapshot(initial.clone(), 0, 5000);
	let (session, server) = plan_fixture(
		&initial,
		[
			ok(
				"budget/moveMoney",
				move_request(None, Some("groceries"), 5000),
				assigned,
			),
			ok(
				"budget/moveMoney",
				move_request(Some("groceries"), None, 5000),
				initial.clone(),
			),
		],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session.clone());
			// What the Edit menu offers, other than the budget's own items.
			let edit_menu = || {
				crate::commands::available(&navigation, Some(&session))
					.split(',')
					.filter(|word| matches!(*word, "undo" | "redo"))
					.map(str::to_owned)
					.collect::<Vec<_>>()
			};
			// A window wide enough for the table types into a field, not the
			// phone keypad.
			crate::navigation::TEST_WIDTH.set(1024.0);
			tester.resize(1024.0, 768.0).unwrap();
			let before = button("Assigned £200.00 to Groceries. Press to change.");
			wait_for(&mut tester, &before).await;
			assert!(edit_menu().is_empty(), "nothing to undo or redo yet");
			tester.tap(&before).unwrap();
			tester
				.enter_text(&Finder::test_id("plan-assigned-editor"), "+100/2")
				.unwrap();
			// What the sum comes to takes the hint's line.
			let hint = tester.get(&Finder::test_id("plan-assigned-hint")).unwrap();
			assert_eq!(hint.props.text.as_deref(), Some("= £250.00"));
			tester.tap(&button("Save")).unwrap();
			wait_for(&mut tester, &button("Undo")).await;
			tester
				.get(&button("Assigned £250.00 to Groceries. Press to change."))
				.unwrap();
			assert_eq!(edit_menu(), ["undo"]);
			tester.tap(&button("Undo")).unwrap();
			plan_save_settles(&mut tester).await;
			wait_for(&mut tester, &before).await;
			assert_eq!(edit_menu(), ["redo"]);
		})
		.await;
	server.join().unwrap();
}

/// A new budget gets a three-step first-payday coach inline above its plan:
/// steps finish from the budget's own state, any can be skipped, the coach
/// can be hidden, and the plan stays usable around it.
#[tokio::test(flavor = "current_thread")]
async fn plan_coaches_a_new_budget_through_its_first_payday() {
	let mut fresh = plan_month("home");
	for row in fresh["envelopes"].as_array_mut().unwrap() {
		row["allocatedMinor"] = json!(0);
		row["activityMinor"] = json!(0);
		row["availableMinor"] = json!(0);
		row["goalUnderfundedMinor"] = json!(0);
		row["goal"] = Value::Null;
	}
	fresh["summary"]["allocatedMinor"] = json!(0);
	let (session, server) = plan_fixture(&fresh, []);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session);
			let coach = Finder::test_id("plan-first-payday");
			wait_for(&mut tester, &coach).await;
			// Money is waiting, so the first step is done and the second is next.
			tester
				.get(&Finder::label("Step 1 of 3, Record your pay, done"))
				.unwrap();
			tester
				.get(&Finder::label("Step 2 of 3, Give every pound a job, next"))
				.unwrap();
			// It never blocks: the plan's own controls stay in reach.
			tester
				.get(&Finder::test_id("plan-category-groceries"))
				.unwrap();
			tester.get(&button("Add group")).unwrap();
			tester
				.tap(&button("Skip step 2: Give every pound a job"))
				.unwrap();
			tester
				.get(&Finder::label("Step 3 of 3, Plan for what's coming, next"))
				.unwrap();
			tester.tap(&button("Set a target")).unwrap();
			assert!(matches!(
				navigation.current(),
				Route::Plan(plan) if plan.sheet.as_deref() == Some("target:groceries")
			));
			tester.tap(&button("Close")).unwrap();
			tester.tap(&button("Hide these tips")).unwrap();
			assert!(tester.query(&coach).unwrap().is_none());
		})
		.await;
	server.join().unwrap();
}

/// A phone types the amount on the app keypad, which stays in view with the
/// figure until Save.
#[tokio::test(flavor = "current_thread")]
async fn plan_phone_types_the_assigned_amount_on_the_keypad() {
	let initial = plan_month("home");
	let assigned = assign_snapshot(initial.clone(), 0, 5000);
	let first = format!("{}T00:00:00.000Z", month_day(1));
	let last = chrono::NaiveDate::parse_from_str(&month_day(1), "%Y-%m-%d")
		.unwrap()
		.checked_add_months(chrono::Months::new(1))
		.unwrap()
		.pred_opt()
		.unwrap();
	let (session, server) = plan_fixture(
		&initial,
		[
			ok(
				"transaction/list",
				json!({"query":{
					"entityId":"home","envelopeId":"groceries",
					"fromDate":first,"toDate":format!("{last}T00:00:00.000Z"),
					"uncategorizedOnly":false,"limit":5
				}}),
				json!({"items":[],"nextCursor":null}),
			),
			ok(
				"budget/moveMoney",
				move_request(None, Some("groceries"), 5000),
				assigned,
			),
		],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			// The category sheet carries the assigned field on a phone.
			let navigation =
				Navigation::new(Route::parse("/budgets/home/plan?cat=groceries").unwrap());
			let mut tester = mount(navigation, session);
			let before = button("Assigned £200.00 to Groceries. Press to change.");
			wait_for(&mut tester, &before).await;
			tester.tap(&before).unwrap();
			assert!(
				tester
					.query(&Finder::test_id("plan-assigned-editor"))
					.unwrap()
					.is_none(),
				"no system keyboard field on a phone"
			);
			// The first key replaces the figure shown, as on a calculator.
			tester
				.get(&Finder::aria_role(Role::TextBox, "Assigned amount £200.00"))
				.unwrap();
			for key in ["2", "5", "0"] {
				tester.tap(&button(key)).unwrap();
			}
			tester
				.get(&Finder::aria_role(Role::TextBox, "Assigned amount £250"))
				.unwrap();
			for key in ["Minus", "5", "0", "Plus", "5", "0"] {
				tester.tap(&button(key)).unwrap();
			}
			tester
				.get(&Finder::aria_role(
					Role::TextBox,
					"Assigned amount £250 − 50 + 50",
				))
				.unwrap();
			let keypad = tester.get(&Finder::test_id("amount-keypad")).unwrap().frame;
			assert!(keypad.y + keypad.height <= 844.0, "{keypad:?}");
			// The keypad's own Done key saves the figure, beside the digits.
			assert!(
				tester.query(&button("Save")).unwrap().is_none(),
				"a phone saves with the keypad's Done"
			);
			tester.tap(&button("Done")).unwrap();
			wait_for(&mut tester, &button("Undo")).await;
			tester
				.get(&button("Assigned £250.00 to Groceries. Press to change."))
				.unwrap();
		})
		.await;
	server.join().unwrap();
}

/// Back, from the system on Android and from Go > Back on the Mac, closes
/// the open sheet, then the selection, then leaves the screen; Escape closes
/// the same things in the same order and never leaves. The Mac menu offers
/// Back only while there is something for it to do.
#[tokio::test(flavor = "current_thread")]
async fn back_closes_the_sheet_then_the_selection_then_the_screen() {
	use crate::commands::Command;
	use crate::commands::available;
	use crate::commands::run;

	let initial = plan_month("home");
	let first = format!("{}T00:00:00.000Z", month_day(1));
	let last = chrono::NaiveDate::parse_from_str(&month_day(1), "%Y-%m-%d")
		.unwrap()
		.checked_add_months(chrono::Months::new(1))
		.unwrap()
		.pred_opt()
		.unwrap();
	let list = ok(
		"transaction/list",
		json!({"query":{
			"entityId":"home","envelopeId":"groceries",
			"fromDate":first,"toDate":format!("{last}T00:00:00.000Z"),
			"uncategorizedOnly":false,"limit":5
		}}),
		json!({"items":[],"nextCursor":null}),
	);
	// The sheet remembers the category's activity for the month, so
	// opening it again asks for nothing more.
	let (session, server) = plan_fixture(&initial, [list]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let plan = "/budgets/home/plan";
			let selected = "/budgets/home/plan?cat=groceries";
			let filling = "/budgets/home/plan?cat=groceries&sheet=fill";
			let navigation = Navigation::new(Route::parse(plan).unwrap());
			let mut tester = mount(navigation.clone(), session.clone());
			wait_for(&mut tester, &button("More actions for Groceries")).await;
			assert!(
				!available(&navigation, Some(&session))
					.split(',')
					.any(|word| word == "back")
			);
			assert!(
				available(&navigation, Some(&session))
					.split(',')
					.any(|word| word == "budget")
			);
			navigation.navigate(Route::parse(selected).unwrap());
			navigation.navigate(Route::parse(filling).unwrap());
			wait_for(&mut tester, &Finder::test_id("plan-sheet-panel")).await;
			// The sheet's read of the month is answered before Back closes
			// it, so no request is left half sent when the test ends.
			tokio::time::timeout(Duration::from_secs(5), async {
				while !server.is_finished() {
					tokio::time::sleep(Duration::from_millis(10)).await;
					tester.pump();
				}
			})
			.await
			.expect("the sheet read the category's month");
			assert!(
				available(&navigation, Some(&session))
					.split(',')
					.any(|word| word == "back")
			);

			// Escape closes the sheet, then the selection, then nothing.
			assert!(run(Command::Close, &navigation, Some(&session)));
			tester.pump();
			assert_eq!(navigation.current().href().as_str(), selected);
			wait_for(&mut tester, &button("Close category")).await;
			assert!(run(Command::Close, &navigation, Some(&session)));
			tester.pump();
			assert_eq!(navigation.current().href().as_str(), plan);
			assert!(!run(Command::Close, &navigation, Some(&session)));
			assert_eq!(navigation.current().href().as_str(), plan);

			// Back does the same, then leaves the screen; with nowhere left
			// to go, it says so, and Android leaves the app.
			navigation.navigate(Route::parse(selected).unwrap());
			navigation.navigate(Route::parse(filling).unwrap());
			wait_for(&mut tester, &Finder::test_id("plan-sheet-panel")).await;
			assert!(run(Command::Back, &navigation, Some(&session)));
			tester.pump();
			assert_eq!(navigation.current().href().as_str(), selected);
			wait_for(&mut tester, &button("Close category")).await;
			assert!(run(Command::Back, &navigation, Some(&session)));
			tester.pump();
			assert_eq!(navigation.current().href().as_str(), plan);
			// Then the screen the app opened on, which has since written its
			// month into the address.
			assert!(run(Command::Back, &navigation, Some(&session)));
			tester.pump();
			let opened = navigation.current().href();
			assert!(
				opened.as_str().starts_with(plan) && !opened.as_str().contains("cat="),
				"{opened:?}"
			);
			assert!(!run(Command::Back, &navigation, Some(&session)));
		})
		.await;
	server.join().unwrap();
}

/// Back with the phone's keypad open in the category sheet puts the keypad
/// away and keeps the sheet; the next Back closes the sheet. The figure
/// typed is dropped, as Escape drops it.
#[tokio::test(flavor = "current_thread")]
async fn back_puts_the_keypad_away_before_the_sheet() {
	let initial = plan_month("home");
	let first = format!("{}T00:00:00.000Z", month_day(1));
	let last = chrono::NaiveDate::parse_from_str(&month_day(1), "%Y-%m-%d")
		.unwrap()
		.checked_add_months(chrono::Months::new(1))
		.unwrap()
		.pred_opt()
		.unwrap();
	let (session, server) = plan_fixture(
		&initial,
		[ok(
			"transaction/list",
			json!({"query":{
				"entityId":"home","envelopeId":"groceries",
				"fromDate":first,"toDate":format!("{last}T00:00:00.000Z"),
				"uncategorizedOnly":false,"limit":5
			}}),
			json!({"items":[],"nextCursor":null}),
		)],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			let selected = "/budgets/home/plan?cat=groceries";
			let navigation = Navigation::new(Route::parse(selected).unwrap());
			let mut tester = mount(navigation.clone(), session);
			let assigned = button("Assigned £200.00 to Groceries. Press to change.");
			wait_for(&mut tester, &assigned).await;
			tester.tap(&assigned).unwrap();
			tester.tap(&button("9")).unwrap();
			tester.get(&Finder::test_id("amount-keypad")).unwrap();

			assert!(crate::navigation::handle_system_back());
			tester.pump();
			assert!(
				tester
					.query(&Finder::test_id("amount-keypad"))
					.unwrap()
					.is_none(),
				"the keypad is put away"
			);
			assert!(
				navigation
					.current()
					.href()
					.as_str()
					.contains("cat=groceries")
			);
			tester.get(&button("Close category")).unwrap();
			tester.get(&assigned).unwrap();

			assert!(crate::navigation::handle_system_back());
			tester.pump();
			assert!(!navigation.current().href().as_str().contains("cat="));

			// The sheet asked for the category's recent activity as it
			// opened; let that answer arrive before the screen goes.
			tokio::time::timeout(Duration::from_secs(5), async {
				while !server.is_finished() {
					tokio::time::sleep(Duration::from_millis(10)).await;
					tester.pump();
				}
			})
			.await
			.expect("the sheet asked for its activity");
		})
		.await;
	server.join().unwrap();
}

/// The Mac menu's commands go where the sidebar and shortcuts go, and say
/// when they do nothing, so the menu can be honest about them.
#[tokio::test(flavor = "current_thread")]
async fn menu_commands_open_screens_and_offer_only_what_applies() {
	use crate::commands::Command;
	use crate::commands::Section;
	use crate::commands::available;
	use crate::commands::run;

	let initial = plan_month("home");
	let (session, server) = plan_fixture(&initial, []);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session.clone());
			wait_for(&mut tester, &button("More actions for Groceries")).await;
			let words = available(&navigation, Some(&session));
			let words: Vec<_> = words.split(',').collect();
			// A household keeps no books; a plan with nothing changed yet has
			// nothing to undo or redo; a 390-point window has no full sidebar
			// to toggle.
			assert_eq!(words, ["budget"]);

			assert!(!run(
				Command::Show(Section::Books),
				&navigation,
				Some(&session)
			));
			assert!(!run(Command::NewEntry, &navigation, Some(&session)));
			assert!(!run(Command::ToggleSidebar, &navigation, Some(&session)));
			assert!(
				!run(Command::Show(Section::Plan), &navigation, Some(&session)),
				"already there"
			);
			assert!(run(Command::Settings, &navigation, Some(&session)));
			assert_eq!(navigation.current().href().as_str(), "/budgets/home/more");
			assert!(run(
				Command::Show(Section::Taxes),
				&navigation,
				Some(&session)
			));
			assert_eq!(navigation.current().href().as_str(), "/budgets/home/tax");
			assert!(run(Command::NewTransaction, &navigation, Some(&session)));
			assert_eq!(
				navigation.current().href().as_str(),
				"/budgets/home/accounts?sheet=add"
			);
			assert!(run(Command::Back, &navigation, Some(&session)));

			assert_eq!(
				Command::parse("key:m:k"),
				Some(Command::Key(leptoskit::native::KeyPress::new("k").meta()))
			);
			// The Mac's ⌘K reaches the app's primary-key search shortcut,
			// whichever modifier the app reads as primary.
			let Some(Command::Key(search)) = Command::parse("key:p:k") else {
				panic!("key:p:k is a key");
			};
			assert!(search.is_primary());
			assert_eq!(
				Command::parse("show:guide"),
				Some(Command::Show(Section::Guide))
			);
			assert_eq!(Command::parse("show:elsewhere"), None);
			assert_eq!(Command::parse("key:q:k"), None);
			assert_eq!(Command::parse("key:m:"), None);
		})
		.await;
	server.join().unwrap();
}

/// The Mac's Go > Search… (⌘K) opens Jot, drawn open as a native host draws
/// it, which reads the budget's accounts, month and payees.
#[tokio::test(flavor = "current_thread")]
async fn menu_search_opens_jot() {
	use crate::commands::Command;
	use crate::commands::run;

	let initial = plan_month("home");
	let (session, server) = fixture_requests(
		vec![
			open_request(&entity("home", "Home"), initial.clone()),
			ok("account/list", json!({"entityId":"home"}), json!([])),
			month_request("home", initial),
			ok("payee/list", json!({"entityId":"home"}), json!([])),
		],
		false,
	);
	session.sign_in(serde_json::from_value(credentials()).unwrap());
	crate::components::ledger_layout::IN_APP_SHEETS.set(true);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session.clone());
			wait_for(&mut tester, &button("More actions for Groceries")).await;
			assert_eq!(Command::parse("search"), Some(Command::Search));
			assert!(run(Command::Search, &navigation, Some(&session)));
			wait_for(&mut tester, &Finder::test_id("jot-pad")).await;
			// Drawn in the app, Jot's sheet is a view: the initial focus it
			// asks for must not leave it a closed overlay, which shows nothing.
			let pad = tester.get(&Finder::test_id("jot-pad")).unwrap();
			assert_eq!(pad.kind, leptoskit::native::NativeKind::View);
			assert!(pad.props.overlay.is_none(), "Jot is drawn open");
			tokio::time::timeout(Duration::from_secs(5), async {
				while !server.is_finished() {
					tokio::time::sleep(Duration::from_millis(10)).await;
					tester.pump();
				}
			})
			.await
			.expect("Jot read the budget's names");
		})
		.await;
	crate::components::ledger_layout::IN_APP_SHEETS.set(false);
	server.join().unwrap();
}

/// A change made in an open sheet reports itself in that sheet: the page's
/// notice would sit behind the sheet, its Undo out of sight and reach. This
/// holds where the host presents the sheet and where the app draws it.
#[tokio::test(flavor = "current_thread")]
async fn plan_undo_stays_above_the_open_category_sheet() {
	for in_app in [false, true] {
		let initial = plan_month("home");
		let assigned = assign_snapshot(initial.clone(), 0, 5000);
		let first = format!("{}T00:00:00.000Z", month_day(1));
		let last = chrono::NaiveDate::parse_from_str(&month_day(1), "%Y-%m-%d")
			.unwrap()
			.checked_add_months(chrono::Months::new(1))
			.unwrap()
			.pred_opt()
			.unwrap();
		let (session, server) = plan_fixture(
			&initial,
			[
				ok(
					"transaction/list",
					json!({"query":{
						"entityId":"home","envelopeId":"groceries",
						"fromDate":first,"toDate":format!("{last}T00:00:00.000Z"),
						"uncategorizedOnly":false,"limit":5
					}}),
					json!({"items":[],"nextCursor":null}),
				),
				ok(
					"budget/moveMoney",
					move_request(None, Some("groceries"), 5000),
					assigned,
				),
				ok(
					"budget/moveMoney",
					move_request(Some("groceries"), None, 5000),
					initial.clone(),
				),
			],
		);
		crate::components::ledger_layout::IN_APP_SHEETS.set(in_app);
		tokio::task::LocalSet::new()
			.run_until(async {
				let navigation =
					Navigation::new(Route::parse("/budgets/home/plan?cat=groceries").unwrap());
				let mut tester = mount(navigation.clone(), session);
				let before = button("Assigned £200.00 to Groceries. Press to change.");
				wait_for(&mut tester, &before).await;
				tester.tap(&before).unwrap();
				for key in ["2", "5", "0"] {
					tester.tap(&button(key)).unwrap();
				}
				tester.tap(&button("Done")).unwrap();
				wait_for(&mut tester, &button("Undo")).await;
				tester.get(&Finder::test_id("nest-save")).unwrap();

				// The notice is inside the sheet, under its header, and the
				// page beneath keeps none of its own.
				let panel = tester
					.get(&Finder::test_id("plan-sheet-panel"))
					.unwrap()
					.frame;
				let toast = tester.get(&Finder::test_id("plan-toast")).unwrap().frame;
				let undo = tester.get(&button("Undo")).unwrap().frame;
				for frame in [toast, undo] {
					assert!(
						frame.y >= panel.y
							&& frame.y + frame.height <= panel.y + panel.height
							&& frame.x >= panel.x
							&& frame.x + frame.width <= panel.x + panel.width,
						"in_app {in_app}: {frame:?} is outside the sheet {panel:?}"
					);
				}
				let header = tester.get(&button("Close category")).unwrap().frame;
				assert!(toast.y >= header.y + header.height, "in_app {in_app}");
				assert_eq!(
					tester.find_all(&Finder::test_id("plan-toast")).len(),
					1,
					"in_app {in_app}: one notice"
				);

				// Undo there puts the figure back, with the sheet still open.
				tester.tap(&button("Undo")).unwrap();
				plan_save_settles(&mut tester).await;
				assert!(tester.query(&Finder::test_id("nest-save")).unwrap().is_none());
				wait_for(
					&mut tester,
					&button("Assigned £200.00 to Groceries. Press to change."),
				)
				.await;
				assert!(
					navigation
						.current()
						.href()
						.as_str()
						.contains("cat=groceries")
				);
				tester.get(&Finder::test_id("plan-sheet-panel")).unwrap();
			})
			.await;
		crate::components::ledger_layout::IN_APP_SHEETS.set(false);
		server.join().unwrap();
	}
}

#[tokio::test(flavor = "current_thread")]
async fn plan_assignment_refusal_keeps_the_entered_amount_and_retries_the_same_delta() {
	let initial = plan_month("home");
	let request = move_request(Some("groceries"), None, 2000);
	let (session, server) = plan_fixture(
		&initial,
		[
			(
				"budget/moveMoney",
				request.clone(),
				"400 Bad Request",
				json!({}),
			),
			ok(
				"budget/moveMoney",
				request,
				assign_snapshot(initial.clone(), 0, -2000),
			),
		],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(plan_navigation(), session);
			// A window wide enough for the table types into a field, not the
			// phone keypad.
			crate::navigation::TEST_WIDTH.set(1024.0);
			tester.resize(1024.0, 768.0).unwrap();
			let assign = button("Assigned £200.00 to Groceries. Press to change.");
			wait_for(&mut tester, &assign).await;
			tester.tap(&assign).unwrap();
			tester
				.enter_text(&Finder::test_id("plan-assigned-editor"), "-20")
				.unwrap();
			tester.tap(&button("Save")).unwrap();
			wait_for(&mut tester, &button("Try again")).await;
			tester
				.get(&button("Assigned £180.00 to Groceries. Press to change."))
				.unwrap();
			tester.get_by_text("Not saved.").unwrap();
			tester.tap(&button("Try again")).unwrap();
			wait_for(&mut tester, &button("Undo")).await;
			assert!(tester.query(&button("Try again")).unwrap().is_none());
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn plan_fill_previews_then_reports_the_exact_partial_result_and_reverses_it() {
	let initial = plan_month("home");
	let (session, server) = plan_fixture(
		&initial,
		[
			ok(
				"budget/moveMoney",
				move_request(None, Some("groceries"), 10_000),
				assign_snapshot(initial.clone(), 0, 10_000),
			),
			(
				"budget/moveMoney",
				move_request(None, Some("gifts"), 28_000),
				"400 Bad Request",
				json!({}),
			),
			ok(
				"budget/moveMoney",
				move_request(Some("groceries"), None, 10_000),
				initial.clone(),
			),
		],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session);
			let open = button("Fill what's needed");
			tester.resize(390.0, 1100.0).unwrap();
			wait_for(&mut tester, &open).await;
			tester.tap(&open).unwrap();
			tester.get_by_text("£1,000.00 → £620.00").unwrap();
			assert!(navigation.current().href().as_str().contains("sheet=fill"));
			tester.tap(&button("Fill 2 categories · £380.00")).unwrap();
			wait_for_text_count(
				&mut tester,
				"Saved £100.00 to Groceries. Not saved: £280.00 to Gifts. £900.00 ready to assign.",
				2,
			)
			.await;
			assert!(tester.query(&Finder::test_id("nest-save")).unwrap().is_none());
			tester.tap(&button("Undo")).unwrap();
			plan_save_settles(&mut tester).await;
			wait_for(&mut tester, &Finder::text("£1,000.00")).await;
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn plan_covers_in_one_step_and_can_undo() {
	let initial = plan_month("home");
	let (session, server) = plan_fixture(
		&initial,
		[
			ok(
				"budget/moveMoney",
				move_request(None, Some("eating"), 2650),
				assign_snapshot(initial.clone(), 2, 2650),
			),
			ok(
				"budget/moveMoney",
				move_request(Some("eating"), None, 2650),
				initial.clone(),
			),
		],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			// The Plan's own Cover controls open Jot's note (see the Jot
			// tests); the register's "Cover it" still opens this sheet by its
			// address.
			let navigation =
				Navigation::new(Route::parse("/budgets/home/plan?sheet=cover:eating").unwrap());
			let mut tester = mount(navigation, session);
			let over = button("Cover the overspending on Eating out");
			wait_for(&mut tester, &Finder::text("£1,000.00 → £973.50")).await;
			tester.get_by_text("£1,000.00 → £973.50").unwrap();
			assert_eq!(tester.query_all_by_text("-£26.50 → £0.00").len(), 2);
			tester
				.tap(&button("Cover £26.50 from Ready to assign"))
				.unwrap();
			wait_for(&mut tester, &button("Undo")).await;
			tester.tap(&button("Undo")).unwrap();
			plan_save_settles(&mut tester).await;
			wait_for(&mut tester, &over).await;
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn plan_filters_collapse_and_keep_the_month_in_the_address() {
	let initial = plan_month("home");
	let (session, server) = plan_fixture(&initial, []);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session);
			wait_for(&mut tester, &button("All (3)")).await;
			assert!(navigation.current().href().as_str().contains("m="));
			tester.get(&button("Needs money (2)")).unwrap();
			tester.get(&button("Overspent (1)")).unwrap();
			tester.get(&button("Money available (2)")).unwrap();
			tester.tap(&button("Overspent (1)")).unwrap();
			assert!(navigation.current().href().as_str().contains("f=over"));
			assert!(
				tester
					.query(&Finder::test_id("plan-row-groceries"))
					.unwrap()
					.is_none()
			);
			tester.get(&Finder::test_id("plan-row-eating")).unwrap();
			tester.tap(&button("Everyday")).unwrap();
			assert!(
				tester
					.query(&Finder::test_id("plan-row-eating"))
					.unwrap()
					.is_none()
			);
			tester.tap(&button("Everyday")).unwrap();
			tester.get(&Finder::test_id("plan-row-eating")).unwrap();
			tester.tap(&button("All (3)")).unwrap();
			tester.get(&Finder::test_id("plan-row-groceries")).unwrap();
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn plan_adds_groups_and_categories_through_the_catalogue() {
	let initial = plan_month("home");
	let group = json!({"id":"holidays","entityId":"home","name":"Holidays","sortOrder":1,"isHidden":false,"createdAt":"now","updatedAt":"now"});
	let mut grouped = initial.clone();
	grouped["categories"]
		.as_array_mut()
		.unwrap()
		.push(group.clone());
	let mut extended = grouped.clone();
	let envelope = json!({"id":"tickets","entityId":"home","categoryId":"holidays","name":"Tickets","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"});
	extended["envelopes"].as_array_mut().unwrap().push(json!({
		"envelope":envelope, "carryoverMinor":0, "allocatedMinor":0, "activityMinor":0, "availableMinor":0, "goalUnderfundedMinor":0
	}));
	let (session, server) = plan_fixture(
		&initial,
		[
			ok(
				"category/create",
				json!({"entityId":"home","name":"Holidays"}),
				group,
			),
			month_request("home", grouped),
			ok(
				"envelope/create",
				json!({"categoryId":"holidays","name":"Tickets","note":null,"taxCategoryCode":null}),
				envelope,
			),
			month_request("home", extended),
		],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(plan_navigation(), session);
			wait_for(&mut tester, &button("Add group")).await;
			tester.tap(&button("Add group")).unwrap();
			tester
				.enter_text(&Finder::label("Group name"), "Holidays")
				.unwrap();
			tester.tap(&Finder::test_id("plan-structure-save")).unwrap();
			tester.resize(390.0, 1400.0).unwrap();
			let more = button("More actions for Holidays");
			wait_for(&mut tester, &more).await;
			// Closing the sheet hands focus back to the control that opened it.
			assert!(
				tester
					.find(&button("Add group"))
					.unwrap()
					.props
					.focus_request
					.is_some()
			);
			tester.tap(&more).unwrap();
			tester.tap(&button("Add a category")).unwrap();
			let name = Finder::label("Category name");
			tester.enter_text(&name, "Tickets").unwrap();
			// Cmd-Enter in the form does what its primary action does.
			let mut command_enter = leptoskit::native::KeyPress::new("Enter");
			command_enter.meta = true;
			tester.press_key(&name, command_enter).unwrap();
			wait_for(&mut tester, &Finder::test_id("plan-row-tickets")).await;
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn plan_category_address_closes_before_leaving_and_docks_when_resized() {
	let initial = plan_month("home");
	let first = format!("{}T00:00:00.000Z", month_day(1));
	let last = chrono::NaiveDate::parse_from_str(&month_day(1), "%Y-%m-%d")
		.unwrap()
		.checked_add_months(chrono::Months::new(1))
		.unwrap()
		.pred_opt()
		.unwrap();
	let activity = |items: Vec<Value>| {
		ok(
			"transaction/list",
			json!({"query":{
				"entityId":"home","envelopeId":"groceries",
				"fromDate":first,"toDate":format!("{last}T00:00:00.000Z"),
				"uncategorizedOnly":false,"limit":5
			}}),
			json!({"items":items,"nextCursor":null}),
		)
	};
	let mut purchase = posted("bank", "Everyday card", "GBP", -4500, "Market groceries");
	purchase["lines"] = json!([{"envelopeId":"groceries","amountMinor":-4500}]);
	let (session, server) = plan_fixture(&initial, [activity(vec![purchase]), activity(vec![])]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session);
			let category = Finder::test_id("plan-category-groceries");
			wait_for(&mut tester, &category).await;
			let banner = tester.get(&Finder::test_id("plan-banner")).unwrap().frame;
			let page = tester.get(&Finder::test_id("plan-scroll")).unwrap().frame;
			assert!(banner.y + banner.height < page.y + 0.5);
			tester.tap(&category).unwrap();
			assert!(tester.describe().contains("Loading recent activity"));
			wait_for_tree_text(&mut tester, "Market groceries").await;
			assert!(!tester.describe().contains("Loading recent activity"));
			assert!(
				navigation
					.current()
					.href()
					.as_str()
					.contains("cat=groceries")
			);
			let sheet = tester.get(&Finder::test_id("plan-sheet")).unwrap().frame;
			assert!(sheet.width >= 390.0 - 0.5);
			tester.resize(1024.0, 768.0).unwrap();
			tester.get(&Finder::test_id("plan-sheet")).unwrap();
			tester.resize(1440.0, 900.0).unwrap();
			let dock = tester
				.get(&Finder::test_id("plan-inspector"))
				.unwrap()
				.frame;
			assert_eq!(dock.width, 360.0);
			tester.resize(390.0, 844.0).unwrap();
			assert!(crate::navigation::handle_system_back());
			tester.pump();
			assert!(matches!(navigation.current(), Route::Plan(plan) if plan.cat.is_none()));
			tester.tap(&category).unwrap();
			wait_for_tree_text(&mut tester, "No recent activity.").await;
			tester
				.press_key(
					&button("Close category"),
					leptoskit::native::KeyPress {
						key: "Escape".into(),
						ctrl: false,
						alt: false,
						shift: false,
						meta: false,
					},
				)
				.unwrap();
			assert!(matches!(navigation.current(), Route::Plan(plan) if plan.cat.is_none()));
		})
		.await;
	server.join().unwrap();
}

fn month_day(day: u32) -> String {
	let month = month_key();
	let date = NaiveDate::from_ymd_opt(month / 100, (month % 100) as u32, day).unwrap();
	date.format("%Y-%m-%d").to_string()
}

#[tokio::test(flavor = "current_thread")]
async fn plan_move_checks_precision_keeps_its_draft_and_reverses_a_transfer() {
	let initial = plan_month("home");
	let moved = assign_snapshot(assign_snapshot(initial.clone(), 0, -2000), 1, 2000);
	let (session, server) = plan_fixture(
		&initial,
		[
			ok(
				"budget/moveMoney",
				move_request(Some("groceries"), Some("gifts"), 2000),
				moved,
			),
			ok(
				"budget/moveMoney",
				move_request(Some("gifts"), Some("groceries"), 2000),
				initial.clone(),
			),
		],
	);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = plan_navigation();
			let mut tester = mount(navigation.clone(), session);
			let category = Finder::test_id("plan-category-groceries");
			wait_for(&mut tester, &category).await;
			let plan = match navigation.current() {
				Route::Plan(plan) => plan,
				_ => unreachable!(),
			};
			// Precision is checked where the amount is typed into a field; the
			// phone keypad cannot take a third decimal at all.
			crate::navigation::TEST_WIDTH.set(1024.0);
			navigation.navigate(crate::routes::Plan {
				sheet: Some("move:groceries".into()),
				..plan.clone()
			});
			tester.pump();
			tester.resize(1024.0, 1600.0).unwrap();
			let amount = Finder::label("Move amount");
			tester.enter_text(&amount, "20.001").unwrap();
			tester.tap(&Finder::test_id("destination-gifts")).unwrap();
			assert!(tester.tap(&button("Move money")).is_err());
			tester.enter_text(&amount, "20").unwrap();
			tester.get_by_text("£150.00 → £130.00").unwrap();
			tester.get_by_text("£20.00 → £40.00").unwrap();
			tester.tap(&button("Close")).unwrap();
			assert!(matches!(navigation.current(), Route::Plan(plan) if plan.sheet.is_none()));
			navigation.navigate(crate::routes::Plan {
				sheet: Some("move:groceries".into()),
				..plan
			});
			tester.pump();
			assert_eq!(
				tester.get(&amount).unwrap().props.value.as_deref(),
				Some("20")
			);
			tester.tap(&button("Move £20.00")).unwrap();
			wait_for(&mut tester, &button("Undo")).await;
			tester.tap(&button("Undo")).unwrap();
			plan_save_settles(&mut tester).await;
			wait_for_text_count(
				&mut tester,
				"Undone: Moved £20.00 from Groceries to Gifts. £1,000.00 ready to assign.",
				2,
			)
			.await;
		})
		.await;
	server.join().unwrap();
}

async fn wait_for_text_count(tester: &mut WidgetTester, text: &str, count: usize) {
	tokio::time::timeout(Duration::from_secs(5), async {
		while tester.query_all_by_text(text).len() != count {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| {
		panic!(
			"Expected {count} occurrences of {text}\n{}",
			tester.describe()
		)
	});
}

async fn wait_for_tree_text(tester: &mut WidgetTester, text: &str) {
	tokio::time::timeout(Duration::from_secs(5), async {
		while !tester.tree().contains(text) {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("Expected {text} in the tree\n{}", tester.describe()));
}
