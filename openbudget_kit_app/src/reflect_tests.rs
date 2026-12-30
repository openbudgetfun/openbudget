use std::time::Duration;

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
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

use crate::components::calm;
use crate::routes::Navigation;
use crate::routes::Reflect;
use crate::routes::Route;
use crate::services::session::Session;
use crate::services::session::{self};

const WAIT: Duration = Duration::from_secs(3);

struct Request {
	path: String,
	token: String,
	body: Value,
	response: oneshot::Sender<Value>,
}

impl Request {
	fn reply(self, body: Value) {
		self.response.send(body).unwrap();
	}
}

struct Fixture {
	session: Session,
	requests: mpsc::UnboundedReceiver<Request>,
	server: tokio::task::JoinHandle<()>,
}

impl Fixture {
	async fn new() -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}/api", listener.local_addr().unwrap());
		let session = Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
		let (sender, requests) = mpsc::unbounded_channel();
		let server = tokio::spawn(async move {
			while let Ok((stream, _)) = listener.accept().await {
				tokio::spawn(serve(stream, sender.clone()));
			}
		});
		Self {
			session,
			requests,
			server,
		}
	}

	async fn next_request(&mut self, token: &str) -> Request {
		let request = tokio::time::timeout(WAIT, self.requests.recv())
			.await
			.unwrap()
			.unwrap();
		assert_eq!(request.token, format!("Bearer {token}"));
		request
	}

	/// The budget and its month in progress, from what the Plan opens with.
	async fn current_month(&mut self, token: &str, entity: &Value, month: i32) {
		let request = self.next_request(token).await;
		assert_eq!(request.path, "budget/open");
		assert_eq!(request.body, json!({"entityId": entity["id"], "month": null}));
		request.reply(json!({"entity": entity, "currentMonth": month, "plan": {
			"entityId": entity["id"], "month": month, "currencyCode": entity["baseCurrencyCode"],
			"categories": [], "envelopes": [],
			"summary": {"month": month, "incomeMinor": 0, "uncategorizedMinor": 0, "fxDifferenceMinor": 0,
				"allocatedMinor": 0, "activityMinor": 0, "overspentLastMonthMinor": 0,
				"assignedInFutureMinor": 0, "readyToAssignMinor": 0, "availableMinor": 0}
		}}));
	}

	/// The four reads a period needs, in whatever order they arrive.
	async fn reports(&mut self, id: &str, token: &str, from: i32, to: i32) -> Reports {
		let mut spending = None;
		let mut months = None;
		let mut worth = None;
		let mut envelopes = None;
		for _ in 0..4 {
			let request = self.next_request(token).await;
			match request.path.as_str() {
				"report/spending" => {
					assert_eq!(
						request.body,
						json!({"entityId": id, "fromMonth": from, "toMonth": to, "grouping": "envelope", "byMonth": true})
					);
					spending = Some(request);
				}
				"report/monthSummaries" => {
					assert_eq!(
						request.body,
						json!({"entityId": id, "fromMonth": from, "toMonth": to})
					);
					months = Some(request);
				}
				"report/netWorth" => {
					assert_eq!(
						request.body,
						json!({"entityIds":null,"currencyCode":null,"asOf":null})
					);
					worth = Some(request);
				}
				"envelope/list" => {
					assert_eq!(request.body, json!({"entityId": id}));
					envelopes = Some(request);
				}
				path => panic!("unexpected request to {path}"),
			}
		}
		Reports {
			spending: spending.unwrap(),
			months: months.unwrap(),
			worth: worth.unwrap(),
			envelopes: envelopes.unwrap(),
		}
	}
}

struct Reports {
	spending: Request,
	months: Request,
	worth: Request,
	envelopes: Request,
}

impl Reports {
	fn reply(self, spending: Value, months: Value, worth: Value) {
		self.spending.reply(spending);
		self.months.reply(months);
		self.worth.reply(worth);
		self.envelopes.reply(json!([]));
	}
}

impl Drop for Fixture {
	fn drop(&mut self) {
		self.server.abort();
	}
}

async fn serve(stream: TcpStream, sender: mpsc::UnboundedSender<Request>) {
	let mut stream = BufReader::new(stream);
	let mut line = String::new();
	stream.read_line(&mut line).await.unwrap();
	let path = line
		.trim_end()
		.strip_prefix("POST /api/")
		.and_then(|path| path.strip_suffix(" HTTP/1.1"))
		.unwrap()
		.to_owned();
	let mut length = 0;
	let mut token = String::new();

	loop {
		line.clear();
		assert!(stream.read_line(&mut line).await.unwrap() > 0);

		if line == "\r\n" {
			break;
		}

		let (name, value) = line.split_once(':').unwrap();

		if name.eq_ignore_ascii_case("content-length") {
			length = value.trim().parse().unwrap();
		}

		if name.eq_ignore_ascii_case("authorization") {
			token = value.trim().to_owned();
		}
	}

	let mut body = vec![0; length];
	stream.read_exact(&mut body).await.unwrap();
	let (response, receive) = oneshot::channel();
	let request = Request {
		path,
		token,
		body: serde_json::from_slice(&body).unwrap(),
		response,
	};

	if sender.send(request).is_err() {
		return;
	}

	if let Ok(body) = receive.await {
		let body = body.to_string();
		let reply = format!(
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
			body.len()
		);
		let _ = stream.write_all(reply.as_bytes()).await;
	}
}

fn sign_in(session: &Session, token: &str) {
	session.sign_in(
		serde_json::from_value(json!({
			"authStrategy": "jwt", "token": token, "authUserId": token, "scopeNames": []
		}))
		.unwrap(),
	);
}

fn entity(id: &str, name: &str, currency: &str) -> Value {
	json!({
		"id": id, "name": name, "ownerId": "owner", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": currency, "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01T00:00:00.000Z",
		"updatedAt": "2026-01-01T00:00:00.000Z"
	})
}

fn summary(month: i32, income: i64) -> Value {
	json!({
		"month": month, "incomeMinor": income,
		"uncategorizedMinor": 0, "fxDifferenceMinor": 0, "allocatedMinor": 50000, "activityMinor": -20,
		"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0, "readyToAssignMinor": 0, "availableMinor": 40
	})
}

fn spending(group: Option<&str>, name: &str, month: i32, spent: i64, received: i64) -> Value {
	json!({
		"groupId": group, "name": name, "month": month,
		"outflowMinor": spent, "inflowMinor": received, "transactionCount": 1
	})
}

fn account(id: &str, code: &str, balance: i64, converted: Option<i64>) -> Value {
	json!({"accountId":id,"entityId":"home","name":id,"kind":"checking","currencyCode":code,
	"balanceMinor":balance,"convertedMinor":converted,"isLiability":false})
}

fn snapshot(accounts: Value, total: i64) -> Value {
	json!({"currencyCode":"GBP","asOf":"2026-12-20","netWorthMinor":total,"assetsMinor":total,"liabilitiesMinor":0,
	"isComplete":true,"missingCurrencyCodes":[],"hasStaleRates":false,"accounts":accounts,"currencies":[],
	"entities":[{"entityId":"home","name":"Household","kind":"individual","assetsMinor":total,"liabilitiesMinor":0,"netWorthMinor":total,"isComplete":true}]})
}

/// Six months of a household: rent every month, more food in October, when
/// less came in, and a little spending with no category in December.
fn six_months() -> (Value, Value) {
	let mut rows = Vec::new();
	let mut months = Vec::new();
	for month in 202607..=202612 {
		rows.push(spending(Some("rent"), "Rent", month, -90_000, 0));
		rows.push(spending(
			Some("food"),
			"Food",
			month,
			if month == 202610 { -20_000 } else { -10_000 },
			0,
		));
		months.push(summary(
			month,
			if month == 202610 { 100_000 } else { 300_000 },
		));
	}
	rows.push(spending(None, "No envelope", 202612, -1_500, 0));
	rows.push(spending(Some("salary"), "Salary", 202612, 0, 300_000));
	(json!(rows), json!(months))
}

fn route(id: &str) -> Reflect {
	Reflect::new(id)
}

fn mount(navigation: Navigation, session: Session) -> WidgetTester {
	let owner = Owner::new();
	let screen = owner.with(ScreenState::new);
	WidgetTester::new(
		move || {
			owner.with(|| {
				screen.provide();
				session::install(Ok(session.clone()));
				screen.build(|| navigation.render())
			})
		},
		390.0,
		844.0,
	)
	.unwrap()
}

/// Resizes the window the width model reads as well as the tester's.
fn resize(tester: &mut WidgetTester, width: f32, height: f32) {
	crate::navigation::TEST_WIDTH.set(width);
	tester.resize(width, height).unwrap();
	tester.pump();
}

fn button(name: &str) -> Finder {
	Finder::aria_role(Role::Button, name)
}

fn link(name: &str) -> Finder {
	Finder::aria_role(Role::Link, name)
}

async fn wait_for(tester: &mut WidgetTester, text: &str) {
	tokio::time::timeout(WAIT, async {
		loop {
			tester.pump();
			if !tester.query_all_by_text(text).is_empty() {
				break;
			}
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{text:?} did not appear\n{}", tester.describe()));
}

async fn wait_for_widget(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(WAIT, async {
		loop {
			tester.pump();
			if !tester.find_all(finder).is_empty() {
				break;
			}
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} did not appear\n{}", tester.describe()));
}

async fn check_late_reply(tester: &mut WidgetTester, forbidden: &str) {
	for _ in 0..10 {
		tokio::time::sleep(Duration::from_millis(10)).await;
		tester.pump();
		assert!(tester.query_all_by_text(forbidden).is_empty());
	}
}

/// Mounts Reflect for the household and answers the six-month reads.
async fn six_month_household(api: &mut Fixture, nav: Navigation) -> WidgetTester {
	sign_in(&api.session, "current");
	let mut tester = mount(nav, api.session.clone());
	api.current_month(
		"current",
		&entity("home", "Household", "GBP"), 202612,
	)
	.await;
	let (rows, months) = six_months();
	api.reports("home", "current", 202607, 202612).await.reply(
		rows,
		months,
		snapshot(
			json!([account("everyday", "GBP", 250_000, Some(250_000))]),
			250_000,
		),
	);
	wait_for(&mut tester, "£16,000.00").await;
	tester
}

#[tokio::test]
async fn reflect_reads_six_months_and_says_what_the_chart_draws() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = six_month_household(&mut api, Navigation::new(route("home"))).await;

			// Income, spending, kept and net worth, with closed accounts left out.
			let glance = tester
				.find(&Finder::aria_role(
					Role::Group,
					"Jul – Dec 2026 at a glance",
				))
				.unwrap();
			assert!(glance.frame.width <= 390.0);
			for figure in ["£16,000.00", "£6,115.00", "+£9,885.00", "£2,500.00"] {
				tester.get_by_text(figure).unwrap();
			}
			// December is still running, so the average counts July to
			// November: £13,000 over five months.
			tester.get_by_text("£2,600.00 a month on average over full months").unwrap();
			tester.get_by_text("62% of income").unwrap();
			tester.get_by_text("Across 1 open account").unwrap();
			tester.find(&Finder::test_id("money-funded")).unwrap();

			// The chart is named by what it shows, and the words are on the page.
			let words = "£16,000.00 came in and £6,115.00 went out over these 6 months. \
			             More went out than came in during October.";
			tester.find(&Finder::aria_role(Role::Img, words)).unwrap();
			tester.resize(390.0, 2600.0).unwrap();
			tester.get_by_text(words).unwrap();

			// Where the money went, largest first, with shares.
			for name in [
				"Rent, £5,400.00, 88% of spending",
				"Food, £700.00, 11% of spending",
				"Uncategorised, £15.00, <1% of spending",
			] {
				tester.find(&link(name)).unwrap();
			}
			assert!(tester.query_all_by_text("Salary").is_empty());

			// On a phone the months are a list; the kept figure carries its sign.
			tester
				.find(&Finder::aria_role(Role::List, "Month by month"))
				.unwrap();
			tester
				.find(&Finder::label(
					"October 2026: In £1,000.00 · Out £1,100.00, kept £100.00 over",
				))
				.unwrap();

			// The chart's table alternative shows the same months as numbers.
			tester.tap(&button("Show as table")).unwrap();
			tester
				.find(&Finder::aria_role(
					Role::Table,
					"Income and spending by month",
				))
				.unwrap();
			assert!(
				tester
					.find_all(&Finder::test_id("reflect-chart"))
					.is_empty()
			);
			tester.tap(&button("Show as chart")).unwrap();
			tester.find(&Finder::test_id("reflect-chart")).unwrap();

			// A wide window has room for the full month-by-month table.
			resize(&mut tester, 1440.0, 2000.0);
			tester
				.find(&Finder::aria_role(Role::Table, "Month by month"))
				.unwrap();
			tester.get_by_text("Left to assign").unwrap();
			tester.get_by_text("All figures in GBP").unwrap();
			// The four cards stand the same height, whatever their notes say.
			let cards = tester.find_all(&Finder::test_id("reflect-figure"));
			assert_eq!(cards.len(), 4);
			for card in &cards {
				assert!((card.frame.height - cards[0].frame.height).abs() < 0.5, "{cards:?}");
			}
			calm::assert_disabled_controls_say_why(&tester);
		})
		.await;
}

#[tokio::test]
async fn reflect_keeps_the_period_in_the_address() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let nav = Navigation::new(route("home"));
			let mut tester = six_month_household(&mut api, nav.clone()).await;

			// The period chips sit cleanly under the Reflect heading on phones
			// instead of stacking a second bar over the bottom tabs.
			let chips = tester.find(&Finder::test_id("reflect-period")).unwrap();
			assert!(chips.frame.y > 0.0 && chips.frame.y < 300.0, "{:?}", chips.frame);

			tester.tap(&button("This month")).unwrap();
			assert_eq!(
				nav.current(),
				Reflect {
					period: Some("month".into()),
					..route("home")
				}
				.into()
			);
			// The budget's month is already known: only the reports are read.
			api.reports("home", "current", 202612, 202612).await.reply(
				json!([]),
				json!([summary(202612, 0)]),
				snapshot(json!([]), 0),
			);
			wait_for(&mut tester, "Nothing spent yet in December.").await;
			tester.find(&Finder::test_id("nest-sleep")).unwrap();

			tester.tap(&button("This year")).unwrap();
			assert!(matches!(
				nav.current(),
				Route::Reflect(Reflect { ref period, .. }) if period.as_deref() == Some("year")
			));
			let year = api.reports("home", "current", 202601, 202612).await;

			// A custom period is chosen a month at a time, never typed.
			tester.tap(&button("Custom")).unwrap();
			drop(year);
			tester
				.find(&Finder::aria_role(Role::Group, "From: January 2026"))
				.unwrap();
			let later = button("Later to month");
			assert_eq!(
				tester
					.get(&later)
					.unwrap()
					.props
					.aria()
					.description
					.as_deref(),
				Some("Reflect looks back from this month.")
			);
			for _ in 0..2 {
				tester.tap(&button("Later from month")).unwrap();
			}
			for _ in 0..2 {
				tester.tap(&button("Earlier to month")).unwrap();
			}
			tester.tap(&button("Show Mar – Oct 2026")).unwrap();
			assert_eq!(
				nav.current(),
				Reflect {
					period: Some("custom".into()),
					from: Some("2026-03".into()),
					to: Some("2026-10".into()),
					..route("home")
				}
				.into()
			);
			api.reports("home", "current", 202603, 202610).await;

			// The same address opens the same period after a reload.
			let reloaded =
				Route::parse("/budgets/home/reflect?period=custom&from=2026-03&to=2026-10")
					.unwrap();
			assert_eq!(reloaded, nav.current());
		})
		.await;
}

#[tokio::test]
async fn reflect_opens_a_category_with_the_register_query() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let nav = Navigation::new(route("home"));
			let mut tester = six_month_household(&mut api, nav.clone()).await;
			tester.resize(390.0, 2600.0).unwrap();

			tester
				.tap(&link("Rent, £5,400.00, 88% of spending"))
				.unwrap();
			assert_eq!(
				nav.current(),
				Reflect {
					cat: Some("rent".into()),
					..route("home")
				}
				.into()
			);
			let request = api.next_request("current").await;
			assert_eq!(request.path, "transaction/list");
			assert_eq!(
				request.body,
				json!({"query": {
					"entityId": "home", "envelopeId": "rent",
					"fromDate": "2026-07-01T00:00:00.000Z", "toDate": "2026-12-31T00:00:00.000Z",
					"uncategorizedOnly": false, "limit": 100
				}})
			);
			request.reply(json!({"items": [{
				"transaction": {
					"id": "t1", "accountId": "everyday", "date": "2026-12-01T00:00:00.000Z",
					"amountMinor": -90000, "revision": 1
				},
				"accountCurrencyCode": "GBP", "accountName": "Everyday", "payeeName": "Landlord",
				"lines": [{"amountMinor": -90000, "envelopeId": "rent"}]
			}, {
				"transaction": {
					"id": "t2", "accountId": "travel", "date": "2026-11-30T00:00:00.000Z",
					"amountMinor": -2000, "baseAmountMinor": -1594, "revision": 1
				},
				"accountCurrencyCode": "USD", "accountName": "Travel", "payeeName": "Hostel",
				"lines": [{"amountMinor": -2000, "baseAmountMinor": -1594, "envelopeId": "rent"}]
			}], "nextCursor": null}));
			let row = link("1 Dec, Landlord, Everyday, minus £900.00");
			wait_for_widget(&mut tester, &row).await;
			// Another currency shows what the server converted it to, and
			// what moved in the account.
			tester
				.find(&link(
					"30 Nov, Hostel, Travel, minus £15.94, minus $20.00 in the account",
				))
				.unwrap();
			// Below the docking width the transactions open in a sheet.
			tester.find(&Finder::test_id("reflect-sheet")).unwrap();
			let href = tester.get(&row).unwrap().props.href().map(str::to_owned);
			assert!(
				href.as_deref().is_some_and(|href| {
					href.starts_with("/budgets/home/accounts?") && href.contains("txn=t1")
				}),
				"{href:?}"
			);

			// Wide enough, they dock beside the page instead.
			resize(&mut tester, 1440.0, 1600.0);
			tester.find(&Finder::test_id("reflect-inspector")).unwrap();
			assert!(
				tester
					.find_all(&Finder::test_id("reflect-sheet"))
					.is_empty()
			);
			tester.tap(&button("Close Rent")).unwrap();
			assert_eq!(nav.current(), route("home").into());

			// Spending with no category is read with the register's own filter.
			// (The full sidebar reads the accounts it lists first.)
			tester
				.tap(&link("Uncategorised, £15.00, <1% of spending"))
				.unwrap();
			let mut request = api.next_request("current").await;
			while request.path == "account/list" {
				request.reply(json!([]));
				request = api.next_request("current").await;
			}
			assert_eq!(
				request.body,
				json!({"query": {
					"entityId": "home",
					"fromDate": "2026-07-01T00:00:00.000Z", "toDate": "2026-12-31T00:00:00.000Z",
					"uncategorizedOnly": true, "limit": 100
				}})
			);
			request.reply(json!({"items": [], "nextCursor": null}));
			wait_for(&mut tester, "No transactions in this period.").await;
		})
		.await;
}

#[tokio::test]
async fn reflect_counts_other_currencies_at_their_rate_and_names_what_it_cannot() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			sign_in(&api.session, "current");
			let mut tester = mount(
				Navigation::new(Reflect {
					period: Some("month".into()),
					..route("home")
				}),
				api.session.clone(),
			);
			api.current_month(
				"current",
				&entity("home", "Household", "GBP"), 202612,
			)
			.await;
			api.reports("home", "current", 202612, 202612).await.reply(
				json!([spending(Some("rent"), "Rent", 202612, -1000, 0)]),
				json!([summary(202612, 5000)]),
				{
					let mut view=snapshot(json!([
						account("pounds", "GBP", 100_000, Some(100_000)),
						account("naira", "NGN", 500_000, None),
						account("dollars", "USD", 50_000, Some(40_000))
					]),140_000);
					view["currencies"]=json!([
						{"currencyCode":"NGN","nativeMinor":500000,"convertedMinor":null,"isStale":false,"accountCount":1},
						{"currencyCode":"USD","nativeMinor":50000,"convertedMinor":40000,"fxRate":"0.80","fxRateDate":"2026-12-01","fxRateSource":"market","isStale":false,"accountCount":1}
					]);
					view["isComplete"]=json!(false);
					view["missingCurrencyCodes"]=json!(["NGN"]);
					view
				},
			);
			tester.resize(390., 4600.).unwrap();
			tester.pump();
			wait_for(&mut tester, "No rate available · NGN").await;
			wait_for(&mut tester, "£1,400.00").await;
			tester
				.get_by_text(
					"Across 3 open accounts. $1 = £0.8 · rate from 1 Dec. Leaves out ₦5,000.00: no rate yet",
				)
				.unwrap();
			// This month alone is still going: both totals say so.
			assert_eq!(tester.query_all_by_text("So far").len(), 2);
		})
		.await;
}

#[tokio::test]
async fn reflect_says_when_it_cannot_load_and_retries_quietly() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			sign_in(&api.session, "current");
			let mut tester = mount(Navigation::new(route("home")), api.session.clone());
			tester.find(&Finder::test_id("reflect-pencil")).unwrap();
			api.current_month(
				"current",
				&entity("home", "Household", "GBP"), 202612,
			)
			.await;
			// A month missing from the summaries cannot be trusted.
			api.reports("home", "current", 202607, 202612).await.reply(
				json!([]),
				json!([summary(202612, 1)]),
				snapshot(json!([]), 0),
			);
			wait_for(
				&mut tester,
				"Could not load Reflect. Check your connection and try again.",
			)
			.await;
			tester.tap(&button("Retry")).unwrap();
			let (rows, months) = six_months();
			api.reports("home", "current", 202607, 202612)
				.await
				.reply(rows, months, snapshot(json!([]), 0));
			wait_for(&mut tester, "£16,000.00").await;
			assert!(tester.find_all(&button("Retry")).is_empty());
		})
		.await;
}

#[tokio::test]
async fn reflect_never_replaces_a_newer_period_with_a_late_report() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			sign_in(&api.session, "current");
			let home = entity("home", "Household", "KWD");
			let nav = Navigation::new(Reflect {
				period: Some("month".into()),
				..route("home")
			});
			let mut tester = mount(nav, api.session.clone());
			tester.resize(390.0, 2600.0).unwrap();
			api.current_month("current", &home, 202612)
				.await;
			let old = api.reports("home", "current", 202612, 202612).await;

			tester.tap(&button("This year")).unwrap();
			let mut months: Vec<_> = (202601..=202612).map(|month| summary(month, 0)).collect();
			months.rotate_left(3);
			api.reports("home", "current", 202601, 202612).await.reply(
				json!([spending(Some("new"), "January spending", 202601, -1234, 0)]),
				json!(months),
				snapshot(json!([]), 0),
			);
			wait_for(&mut tester, "January spending").await;

			old.reply(
				json!([spending(Some("old"), "December spending", 202612, -300, 0)]),
				json!([summary(202612, 999)]),
				snapshot(json!([]), 0),
			);
			check_late_reply(&mut tester, "December spending").await;
			tester.get_by_text("January spending").unwrap();
		})
		.await;
}

#[tokio::test]
async fn reflect_isolates_inflight_reads_by_entity_and_session() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			sign_in(&api.session, "first");
			let home = entity("home", "Household", "GBP");
			let studio = entity("studio", "Studio", "JPY");
			let month = |id: &str| {
				Reflect {
					period: Some("month".into()),
					..route(id)
				}
			};
			let nav = Navigation::new(month("home"));
			let mut tester = mount(nav.clone(), api.session.clone());
			tester.resize(390.0, 2600.0).unwrap();
			api.current_month("first", &home, 202611)
				.await;
			let old_entity = api.reports("home", "first", 202611, 202611).await;

			nav.navigate(month("studio"));
			tester.pump();
			api.current_month("first", &studio, 202612)
				.await;
			let old_session = api.reports("studio", "first", 202612, 202612).await;

			sign_in(&api.session, "second");
			tester.pump();
			api.current_month("second", &studio, 202701)
				.await;
			api.reports("studio", "second", 202701, 202701).await.reply(
				json!([spending(
					Some("new"),
					"New session spending",
					202701,
					-222,
					0
				)]),
				json!([summary(202701, 333)]),
				snapshot(json!([]), 0),
			);
			wait_for(&mut tester, "New session spending").await;

			old_entity.reply(
				json!([spending(
					Some("old"),
					"Prior entity spending",
					202611,
					-345,
					0
				)]),
				json!([summary(202611, 456)]),
				snapshot(json!([]), 0),
			);
			old_session.reply(
				json!([spending(
					Some("old"),
					"Prior session spending",
					202612,
					-789,
					0
				)]),
				json!([summary(202612, 567)]),
				snapshot(json!([]), 0),
			);
			check_late_reply(&mut tester, "Prior entity spending").await;
			check_late_reply(&mut tester, "Prior session spending").await;
			// The spending figure and the one category that made it.
			assert_eq!(tester.query_all_by_text("¥222").len(), 2);
		})
		.await;
}

/// Reflect keeps one primary and fits, with touch-sized controls on phones,
/// at every width.
#[tokio::test]
async fn reflect_keeps_one_primary_and_fits_at_every_width() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = six_month_household(&mut api, Navigation::new(route("home"))).await;
			crate::test_api::guard(&mut tester, "Reflect");
		})
		.await;
}

/// Larger text wraps or takes another line on Reflect.
#[tokio::test]
async fn reflect_holds_larger_text() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = six_month_household(&mut api, Navigation::new(route("home"))).await;
			crate::test_api::assert_words_fit(&mut tester, "Reflect");
		})
		.await;
}

/// At the usual text size the four figures stay two to a line, however long
/// the note under one of them is.
#[tokio::test]
async fn reflect_keeps_two_figures_to_a_line() {
	for width in [320.0, 390.0] {
		tokio::task::LocalSet::new()
			.run_until(async move {
				crate::navigation::TEST_WIDTH.set(width);
				let mut api = Fixture::new().await;
				let mut tester =
					six_month_household(&mut api, Navigation::new(route("home"))).await;
				tester.resize(width, 2600.0).unwrap();
				let tops: Vec<f32> = tester
					.find_all(&Finder::test_id("reflect-figure"))
					.iter()
					.map(|card| card.frame.y)
					.collect();
				let [first, second, third, fourth] = tops[..] else {
					panic!("{tops:?}");
				};
				assert_eq!((first, third), (second, fourth), "{width} wide");
				assert!(third > first, "{width} wide");
			})
			.await;
	}
}

/// Every screen's header names its budget, even one opened straight from
/// its address, before anything on the screen itself has been read.
#[tokio::test]
async fn the_header_names_the_budget_on_a_screen_opened_by_its_address() {
	tokio::task::LocalSet::new()
		.run_until(async {
			crate::routes::budgets::entity_id::layout::READS_ENTITY.set(true);
			let mut api = Fixture::new().await;
			sign_in(&api.session, "current");
			let mut tester = mount(Navigation::new(route("home")), api.session.clone());
			// The screen's own reads wait; only the header's is answered.
			let mut waiting = Vec::new();
			loop {
				let request = api.next_request("current").await;
				if request.path == "entity/get" {
					assert_eq!(request.body, json!({"entityId": "home"}));
					request.reply(entity("home", "Household", "GBP"));
					break;
				}
				waiting.push(request);
			}
			wait_for_widget(&mut tester, &link("Switch budget: Household")).await;
			// It is read once, however often the screen is built.
			for _ in 0..5 {
				tokio::time::sleep(Duration::from_millis(10)).await;
				tester.pump();
			}
			while let Ok(request) = api.requests.try_recv() {
				assert_ne!(request.path, "entity/get");
			}
			drop(waiting);
		})
		.await;
}

/// Reflect reads the budget with its month, and the header names it from
/// that read.
#[tokio::test]
async fn reflect_names_its_budget_in_the_header() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let tester = six_month_household(&mut api, Navigation::new(route("home"))).await;
			tester.find(&link("Switch budget: Household")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn net_worth_tabs_use_the_server_snapshot_and_history_marks_incomplete_dates() {
	tokio::task::LocalSet::new().run_until(async {
		let mut api = Fixture::new().await;
		let mut tester = six_month_household(&mut api, Navigation::new(route("home"))).await;
		tester.resize(390., 4600.).unwrap();
		tester.pump();
			tester.tap(&button("Explore net worth")).unwrap();
		let request = api.next_request("current").await;
		assert_eq!(request.path, "report/netWorthHistory");
		assert_eq!(request.body, json!({
			"entityIds":null,"currencyCode":"GBP","granularity":"day",
			"fromDate":"2026-09-19T00:00:00.000Z","toDate":"2026-12-20T00:00:00.000Z"
		}));
		request.reply(json!({"currencyCode":"GBP","granularity":"day","points":[
			{"date":"2026-12-19","assetsMinor":210000,"liabilitiesMinor":0,"netWorthMinor":210000,"isComplete":false},
			{"date":"2026-12-20","assetsMinor":250000,"liabilitiesMinor":0,"netWorthMinor":250000,"isComplete":true}
		]}));
		wait_for_widget(&mut tester, &Finder::test_id("reflect-worth-chart")).await;
		wait_for(&mut tester,"2026-12-19* · GBP £2,100.00").await;
		tester.tap(&Finder::aria_role(Role::Radio,"By account")).unwrap();
		wait_for(&mut tester,"everyday · Household\nGBP £2,500.00").await;
		tester.tap(&Finder::aria_role(Role::Radio,"By currency")).unwrap();
		wait_for(&mut tester,"No accounts in this view.").await;
		tester.tap(&Finder::aria_role(Role::Radio,"1 year")).unwrap();
		let request=api.next_request("current").await;
		assert_eq!(request.body["granularity"],"week");
		assert_eq!(request.body["fromDate"],"2025-12-19T00:00:00.000Z");
		request.reply(json!({"currencyCode":"GBP","granularity":"week","points":[]}));
		wait_for(&mut tester,"No recorded balances in this period.").await;
		tester.tap(&Finder::aria_role(Role::Radio,"All")).unwrap();
		for (start,end) in [("1900-01-01","1933-04-30"),("1933-05-01","1966-08-31"),("1966-09-01","1999-12-31"),("2000-01-01","2026-12-20")] {
			let request=api.next_request("current").await;
			assert_eq!(request.body["granularity"],"month");
			assert_eq!(request.body["fromDate"],format!("{start}T00:00:00.000Z"));
			assert_eq!(request.body["toDate"],format!("{end}T00:00:00.000Z"));
			request.reply(json!({"currencyCode":"GBP","granularity":"month","points":[]}));
		}
		wait_for(&mut tester,"No recorded balances in this period.").await;
	}).await;
}

#[tokio::test]
async fn optional_net_worth_failure_keeps_income_and_spending_visible() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			sign_in(&api.session, "current");
			let mut tester = mount(Navigation::new(route("home")), api.session.clone());
			api.current_month(
				"current",
				&entity("home","Household","GBP"), 202612,
			)
			.await;
			let (rows, months) = six_months();
			api.reports("home", "current", 202607, 202612)
				.await
				.reply(rows, months, Value::Null);
			tester.resize(390., 4600.).unwrap();
			tester.pump();
			wait_for(&mut tester, "Could not load net worth.").await;
			tester.get_by_text("£16,000.00").unwrap();
			tester.get_by_text("£6,115.00").unwrap();
		})
		.await;
}
