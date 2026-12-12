use std::time::Duration;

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
		let session = Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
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

	async fn current_month(&mut self, token: &str, entities: Value) {
		let request = self.next_request(token).await;
		assert_eq!(request.path, "entity/listSummaries");
		assert_eq!(request.body, json!({}));
		request.reply(entities);
	}

	/// The four reads a period needs, in whatever order they arrive.
	async fn reports(&mut self, id: &str, token: &str, from: i32, to: i32) -> Reports {
		let mut spending = None;
		let mut months = None;
		let mut accounts = None;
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
				"account/list" => {
					assert_eq!(request.body, json!({"entityId": id}));
					accounts = Some(request);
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
			accounts: accounts.unwrap(),
			envelopes: envelopes.unwrap(),
		}
	}
}

struct Reports {
	spending: Request,
	months: Request,
	accounts: Request,
	envelopes: Request,
}

impl Reports {
	fn reply(self, spending: Value, months: Value, accounts: Value) {
		self.spending.reply(spending);
		self.months.reply(months);
		self.accounts.reply(accounts);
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
		"__className__": "BudgetMonthSummary", "month": month, "incomeMinor": income,
		"uncategorizedMinor": 0, "fxDifferenceMinor": 0, "allocatedMinor": 50000, "activityMinor": -20,
		"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0, "readyToAssignMinor": 0, "availableMinor": 40
	})
}

fn spending(group: Option<&str>, name: &str, month: i32, spent: i64, received: i64) -> Value {
	json!({
		"__className__": "SpendingRow", "groupId": group, "name": name, "month": month,
		"outflowMinor": spent, "inflowMinor": received, "transactionCount": 1
	})
}

fn account(id: &str, code: &str, balance: i64, closed: bool) -> Value {
	json!({
		"id": id, "entityId": "home", "name": id, "kind": "checking", "currencyCode": code,
		"balanceSource": "transactions", "balanceMinor": balance, "onBudget": true,
		"closedAt": if closed { json!("2026-01-01T00:00:00.000Z") } else { Value::Null }
	})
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
		json!([{"entity": entity("home", "Household", "GBP"), "month": 202612}]),
	)
	.await;
	let (rows, months) = six_months();
	api.reports("home", "current", 202607, 202612).await.reply(
		rows,
		months,
		json!([
			account("everyday", "GBP", 250_000, false),
			account("old", "GBP", 999_999, true)
		]),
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
			// A short breakdown gives the chart more space and its bars
			// a separate line under each category's figures.
			let chart = tester.find(&Finder::test_id("reflect-chart")).unwrap().frame;
			let rent = tester
				.find(&link("Rent, £5,400.00, 88% of spending"))
				.unwrap()
				.frame;
			assert!(
				chart.x + chart.width <= rent.x && chart.width > rent.width,
				"{chart:?} {rent:?}"
			);
			let bars = tester.find_all(&Finder::test_id("reflect-share-bar"));
			assert_eq!(bars.len(), 3);
			let bar = bars[0].frame;
			let amount = tester.find(&Finder::text("£5,400.00")).unwrap().frame;
			assert!(bar.y >= amount.y + amount.height && bar.width > rent.width * 0.9, "{bar:?} {rent:?}");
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
async fn reflect_keeps_periods_and_figures_above_the_phone_tabs() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = six_month_household(&mut api, Navigation::new(route("home"))).await;
			for (width, height) in [(320.0, 568.0), (390.0, 844.0)] {
				resize(&mut tester, width, height);
				let tabs = tester.find(&Finder::test_id("budget-tabs")).unwrap().frame;
				let period = tester.find(&Finder::test_id("reflect-period")).unwrap().frame;
				let mut edge = period.x;
				for name in ["This month", "Last 6 months", "This year", "Custom"] {
					let chip = tester.find(&button(name)).unwrap().frame;
					assert!(chip.width >= 44.0 && chip.height >= 44.0, "{name} {chip:?}");
					assert!(
						(chip.y - period.y).abs() < 0.5 && chip.x >= edge,
						"{name} {chip:?}"
					);
					edge = chip.x + chip.width;
				}
				assert!(edge <= period.x + period.width + 0.5, "{edge} {period:?}");
				let cards = tester.find_all(&Finder::test_id("reflect-figure"));
				assert_eq!(cards.len(), 4);
				let values = ["£16,000.00", "£6,115.00", "+£9,885.00", "£2,500.00"];
				for (card, value) in cards.iter().zip(values) {
					let amount = tester.find(&Finder::text(value)).unwrap().frame;
					let face = card.frame;
					assert!(
						amount.x >= face.x && amount.x + amount.width <= face.x + face.width + 0.5,
						"{amount:?} {face:?}"
					);
					assert!(amount.height <= 30.0, "{value} {amount:?}");
					assert!(amount.y + amount.height <= tabs.y, "{value} {amount:?} {tabs:?}");
				}
				if width == 320.0 {
					for label in ["Still under way", "More out than in"] {
						let key = tester.find(&Finder::text(label)).unwrap().frame;
						assert!(key.y + key.height <= tabs.y, "{label} {key:?} {tabs:?}");
					}
				}
				if width == 390.0 {
					let december = tester.find(&Finder::text("Dec")).unwrap().frame;
					assert!(december.y + december.height <= tabs.y, "{december:?} {tabs:?}");
				}
			}
		})
		.await;
}

#[tokio::test]
async fn reflect_gives_long_figures_and_category_names_room_on_phones() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			sign_in(&api.session, "current");
			let mut tester = mount(Navigation::new(route("home")), api.session.clone());
			resize(&mut tester, 320.0, 2600.0);
			api.current_month(
				"current",
				json!([{"entity": entity("home", "Household", "GBP"), "month": 202612}]),
			)
			.await;
			let name = "School fees and after-school activities";
			let (_, months) = six_months();
			api.reports("home", "current", 202607, 202612).await.reply(
				json!([
					spending(Some("school"), name, 202612, -120_000, 0),
					spending(Some("food"), "Food", 202612, -30_000, 0)
				]),
				months,
				json!([account("everyday", "GBP", 12_345_678_901, false)]),
			);
			wait_for(&mut tester, "£123,456,789.01").await;
			let cards = tester.find_all(&Finder::test_id("reflect-figure"));
			assert_eq!(cards.len(), 4);
			for pair in cards.windows(2) {
				let (a, b) = (pair[0].frame, pair[1].frame);
				assert!(
					a.y + a.height <= b.y && (a.x - b.x).abs() < 0.5,
					"{cards:?}"
				);
			}
			let worth = tester.find(&Finder::text("£123,456,789.01")).unwrap().frame;
			let card = cards[3].frame;
			assert!(worth.x >= card.x && worth.x + worth.width <= card.x + card.width + 0.5);
			assert!(worth.height <= 30.0, "{worth:?}");
			let label = tester.find(&Finder::text(name)).unwrap().frame;
			let amount = tester.find(&Finder::text("£1,200.00")).unwrap().frame;
			let share = tester.find(&Finder::text("80%")).unwrap().frame;
			assert!(label.y + label.height <= amount.y.min(share.y) + 0.5);
			assert!(amount.x + amount.width <= share.x && share.x + share.width <= 320.0);
			tester
				.find(&link(&format!("{name}, £1,200.00, 80% of spending")))
				.unwrap();

			resize(&mut tester, 1440.0, 2000.0);
			let cards = tester.find_all(&Finder::test_id("reflect-figure"));
			assert_eq!(cards.len(), 4);
			for pair in cards.windows(2) {
				let (a, b) = (pair[0].frame, pair[1].frame);
				assert!(a.x + a.width <= b.x && (a.y - b.y).abs() < 0.5, "{cards:?}");
			}
			let label = tester.find(&Finder::text(name)).unwrap().frame;
			let amount = tester.find(&Finder::text("£1,200.00")).unwrap().frame;
			assert!(label.x + label.width <= amount.x && amount.y < label.y + label.height);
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
				json!([]),
			);
			wait_for(&mut tester, "Nothing spent yet in December.").await;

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
					"__className__": "TransactionQuery", "entityId": "home", "envelopeId": "rent",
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
					"__className__": "TransactionQuery", "entityId": "home",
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
				json!([{"entity": entity("home", "Household", "GBP"), "month": 202612}]),
			)
			.await;
			api.reports("home", "current", 202612, 202612).await.reply(
				json!([spending(Some("rent"), "Rent", 202612, -1000, 0)]),
				json!([summary(202612, 5000)]),
				json!([
					account("pounds", "GBP", 100_000, false),
					account("naira", "NGN", 500_000, false),
					account("dollars", "USD", 50_000, false)
				]),
			);
			// Today in the budget's own zone, as the native hosts read it too.
			let today = crate::services::entity_today("Europe/London").unwrap();
			let today = format!("{today}T00:00:00.000Z");
			let naira = api.next_request("current").await;
			assert_eq!(naira.path, "fxRate/quote");
			assert_eq!(
				naira.body,
				json!({"fromCurrencyCode": "NGN", "toCurrencyCode": "GBP", "date": today})
			);
			naira.reply(Value::Null);
			let dollars = api.next_request("current").await;
			assert_eq!(
				dollars.body,
				json!({"fromCurrencyCode": "USD", "toCurrencyCode": "GBP", "date": today})
			);
			dollars.reply(json!({
				"fromCurrencyCode": "USD", "toCurrencyCode": "GBP", "rate": "0.80",
				"rateDate": "2026-12-01T00:00:00.000Z", "source": "market", "isStale": false
			}));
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
				json!([{"entity": entity("home", "Household", "GBP"), "month": 202612}]),
			)
			.await;
			// A month missing from the summaries cannot be trusted.
			api.reports("home", "current", 202607, 202612).await.reply(
				json!([]),
				json!([summary(202612, 1)]),
				json!([]),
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
				.reply(rows, months, json!([]));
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
			api.current_month("current", json!([{"entity": home, "month": 202612}]))
				.await;
			let old = api.reports("home", "current", 202612, 202612).await;

			tester.tap(&button("This year")).unwrap();
			let mut months: Vec<_> = (202601..=202612).map(|month| summary(month, 0)).collect();
			months.rotate_left(3);
			api.reports("home", "current", 202601, 202612).await.reply(
				json!([spending(Some("new"), "January spending", 202601, -1234, 0)]),
				json!(months),
				json!([]),
			);
			wait_for(&mut tester, "January spending").await;

			old.reply(
				json!([spending(Some("old"), "December spending", 202612, -300, 0)]),
				json!([summary(202612, 999)]),
				json!([]),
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
			api.current_month("first", json!([{"entity": home, "month": 202611}]))
				.await;
			let old_entity = api.reports("home", "first", 202611, 202611).await;

			nav.navigate(month("studio"));
			tester.pump();
			api.current_month("first", json!([{"entity": studio, "month": 202612}]))
				.await;
			let old_session = api.reports("studio", "first", 202612, 202612).await;

			sign_in(&api.session, "second");
			tester.pump();
			api.current_month("second", json!([{"entity": studio, "month": 202701}]))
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
				json!([]),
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
				json!([]),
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
				json!([]),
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
