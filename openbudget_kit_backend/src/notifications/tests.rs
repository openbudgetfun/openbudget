//! What is told, to whom, and that it is told once. Time is always an
//! argument, and what a test makes is dated by it: none reads today's date.

mod inbox;
#[cfg(feature = "history-rehearsal")]
mod postgres;

use chrono::DateTime;
use chrono::Utc;
use openbudget_api::NotificationKind as Kind;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::Db;
use openbudget_db::MonzoConnection;
use openbudget_db::NewAccount;
use openbudget_db::NewCategory;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use openbudget_db::NewEnvelope;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::NewMonzoConnection;
use openbudget_db::NewNotice;
use openbudget_db::NewPlaidConnection;
use openbudget_db::NewRecurringTransaction;
use openbudget_db::NewSimplefinConnection;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::PlaidConnection;
use openbudget_db::SimplefinConnection;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value as Json;
use serde_json::json;

use super::*;
use crate::api::guide::tests::support;
use crate::background::Report;

fn at(text: &str) -> DateTime<Utc> {
	text.parse().unwrap()
}

fn day(text: &str) -> DateTime<Utc> {
	at(&format!("{text}T00:00:00Z"))
}

/// Long before anything a test looks at.
fn earlier() -> DateTime<Utc> {
	day("2027-01-01")
}

async fn state() -> BackendState {
	server(&openbudget_db::open_in_memory().await.unwrap())
}

/// A server that has just started on `db`.
fn server(db: &Db) -> BackendState {
	BackendState::new(db.clone(), "https://openbudget.test", b"synthetic-notifications-key", None).unwrap()
}

async fn sweep(state: &BackendState, now: &str) -> Report {
	let report = Box::pin(super::sweep::run(state, at(now))).await.unwrap();
	assert_eq!(report.failed, 0, "{now}: {report:?}");
	report
}

/// Everything `user` was ever told, oldest first.
async fn told(state: &BackendState, user: User) -> Vec<Notification> {
	Notification::query()
		.filter(|n| n.user_id.eq(user))
		.order_by(|n| n.created_at.asc())
		.order_by(|n| n.id.asc())
		.all(&state.db)
		.await
		.unwrap()
}

async fn topics(state: &BackendState, user: User) -> Vec<String> {
	told(state, user).await.into_iter().map(|n| n.topic).collect()
}

/// Says a row was made at `when`: the database stamps the real time.
async fn made(db: &Db, table: &str, id: Uuid, when: DateTime<Utc>) {
	let sql = format!("UPDATE \"{table}\" SET created_at = $1 WHERE id = $2");
	let args = vec![Value::Timestamp(when), Value::Uuid(id)];
	assert_eq!(db.execute(numbered(db, &sql, args)).await.unwrap(), 1);
}

async fn budget(state: &BackendState, owner: User, zone: &str, sort_order: i32) -> Entity {
	NewEntity {
		owner_id: owner,
		name: "Synthetic budget".into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: zone.into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&state.db)
	.await
	.unwrap()
}

async fn share(state: &BackendState, budget: &Entity, with: User, role: &str) -> EntityMember {
	NewEntityMember {
		entity_id: budget.id,
		user_id: with,
		role: role.into(),
		invited_by_id: None,
	}
	.insert(&state.db)
	.await
	.unwrap()
}

async fn account(state: &BackendState, budget: &Entity, currency: &str) -> Account {
	NewAccount {
		entity_id: budget.id,
		name: "Synthetic account".into(),
		kind: "checking".into(),
		currency_code: currency.into(),
		balance_source: "transactions".into(),
		balance_minor: 0,
		on_budget: true,
		institution_id: None,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: None,
		sort_order: 0,
		closed_at: None,
	}
	.insert(&state.db)
	.await
	.unwrap()
}

/// A bill made in January.
async fn bill(state: &BackendState, account: &Account, frequency: &str, next: &str) -> RecurringTransaction {
	let row = NewRecurringTransaction {
		entity_id: account.entity_id,
		account_id: account.id,
		payee_id: None,
		envelope_id: None,
		description: "Synthetic landlord".into(),
		memo: None,
		amount_minor: -90_000,
		frequency: frequency.into(),
		next_date: day(next),
		end_date: None,
		is_active: true,
	}
	.insert(&state.db)
	.await
	.unwrap();
	made(&state.db, "recurring_transaction", row.id.uuid(), earlier()).await;
	row
}

struct Envelopes {
	category: Category,
	account: Account,
}

impl Envelopes {
	async fn new(state: &BackendState, budget: &Entity) -> Self {
		let category = NewCategory {
			entity_id: budget.id,
			name: "Synthetic category".into(),
			sort_order: 0,
			is_hidden: false,
		}
		.insert(&state.db)
		.await
		.unwrap();
		let account = account(state, budget, "GBP").await;
		Self { category, account }
	}

	async fn add(&self, state: &BackendState) -> Envelope {
		NewEnvelope {
			entity_id: self.account.entity_id,
			category_id: self.category.id,
			name: "Synthetic envelope".into(),
			sort_order: 0,
			note: None,
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden: false,
		}
		.insert(&state.db)
		.await
		.unwrap()
	}
}

async fn assign(state: &BackendState, envelope: &Envelope, month: i32, minor: i64) {
	NewMonthlyAllocation {
		entity_id: envelope.entity_id,
		envelope_id: envelope.id,
		month,
		allocated_minor: minor,
	}
	.insert(&state.db)
	.await
	.unwrap();
}

/// A payment as a bank connection adds it: `base` is what it comes to in the
/// budget's currency.
async fn paid(
	state: &BackendState,
	account: &Account,
	envelope: Option<&Envelope>,
	on: &str,
	(amount, base): (i64, i64),
) -> Transaction {
	let row = NewTransaction {
		entity_id: account.entity_id,
		account_id: account.id,
		date: day(on),
		amount_minor: amount,
		base_amount_minor: base,
		fx_rate: "1".into(),
		fx_rate_date: day(on),
		fx_rate_source: "manual".into(),
		kind: "standard".into(),
		status: "uncleared".into(),
		flag: None,
		payee_id: None,
		description: "Synthetic shop".into(),
		memo: None,
		external_id: Some(Uuid::new_v4().to_string()),
		recurring_transaction_id: None,
		revision: 0,
	}
	.insert(&state.db)
	.await
	.unwrap();
	NewTransactionLine {
		transaction_id: row.id,
		amount_minor: amount,
		base_amount_minor: base,
		envelope_id: envelope.map(|e| e.id),
		ledger_account_id: None,
		tax_category_code: None,
		business_use_percent: None,
		sales_tax_minor: None,
		memo: None,
		sort_order: 0,
		filing: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	row
}

/// A payment to sort that arrived at `when`.
async fn arrived(state: &BackendState, account: &Account, on: &str, when: &str) -> Transaction {
	let row = paid(state, account, None, on, (-500, -500)).await;
	made(&state.db, "transaction", row.id.uuid(), at(when)).await;
	row
}

// ---- What a message can hold ----

#[test]
fn a_message_has_no_room_for_anyones_words() {
	// Nothing that holds a `String` is `Copy`.
	fn holds_no_text<T: Copy>() {}
	holds_no_text::<Event>();
	holds_no_text::<Message>();

	for topic in [
		Topic::BillDue,
		Topic::FineDeadline,
		Topic::OverBudget,
		Topic::ToSort,
		Topic::BankStopped,
		Topic::Invited,
		Topic::Joined,
		Topic::WeeklyReview,
		Topic::Other,
	] {
		let words: &'static str = words(topic);
		assert!(!words.is_empty());
		assert!(!words.contains(['{', '}']), "{words}");
		assert!(!words.chars().any(|c| c.is_ascii_digit()), "{words}");
	}
}

#[tokio::test]
async fn what_is_kept_is_a_topic_and_ids() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let rent = bill(&state, &account(&state, &home, "GBP").await, "monthly", "2027-03-13").await;
	sweep(&state, "2027-03-10T09:00:00Z").await;

	let [row] = &told(&state, owner).await[..] else {
		panic!("one notification");
	};
	assert_eq!(row.topic, "billDue");
	assert_eq!(row.entity_id, home.id);
	assert_eq!(row.subject_id, Some(rent.id.uuid()));
	assert_eq!(row.event_key, format!("bill:{}:2027-03-13", home.id));
}

// ---- The switches ----

#[tokio::test]
async fn everything_starts_on_but_the_weekly_review_and_each_person_has_their_own() {
	let state = state().await;
	let (_, ada) = support::person(&state, "ada@example.com").await;
	let (_, bola) = support::person(&state, "bola@example.com").await;
	let on = async |token: &str| -> Vec<(String, bool, bool)> {
		support::ok(&state, token, "/notification/getChoices", json!({}))
			.await
			.as_array()
			.unwrap()
			.iter()
			.map(|c| {
				(
					c["kind"].as_str().unwrap().to_owned(),
					c["on"].as_bool().unwrap(),
					c["chosen"].as_bool().unwrap(),
				)
			})
			.collect()
	};
	let starts: Vec<_> = Kind::ALL
		.iter()
		.map(|kind| (kind.as_str().to_owned(), *kind != Kind::WeeklyReview, false))
		.collect();
	assert_eq!(on(&ada).await, starts);

	for (kind, to) in [("toSort", false), ("weeklyReview", true), ("weeklyReview", false), ("weeklyReview", true)] {
		support::ok(&state, &ada, "/notification/setChoice", json!({"kind": kind, "on": to})).await;
	}
	let mut changed = starts.clone();
	changed[2] = ("toSort".into(), false, true);
	changed[5] = ("weeklyReview".into(), true, true);
	assert_eq!(on(&ada).await, changed);
	assert_eq!(on(&bola).await, starts);

	for bad in [json!({"kind": "everything", "on": true}), json!({"kind": "toSort"}), json!({})] {
		let (status, _) = support::call(&state, &ada, "/notification/setChoice", bad).await;
		assert_eq!(status.as_u16(), 400);
	}
	let (status, _) = support::call(&state, "nobody", "/notification/getChoices", json!({})).await;
	assert_eq!(status.as_u16(), 401);
}

#[tokio::test]
async fn a_kind_that_is_off_is_not_told() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let other = support::user(&state, "bola@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	share(&state, &home, other, "viewer").await;
	bill(&state, &account(&state, &home, "GBP").await, "monthly", "2027-03-13").await;
	choices::set(&state.db, owner, Kind::DueSoon, false).await.unwrap();

	sweep(&state, "2027-03-10T09:00:00Z").await;
	assert!(told(&state, owner).await.is_empty());
	assert_eq!(topics(&state, other).await, ["billDue"]);

	// Turned on while it still holds, it is told.
	choices::set(&state.db, owner, Kind::DueSoon, true).await.unwrap();
	sweep(&state, "2027-03-11T09:00:00Z").await;
	assert_eq!(topics(&state, owner).await, ["billDue"]);
	assert_eq!(told(&state, other).await.len(), 1);
}

// ---- Bills ----

#[tokio::test]
async fn a_bill_is_told_once_however_often_and_wherever_it_is_looked_at() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let bank = account(&state, &home, "GBP").await;
	let mut rent = bill(&state, &bank, "monthly", "2027-03-13").await;
	bill(&state, &bank, "monthly", "2027-03-13").await;

	sweep(&state, "2027-03-09T09:00:00Z").await;
	sweep(&state, "2027-03-10T07:00:00Z").await;
	sweep(&state, "2027-03-10T22:00:00Z").await;
	assert!(told(&state, owner).await.is_empty(), "too soon, or people are asleep");

	sweep(&state, "2027-03-10T08:00:00Z").await;
	// Another server on the same database, and one that restarted.
	sweep(&server(&state.db), "2027-03-10T08:00:00Z").await;
	sweep(&state, "2027-03-11T09:00:00Z").await;
	sweep(&state, "2027-03-13T09:00:00Z").await;
	assert_eq!(topics(&state, owner).await, ["billDue"], "two bills on one day read the same");

	rent.next_date = day("2027-04-13");
	rent.save(&state.db).await.unwrap();
	sweep(&state, "2027-04-10T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 2, "next month's is another");
}

#[tokio::test]
async fn bills_that_are_not_news_say_nothing() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let bank = account(&state, &home, "GBP").await;
	let now = "2027-03-10T09:00:00Z";

	bill(&state, &bank, "daily", "2027-03-11").await;
	bill(&state, &bank, "weekly", "2027-03-12").await;
	// Past dates, as an import of a year brings.
	for past in ["2026-04-13", "2027-02-13", "2027-03-09"] {
		bill(&state, &bank, "monthly", past).await;
	}
	let mut salary = bill(&state, &bank, "monthly", "2027-03-11").await;
	salary.amount_minor = 200_000;
	salary.save(&state.db).await.unwrap();
	let mut paused = bill(&state, &bank, "monthly", "2027-03-12").await;
	paused.is_active = false;
	paused.save(&state.db).await.unwrap();
	let mut over = bill(&state, &bank, "monthly", "2027-03-12").await;
	over.end_date = Some(day("2027-03-01"));
	over.save(&state.db).await.unwrap();
	let gone = bill(&state, &bank, "monthly", "2027-03-12").await;
	gone.destroy(&state.db).await.unwrap();
	let entered_today = bill(&state, &bank, "monthly", "2027-03-13").await;
	made(&state.db, "recurring_transaction", entered_today.id.uuid(), at("2027-03-10T08:30:00Z")).await;

	sweep(&state, now).await;
	assert!(told(&state, owner).await.is_empty(), "{:?}", topics(&state, owner).await);

	sweep(&state, "2027-03-11T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 2, "tomorrow's weekly bill, and the one entered yesterday");
}

#[tokio::test]
async fn the_morning_follows_the_clocks_of_the_budget() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let london = budget(&state, owner, "Europe/London", 0).await;
	let york = budget(&state, owner, "America/New_York", 1).await;
	bill(&state, &account(&state, &london, "GBP").await, "weekly", "2027-03-28").await;
	bill(&state, &account(&state, &york, "USD").await, "weekly", "2027-03-28").await;

	// Clocks in London go forward on Sunday 28 March 2027. Eight on Saturday
	// is 08:00 UTC, and eight on Sunday is 07:00 UTC.
	sweep(&state, "2027-03-27T07:59:00Z").await;
	assert!(told(&state, owner).await.is_empty());
	sweep(&state, "2027-03-28T07:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 1, "London is awake and New York is not");
	sweep(&state, "2027-03-28T12:00:00Z").await;
	let rows = told(&state, owner).await;
	assert_eq!(rows.iter().map(|n| n.entity_id).collect::<Vec<_>>(), [london.id, york.id]);
}

// ---- Fines ----

#[tokio::test]
async fn a_fine_is_told_on_the_days_its_email_goes() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let mut fine = NewNotice {
		entity_id: home.id,
		kind: "councilPcn".into(),
		status: "open".into(),
		issuer: "Synthetic council".into(),
		reference: None,
		currency_code: "GBP".into(),
		full_amount_minor: 7000,
		issued_on: day("2027-03-01"),
		offence_on: None,
		stages: openbudget_db::Json(json!([])),
		deadlines: openbudget_db::Json(json!([
			{"action": "pay", "dueOn": "2027-03-20T00:00:00Z", "fromLetter": true}
		])),
		appeal_to: None,
		steps: None,
		paid_minor: None,
		paid_on: None,
		// The email has its own switch.
		remind_by_email: false,
		last_reminded_on: None,
		note: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	made(&state.db, "notice", fine.id.uuid(), at("2027-03-13T08:00:00Z")).await;

	sweep(&state, "2027-03-13T09:00:00Z").await;
	assert!(told(&state, owner).await.is_empty(), "entered today");
	for (now, so_far) in [("2027-03-16", 0), ("2027-03-17", 1), ("2027-03-18", 1), ("2027-03-19", 2)] {
		sweep(&state, &format!("{now}T09:00:00Z")).await;
		sweep(&state, &format!("{now}T10:00:00Z")).await;
		assert_eq!(told(&state, owner).await.len(), so_far, "{now}");
	}
	assert_eq!(told(&state, owner).await[0].subject_id, Some(fine.id.uuid()));

	fine.status = "paid".into();
	fine.save(&state.db).await.unwrap();
	sweep(&state, "2027-03-20T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 2, "paid");
}

// ---- Over budget ----

#[tokio::test]
async fn going_over_is_told_once_a_month_and_being_over_is_not_told() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let set = Envelopes::new(&state, &home).await;
	let food = set.add(&state).await;
	let fun = set.add(&state).await;
	assign(&state, &food, 202_703, 10_000).await;
	assign(&state, &fun, 202_703, 1_000).await;
	paid(&state, &set.account, Some(&fun), "2027-03-02", (-2_000, -2_000)).await;

	sweep(&state, "2027-03-10T09:00:00Z").await;
	assert!(told(&state, owner).await.is_empty(), "already over at the first look");

	let shop = paid(&state, &set.account, Some(&food), "2027-03-10", (-12_000, -12_000)).await;
	sweep(&state, "2027-03-10T23:00:00Z").await;
	assert!(told(&state, owner).await.is_empty(), "it waits for the morning");
	sweep(&state, "2027-03-11T09:00:00Z").await;
	let rows = told(&state, owner).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].topic, "overBudget");
	assert_eq!(rows[0].subject_id, Some(food.id.uuid()));

	// Undone, and done again: the same event.
	shop.destroy(&state.db).await.unwrap();
	sweep(&state, "2027-03-12T09:00:00Z").await;
	paid(&state, &set.account, Some(&food), "2027-03-12", (-12_000, -12_000)).await;
	sweep(&state, "2027-03-12T10:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 1);

	// A new month is noted first, whatever the hour, and then told of anew.
	sweep(&state, "2027-04-01T00:30:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 1);
	assign(&state, &food, 202_704, 5_000).await;
	sweep(&state, "2027-04-02T09:00:00Z").await;
	paid(&state, &set.account, Some(&food), "2027-04-02", (-20_000, -20_000)).await;
	sweep(&state, "2027-04-02T10:00:00Z").await;
	let rows = told(&state, owner).await;
	assert_eq!(rows.len(), 2);
	assert_eq!(rows[1].event_key, format!("over:{}:202704", food.id));
}

#[tokio::test]
async fn over_goes_by_the_budgets_currency_and_what_the_plan_shows() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let set = Envelopes::new(&state, &home).await;
	let euros = account(&state, &home, "EUR").await;
	let trip = set.add(&state).await;
	let unplanned = set.add(&state).await;
	let mut hidden = set.add(&state).await;
	hidden.is_hidden = true;
	hidden.save(&state.db).await.unwrap();
	assign(&state, &trip, 202_703, 6_000).await;
	assign(&state, &hidden, 202_703, 100).await;
	sweep(&state, "2027-03-10T09:00:00Z").await;

	// 70.00 EUR, which is 58.00 GBP of the 60.00 there is.
	paid(&state, &euros, Some(&trip), "2027-03-10", (-7_000, -5_800)).await;
	paid(&state, &set.account, Some(&unplanned), "2027-03-10", (-900, -900)).await;
	paid(&state, &set.account, Some(&hidden), "2027-03-10", (-900, -900)).await;
	sweep(&state, "2027-03-10T10:00:00Z").await;
	assert!(told(&state, owner).await.is_empty());

	paid(&state, &euros, Some(&trip), "2027-03-10", (-500, -400)).await;
	sweep(&state, "2027-03-10T11:00:00Z").await;
	assert_eq!(told(&state, owner).await[0].subject_id, Some(trip.id.uuid()));
}

#[tokio::test]
async fn several_that_go_over_at_once_are_one_message_for_each_person() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let member = support::user(&state, "bola@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	share(&state, &home, member, "viewer").await;
	let set = Envelopes::new(&state, &home).await;
	let mut all = Vec::new();
	for _ in 0..5 {
		let envelope = set.add(&state).await;
		assign(&state, &envelope, 202_703, 100).await;
		all.push(envelope);
	}
	sweep(&state, "2027-03-10T09:00:00Z").await;
	for envelope in &all {
		paid(&state, &set.account, Some(envelope), "2027-03-10", (-200, -200)).await;
	}
	sweep(&state, "2027-03-10T10:00:00Z").await;
	sweep(&state, "2027-03-10T11:00:00Z").await;
	assert_eq!(topics(&state, owner).await, ["overBudget"]);
	assert_eq!(topics(&state, member).await, ["overBudget"]);
}

#[tokio::test]
async fn one_that_goes_over_again_does_not_hide_a_new_one() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let set = Envelopes::new(&state, &home).await;
	let (one, two) = (set.add(&state).await, set.add(&state).await);
	for envelope in [&one, &two] {
		assign(&state, envelope, 202_703, 100).await;
	}
	sweep(&state, "2027-03-10T09:00:00Z").await;
	for (first, second, hour) in [(&one, &two, 10), (&two, &one, 12)] {
		// The first alone, then neither, then both at once.
		let alone = paid(&state, &set.account, Some(first), "2027-03-10", (-200, -200)).await;
		sweep(&state, &format!("2027-03-{hour}T09:00:00Z")).await;
		alone.destroy(&state.db).await.unwrap();
		sweep(&state, &format!("2027-03-{hour}T10:00:00Z")).await;
		let both = [
			paid(&state, &set.account, Some(first), "2027-03-10", (-200, -200)).await,
			paid(&state, &set.account, Some(second), "2027-03-10", (-200, -200)).await,
		];
		sweep(&state, &format!("2027-03-{hour}T11:00:00Z")).await;
		assert_eq!(told(&state, owner).await.len(), 2);
		for payment in both {
			payment.destroy(&state.db).await.unwrap();
		}
		sweep(&state, &format!("2027-03-{hour}T12:00:00Z")).await;
	}
}

// ---- Sorting ----

#[tokio::test]
async fn sorting_is_told_once_a_day_whatever_budgets_someone_has() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let viewer = support::user(&state, "bola@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let work = budget(&state, owner, "America/New_York", 1).await;
	share(&state, &home, viewer, "viewer").await;
	let (home, work) = (account(&state, &home, "GBP").await, account(&state, &work, "USD").await);
	arrived(&state, &home, "2027-03-09", "2027-03-10T03:00:00Z").await;
	arrived(&state, &work, "2027-03-09", "2027-03-10T04:00:00Z").await;

	sweep(&state, "2027-03-10T09:00:00Z").await;
	arrived(&state, &home, "2027-03-10", "2027-03-10T09:30:00Z").await;
	sweep(&state, "2027-03-10T10:00:00Z").await;
	assert_eq!(topics(&state, owner).await, ["toSort"]);
	assert!(told(&state, viewer).await.is_empty(), "a viewer cannot sort");

	sweep(&state, "2027-03-11T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 2, "one more came after yesterday's");
	sweep(&state, "2027-03-12T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 2, "nothing new since");
}

#[tokio::test]
async fn an_imported_year_says_at_most_one_thing() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let set = Envelopes::new(&state, &home).await;
	let bank = &set.account;
	let when = "2027-03-10T08:30:00Z";
	for month in 1..=12 {
		arrived(&state, bank, &format!("2026-{month:02}-15"), when).await;
	}
	// Rows of a pasted statement, however recent.
	let mut pasted = arrived(&state, bank, "2027-03-09", when).await;
	pasted.external_id = Some(format!("csv:{}", Uuid::new_v4().simple()));
	pasted.save(&state.db).await.unwrap();
	let mut typed = arrived(&state, bank, "2027-03-09", when).await;
	typed.external_id = None;
	typed.save(&state.db).await.unwrap();
	sweep(&state, "2027-03-10T09:00:00Z").await;
	assert!(told(&state, owner).await.is_empty());

	let sorted = arrived(&state, bank, "2027-03-09", when).await;
	let food = set.add(&state).await;
	TransactionLine::update()
		.filter(|l| l.transaction_id.eq(sorted.id))
		.set(|l| l.envelope_id, Some(food.id))
		.run(&state.db)
		.await
		.unwrap();
	let deleted = arrived(&state, bank, "2027-03-09", when).await;
	deleted.destroy(&state.db).await.unwrap();
	sweep(&state, "2027-03-10T09:10:00Z").await;
	assert!(told(&state, owner).await.is_empty(), "sorted, and deleted");

	for on in 4..=9 {
		arrived(&state, bank, &format!("2027-03-0{on}"), when).await;
	}
	sweep(&state, "2027-03-10T09:20:00Z").await;
	sweep(&state, "2027-03-11T09:20:00Z").await;
	assert_eq!(topics(&state, owner).await, ["toSort"], "once for all of last week");
}

// ---- Banks ----

async fn monzo(state: &BackendState, budget: &Entity, by: User, status: &str, last: Option<&str>) -> MonzoConnection {
	NewMonzoConnection {
		entity_id: budget.id,
		user_id: by,
		client_ciphertext: "synthetic".into(),
		client_nonce: "synthetic".into(),
		tokens_ciphertext: None,
		tokens_nonce: None,
		access_until: None,
		status: status.into(),
		partial: false,
		sign_in_hash: None,
		sign_in_until: None,
		approve_until: None,
		account_id: None,
		hook_hash: None,
		lease: None,
		lease_until: None,
		asked_at: None,
		last_synced_at: last.map(at),
		failing: status == "linked",
	}
	.insert(&state.db)
	.await
	.unwrap()
}

#[tokio::test]
async fn a_connection_that_stopped_is_told_to_whoever_can_connect_it_again() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let linker = support::user(&state, "bola@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	share(&state, &home, linker, "editor").await;
	let mut ended = monzo(&state, &home, linker, "ended", Some("2027-03-10T06:00:00Z")).await;

	sweep(&state, "2027-03-10T09:00:00Z").await;
	sweep(&state, "2027-03-11T09:00:00Z").await;
	assert_eq!(topics(&state, linker).await, ["bankStopped"]);
	assert!(told(&state, owner).await.is_empty());

	// Connected again, and it stops again.
	ended.last_synced_at = Some(at("2027-03-15T06:00:00Z"));
	ended.save(&state.db).await.unwrap();
	sweep(&state, "2027-03-15T09:00:00Z").await;
	assert_eq!(told(&state, linker).await.len(), 2);
}

#[tokio::test]
async fn a_connection_that_fails_is_given_three_days() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	monzo(&state, &home, owner, "linked", Some("2027-03-08T09:00:00Z")).await;
	sweep(&state, "2027-03-10T09:00:00Z").await;
	assert!(told(&state, owner).await.is_empty(), "it may come back");
	sweep(&state, "2027-03-11T09:00:00Z").await;
	sweep(&state, "2027-03-12T09:00:00Z").await;
	assert_eq!(topics(&state, owner).await, ["bankStopped"]);
}

#[tokio::test]
async fn a_connection_never_finished_or_long_gone_says_nothing() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	monzo(&state, &home, owner, "ended", None).await;
	monzo(&state, &home, owner, "ended", Some("2027-01-10T09:00:00Z")).await;
	sweep(&state, "2027-03-10T09:00:00Z").await;
	assert!(told(&state, owner).await.is_empty());
}

#[tokio::test]
async fn every_way_to_connect_a_bank_is_looked_at() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let editor = support::user(&state, "bola@example.com").await;
	let viewer = support::user(&state, "chi@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	share(&state, &home, editor, "editor").await;
	share(&state, &home, viewer, "viewer").await;
	let token: SimplefinConnection = NewSimplefinConnection {
		entity_id: home.id,
		user_id: editor,
		host: "bank.example.com".into(),
		access_ciphertext: None,
		access_nonce: None,
		token_hash: "synthetic".into(),
		status: "ended".into(),
		walk_began_at: None,
		walk_reached_at: None,
		walk_empty: 0,
		requests_on: None,
		requests_made: 0,
		problems: openbudget_db::Json(vec![]),
		lease: None,
		lease_until: None,
		next_at: None,
		last_synced_at: Some(at("2027-03-10T06:00:00Z")),
		failing: false,
	}
	.insert(&state.db)
	.await
	.unwrap();
	let plaid: PlaidConnection = NewPlaidConnection {
		entity_id: home.id,
		plaid_item_id: "synthetic".into(),
		access_token_ciphertext: None,
		access_token_nonce: None,
		plaid_institution_id: None,
		institution_name: None,
		transactions_cursor: None,
		sync_status: "failed".into(),
		last_synced_at: Some(at("2027-02-01T06:00:00Z")),
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	let failed = async |plaid: &PlaidConnection, when: &str| {
		let sql = "UPDATE plaid_connection SET updated_at = $1 WHERE id = $2";
		let args = vec![Value::Timestamp(at(when)), Value::Uuid(plaid.id.uuid())];
		state.db.execute(numbered(&state.db, sql, args)).await.unwrap();
	};
	failed(&plaid, "2027-03-07T09:00:00Z").await;

	sweep(&state, "2027-03-10T09:00:00Z").await;
	let subjects = |rows: Vec<Notification>| rows.into_iter().filter_map(|n| n.subject_id).collect::<Vec<_>>();
	assert_eq!(subjects(told(&state, editor).await), [token.id.uuid(), plaid.id.uuid()]);
	assert_eq!(subjects(told(&state, owner).await), [plaid.id.uuid()], "anyone who edits can mend it");
	assert!(told(&state, viewer).await.is_empty());

	// Tried again without luck: still the same stop.
	failed(&plaid, "2027-03-11T09:00:00Z").await;
	sweep(&state, "2027-03-15T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 1);
}

// ---- Sharing ----

#[tokio::test]
async fn an_invitation_is_told_to_its_account_and_joining_to_the_owner() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let (guest, bola) = support::person(&state, "bola@example.com").await;
	let admin = support::user(&state, "chi@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	share(&state, &home, admin, "admin").await;
	let invite = async |email: Json| {
		let args = json!({"entityId": home.id, "role": "viewer", "email": email});
		support::ok(&state, &ada, "/member/invite", args).await
	};
	let keys = |answer: &Json| answer.as_object().unwrap().keys().cloned().collect::<Vec<_>>();

	let stranger = invite(json!("nobody@example.com")).await;
	let open = invite(Json::Null).await;
	invite(json!("chi@example.com")).await;
	let made = invite(json!(" Bola@Example.com ")).await;
	assert_eq!(keys(&stranger), keys(&made), "the answer does not say who has an account");
	assert_eq!(keys(&open), keys(&made));

	let rows = told(&state, guest).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].topic, "invited");
	assert_eq!(rows[0].subject_id.unwrap().to_string(), made["invite"]["id"]);
	assert!(told(&state, admin).await.is_empty(), "already there");
	assert!(told(&state, owner).await.is_empty());

	let args = json!({"token": made["token"]});
	support::ok(&state, &bola, "/member/acceptInvite", args.clone()).await;
	let (status, _) = support::call(&state, &bola, "/member/acceptInvite", args).await;
	assert_eq!(status.as_u16(), 404);
	assert_eq!(topics(&state, owner).await, ["joined"]);
	assert!(told(&state, admin).await.is_empty(), "only the owner's budget was joined");
	assert_eq!(told(&state, guest).await.len(), 1);
}

#[tokio::test]
async fn sharing_that_is_off_is_not_told_and_still_works() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let (guest, bola) = support::person(&state, "bola@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	for person in [owner, guest] {
		choices::set(&state.db, person, Kind::Sharing, false).await.unwrap();
	}
	let args = json!({"entityId": home.id, "role": "viewer", "email": "bola@example.com"});
	let made = support::ok(&state, &ada, "/member/invite", args).await;
	support::ok(&state, &bola, "/member/acceptInvite", json!({"token": made["token"]})).await;
	assert!(told(&state, owner).await.is_empty());
	assert!(told(&state, guest).await.is_empty());
}

// ---- Access ----

#[tokio::test]
async fn someone_removed_is_told_nothing_more() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let member = support::user(&state, "bola@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	share(&state, &home, member, "editor").await;
	let bank = account(&state, &home, "GBP").await;
	bill(&state, &bank, "monthly", "2027-03-13").await;
	sweep(&state, "2027-03-10T09:00:00Z").await;
	assert_eq!(told(&state, member).await.len(), 1);

	let args = json!({"entityId": home.id, "userId": member});
	support::ok(&state, &ada, "/member/remove", args).await;
	bill(&state, &bank, "monthly", "2027-03-23").await;
	arrived(&state, &bank, "2027-03-19", "2027-03-20T04:00:00Z").await;
	monzo(&state, &home, member, "ended", Some("2027-03-20T06:00:00Z")).await;
	sweep(&state, "2027-03-20T09:00:00Z").await;
	assert_eq!(told(&state, member).await.len(), 1);
	assert_eq!(topics(&state, owner).await, ["billDue", "billDue", "toSort"]);
}

#[tokio::test]
async fn an_archived_budget_is_quiet_and_a_deleted_one_leaves_nothing() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let mut home = budget(&state, owner, "Europe/London", 0).await;
	let set = Envelopes::new(&state, &home).await;
	bill(&state, &set.account, "monthly", "2027-03-13").await;
	sweep(&state, "2027-03-10T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 1);

	home.archived_at = Some(at("2027-03-11T09:00:00Z"));
	home.save(&state.db).await.unwrap();
	bill(&state, &set.account, "monthly", "2027-03-14").await;
	arrived(&state, &set.account, "2027-03-11", "2027-03-11T09:00:00Z").await;
	monzo(&state, &home, owner, "ended", Some("2027-03-11T06:00:00Z")).await;
	sweep(&state, "2027-03-12T09:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 1);

	support::ok(&state, &ada, "/entity/delete", json!({"entityId": home.id, "confirmName": home.name})).await;
	assert!(told(&state, owner).await.is_empty());
	assert_eq!(openbudget_db::OverBudgetLook::query().count(&state.db).await.unwrap(), 0);
	sweep(&state, "2027-03-13T09:00:00Z").await;
}

// ---- The weekly review ----

#[tokio::test]
async fn the_weekly_review_is_for_those_who_asked_on_sunday_afternoon() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let other = support::user(&state, "bola@example.com").await;
	let first = budget(&state, owner, "Europe/London", 0).await;
	budget(&state, owner, "America/New_York", 1).await;
	share(&state, &first, other, "viewer").await;
	choices::set(&state.db, owner, Kind::WeeklyReview, true).await.unwrap();

	// Sunday 21 March 2027, before the clocks go forward: five is 17:00 UTC.
	for now in ["2027-03-20T17:00:00Z", "2027-03-21T16:00:00Z", "2027-03-22T17:00:00Z"] {
		sweep(&state, now).await;
	}
	assert!(told(&state, owner).await.is_empty());
	for now in ["2027-03-21T17:00:00Z", "2027-03-21T18:00:00Z", "2027-03-21T21:30:00Z"] {
		sweep(&state, now).await;
	}
	assert_eq!(topics(&state, owner).await, ["weeklyReview"], "one, for two budgets");

	// The Sunday they do: five is 16:00 UTC.
	sweep(&state, "2027-03-28T16:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 2);
	// And the Sunday they go back.
	sweep(&state, "2027-10-31T16:00:00Z").await;
	let before = told(&state, owner).await.len();
	sweep(&state, "2027-10-31T17:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), before + 1);
	assert!(told(&state, other).await.is_empty());
}

// ---- Keeping ----

#[tokio::test]
async fn old_notifications_are_removed() {
	let state = state().await;
	let owner = support::user(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	bill(&state, &account(&state, &home, "GBP").await, "monthly", "2027-03-13").await;
	sweep(&state, "2027-03-10T09:00:00Z").await;
	sweep(&state, "2027-06-08T08:00:00Z").await;
	assert_eq!(told(&state, owner).await.len(), 1);
	sweep(&state, "2027-06-09T09:00:00Z").await;
	assert!(told(&state, owner).await.is_empty());
}
