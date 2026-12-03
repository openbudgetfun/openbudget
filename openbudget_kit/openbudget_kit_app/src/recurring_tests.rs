use std::time::Duration;

use leptoskit::native::Role;
use leptoskit::native::Tristate;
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
const CALENDAR_PATH: &str = "/budgets/home/more/recurring/calendar";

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

fn summary(id: &str, month: i32) -> Value {
	json!({
		"month": month,
		"entity": {
			"id": id, "name": id, "ownerId": "owner", "kind": "individual",
			"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Pacific/Auckland",
			"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
			"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01T00:00:00.000Z",
			"updatedAt": "2026-01-01T00:00:00.000Z",
		}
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
		reply(self.recurring("list", entity()).await, 200, rows).await;
		reply(self.recurring("countDue", entity()).await, 200, json!(due)).await;
		self.accounts("test-token", accounts).await;
	}

	async fn summaries(&self, token: &str, rows: Value) {
		reply(
			self.expect("entity/listSummaries", Some(token), json!({}))
				.await,
			200,
			rows,
		)
		.await;
	}

	async fn accounts(&self, token: &str, rows: Value) {
		reply(
			self.expect("account/list", Some(token), entity()).await,
			200,
			rows,
		)
		.await;
	}

	async fn references(&self, payees: Value, envelopes: Value) {
		for (path, rows) in [("payee/list", payees), ("envelope/list", envelopes)] {
			reply(
				self.expect(path, Some("test-token"), entity()).await,
				200,
				rows,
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
	mount_at(session, PATH)
}

fn mount_at(session: Session, path: &str) -> (WidgetTester, Navigation) {
	let route = Route::parse(path).unwrap();
	assert_eq!(route.href().as_str(), path);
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

fn radio(label: &str) -> Finder {
	Finder::aria_role(Role::Radio, label)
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
			shown(&mut tester, "Next 31 Jan 2026").await;
			shown(&mut tester, "1 schedule due").await;
			assert!(
				tester
					.find(&button("Skip next occurrence for Pay"))
					.is_err()
			);

			tester.resize(320.0, 800.0).unwrap();
			tester.find(&button("‹ More")).unwrap();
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
				"Skip the next occurrence of Rent (shown for 28 Feb 2026)?",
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
			shown(&mut tester, "Next 28 Mar 2026").await;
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
			tester.tap(&button("Retry")).unwrap();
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
			fixture.accounts("fresh-token", json!([])).await;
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
			shown(&mut tester, "Next 31 Jan 2026").await;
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
			shown(&mut tester, "Next 28 Feb 2026").await;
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
			fixture.accounts("new-session", json!([])).await;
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

#[tokio::test]
async fn add_from_empty_rejects_invalid_amounts_and_dates_then_refreshes_once() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone());
			tester.resize(390.0, 2000.0).unwrap();
			let mut closed = account("closed", "Closed", "GBP");
			closed["closedAt"] = json!("2026-01-01T00:00:00.000Z");
			let mut foreign = account("foreign", "Other entity", "KWD");
			foreign["entityId"] = json!("away");
			let mut snapshot = account("snapshot", "Snapshot", "GBP");
			snapshot["balanceSource"] = json!("snapshots");
			let accounts = json!([
				account("yen", "Cash", "JPY"),
				account("dinar", "Savings", "KWD"),
				closed,
				foreign,
				snapshot
			]);
			fixture.list(json!([]), 0, accounts.clone()).await;
			shown(&mut tester, "No recurring transactions yet").await;
			assert!(tester.find(&button("Save schedule")).is_err());
			assert!(tester.find(&button("Refresh schedules")).is_err());
			tester.tap(&button("Add schedule")).unwrap();
			assert!(tester.find(&button("Add schedule")).is_err());
			tester.find(&button("Save schedule")).unwrap();
			fixture
				.references(
					json!([
						{"id": "partner", "entityId": "home", "name": "Partner"},
						{"id": "foreign-payee", "entityId": "away", "name": "Other payee"}
					]),
					json!([{"id": "savings", "entityId": "home", "name": "Savings envelope"}]),
				)
				.await;
			shown(&mut tester, "No payee ›").await;
			tester.tap(&button("Account: Choose account")).unwrap();
			for label in ["Closed (GBP)", "Other entity (KWD)", "Snapshot (GBP)"] {
				assert!(tester.find(&radio(label)).is_err());
			}
			tester.tap(&radio("Cash (JPY)")).unwrap();
			tester
				.enter_text(&Finder::label("Description"), "  Contract fees  ")
				.unwrap();
			tester
				.enter_text(&Finder::label("Amount (JPY)"), "12.1")
				.unwrap();
			tester.tap(&button("Save schedule")).unwrap();
			shown(
				&mut tester,
				"Enter a positive amount within the currency’s precision and allowed range.",
			)
			.await;
			fixture.quiet().await;
			tester.tap(&button("Account: Cash")).unwrap();
			tester.tap(&radio("Savings (KWD)")).unwrap();
			tester.tap(&button("Save schedule")).unwrap();
			shown(
				&mut tester,
				"Enter a positive amount within the currency’s precision and allowed range.",
			)
			.await;
			tester
				.enter_text(&Finder::label("Amount (KWD)"), "12.345")
				.unwrap();
			crate::components::calendar::select_date_for_test(
				&mut tester,
				"Start date",
				crate::services::entity_today("UTC"),
				chrono::NaiveDate::from_ymd_opt(2028, 2, 29).unwrap(),
			);
			tester.tap(&button("More details")).unwrap();
			tester
				.enter_text(&Finder::label("End date (optional)"), "2028-01-31")
				.unwrap();
			tester.tap(&button("Save schedule")).unwrap();
			shown(
				&mut tester,
				"The end date must be on or after the schedule date.",
			)
			.await;
			fixture.quiet().await;
			tester
				.enter_text(&Finder::label("End date (optional)"), "2028-03-31")
				.unwrap();
			tester
				.enter_text(&Finder::label("Memo (optional)"), " Invoice ")
				.unwrap();
			tester.tap(&radio("Income")).unwrap();
			tester.tap(&radio("Every two weeks")).unwrap();
			tester.tap(&button("Payee: No payee")).unwrap();
			assert!(tester.find(&radio("Other payee")).is_err());
			tester.tap(&radio("Partner")).unwrap();
			tester.tap(&button("Envelope: No envelope")).unwrap();
			tester.tap(&radio("Savings envelope")).unwrap();
			tester.tap(&button("Save schedule")).unwrap();
			assert!(tester.tap(&button("Save schedule")).is_err());
			let create = fixture
				.recurring(
					"create",
					json!({
						"accountId": "dinar", "description": "Contract fees", "amountMinor": 12345,
						"frequency": "biweekly", "nextDate": "2028-02-29T00:00:00.000Z",
						"endDate": "2028-03-31T00:00:00.000Z", "memo": "Invoice",
						"payeeId": "partner", "envelopeId": "savings"
					}),
				)
				.await;
			fixture.quiet().await;
			let mut created = schedule("new-schedule", "Contract fees", 12345, "2028-02-29", true);
			created["accountId"] = json!("dinar");
			created["frequency"] = json!("biweekly");
			reply(create, 200, created.clone()).await;
			fixture.list(json!([created]), 0, accounts).await;
			shown(&mut tester, "Schedule added.").await;
			shown(&mut tester, "Next 29 Feb 2028").await;
			assert_eq!(navigation.current().href().as_str(), PATH);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn edit_preserves_direction_and_leaves_advanced_date_untouched_while_clearing_options() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone());
			let accounts = json!([account("rent", "Current", "KWD")]);
			let mut original = schedule("rent", "Rent", -12345, "2027-01-31", true);
			original["memo"] = json!("Old memo");
			original["endDate"] = json!("2027-04-30T00:00:00.000Z");
			original["payeeId"] = json!("vendor");
			original["envelopeId"] = json!("housing");
			fixture.list(json!([original]), 1, accounts.clone()).await;
			shown(&mut tester, "Next 31 Jan 2027").await;
			tester.tap(&button("Edit schedule for Rent")).unwrap();
			fixture
				.references(
					json!([{"id": "vendor", "entityId": "home", "name": "Landlord"}]),
					json!([{"id": "housing", "entityId": "home", "name": "Housing"}]),
				)
				.await;
			shown(&mut tester, "Landlord ›").await;
			shown(&mut tester, "Housing ›").await;
			shown(&mut tester, "Expense").await;
			assert!(tester.find(&radio("Income")).is_err());
			tester.tap(&button("Save schedule")).unwrap();
			shown(&mut tester, "Change a field before saving.").await;
			fixture.quiet().await;
			tester
				.enter_text(&Finder::label("Description"), "Rent renewal")
				.unwrap();
			tester
				.enter_text(&Finder::label("Amount (KWD)"), "98.765")
				.unwrap();
			tester.tap(&button("More details")).unwrap();
			tester
				.enter_text(&Finder::label("End date (optional)"), "")
				.unwrap();
			tester
				.enter_text(&Finder::label("Memo (optional)"), " ")
				.unwrap();
			tester.tap(&button("Payee: Landlord")).unwrap();
			tester.tap(&radio("No payee")).unwrap();
			tester.tap(&button("Envelope: Housing")).unwrap();
			tester.tap(&radio("No envelope")).unwrap();
			tester.tap(&button("Save schedule")).unwrap();
			let update = fixture
				.recurring(
					"update",
					json!({
						"recurringTransactionId": "rent", "description": "Rent renewal", "amountMinor": -98765,
						"frequency": null, "nextDate": null, "endDate": null, "clearEndDate": true,
						"memo": "", "payeeId": null, "clearPayee": true, "envelopeId": null, "clearEnvelope": true
					}),
				)
				.await;
			let updated = schedule("rent", "Rent renewal", -98765, "2027-02-28", true);
			reply(update, 200, updated.clone()).await;
			fixture.list(json!([updated]), 0, accounts).await;
			shown(&mut tester, "Schedule updated.").await;
			shown(&mut tester, "Next 28 Feb 2027").await;
			shown(&mut tester, "Rent renewal").await;
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn failed_create_requires_reading_current_schedules_before_another_save() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone());
			let accounts = json!([account("yen", "Cash", "JPY")]);
			fixture.list(json!([]), 0, accounts.clone()).await;
			shown(&mut tester, "No recurring transactions yet").await;
			tester.tap(&button("Add schedule")).unwrap();
			fixture.references(json!([]), json!([])).await;
			shown(&mut tester, "No payee ›").await;
			tester.tap(&button("Account: Choose account")).unwrap();
			tester.tap(&radio("Cash (JPY)")).unwrap();
			tester
				.enter_text(&Finder::label("Description"), "Insurance")
				.unwrap();
			tester
				.enter_text(&Finder::label("Amount (JPY)"), "125")
				.unwrap();
			crate::components::calendar::select_date_for_test(
				&mut tester,
				"Start date",
				crate::services::entity_today("UTC"),
				chrono::NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
			);
			tester.tap(&button("Save schedule")).unwrap();
			reply(
				fixture
					.recurring(
						"create",
						json!({
							"accountId": "yen", "description": "Insurance", "amountMinor": -125,
							"frequency": "monthly", "nextDate": "2027-12-31T00:00:00.000Z",
							"endDate": null, "memo": null, "payeeId": null, "envelopeId": null
						}),
					)
					.await,
				500,
				json!(null),
			)
			.await;
			shown(
				&mut tester,
				"Could not confirm the action. Refresh schedules to check their current state.",
			)
			.await;
			assert!(tester.find(&button("Add schedule")).is_err());
			fixture.quiet().await;
			tester.tap(&button("Refresh schedules")).unwrap();
			let mut created = schedule("persisted", "Insurance", -125, "2027-12-31", true);
			created["accountId"] = json!("yen");
			fixture.list(json!([created]), 0, accounts).await;
			shown(&mut tester, "Insurance").await;
			assert!(tester.find(&button("Save schedule")).is_err());
			assert!(tester.find(&button("Add schedule")).is_ok());
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn late_update_does_not_refresh_or_replace_the_other_entity() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone());
			fixture
				.list(
					json!([schedule("rent", "Rent", -12345, "2028-01-31", true)]),
					0,
					json!([account("rent", "Current", "GBP")]),
				)
				.await;
			shown(&mut tester, "Next 31 Jan 2028").await;
			tester.tap(&button("Edit schedule for Rent")).unwrap();
			fixture.references(json!([]), json!([])).await;
			shown(&mut tester, "No payee ›").await;
			crate::components::calendar::select_date_for_test(
				&mut tester,
				"Next date",
				Some(chrono::NaiveDate::from_ymd_opt(2028, 1, 31).unwrap()),
				chrono::NaiveDate::from_ymd_opt(2028, 2, 29).unwrap(),
			);
			tester.tap(&button("Save schedule")).unwrap();
			let update = fixture
				.recurring(
					"update",
					json!({
						"recurringTransactionId": "rent", "description": null, "amountMinor": null,
						"frequency": null, "nextDate": "2028-02-29T00:00:00.000Z", "endDate": null,
						"clearEndDate": null, "memo": null, "payeeId": null, "clearPayee": null,
						"envelopeId": null, "clearEnvelope": null
					}),
				)
				.await;
			let path = "/budgets/away/more/recurring";
			navigation.replace(Route::parse(path).unwrap());
			tester.pump();
			for (endpoint, rows) in [
				("recurringTransaction/list", json!([])),
				("recurringTransaction/countDue", json!(0)),
				("account/list", json!([])),
			] {
				let read = fixture
					.expect(endpoint, Some("test-token"), json!({"entityId": "away"}))
					.await;
				reply(read, 200, rows).await;
			}
			shown(&mut tester, "No recurring transactions yet").await;
			reply(
				update,
				200,
				schedule("rent", "Rent", -12345, "2028-02-29", true),
			)
			.await;
			fixture.quiet().await;
			tester.pump();
			assert_eq!(navigation.current().href().as_str(), path);
			assert!(tester.query_by_text("Schedule updated.").unwrap().is_none());
			tester.find(&button("Add schedule")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn calendar_opens_from_the_list_and_selects_projected_days_on_a_narrow_phone() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone());
			let mut rent = schedule("rent", "Studio rent", -12345, "2026-01-31", true);
			rent["endDate"] = json!("2026-03-28T00:00:00.000Z");
			let income = schedule("income", "Contract income", 987654, "2026-02-28", true);
			let inactive = schedule("inactive", "Inactive bill", -90, "2026-02-28", false);
			let rows = json!([rent, income, inactive]);
			let accounts = json!([
				account("rent", "Studio", "KWD"),
				account("income", "Savings", "JPY"),
			]);
			fixture.list(rows.clone(), 0, accounts.clone()).await;
			shown(&mut tester, "No schedules due").await;
			tester.tap(&button("Open recurring calendar")).unwrap();
			assert_eq!(navigation.current().href().as_str(), CALENDAR_PATH);

			fixture
				.summaries(
					"test-token",
					json!([summary("other", 202601), summary("home", 202602)]),
				)
				.await;
			reply(fixture.recurring("list", entity()).await, 200, rows.clone()).await;
			fixture.accounts("test-token", accounts.clone()).await;
			tester.resize(320.0, 800.0).unwrap();
			shown(&mut tester, "February 2026").await;
			tester
				.get_by_text("Projected occurrences. See Accounts for posted transactions.")
				.unwrap();

			let day = button("Saturday, February 28, 2026, 2 projections");
			let target = tester.find(&day).unwrap();
			assert!(target.frame.width >= 44.0, "{:?}", target.frame);
			assert!(target.frame.height >= 44.0, "{:?}", target.frame);
			tester.tap(&day).unwrap();

			assert_eq!(
				tester.find(&day).unwrap().props.aria.unwrap().pressed,
				Some(Tristate::True)
			);
			// Headless taps do not scroll the detail list above the new tab bar.
			tester.resize(320.0, 900.0).unwrap();
			for text in [
				"28 Feb 2026",
				"Studio rent",
				"-KWD 12.345",
				"Contract income",
				"¥987,654",
			] {
				tester.get_by_text(text).unwrap();
			}
			assert!(tester.query_by_text("Inactive bill").unwrap().is_none());

			tester.tap(&button("Next month")).unwrap();
			tester.get_by_text("March 2026").unwrap();
			tester
				.get_by_text("Select a day to see its projections.")
				.unwrap();
			assert!(tester.query_by_text("Studio rent").unwrap().is_none());
			tester
				.tap(&button("Saturday, March 28, 2026, 2 projections"))
				.unwrap();
			tester.get_by_text("Studio rent").unwrap();

			tester
				.tap(&button("Tuesday, March 31, 2026, no projections"))
				.unwrap();
			tester
				.get_by_text("No projected occurrences on this day.")
				.unwrap();
			tester.tap(&button("Next month")).unwrap();
			tester
				.tap(&button("Tuesday, April 28, 2026, 1 projection"))
				.unwrap();
			tester.get_by_text("Contract income").unwrap();
			assert!(tester.query_by_text("Studio rent").unwrap().is_none());
			tester.tap(&button("Previous month")).unwrap();
			tester.get_by_text("March 2026").unwrap();
			fixture.quiet().await;

			tester
				.tap(&button("Back to recurring transactions"))
				.unwrap();
			assert_eq!(navigation.current().href().as_str(), PATH);
			fixture.list(rows, 0, accounts).await;
			shown(&mut tester, "No schedules due").await;
			tester.find(&button("Add schedule")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn calendar_discards_reads_from_an_old_route_and_a_replaced_session() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount_at(fixture.session.clone(), CALENDAR_PATH);
			fixture
				.summaries("test-token", json!([summary("home", 202602)]))
				.await;
			let old_route = fixture.recurring("list", entity()).await;

			let studio_path = "/budgets/studio/more/recurring/calendar";
			let studio = json!({"entityId": "studio"});
			navigation.navigate(Route::parse(studio_path).unwrap());
			tester.pump();
			fixture
				.summaries("test-token", json!([summary("studio", 202603)]))
				.await;
			let old_session = fixture
				.expect(
					"recurringTransaction/list",
					Some("test-token"),
					studio.clone(),
				)
				.await;

			fixture.session.sign_in(credentials("new-token"));
			tester.pump();
			fixture
				.summaries("new-token", json!([summary("studio", 202604)]))
				.await;

			let mut fresh = schedule("income", "New session income", 123, "2026-04-01", true);
			fresh["entityId"] = json!("studio");
			reply(
				fixture
					.expect(
						"recurringTransaction/list",
						Some("new-token"),
						studio.clone(),
					)
					.await,
				200,
				json!([fresh]),
			)
			.await;
			let mut linked = account("income", "Studio", "JPY");
			linked["entityId"] = json!("studio");
			reply(
				fixture
					.expect("account/list", Some("new-token"), studio)
					.await,
				200,
				json!([linked]),
			)
			.await;
			shown(&mut tester, "April 2026").await;
			tester
				.tap(&button("Wednesday, April 1, 2026, 1 projection"))
				.unwrap();
			tester.get_by_text("New session income").unwrap();

			reply(
				old_route,
				200,
				json!([schedule("old", "Old route", -1, "2026-02-01", true)]),
			)
			.await;
			let mut old = schedule("old", "Old session", -1, "2026-03-01", true);
			old["entityId"] = json!("studio");
			reply(old_session, 200, json!([old])).await;
			fixture.quiet().await;
			tester.pump();

			assert_eq!(navigation.current().href().as_str(), studio_path);
			for text in ["February 2026", "March 2026", "Old route", "Old session"] {
				assert!(tester.query_by_text(text).unwrap().is_none());
			}
			tester.get_by_text("New session income").unwrap();
			tester.get_by_text("¥123").unwrap();
		})
		.await;
}
