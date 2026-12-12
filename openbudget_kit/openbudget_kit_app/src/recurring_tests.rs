//! Recurring against a stub server: what each schedule says, the calendar,
//! the add and edit sheet, and every change sent once with its Undo.

use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::native::Tristate;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_money::format_minor_for_code;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::calm;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Recurring;
use crate::routes::Route;
use crate::test_api::*;

const PATH: &str = "/budgets/home/more/recurring";
const CALENDAR_PATH: &str = "/budgets/home/more/recurring/calendar";
const UNCERTAIN: &str = "Could not confirm that change. It may already have been made, so nothing \
                         is sent again until you check. What you typed is kept.";

// ── The stub server ─────────────────────────────────────────────────────

impl Fixture {
	async fn recurring(&mut self, method: &str, body: Value) -> Request {
		self.expect(
			&format!("recurringTransaction/{method}"),
			Some("test-token"),
			body,
		)
		.await
	}

	/// The five reads the screen sends at once, in whatever order they come.
	async fn load(&mut self, token: &str, entity: &str) -> Load {
		let mut load = Load::default();
		for _ in 0..5 {
			let request = self.next().await;
			assert_eq!(request.token.as_deref(), Some(&*format!("Bearer {token}")));
			let slot = match request.path.as_str() {
				"recurringTransaction/list" => &mut load.list,
				"recurringTransaction/countDue" => &mut load.due,
				"account/list" => &mut load.accounts,
				"payee/list" => &mut load.payees,
				"budget/getMonth" => {
					assert_eq!(
						request.body,
						json!({"entityId": entity, "month": month_number(today())})
					);
					&mut load.month
				}
				path => panic!("unexpected request to {path}"),
			};
			if request.path != "budget/getMonth" {
				assert_eq!(request.body, json!({"entityId": entity}));
			}
			assert!(slot.is_none(), "{} was read twice", request.path);
			*slot = Some(request);
		}
		load
	}
}

#[derive(Default)]
struct Load {
	list: Option<Request>,
	due: Option<Request>,
	accounts: Option<Request>,
	month: Option<Request>,
	payees: Option<Request>,
}

impl Load {
	fn reply(self, household: &Household) {
		self.list.unwrap().reply(household.schedules.clone());
		self.due.unwrap().reply(json!(household.due));
		self.accounts.unwrap().reply(household.accounts.clone());
		self.month.unwrap().reply(household.month.clone());
		self.payees.unwrap().reply(household.payees.clone());
	}
}

// ── Data ────────────────────────────────────────────────────────────────

fn today() -> NaiveDate {
	crate::services::entity_today("UTC").unwrap()
}

fn later(days: u64) -> NaiveDate {
	today().checked_add_days(Days::new(days)).unwrap()
}

fn month_number(date: NaiveDate) -> i32 {
	date.year() * 100 + date.month() as i32
}

fn wire(date: NaiveDate) -> String {
	format!("{date}T00:00:00.000Z")
}

fn full_day(date: NaiveDate) -> String {
	date.format("%-d %b %Y").to_string()
}

fn day(date: NaiveDate) -> String {
	date.format("%-d %b").to_string()
}

/// An amount as a row says it aloud.
fn spoken(minor: i64, code: &str) -> String {
	calm::spoken_amount(&format_minor_for_code(minor, code))
}

fn schedule(id: &str, account: &str, name: &str, amount: i64, next: NaiveDate) -> Value {
	json!({
		"id": id, "entityId": "home", "accountId": account, "description": name,
		"amountMinor": amount, "frequency": "monthly", "nextDate": wire(next),
		"payeeId": null, "envelopeId": null, "memo": null, "endDate": null, "isActive": true,
	})
}

fn account(id: &str, name: &str, currency: &str) -> Value {
	json!({
		"id": id, "entityId": "home", "name": name, "kind": "checking",
		"currencyCode": currency, "balanceSource": "transactions",
		"balanceMinor": 0, "onBudget": true,
	})
}

fn envelope(id: &str, name: &str, available: i64) -> Value {
	json!({
		"envelope": {
			"id": id, "entityId": "home", "categoryId": "living", "name": name,
			"sortOrder": 0, "isHidden": false, "createdAt": "2026-01-01", "updatedAt": "2026-01-01"
		},
		"carryoverMinor": 0, "allocatedMinor": available, "activityMinor": 0,
		"availableMinor": available, "goalUnderfundedMinor": 0
	})
}

fn month(envelopes: Vec<Value>) -> Value {
	let number = month_number(today());
	json!({
		"entityId": "home", "month": number, "currencyCode": "GBP",
		"summary": {
			"month": number, "incomeMinor": 0, "uncategorizedMinor": 0, "fxDifferenceMinor": 0,
			"allocatedMinor": 0, "activityMinor": 0, "overspentLastMonthMinor": 0,
			"assignedInFutureMinor": 0, "readyToAssignMinor": 0, "availableMinor": 0
		},
		"categories": [],
		"envelopes": envelopes,
	})
}

/// What the five reads answer.
#[derive(Clone)]
struct Household {
	schedules: Value,
	due: usize,
	accounts: Value,
	month: Value,
	payees: Value,
}

impl Household {
	fn empty(accounts: Value) -> Self {
		Self {
			schedules: json!([]),
			due: 0,
			accounts,
			month: month(Vec::new()),
			payees: json!([]),
		}
	}

	/// Rent from Everyday, the phone bill its category cannot cover yet,
	/// pay coming in, insurance paid in dollars and a paused gym.
	fn full() -> Self {
		let mut rent = schedule("rent", "everyday", "Rent", -90_000, later(10));
		rent["envelopeId"] = json!("rent");
		rent["payeeId"] = json!("landlord");
		rent["memo"] = json!("Flat 2");
		rent["endDate"] = json!(wire(later(400)));
		let mut phone = schedule("phone", "everyday", "Phone", -2_500, later(3));
		phone["envelopeId"] = json!("bills");
		let salary = schedule("salary", "everyday", "Salary", 240_000, later(20));
		let mut insurance = schedule("insurance", "dollars", "Insurance", -1_200, later(12));
		insurance["envelopeId"] = json!("travel");
		let mut gym = schedule("gym", "everyday", "Gym", -3_000, later(5));
		gym["isActive"] = json!(false);
		Self {
			schedules: json!([rent, phone, salary, insurance, gym]),
			due: 0,
			accounts: json!([
				account("everyday", "Everyday", "GBP"),
				account("dollars", "Travel dollars", "USD"),
			]),
			month: month(vec![
				envelope("rent", "🏠 Rent", 100_000),
				envelope("bills", "Phone and internet", 1_000),
				envelope("travel", "Travel", 5_000),
			]),
			payees: json!([{"id": "landlord", "entityId": "home", "name": "Landlord"}]),
		}
	}

	fn row(&self, id: &str) -> Value {
		self.schedules
			.as_array()
			.unwrap()
			.iter()
			.find(|row| row["id"] == json!(id))
			.unwrap()
			.clone()
	}

	fn with(mut self, id: &str, row: Option<Value>) -> Self {
		let rows = self.schedules.as_array_mut().unwrap();
		let at = rows.iter().position(|row| row["id"] == json!(id));
		match (at, row) {
			(Some(at), Some(row)) => rows[at] = row,
			(Some(at), None) => {
				rows.remove(at);
			}
			(None, Some(row)) => rows.push(row),
			(None, None) => {}
		}
		self
	}
}

// ── The screen ──────────────────────────────────────────────────────────

/// Mounts Recurring at this width and answers its reads.
async fn ready(
	api: &mut Fixture,
	route: impl Into<Route>,
	width: f32,
	household: &Household,
) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(api.session.clone(), route);
	resize(&mut tester, width, 2600.0);
	api.load("test-token", "home").await.reply(household);
	wait_for_widget(&mut tester, &Finder::test_id("primary-action")).await;
	(tester, navigation)
}

fn href(route: impl Into<Route>) -> String {
	route.into().href().as_str().to_owned()
}

fn at(id: Option<&str>, sheet: Option<&str>) -> Recurring {
	Recurring {
		id: id.map(str::to_owned),
		sheet: sheet.map(str::to_owned),
		..Recurring::new("home")
	}
}

/// Opens the date picker from its row and chooses `target`.
fn pick_date(tester: &mut WidgetTester, row: &str, opening: NaiveDate, target: NaiveDate) {
	tester.tap(&Finder::label(row)).unwrap();
	let months =
		(target.year() - opening.year()) * 12 + target.month() as i32 - opening.month() as i32;
	for _ in 0..months.unsigned_abs() {
		tester
			.tap(&Finder::label(if months < 0 {
				"Previous month"
			} else {
				"Next month"
			}))
			.unwrap();
	}
	tester
		.tap(&Finder::label(target.format("%A, %-d %B %Y").to_string()))
		.unwrap();
	tester
		.tap(&Finder::label(format!("Use {}", full_day(target))))
		.unwrap();
}

// ── Tests ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn calendar_jump_focuses_and_reveals_the_displayed_month_without_navigating() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let month = today().with_day(1).unwrap() + Months::new(1);
			let route = Recurring {
				month: Some(month.format("%Y-%m").to_string()),
				..Recurring::new("home")
			};
			let (mut tester, navigation) =
				ready(&mut api, route.clone(), 390.0, &Household::full()).await;
			resize(&mut tester, 390.0, 844.0);
			let jump = button("Calendar");
			let add = tester.find(&button("Add schedule")).unwrap().frame;
			let target = tester.find(&jump).unwrap().frame;
			assert!(target.width >= 44.0 && target.height >= 44.0);
			assert!(target.x >= add.x + add.width);
			assert!(target.y < add.y + add.height && add.y < target.y + target.height);

			// WidgetTester exposes the host requests, not native scroll offsets.
			let heading = Finder::aria_role(Role::Heading, month.format("%B %Y").to_string());
			let before = tester.find(&heading).unwrap().props;
			assert!(before.focus_request.is_none() && before.reveal.is_none());
			tester.tap(&jump).unwrap();
			let first = tester.find(&heading).unwrap().props;
			assert!(first.focus_request.is_some());
			assert_eq!(first.reveal.unwrap().align, ScrollAlign::Start);
			tester.tap(&jump).unwrap();
			let again = tester.find(&heading).unwrap().props;
			assert!(again.focus_request > first.focus_request);
			assert!(again.reveal.unwrap().serial > first.reveal.unwrap().serial);
			assert_eq!(href(navigation.current()), href(route));
			resize(&mut tester, 1440.0, 1100.0);
			absent(&tester, &jump);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn each_schedule_says_when_it_lands_and_whether_its_category_has_the_money() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let household = Household::full();
			let (mut tester, navigation) =
				ready(&mut api, Recurring::new("home"), 390.0, &household).await;
			assert_eq!(href(navigation.current()), PATH);
			tester
				.get_by_text("5 schedules · 1 paused or ended")
				.unwrap();

			// Each row is one sentence: amount, how often, when, and where the
			// money stands. Paused ones say so instead of a date.
			let rows = [
				format!(
					"Phone, {} monthly, next {}, in 3 days, needs £15.00",
					spoken(-2_500, "GBP"),
					full_day(later(3))
				),
				format!(
					"Rent, {} monthly, next {}, in 10 days, funded",
					spoken(-90_000, "GBP"),
					full_day(later(10))
				),
				format!(
					"Insurance, {} monthly, next {}, in 12 days, paid in USD",
					spoken(-1_200, "USD"),
					full_day(later(12))
				),
				format!(
					"Salary, {} monthly, next {}, in 20 days, income",
					spoken(240_000, "GBP"),
					full_day(later(20))
				),
				format!("Gym, {} monthly, paused", spoken(-3_000, "GBP")),
			];
			for name in &rows {
				tester.find(&link(name)).unwrap();
			}
			// Omit the duplicate category from the subtitle only.
			tester.get_by_text("Everyday · Landlord").unwrap();
			tester.get_by_text("Everyday · Phone and internet").unwrap();
			let rent = tester.find(&link(&rows[1])).unwrap();
			assert_eq!(
				rent.props.aria().description.as_deref(),
				Some("Category: 🏠 Rent")
			);
			// Soonest first; paused last.
			let tops: Vec<f32> = rows
				.iter()
				.map(|name| tester.find(&link(name)).unwrap().frame.y)
				.collect();
			assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
			for row in tester.find_all(&Finder::test_id("recurring-row")) {
				assert!(row.frame.height >= 44.0, "{:?}", row.frame);
			}

			// The chips filter by direction and say how many each holds.
			tester.tap(&button("Coming in, 1")).unwrap();
			tester.find(&link(&rows[3])).unwrap();
			absent(&tester, &link(&rows[0]));
			assert_eq!(
				tester
					.find(&button("Coming in, 1"))
					.unwrap()
					.props
					.aria
					.unwrap()
					.pressed,
				Some(Tristate::True)
			);
			tester.tap(&button("All, 5")).unwrap();

			// The calendar moves by month in the address and comes back.
			tester.tap(&button("Later month")).unwrap();
			let next_month = today().with_day(1).unwrap() + Months::new(1);
			assert_eq!(
				href(navigation.current()),
				href(Recurring {
					month: Some(next_month.format("%Y-%m").to_string()),
					..Recurring::new("home")
				})
			);
			tester
				.get_by_text(&next_month.format("%B %Y").to_string())
				.unwrap();
			tester.tap(&button("This month")).unwrap();
			assert_eq!(href(navigation.current()), PATH);

			// Rent's day names what lands on it, in words.
			let rent_day = later(10);
			if rent_day.month() != today().month() {
				tester.tap(&button("Later month")).unwrap();
			}
			let cell = button(&format!(
				"{}: Rent {}",
				rent_day.format("%A %-d %B"),
				spoken(-90_000, "GBP")
			));
			let target = tester.find(&cell).unwrap();
			assert!(target.frame.height >= 44.0, "{:?}", target.frame);
			tester.tap(&cell).unwrap();
			assert_eq!(
				tester.find(&cell).unwrap().props.aria.unwrap().pressed,
				Some(Tristate::True)
			);
			tester
				.tap(&link(&format!("Rent, {}", spoken(-90_000, "GBP"))))
				.unwrap();
			let open = at(Some("rent"), None);
			assert_eq!(
				href(navigation.current()),
				href(Recurring {
					month: (rent_day.month() != today().month())
						.then(|| rent_day.format("%Y-%m").to_string()),
					..open
				})
			);

			// On a phone the schedule opens in a sheet with its facts.
			wait_for_widget(&mut tester, &Finder::test_id("recurring-detail")).await;
			tester
				.get_by_text("OpenBudget adds it to Everyday on each date, within the hour.")
				.unwrap();
			for fact in [
				"How often: Monthly".to_owned(),
				format!("Ends: {}", full_day(later(400))),
				"Category: 🏠 Rent".to_owned(),
				"Payee: Landlord".to_owned(),
				"Memo: Flat 2".to_owned(),
			] {
				tester.find(&Finder::label(fact)).unwrap();
			}
			absent(&tester, &Finder::test_id("recurring-inspector"));
			tester.tap(&button("Close Rent")).unwrap();
			absent(&tester, &Finder::test_id("recurring-detail"));

			// A wide window is a table beside the calendar, and an open
			// schedule docks beside them.
			resize(&mut tester, 1440.0, 1400.0);
			let list = tester.find(&Finder::test_id("recurring-list")).unwrap();
			let calendar = tester.find(&Finder::test_id("recurring-calendar")).unwrap();
			assert!(calendar.frame.x > list.frame.x + list.frame.width - 1.0);
			tester.tap(&link(&rows[0])).unwrap();
			wait_for_widget(&mut tester, &Finder::test_id("recurring-inspector")).await;
			absent(&tester, &Finder::test_id("recurring-detail"));
			// The row and the inspector both say what it needs.
			assert_eq!(tester.query_all_by_text("Needs £15.00").len(), 2);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_bill_already_paid_this_month_says_so_instead_of_asking_again() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			// Rent came out today and next lands a month on, so its category
			// is spent: this month's money must not be asked for it again.
			let paid = today();
			let next = paid.checked_add_months(Months::new(1)).unwrap();
			let mut rent = Household::full().row("rent");
			rent["nextDate"] = json!(wire(next));
			rent["createdAt"] = json!("2026-01-01T09:30:00.000Z");
			let mut household = Household::full().with("rent", Some(rent));
			household.month = month(vec![
				envelope("rent", "🏠 Rent", 0),
				envelope("bills", "Phone and internet", 1_000),
				envelope("travel", "Travel", 5_000),
			]);
			let (mut tester, _) =
				ready(&mut api, Recurring::new("home"), 1440.0, &household).await;
			let back = next.checked_sub_months(Months::new(1)).unwrap();
			let words = format!("Paid {}", day(back));
			assert_eq!(tester.query_all_by_text(&words).len(), 1);
			assert!(tester.query_all_by_text("Needs £900.00").is_empty());
			// The calendar keeps it on the day it came out.
			tester
				.tap(&Finder::label(format!("{}: Rent paid", back.format("%A %-d %B"))))
				.unwrap();
			tester.find(&link(&format!("Rent, {}, paid", spoken(-90_000, "GBP")))).unwrap();
			tester.find(&Finder::text("Paid")).unwrap();
			// Without its creation date nothing says it was posted, so the
			// next charge is still weighed against this month's money.
			let mut fresh = household.row("rent");
			fresh["createdAt"] = json!(wire(next));
			let fresh = household.clone().with("rent", Some(fresh));
			drop(tester);
			api.quiet().await;
			let mut api = Fixture::new().await;
			let (tester, _) = ready(&mut api, Recurring::new("home"), 1440.0, &fresh).await;
			assert_eq!(tester.query_all_by_text("Needs £900.00").len(), 1);
			assert!(tester.query_all_by_text(&words).is_empty());
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn adding_what_is_due_is_sent_once_and_a_lost_reply_waits_for_a_fresh_read() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let accounts = json!([account("everyday", "Everyday", "GBP")]);
			let veg = {
				let mut row = schedule("veg", "everyday", "Veg box", -4_500, today());
				row["frequency"] = json!("weekly");
				row
			};
			let due = Household {
				schedules: json!([veg]),
				due: 1,
				..Household::empty(accounts.clone())
			};
			let (mut tester, _) = ready(&mut api, Recurring::new("home"), 390.0, &due).await;
			tester.get_by_text("1 schedule · 1 due").unwrap();
			tester
				.get_by_text(
					"1 date is due and not added yet. OpenBudget adds it within the hour, or you can add it now.",
				)
				.unwrap();
			tester
				.find(&link(&format!(
					"Veg box, {} weekly, next {}, today",
					spoken(-4_500, "GBP"),
					full_day(today())
				)))
				.unwrap();

			tester.tap(&button("Add 1 now")).unwrap();
			let post = api.recurring("postDue", json!({"entityId": "home"})).await;
			tester.pump();
			// While it is on its way nothing else can be sent.
			assert!(tester.tap(&button("Add 1 now")).is_err());
			assert!(tester.tap(&button("Add schedule")).is_err());
			api.quiet().await;

			post.fail(500, Value::Null);
			wait_for(&mut tester, UNCERTAIN).await;
			api.quiet().await;
			absent(&tester, &button("Calendar"));
			absent(&tester, &button("Add 1 now"));
			assert!(tester.tap(&button("Add schedule")).is_err());
			tester
				.get_by_text(
					"Check your schedules first: the last change may already have been made.",
				)
				.unwrap();

			tester.tap(&button("Check schedules")).unwrap();
			api.load("test-token", "home").await.reply(&due);
			wait_for_widget(&mut tester, &button("Add 1 now")).await;

			press(&mut tester, &button("Add 1 now")).await;
			api.recurring("postDue", json!({"entityId": "home"}))
				.await
				.reply(json!(1));
			let mut moved = due.row("veg");
			moved["nextDate"] = json!(wire(later(7)));
			api.load("test-token", "home").await.reply(&Household {
				due: 0,
				..due.clone().with("veg", Some(moved))
			});
			wait_for(
				&mut tester,
				"Added 1 transaction to its account. To take it back, delete it in Accounts.",
			)
			.await;
			// The server says only how many it added, so there is nothing to undo.
			wait_gone(&mut tester, &Finder::test_id("recurring-due")).await;
			absent(&tester, &button("Undo"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn skipping_sends_the_date_shown_a_stale_one_asks_for_a_read_and_undo_puts_it_back() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let household = Household::full();
			let (mut tester, navigation) =
				ready(&mut api, at(Some("rent"), None), 1440.0, &household).await;
			wait_for_widget(&mut tester, &Finder::test_id("recurring-inspector")).await;
			let skip = button(&format!("Skip Rent on {}", full_day(later(10))));
			let expected = json!({
				"recurringTransactionId": "rent",
				"expectedOccurrenceDate": wire(later(10)),
			});

			// The date moved on elsewhere: the server refuses, and the screen
			// reads again before anything else is sent.
			tester.tap(&skip).unwrap();
			api.recurring("skipOccurrence", expected.clone())
				.await
				.fail(
					400,
					json!({"__className__": "ValidationException", "message": "The occurrence has changed."}),
				);
			wait_for(&mut tester, UNCERTAIN).await;
			absent(&tester, &skip);
			api.quiet().await;
			tester.tap(&button("Check schedules")).unwrap();
			api.load("test-token", "home").await.reply(&household);
			wait_for_widget(&mut tester, &skip).await;

			tester.tap(&skip).unwrap();
			let request = api.recurring("skipOccurrence", expected).await;
			tester.pump();
			assert!(tester.tap(&skip).is_err());
			api.quiet().await;
			let mut moved = household.row("rent");
			let after = later(10) + Months::new(1);
			moved["nextDate"] = json!(wire(after));
			request.reply(moved.clone());
			api.load("test-token", "home")
				.await
				.reply(&household.clone().with("rent", Some(moved)));
			wait_for(
				&mut tester,
				&format!(
					"Skipped Rent on {}. Next is {}.",
					day(later(10)),
					day(after)
				),
			)
			.await;
			assert_eq!(href(navigation.current()), href(at(Some("rent"), None)));

			press(&mut tester, &button("Undo")).await;
			api.recurring(
				"update",
				json!({"recurringTransactionId": "rent", "nextDate": wire(later(10)), "isActive": true}),
			)
			.await
			.reply(household.row("rent"));
			api.load("test-token", "home").await.reply(&household);
			wait_for(
				&mut tester,
				&format!("Rent lands on {} again.", day(later(10))),
			)
			.await;
			absent(&tester, &button("Undo"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn an_expired_session_never_replays_a_change_but_refreshes_the_read_after_it() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let household = Household::full();
			let (mut tester, _) =
				ready(&mut api, at(Some("phone"), None), 1440.0, &household).await;
			let skip = button(&format!("Skip Phone on {}", full_day(later(3))));
			wait_for_widget(&mut tester, &skip).await;
			tester.tap(&skip).unwrap();
			api.recurring(
				"skipOccurrence",
				json!({"recurringTransactionId": "phone", "expectedOccurrenceDate": wire(later(3))}),
			)
			.await
			.fail(401, Value::Null);
			wait_for(&mut tester, UNCERTAIN).await;
			// Neither a refresh nor the skip again: it may have happened.
			api.quiet().await;

			tester.tap(&button("Check schedules")).unwrap();
			let stale = api.load("test-token", "home").await;
			stale.list.unwrap().fail(401, Value::Null);
			api.expect(
				"jwtRefresh/refreshAccessToken",
				None,
				json!({"refreshToken": "refresh-token"}),
			)
			.await
			.reply(auth("fresh-token"));
			for request in [stale.due, stale.accounts, stale.month, stale.payees] {
				request.unwrap().fail(401, Value::Null);
			}
			api.load("fresh-token", "home").await.reply(&household);
			wait_for_widget(&mut tester, &skip).await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn pausing_and_deleting_each_say_what_happened_and_undo() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let household = Household::full();
			let (mut tester, navigation) =
				ready(&mut api, at(Some("phone"), None), 1440.0, &household).await;
			wait_for_widget(&mut tester, &button("Pause")).await;

			tester.tap(&button("Pause")).unwrap();
			let mut paused = household.row("phone");
			paused["isActive"] = json!(false);
			api.recurring(
				"update",
				json!({"recurringTransactionId": "phone", "isActive": false}),
			)
			.await
			.reply(paused.clone());
			let quiet = household.clone().with("phone", Some(paused.clone()));
			api.load("test-token", "home").await.reply(&quiet);
			wait_for(
				&mut tester,
				"Paused Phone. Nothing is added until you resume it.",
			)
			.await;
			wait_for(&mut tester, "Paused. Nothing is added until you resume it.").await;
			tester.find(&button("Resume")).unwrap();
			absent(
				&tester,
				&button(&format!("Skip Phone on {}", full_day(later(3)))),
			);

			press(&mut tester, &button("Undo")).await;
			api.recurring(
				"update",
				json!({"recurringTransactionId": "phone", "isActive": true}),
			)
			.await
			.reply(household.row("phone"));
			api.load("test-token", "home").await.reply(&household);
			wait_for(&mut tester, "Phone is running again.").await;

			press(&mut tester, &button("Delete Phone")).await;
			api.recurring("delete", json!({"recurringTransactionId": "phone"}))
				.await
				.reply(household.row("phone"));
			let without = household.clone().with("phone", None);
			api.load("test-token", "home").await.reply(&without);
			wait_for(
				&mut tester,
				"Deleted Phone. What it already added stays in Accounts.",
			)
			.await;
			assert_eq!(href(navigation.current()), PATH);
			absent(&tester, &Finder::test_id("recurring-inspector"));

			// Undo makes it again with every field it had.
			press(&mut tester, &button("Undo")).await;
			let mut again = household.row("phone");
			again["id"] = json!("phone-2");
			api.recurring(
				"create",
				json!({
					"accountId": "everyday", "description": "Phone", "amountMinor": -2_500,
					"frequency": "monthly", "nextDate": wire(later(3)), "payeeId": null,
					"envelopeId": "bills", "memo": null, "endDate": null
				}),
			)
			.await
			.reply(again.clone());
			api.load("test-token", "home")
				.await
				.reply(&without.with("phone-2", Some(again)));
			wait_for(&mut tester, "Brought back Phone.").await;
			assert_eq!(href(navigation.current()), href(at(Some("phone-2"), None)));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn adding_checks_each_field_beside_it_and_sends_exactly_what_was_chosen() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut closed = account("closed", "Closed", "GBP");
			closed["closedAt"] = json!("2026-01-01T00:00:00.000Z");
			let mut foreign = account("foreign", "Other budget", "KWD");
			foreign["entityId"] = json!("away");
			let mut snapshot = account("snapshot", "Snapshot", "GBP");
			snapshot["balanceSource"] = json!("snapshots");
			let empty = Household {
				payees: json!([
					{"id": "partner", "entityId": "home", "name": "Partner"},
					{"id": "foreign-payee", "entityId": "away", "name": "Other payee"}
				]),
				month: month(vec![envelope("savings", "Savings pot", 50_000)]),
				..Household::empty(json!([
					account("yen", "Cash", "JPY"),
					account("dinar", "Savings", "KWD"),
					closed,
					foreign,
					snapshot
				]))
			};
			let (mut tester, navigation) =
				ready(&mut api, Recurring::new("home"), 1440.0, &empty).await;
			tester
				.get_by_text(
					"Nothing repeats yet. Add rent, pay or a subscription once and OpenBudget adds it on each date.",
				)
				.unwrap();
			tester.tap(&button("Add schedule")).unwrap();
			assert_eq!(href(navigation.current()), href(at(None, Some("add"))));
			wait_for(&mut tester, "New schedule").await;
			// The sheet's button is the only primary on screen.
			assert_eq!(tester.find_all(&Finder::test_id("primary-action")).len(), 1);

			tester.tap(&button("Add schedule")).unwrap();
			wait_for(
				&mut tester,
				"Choose the account it comes out of or goes into.",
			)
			.await;
			api.quiet().await;

			// Only open accounts of this budget that count their transactions.
			tester.tap(&button("Account: Choose account")).unwrap();
			tester.find(&button("Cash · JPY")).unwrap();
			tester.find(&button("Savings · KWD")).unwrap();
			for gone in ["Closed · GBP", "Other budget · KWD", "Snapshot · GBP"] {
				absent(&tester, &button(gone));
			}
			absent(&tester, &Finder::test_id("primary-action"));
			tester.tap(&button("Cash · JPY")).unwrap();

			tester.tap(&button("Add schedule")).unwrap();
			wait_for(&mut tester, "Name it, such as Rent or Salary.").await;
			tester
				.enter_text(&Finder::label("Name"), "  Contract fees  ")
				.unwrap();
			tester
				.enter_text(&Finder::label("Amount (JPY)"), "12.1")
				.unwrap();
			tester.tap(&button("Add schedule")).unwrap();
			wait_for(&mut tester, "Enter a whole amount above zero in JPY.").await;
			api.quiet().await;

			tester.tap(&button("Account: Cash · JPY")).unwrap();
			tester.tap(&button("Savings · KWD")).unwrap();
			tester
				.enter_text(&Finder::label("Amount (KWD)"), "12.345")
				.unwrap();
			let first = later(45);
			pick_date(
				&mut tester,
				&format!("First date: {}", full_day(today())),
				today(),
				first,
			);
			tester.tap(&button("End date and memo")).unwrap();
			let early = first.pred_opt().unwrap();
			pick_date(&mut tester, "Ends: No end date", first, early);
			tester.tap(&button("Add schedule")).unwrap();
			wait_for(
				&mut tester,
				&format!(
					"It cannot end before it next lands on {}. Choose a later end date or remove it.",
					full_day(first)
				),
			)
			.await;
			api.quiet().await;
			let end = first + Months::new(2);
			pick_date(
				&mut tester,
				&format!("Ends: {}", full_day(early)),
				early,
				end,
			);
			tester
				.enter_text(&Finder::label("Memo"), " Invoice ")
				.unwrap();
			tester.tap(&button("Money coming in")).unwrap();
			tester.tap(&button("Every two weeks")).unwrap();
			tester.tap(&button("Payee: No payee")).unwrap();
			absent(&tester, &button("Other payee"));
			tester.tap(&button("Partner")).unwrap();
			tester.tap(&button("Category: No category")).unwrap();
			tester
				.tap(&Finder::label(format!(
					"Savings pot, {} available",
					spoken(50_000, "GBP")
				)))
				.unwrap();

			tester.tap(&button("Add schedule")).unwrap();
			let create = api
				.recurring(
					"create",
					json!({
						"accountId": "dinar", "description": "Contract fees", "amountMinor": 12_345,
						"frequency": "biweekly", "nextDate": wire(first), "payeeId": "partner",
						"envelopeId": "savings", "memo": "Invoice", "endDate": wire(end)
					}),
				)
				.await;
			tester.pump();
			assert!(tester.tap(&button("Add schedule")).is_err());
			api.quiet().await;
			let mut created = schedule("made", "dinar", "Contract fees", 12_345, first);
			created["frequency"] = json!("biweekly");
			create.reply(created.clone());
			let with = Household {
				schedules: json!([created]),
				..empty.clone()
			};
			api.load("test-token", "home").await.reply(&with);
			wait_for(
				&mut tester,
				&format!(
					"Added Contract fees: {} every two weeks, first on {}.",
					format_minor_for_code(12_345, "KWD"),
					full_day(first)
				),
			)
			.await;
			assert_eq!(href(navigation.current()), href(at(Some("made"), None)));
			absent(&tester, &Finder::test_id("recurring-sheet"));

			press(&mut tester, &button("Undo")).await;
			api.recurring("delete", json!({"recurringTransactionId": "made"}))
				.await
				.reply(with.row("made"));
			api.load("test-token", "home").await.reply(&empty);
			wait_for(&mut tester, "Removed Contract fees again.").await;
			assert_eq!(href(navigation.current()), PATH);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn editing_sends_only_what_changed_and_undo_restores_every_field() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let household = Household::full();
			let (mut tester, navigation) =
				ready(&mut api, at(Some("rent"), None), 1440.0, &household).await;
			wait_for_widget(&mut tester, &button("Edit")).await;
			tester.tap(&button("Edit")).unwrap();
			assert_eq!(
				href(navigation.current()),
				href(at(Some("rent"), Some("edit")))
			);
			wait_for(&mut tester, "Edit schedule").await;
			// Which way it goes and its account stay as they are.
			tester
				.find(&Finder::label("Goes out of: Everyday"))
				.unwrap();
			absent(&tester, &button("Money coming in"));

			tester.tap(&button("Save changes")).unwrap();
			wait_for(&mut tester, "Nothing has changed yet.").await;
			api.quiet().await;

			tester
				.enter_text(&Finder::label("Name"), "Rent renewal")
				.unwrap();
			tester
				.enter_text(&Finder::label("Amount (GBP)"), "987.65")
				.unwrap();
			tester.tap(&button("Remove end date")).unwrap();
			tester.enter_text(&Finder::label("Memo"), " ").unwrap();
			tester.tap(&button("Payee: Landlord")).unwrap();
			tester.tap(&button("No payee")).unwrap();
			tester.tap(&button("Category: 🏠 Rent")).unwrap();
			tester.tap(&button("No category")).unwrap();
			tester.tap(&button("Save changes")).unwrap();

			let mut renewed = household.row("rent");
			renewed["description"] = json!("Rent renewal");
			renewed["amountMinor"] = json!(-98_765);
			api.recurring(
				"update",
				json!({
					"recurringTransactionId": "rent", "description": "Rent renewal",
					"amountMinor": -98_765, "frequency": null, "nextDate": null,
					"payeeId": null, "clearPayee": true, "envelopeId": null, "clearEnvelope": true,
					"memo": "", "endDate": null, "clearEndDate": true
				}),
			)
			.await
			.reply(renewed.clone());
			api.load("test-token", "home")
				.await
				.reply(&household.clone().with("rent", Some(renewed)));
			wait_for(
				&mut tester,
				&format!(
					"Saved Rent renewal: {} monthly.",
					format_minor_for_code(-98_765, "GBP")
				),
			)
			.await;
			assert_eq!(href(navigation.current()), href(at(Some("rent"), None)));

			press(&mut tester, &button("Undo")).await;
			api.recurring(
				"update",
				json!({
					"recurringTransactionId": "rent", "description": "Rent",
					"amountMinor": -90_000, "frequency": "monthly", "nextDate": wire(later(10)),
					"payeeId": "landlord", "clearPayee": null, "envelopeId": "rent",
					"clearEnvelope": null, "memo": "Flat 2", "endDate": wire(later(400)),
					"clearEndDate": null
				}),
			)
			.await
			.reply(household.row("rent"));
			api.load("test-token", "home").await.reply(&household);
			wait_for(&mut tester, "Put Rent back as it was.").await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_lost_add_keeps_what_was_typed_on_the_phone_keypad_and_waits_for_a_read() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let empty = Household::empty(json!([account("everyday", "Everyday", "GBP")]));
			let (mut tester, navigation) =
				ready(&mut api, Recurring::new("home"), 390.0, &empty).await;
			absent(&tester, &button("Calendar"));
			tester.tap(&button("Add schedule")).unwrap();
			wait_for(&mut tester, "New schedule").await;
			// The one account it can use is already chosen.
			tester.find(&button("Account: Everyday · GBP")).unwrap();
			for key in ["1", "2", "Decimal point", "5"] {
				tester.tap(&button(key)).unwrap();
			}
			tester.find(&Finder::label("Amount £12.5")).unwrap();
			tester
				.enter_text(&Finder::label("Name"), "Insurance")
				.unwrap();
			tester.tap(&button("Add schedule")).unwrap();
			api.recurring(
				"create",
				json!({
					"accountId": "everyday", "description": "Insurance", "amountMinor": -1_250,
					"frequency": "monthly", "nextDate": wire(today()), "payeeId": null,
					"envelopeId": null, "memo": null, "endDate": null
				}),
			)
			.await
			.fail(500, Value::Null);
			wait_for(&mut tester, UNCERTAIN).await;
			absent(&tester, &Finder::test_id("recurring-sheet"));
			api.quiet().await;

			// The read shows it was made after all; the sheet comes back with
			// the draft, to keep or close.
			tester.tap(&button("Check schedules")).unwrap();
			let mut made = schedule("made", "everyday", "Insurance", -1_250, today());
			made["isActive"] = json!(true);
			api.load("test-token", "home").await.reply(&Household {
				schedules: json!([made]),
				due: 1,
				..empty.clone()
			});
			wait_for_widget(&mut tester, &Finder::test_id("recurring-sheet")).await;
			tester.find(&Finder::label("Amount £12.5")).unwrap();
			tester.tap(&button("Close new schedule")).unwrap();
			assert_eq!(href(navigation.current()), PATH);
			wait_for_widget(
				&mut tester,
				&link(&format!(
					"Insurance, {} monthly, next {}, today",
					spoken(-1_250, "GBP"),
					full_day(today())
				)),
			)
			.await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn late_replies_from_another_budget_or_session_change_nothing() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let household = Household::full();
			let (mut tester, navigation) =
				ready(&mut api, at(Some("rent"), None), 1440.0, &household).await;
			wait_for_widget(&mut tester, &button("Edit")).await;
			tester.tap(&button("Edit")).unwrap();
			wait_for(&mut tester, "Edit schedule").await;
			tester
				.enter_text(&Finder::label("Name"), "Rent renewal")
				.unwrap();
			tester.tap(&button("Save changes")).unwrap();
			let update = api.next().await;
			assert_eq!(update.path, "recurringTransaction/update");

			// Another budget opens before the reply arrives.
			navigation.replace(Recurring::new("away"));
			tester.pump();
			let away = api.load("test-token", "away").await;
			away.list.unwrap().reply(json!([]));
			away.due.unwrap().reply(json!(0));
			away.accounts.unwrap().reply(json!([]));
			away.month.unwrap().reply(Value::Null);
			away.payees.unwrap().reply(json!([]));
			wait_for(&mut tester, "Nothing repeats yet. Add rent, pay or a subscription once and OpenBudget adds it on each date.").await;
			let mut renewed = household.row("rent");
			renewed["description"] = json!("Rent renewal");
			update.reply(renewed);
			api.quiet().await;
			tester.pump();
			assert_eq!(href(navigation.current()), href(Recurring::new("away")));
			assert!(tester.query_all_by_text("Saved Rent renewal").is_empty());

			// Back home, adding what is due is still on its way when someone
			// else signs in.
			navigation.replace(Recurring::new("home"));
			tester.pump();
			api.load("test-token", "home").await.reply(&Household {
				due: 2,
				..household.clone()
			});
			wait_for_widget(&mut tester, &button("Add 2 now")).await;
			tester.tap(&button("Add 2 now")).unwrap();
			let post = api.recurring("postDue", json!({"entityId": "home"})).await;
			api.session.sign_in(credentials("new-session"));
			navigation.replace(Login);
			tester.pump();
			post.reply(json!(2));
			api.quiet().await;
			navigation.replace(Recurring::new("home"));
			tester.pump();
			api.load("new-session", "home").await.reply(&household);
			wait_for_widget(&mut tester, &Finder::test_id("recurring-list")).await;
			assert!(
				tester
					.query_all_by_text(
						"Added 2 transactions to their accounts. To take one back, delete it in Accounts."
					)
					.is_empty()
			);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn the_address_brings_back_the_old_calendar_and_an_open_edit_sheet() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let household = Household::full();

			// The calendar is part of Recurring now; its old address opens it.
			let (mut tester, navigation) =
				mount(api.session.clone(), Route::parse(CALENDAR_PATH).unwrap());
			resize(&mut tester, 390.0, 2600.0);
			assert_eq!(href(navigation.current()), PATH);
			api.load("test-token", "home").await.reply(&household);
			wait_for_widget(&mut tester, &Finder::test_id("recurring-calendar")).await;
			drop(tester);

			// A reload with the edit sheet in the address opens it with the
			// schedule as it is.
			let (mut tester, _) = mount(api.session.clone(), at(Some("rent"), Some("edit")));
			resize(&mut tester, 390.0, 2600.0);
			api.load("test-token", "home").await.reply(&household);
			wait_for(&mut tester, "Edit schedule").await;
			tester.find(&button("Payee: Landlord")).unwrap();
			tester.find(&button("Category: 🏠 Rent")).unwrap();
			tester.find(&Finder::label("Amount £900.00")).unwrap();
			absent(&tester, &Finder::test_id("recurring-detail"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn calendar_aligns_dates_and_previews_the_next_three_in_their_own_currencies() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let first = today().with_day(1).unwrap() + Months::new(1);
			let second = first + Days::new(1);
			let mut home = Household::full();
			home.schedules = json!([
				schedule("rent", "everyday", "Rent", -90_000, second),
				schedule("phone", "everyday", "Phone", -2_500, first),
				schedule("insurance", "dollars", "Insurance", -1_200, second),
				schedule(
					"salary",
					"everyday",
					"Salary",
					240_000,
					first + Days::new(3)
				),
				schedule("unknown", "missing", "Unknown", -500, first + Days::new(3)),
			]);
			let route = Recurring {
				month: Some(first.format("%Y-%m").to_string()),
				..Recurring::new("home")
			};
			let (mut tester, _) = ready(&mut api, route, 320.0, &home).await;
			for width in [320.0, 390.0, 1440.0] {
				resize(&mut tester, width, 2600.0);
				let frame = |id: &str| tester.find(&Finder::test_id(id)).unwrap().frame;
				let grid = frame("recurring-calendar");
				let agenda = frame("recurring-agenda");
				assert!(agenda.y >= grid.y + grid.height - 1.0);
				assert!((agenda.x + agenda.width / 2.0 - grid.x - grid.width / 2.0).abs() <= 1.0);
				for index in 0..14 {
					let date = first + Days::new(index);
					let cell = frame(&format!("recurring-day-{date}"));
					let header = frame(&format!("recurring-{}", date.format("%a")));
					assert!(
						(cell.x - header.x).abs() <= 1.0
							&& (cell.width - header.width).abs() <= 1.0
					);
					assert!((cell.width - grid.width / 7.0).abs() <= 1.0);
					assert!(
						cell.width >= 44.0 && cell.height == 44.0,
						"{width} {cell:?}"
					);
					assert!(cell.x >= 0.0 && cell.x + cell.width <= width + 1.0);
					let week = (first.weekday().num_days_from_monday() + date.day0()) / 7;
					assert!((cell.y - header.y - header.height - week as f32 * 44.0).abs() <= 1.0);
				}
				let rows = tester.find_all(&Finder::test_id("recurring-agenda-row"));
				assert_eq!(rows.len(), 3);
				for (name, date, minor, code, value) in [
					("Phone", first, -2_500, "GBP", "GBP -£25.00"),
					("Insurance", second, -1_200, "USD", "USD -$12.00"),
					("Rent", second, -90_000, "GBP", "GBP -£900.00"),
				] {
					let label = format!("{name}, {}, {}", spoken(minor, code), full_day(date));
					let row = tester.find(&link(&label)).unwrap().frame;
					let amount = tester.find(&Finder::text(value)).unwrap().frame;
					assert!(row.height >= 44.0 && row.y >= agenda.y);
					assert!(
						(row.x - agenda.x).abs() <= 1.0 && (row.width - agenda.width).abs() <= 1.0
					);
					assert!(
						amount.y >= row.y && amount.y + amount.height <= row.y + row.height + 1.0
					);
					assert!((amount.x + amount.width - row.x - row.width).abs() <= 1.0);
				}
			}
			for text in [
				"Going out · GBP",
				"£925",
				"Going out · USD",
				"$12",
				"£2,400",
				"Totals exclude items with an unavailable account or currency.",
			] {
				tester.find(&Finder::text(text)).unwrap();
			}
			absent(&tester, &Finder::text("£937"));
			tester
				.tap(&Finder::test_id(format!("recurring-day-{second}")))
				.unwrap();
			for text in ["Daily net · GBP", "Daily net · USD", "£900"] {
				tester.find(&Finder::text(text)).unwrap();
			}
			assert_eq!(tester.query_all_by_text("$12").len(), 2);
			assert_eq!(tester.query_all_by_text("−").len(), 2);
			let empty = Finder::test_id(format!("recurring-day-{}", first + Days::new(2)));
			tester.tap(&empty).unwrap();
			tester
				.find(&Finder::text("Nothing lands on this day."))
				.unwrap();
			tester.tap(&empty).unwrap();
			tester.find(&Finder::text("Upcoming")).unwrap();
			tester.tap(&button("Earlier month")).unwrap();
			tester
				.find(&Finder::text("No upcoming items in this month."))
				.unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn calendar_marks_the_daily_net_separately_from_the_amount() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let first = today().with_day(1).unwrap() + Months::new(1);
			let mut home = Household::empty(json!([account("a", "Everyday", "GBP")]));
			home.month = month(vec![envelope("rain", "☂ Rainy day", 0)]);
			let mut saving = schedule("s", "a", "Save", 500, first + Days::new(2));
			saving["envelopeId"] = json!("rain");
			home.schedules = json!([
				schedule("p", "a", "Pay", 2000, first),
				schedule("b", "a", "Bill", -1000, first + Days::new(1)),
				saving,
				schedule("r", "a", "Refund", 600, first + Days::new(3)),
				schedule("f", "a", "Fee", -600, first + Days::new(3)),
			]);
			let route = Recurring {
				month: Some(first.format("%Y-%m").to_string()),
				..Recurring::new("home")
			};
			let (mut tester, _) = ready(&mut api, route, 320.0, &home).await;
			for width in [320.0, 390.0, 1440.0] {
				resize(&mut tester, width, 2600.0);
				for (index, (sign, total)) in [("+", "£20"), ("−", "£10"), ("→", "£5"), ("=", "£0")]
					.into_iter()
					.enumerate()
				{
					let date = first + Days::new(index as u64);
					let cell = Finder::test_id(format!("recurring-day-{date}"));
					tester.tap(&cell).unwrap();
					let mark = tester.find(&Finder::text(sign)).unwrap().frame;
					let amount = tester.find(&Finder::text(total)).unwrap().frame;
					let agenda = tester
						.find(&Finder::test_id("recurring-agenda"))
						.unwrap()
						.frame;
					assert!(mark.y >= agenda.y, "{width} {sign}");
					assert!((mark.y - amount.y).abs() <= 2.0, "{width} {sign}");
					assert!(mark.x + mark.width <= amount.x + 1.0, "{width} {sign}");
					assert!((mark.x - amount.x).abs() < 24.0, "{width} {sign}");
					tester.tap(&cell).unwrap();
					absent(&tester, &Finder::text(sign));
				}
			}
		})
		.await;
}

/// Recurring with every kind of schedule, and its add and edit sheets, keep
/// one primary and fit at every width.
#[tokio::test]
async fn recurring_and_its_sheets_keep_one_primary_and_fit_at_every_width() {
	LocalSet::new()
		.run_until(async {
			for (route, name) in [
				(at(None, None), "Recurring"),
				(at(Some("rent"), None), "Recurring with Rent open"),
				(at(None, Some("add")), "the add sheet"),
				(at(Some("rent"), Some("edit")), "the edit sheet"),
			] {
				let mut api = Fixture::new().await;
				let (mut tester, _) = ready(&mut api, route, 390.0, &Household::full()).await;
				guard(&mut tester, name);
			}
		})
		.await;
}
