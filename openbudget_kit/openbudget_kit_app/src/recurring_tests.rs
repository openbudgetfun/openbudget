use std::time::Duration;

use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_serverpod_client::AuthSuccess;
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
use tokio::task::LocalSet;
use tokio::time::sleep;
use tokio::time::timeout;

use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session::Session;
use crate::services::session::{self};

const WAIT: Duration = Duration::from_secs(3);
const PATH: &str = "/budgets/home/more/recurring";

fn credentials(token: &str) -> AuthSuccess {
	serde_json::from_value(auth(token)).unwrap()
}

fn auth(token: &str) -> Value {
	json!({
		"authStrategy": "jwt", "token": token, "refreshToken": "refresh-token",
		"authUserId": "test-user", "scopeNames": [],
	})
}

fn schedule(id: &str, description: &str, amount: i64, date: &str, active: bool) -> Value {
	json!({
		"id": id, "entityId": "home", "accountId": id, "description": description,
		"amountMinor": amount, "frequency": "monthly",
		"nextDate": format!("{date}T00:00:00.000Z"), "isActive": active,
	})
}

fn account(id: &str, name: &str, currency: &str) -> Value {
	json!({
		"id": id, "entityId": "home", "name": name, "kind": "checking",
		"currencyCode": currency, "balanceSource": "transactions",
		"balanceMinor": 0, "onBudget": true,
	})
}

struct Fixture {
	session: Session,
	listener: TcpListener,
}

impl Fixture {
	async fn new() -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}/api", listener.local_addr().unwrap());
		let session = Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
		session.sign_in(credentials("test-token"));
		Self { session, listener }
	}

	async fn expect(&self, path: &str, token: Option<&str>, body: Value) -> TcpStream {
		timeout(WAIT, async {
			let (socket, _) = self.listener.accept().await.unwrap();
			let mut reader = BufReader::new(socket);
			let mut line = String::new();
			reader.read_line(&mut line).await.unwrap();
			assert_eq!(line.trim_end(), format!("POST /api/{path} HTTP/1.1"));
			let mut auth = None;
			let mut length = None;
			loop {
				line.clear();
				assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
				if line == "\r\n" {
					break;
				}
				let (name, value) = line.split_once(':').unwrap();
				if name.eq_ignore_ascii_case("content-length") {
					length = Some(value.trim().parse().unwrap());
				}
				if name.eq_ignore_ascii_case("authorization") {
					auth = Some(value.trim().to_owned());
				}
			}
			assert_eq!(auth, token.map(|value| format!("Bearer {value}")));
			let mut contents = vec![0; length.unwrap()];
			reader.read_exact(&mut contents).await.unwrap();
			assert_eq!(serde_json::from_slice::<Value>(&contents).unwrap(), body);
			reader.into_inner()
		})
		.await
		.unwrap_or_else(|_| panic!("request to {path} did not arrive"))
	}

	async fn recurring(&self, method: &str, args: Value) -> TcpStream {
		self.expect(
			&format!("recurringTransaction/{method}"),
			Some("test-token"),
			args,
		)
		.await
	}

	async fn list(&self, rows: Value, due: usize, accounts: Value) {
		let has_rows = !rows.as_array().unwrap().is_empty();
		reply(self.recurring("list", entity()).await, 200, rows).await;
		reply(self.recurring("countDue", entity()).await, 200, json!(due)).await;
		if has_rows {
			reply(
				self.expect("account/list", Some("test-token"), entity())
					.await,
				200,
				accounts,
			)
			.await;
		}
	}

	async fn quiet(&self) {
		assert!(
			timeout(Duration::from_millis(80), self.listener.accept())
				.await
				.is_err(),
			"unexpected request"
		);
	}
}

async fn reply(mut socket: TcpStream, status: u16, body: Value) {
	let body = body.to_string();
	socket
		.write_all(
			format!(
				"HTTP/1.1 {status} response\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
				body.len()
			)
			.as_bytes(),
		)
		.await
		.unwrap();
}

fn entity() -> Value {
	json!({"entityId": "home"})
}

fn mount(session: Session) -> (WidgetTester, Navigation) {
	let route = Route::parse(PATH).unwrap();
	assert_eq!(route.href().as_str(), PATH);
	let navigation = Navigation::new(route);
	let render = navigation.clone();
	let owner = Owner::new();
	let state = owner.with(ScreenState::new);
	let tester = WidgetTester::new(
		move || {
			owner.with(|| {
				state.provide();
				session::install(Ok(session.clone()));
				state.build(|| render.render())
			})
		},
		390.0,
		1350.0,
	)
	.unwrap();
	(tester, navigation)
}

fn button(label: &str) -> Finder {
	Finder::aria_role(Role::Button, label)
}

async fn shown(tester: &mut WidgetTester, label: &str) {
	timeout(WAIT, async {
		while tester.query_by_text(label).unwrap().is_none() {
			sleep(Duration::from_millis(5)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{label} not rendered\n{}", tester.describe()));
}

#[tokio::test]
async fn live_route_formats_account_amounts_and_confirms_each_occurrence_action_once() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone());
			let rent = schedule("rent", "Rent", -12345, "2026-01-31", true);
			let pay = schedule("pay", "Pay", 987654, "2026-03-31", false);
			let accounts = json!([
				account("rent", "Current", "GBP"),
				account("pay", "Yen", "JPY")
			]);
			fixture.list(json!([rent, pay]), 1, accounts.clone()).await;
			shown(&mut tester, "-£123.45").await;
			shown(&mut tester, "¥987,654").await;
			shown(&mut tester, "Monthly · Next 2026-01-31").await;
			shown(&mut tester, "1 schedule due").await;
			assert!(
				tester
					.find(&button("Skip next occurrence for Pay"))
					.is_err()
			);

			tester.resize(320.0, 800.0).unwrap();
			tester.find(&button("Reflect")).unwrap();
			tester.find(&button("Accounts")).unwrap();
			tester.resize(1100.0, 1350.0).unwrap();
			tester.tap(&button("Post due")).unwrap();
			fixture.quiet().await;
			tester.tap(&button("Cancel")).unwrap();
			fixture.quiet().await;
			tester.tap(&button("Post due")).unwrap();
			tester.tap(&button("Confirm posting")).unwrap();
			assert!(tester.tap(&button("Confirm posting")).is_err());
			let post = fixture.recurring("postDue", entity()).await;
			fixture.quiet().await;
			reply(post, 200, json!(3)).await;
			let rent = schedule("rent", "Rent", -12345, "2026-02-28", true);
			fixture.list(json!([rent, pay]), 0, accounts.clone()).await;
			shown(&mut tester, "Posted 3 transactions.").await;
			shown(&mut tester, "No schedules due").await;
			assert!(tester.find(&button("Post due")).is_err());

			tester
				.tap(&button("Skip next occurrence for Rent"))
				.unwrap();
			shown(
				&mut tester,
				"Skip the next occurrence of Rent (shown for 2026-02-28)?",
			)
			.await;
			fixture.quiet().await;
			tester.tap(&button("Confirm skip")).unwrap();
			assert!(tester.tap(&button("Confirm skip")).is_err());
			let skip = fixture
				.recurring(
					"skipOccurrence",
					json!({
						"recurringTransactionId": "rent",
						"expectedOccurrenceDate": "2026-02-28T00:00:00.000Z",
					}),
				)
				.await;
			fixture.quiet().await;
			let rent = schedule("rent", "Rent", -12345, "2026-03-28", true);
			reply(skip, 200, rent.clone()).await;
			fixture.list(json!([rent, pay]), 0, accounts).await;
			shown(&mut tester, "Next occurrence skipped.").await;
			shown(&mut tester, "Monthly · Next 2026-03-28").await;
			assert_eq!(navigation.current().href().as_str(), PATH);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn uncertain_skip_requires_a_read_and_auth_refresh_never_replays_it() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone());
			reply(fixture.recurring("list", entity()).await, 500, json!(null)).await;
			shown(&mut tester, "Could not load recurring transactions.").await;
			tester.tap(&button("Retry loading schedules")).unwrap();
			fixture
				.list(
					json!([schedule("rent", "Rent", -12345, "2026-01-31", true)]),
					1,
					json!([account("rent", "Current", "GBP")]),
				)
				.await;
			shown(&mut tester, "1 schedule due").await;
			tester
				.tap(&button("Skip next occurrence for Rent"))
				.unwrap();
			tester.tap(&button("Confirm skip")).unwrap();
			reply(
				fixture
					.recurring(
						"skipOccurrence",
						json!({
							"recurringTransactionId": "rent",
							"expectedOccurrenceDate": "2026-01-31T00:00:00.000Z",
						}),
					)
					.await,
				401,
				json!(null),
			)
			.await;
			shown(
				&mut tester,
				"Could not confirm the action. Refresh schedules to check their current state.",
			)
			.await;
			fixture.quiet().await;
			assert!(
				tester
					.find(&button("Skip next occurrence for Rent"))
					.is_err()
			);

			tester.tap(&button("Refresh schedules")).unwrap();
			reply(fixture.recurring("list", entity()).await, 401, json!(null)).await;
			reply(
				fixture
					.expect(
						"jwtRefresh/refreshAccessToken",
						None,
						json!({"refreshToken":"refresh-token"}),
					)
					.await,
				200,
				auth("fresh-token"),
			)
			.await;
			reply(
				fixture
					.expect("recurringTransaction/list", Some("fresh-token"), entity())
					.await,
				200,
				json!([]),
			)
			.await;
			reply(
				fixture
					.expect(
						"recurringTransaction/countDue",
						Some("fresh-token"),
						entity(),
					)
					.await,
				200,
				json!(0),
			)
			.await;
			shown(&mut tester, "No recurring transactions yet").await;
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn stale_skip_requires_refresh_and_a_new_confirmation() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone());
			let accounts = json!([account("rent", "Current", "GBP")]);
			fixture
				.list(
					json!([schedule("rent", "Rent", -12345, "2026-01-31", true)]),
					1,
					accounts.clone(),
				)
				.await;
			shown(&mut tester, "Monthly · Next 2026-01-31").await;
			tester
				.tap(&button("Skip next occurrence for Rent"))
				.unwrap();
			tester.tap(&button("Confirm skip")).unwrap();
			let skip = fixture
				.recurring(
					"skipOccurrence",
					json!({
						"recurringTransactionId": "rent",
						"expectedOccurrenceDate": "2026-01-31T00:00:00.000Z",
					}),
				)
				.await;
			reply(
				skip,
				400,
				json!({
					"__className__": "ValidationException",
					"message": "The occurrence has changed. Refresh schedules before skipping.",
				}),
			)
			.await;
			shown(
				&mut tester,
				"Could not confirm the action. Refresh schedules to check their current state.",
			)
			.await;
			assert!(tester.find(&button("Confirm skip")).is_err());
			fixture.quiet().await;

			tester.tap(&button("Refresh schedules")).unwrap();
			fixture
				.list(
					json!([schedule("rent", "Rent", -12345, "2026-02-28", true)]),
					0,
					accounts,
				)
				.await;
			shown(&mut tester, "Monthly · Next 2026-02-28").await;
			assert!(tester.find(&button("Confirm skip")).is_err());
			assert!(
				tester
					.find(&button("Skip next occurrence for Rent"))
					.is_ok()
			);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn uncertain_post_does_not_post_again_when_schedules_are_refreshed() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone());
			let schedules = json!([schedule("rent", "Rent", -12345, "2026-01-31", true)]);
			let accounts = json!([account("rent", "Current", "GBP")]);
			fixture.list(schedules.clone(), 1, accounts.clone()).await;
			shown(&mut tester, "1 schedule due").await;
			tester.tap(&button("Post due")).unwrap();
			tester.tap(&button("Confirm posting")).unwrap();
			reply(
				fixture.recurring("postDue", entity()).await,
				500,
				json!(null),
			)
			.await;
			shown(
				&mut tester,
				"Could not confirm the action. Refresh schedules to check their current state.",
			)
			.await;
			fixture.quiet().await;
			assert!(tester.find(&button("Post due")).is_err());
			tester.tap(&button("Refresh schedules")).unwrap();
			fixture.list(schedules, 1, accounts).await;
			shown(&mut tester, "1 schedule due").await;
			tester.find(&button("Post due")).unwrap();
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn late_post_response_cannot_refresh_or_change_a_replaced_session() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone());
			fixture
				.list(
					json!([schedule("rent", "Rent", -12345, "2026-01-31", true)]),
					1,
					json!([account("rent", "Current", "GBP")]),
				)
				.await;
			shown(&mut tester, "1 schedule due").await;
			tester.tap(&button("Post due")).unwrap();
			tester.tap(&button("Confirm posting")).unwrap();
			let post = fixture.recurring("postDue", entity()).await;
			fixture.session.sign_in(credentials("new-session"));
			navigation.replace(Login);
			tester.pump();
			reply(post, 200, json!(2)).await;
			fixture.quiet().await;
			navigation.replace(Route::parse(PATH).unwrap());
			tester.pump();
			reply(
				fixture
					.expect("recurringTransaction/list", Some("new-session"), entity())
					.await,
				200,
				json!([]),
			)
			.await;
			reply(
				fixture
					.expect(
						"recurringTransaction/countDue",
						Some("new-session"),
						entity(),
					)
					.await,
				200,
				json!(0),
			)
			.await;
			shown(&mut tester, "No recurring transactions yet").await;
			assert!(
				tester
					.query_by_text("Posted 2 transactions.")
					.unwrap()
					.is_none()
			);
			fixture.quiet().await;
		})
		.await;
}
