use std::time::Duration;

use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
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

	async fn entity(&mut self, id: &str, token: &str, body: Value) {
		let request = self.next_request(token).await;
		assert_eq!(request.path, "entity/get");
		assert_eq!(request.body, json!({"entityId": id}));
		request.reply(body);
	}

	async fn current_month(&mut self, token: &str, entities: Value) {
		let request = self.next_request(token).await;
		assert_eq!(request.path, "entity/listSummaries");
		assert_eq!(request.body, json!({}));
		request.reply(entities);
	}

	async fn report_requests(
		&mut self,
		id: &str,
		token: &str,
		from: i32,
		to: i32,
	) -> (Request, Request) {
		let first = self.next_request(token).await;
		let second = self.next_request(token).await;
		let (spending, summaries) = if first.path == "report/spending" {
			(first, second)
		} else {
			(second, first)
		};
		assert_eq!(spending.path, "report/spending");
		assert_eq!(summaries.path, "report/monthSummaries");
		assert_eq!(
			spending.body,
			json!({"entityId": id, "fromMonth": from, "toMonth": to, "grouping": "category", "byMonth": false})
		);
		assert_eq!(
			summaries.body,
			json!({"entityId": id, "fromMonth": from, "toMonth": to})
		);
		(spending, summaries)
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
		"uncategorizedMinor": -7, "fxDifferenceMinor": -8, "allocatedMinor": 10, "activityMinor": -20,
		"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0, "readyToAssignMinor": -30, "availableMinor": 40
	})
}

fn spending(group: Option<&str>, name: &str, spent: i64, received: i64) -> Value {
	json!({
		"__className__": "SpendingRow", "groupId": group, "name": name, "outflowMinor": spent,
		"inflowMinor": received, "transactionCount": 1
	})
}

fn route(id: &str) -> Reflect {
	Reflect {
		entity_id: id.into(),
	}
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

fn button(name: &str) -> Finder {
	Finder::aria_role(Role::Button, name)
}

fn month_field() -> Finder {
	Finder::aria_role(Role::TextBox, "Ending month (YYYY-MM)")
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

async fn check_late_reply(tester: &mut WidgetTester, forbidden: &str) {
	for _ in 0..10 {
		tokio::time::sleep(Duration::from_millis(10)).await;
		tester.pump();
		assert!(tester.query_all_by_text(forbidden).is_empty());
	}
}

#[tokio::test]
async fn reflect_bootstraps_from_the_entity_month_and_filters_with_exact_base_figures() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			sign_in(&api.session, "current");
			let studio = entity("studio", "Studio", "JPY");
			let nav = Navigation::new(route("studio"));
			let mut tester = mount(nav.clone(), api.session.clone());
			tester
				.find(&Finder::aria_role(Role::Status, "Loading current report…"))
				.unwrap();
			api.current_month(
				"current",
				json!([
					{"entity": entity("home", "Household", "GBP"), "month": 202612},
					{"entity": studio, "month": 202701}
				]),
			)
			.await;
			let (spending_request, summaries) = api
				.report_requests("studio", "current", 202701, 202701)
				.await;
			spending_request.reply(json!([
				spending(Some("food"), "Groceries", -9_007_199_254_740_991, 2),
				spending(None, "No category", -17, 0),
				spending(Some("income"), "Income group", 0, 1_000_000)
			]));
			summaries.reply(json!([summary(202701, 1000)]));
			wait_for(&mut tester, "Groceries").await;
			tester.resize(320.0, 844.0).unwrap();
			let amount = tester.get_by_text("¥9,007,199,254,741,008").unwrap();
			assert!(amount.frame.x >= 0.0 && amount.frame.x + amount.frame.width <= 320.0);
			tester.get_by_text("-¥9,007,199,254,740,008").unwrap();
			tester.get_by_text("Uncategorised").unwrap();
			tester.resize(320.0, 2100.0).unwrap();
			tester.get_by_text("FX difference").unwrap();
			tester.get_by_text("-¥8").unwrap();
			assert!(tester.query_all_by_text("Income group").is_empty());
			tester.tap(&button("Change period")).unwrap();
			let field = tester.find(&month_field()).unwrap();
			assert_eq!(field.props.value.as_deref(), Some("2027-01"));
			assert!(field.frame.height >= 44.0);

			tester
				.tap(&Finder::aria_role(Role::Radio, "3 months"))
				.unwrap();
			tester.enter_text(&month_field(), "1900-01").unwrap();
			tester.tap(&button("Apply period")).unwrap();
			tester
				.find(&Finder::aria_role(
					Role::Alert,
					"Enter a month as YYYY-MM and keep the range within 1900–9999.",
				))
				.unwrap();
			tester.get_by_text("Groceries").unwrap();

			tester.enter_text(&month_field(), "2027-02").unwrap();
			tester.tap(&button("Apply period")).unwrap();
			tester.get_by_text("Loading Dec 2026 – Feb 2027…").unwrap();
			assert!(tester.query_all_by_text("Groceries").is_empty());
			api.entity("studio", "current", studio.clone()).await;
			let (rows, months) = api
				.report_requests("studio", "current", 202612, 202702)
				.await;
			rows.reply(json!([]));
			months.reply(json!([summary(202612, 1), summary(202702, 3)]));
			wait_for(&mut tester, "Could not load Dec 2026 – Feb 2027.").await;
			tester.tap(&button("Retry")).unwrap();

			api.entity("studio", "current", studio).await;
			let (rows, months) = api
				.report_requests("studio", "current", 202612, 202702)
				.await;
			rows.reply(json!([spending(Some("refund"), "Refund", 0, 500)]));
			months.reply(json!([
				summary(202701, 2),
				summary(202702, 3),
				summary(202612, 1)
			]));
			wait_for(&mut tester, "No spending in this period.").await;
			for label in [
				"Dec 2026 – Feb 2027",
				"December 2026",
				"January 2027",
				"February 2027",
			] {
				tester.get_by_text(label).unwrap();
			}
			assert_eq!(tester.query_all_by_text("¥6").len(), 2);
			let more = Finder::aria_role(Role::Link, "More");
			tester.find(&more).unwrap();
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Link, "Books"))
					.is_empty()
			);
			assert!(tester.find_all(&button("‹ More")).is_empty());
			tester.tap(&more).unwrap();
			assert!(matches!(nav.current(), Route::More(more) if more.entity_id == "studio"));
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
			let mut tester = mount(Navigation::new(route("home")), api.session.clone());
			api.current_month("current", json!([{"entity": home, "month": 202612}]))
				.await;
			let old = api.report_requests("home", "current", 202612, 202612).await;

			tester.tap(&button("Change period")).unwrap();
			tester.enter_text(&month_field(), "2027-01").unwrap();
			tester.tap(&button("Apply period")).unwrap();
			api.entity("home", "current", home).await;
			let (rows, months) = api.report_requests("home", "current", 202701, 202701).await;
			rows.reply(json!([spending(Some("new"), "January spending", -1234, 0)]));
			months.reply(json!([summary(202701, 0)]));
			wait_for(&mut tester, "KWD 1.234").await;
			assert_eq!(tester.query_all_by_text("KWD 1.234").len(), 2);

			old.0
				.reply(json!([spending(Some("old"), "December spending", -300, 0)]));
			old.1.reply(json!([summary(202612, 999)]));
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
			let nav = Navigation::new(route("home"));
			let mut tester = mount(nav.clone(), api.session.clone());
			api.current_month("first", json!([{"entity": home, "month": 202611}]))
				.await;
			let old_entity = api.report_requests("home", "first", 202611, 202611).await;

			nav.navigate(route("studio"));
			tester.pump();
			api.current_month("first", json!([{"entity": studio, "month": 202612}]))
				.await;
			let old_session = api.report_requests("studio", "first", 202612, 202612).await;

			sign_in(&api.session, "second");
			tester.pump();
			api.current_month("second", json!([{"entity": studio, "month": 202701}]))
				.await;
			let (rows, months) = api
				.report_requests("studio", "second", 202701, 202701)
				.await;
			rows.reply(json!([spending(
				Some("new"),
				"New session spending",
				-222,
				0
			)]));
			months.reply(json!([summary(202701, 333)]));
			wait_for(&mut tester, "New session spending").await;

			old_entity.0.reply(json!([spending(
				Some("old"),
				"Prior entity spending",
				-345,
				0
			)]));
			old_entity.1.reply(json!([summary(202611, 456)]));
			old_session.0.reply(json!([spending(
				Some("old"),
				"Prior session spending",
				-789,
				0
			)]));
			old_session.1.reply(json!([summary(202612, 567)]));
			check_late_reply(&mut tester, "Prior entity spending").await;
			check_late_reply(&mut tester, "Prior session spending").await;
			assert_eq!(tester.query_all_by_text("¥222").len(), 2);
		})
		.await;
}
