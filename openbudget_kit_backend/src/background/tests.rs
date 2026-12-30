//! The runner and the reminder sweeps on in-memory SQLite. Time is always an
//! argument: no test sleeps or reads today's date.
//!
//! One SQLite connection runs these one after another, so nothing here can
//! prove that two runners exclude each other; `postgres.rs` does that on a
//! real database. The tests here prove sequential idempotence: a second run
//! at the same or a later instant never repeats a step.

#[cfg(feature = "history-rehearsal")]
mod postgres;

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Invoice;
use openbudget_db::InvoiceDelivery;
use openbudget_db::NewEntity;
use openbudget_db::Notice;
use openbudget_db::Statement;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::mail::InvoiceMail;
use crate::mail::Mail;
use crate::mail::SendError;
use crate::mail::SendFuture;
use crate::mail::Sender;

/// Keeps every email with the idempotency key it was sent with (empty for
/// an unkeyed send), or refuses them all.
#[derive(Default)]
pub(super) struct Recorder {
	sent: Mutex<Vec<(Mail, String)>>,
	refuse: AtomicBool,
}

impl Recorder {
	pub(super) fn mails(&self) -> Vec<(Mail, String)> {
		self.sent.lock().unwrap().clone()
	}

	fn keyed(&self) -> Vec<(Mail, String)> {
		self.mails()
			.into_iter()
			.filter(|(_, k)| !k.is_empty())
			.collect()
	}

	fn refuse(&self, refuse: bool) {
		self.refuse.store(refuse, Ordering::SeqCst);
	}

	fn take(&self, mail: Mail, key: &str) -> SendFuture<'_> {
		if self.refuse.load(Ordering::SeqCst) {
			return Box::pin(async { Err(SendError::new("the mail service answered 503")) });
		}
		self.sent.lock().unwrap().push((mail, key.to_owned()));
		Box::pin(async { Ok(()) })
	}
}

impl Sender for Recorder {
	fn send(&self, mail: Mail) -> SendFuture<'_> {
		self.take(mail, "")
	}

	fn send_once(&self, mail: Mail, key: &str) -> SendFuture<'_> {
		self.take(mail, key)
	}
}

pub(super) fn state(db: Db, mail: Option<Arc<Recorder>>) -> BackendState {
	let mail = mail.map(|m| InvoiceMail::new("synthetic-background-mail-secret", m).unwrap());
	BackendState::new(
		db,
		"https://openbudget.test",
		b"synthetic-test-key-background-only",
		mail,
	)
	.unwrap()
}

pub(super) async fn person(db: &Db, email: Option<&str>) -> Id<AuthAccount> {
	if let Some(email) = email {
		let email = leptoskit_db::Email::parse(email).unwrap();
		return leptoskit_auth::ensure_verified_email_account(
			&db.system("openbudget-test"),
			&email,
		)
		.await
		.unwrap();
	}
	let u = uuid::Uuid::new_v4();
	let sql = if db.dialect() == openbudget_db::Dialect::Postgres {
		"INSERT INTO auth.accounts (id,created_at) VALUES ($1,$2)"
	} else {
		"INSERT INTO auth_accounts (id,created_at) VALUES ($1,$2)"
	};
	db.execute(Statement {
		sql: sql.into(),
		args: vec![
			openbudget_db::Value::Uuid(u),
			openbudget_db::Value::Timestamp(Utc::now()),
		],
	})
	.await
	.unwrap();
	Id::from_uuid(u)
}

pub(super) async fn budget(db: &Db, owner: Id<AuthAccount>, name: &str, zone: &str) -> Entity {
	NewEntity {
		owner_id: owner,
		name: name.into(),
		kind: "soleTrader".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: zone.into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(db)
	.await
	.unwrap()
}

pub(super) fn at(s: &str) -> DateTime<Utc> {
	s.parse().unwrap()
}

async fn planning(s: &BackendState, owner: Id<AuthAccount>, m: &str, v: Value) -> Value {
	Box::pin(crate::api::planning::service_call(
		s, owner, "notice", m, &v,
	))
	.await
	.unwrap_or_else(|e| panic!("notice {m}: {} {}", e.code, e.message))
}

/// A council PCN issued 1 Dec 2026: pay the reduced 35.00 GBP by Mon 14 Dec,
/// challenge by Mon 28 Dec (the default schedule).
pub(super) async fn notice(
	s: &BackendState,
	owner: Id<AuthAccount>,
	e: &Entity,
	issuer: &str,
	reference: &str,
) -> Notice {
	let created = planning(
		s,
		owner,
		"create",
		json!({"entityId": e.id.to_string(), "draft": {
			"kind": "councilPcn", "issuer": issuer, "reference": reference,
			"currencyCode": "GBP", "fullAmountMinor": 7000,
			"issuedOn": "2026-12-01T00:00:00Z", "stages": [], "deadlines": []
		}}),
	)
	.await;
	let id: Id<Notice> =
		crate::api::state::parse_id(created["id"].as_str().unwrap(), "id").unwrap();
	Notice::query()
		.filter(|n| n.id.eq(id))
		.one(&s.db)
		.await
		.unwrap()
}

async fn reload(s: &BackendState, n: &Notice) -> Option<Notice> {
	Notice::query()
		.filter(|r| r.id.eq(n.id))
		.first(&s.db)
		.await
		.unwrap()
}

fn day(s: &str) -> DateTime<Utc> {
	at(&format!("{s}T00:00:00Z"))
}

// ---- The runner ----

#[tokio::test]
async fn a_run_reports_counts_and_a_failure_does_not_stop_the_next_run() {
	let s = state(openbudget_db::open_in_memory().await.unwrap(), None);
	let calls = Arc::new(AtomicUsize::new(0));
	let seen = calls.clone();
	let flaky = Job::new(
		"flaky",
		Duration::from_secs(60),
		Duration::from_secs(5),
		move |_, _| {
			let n = seen.fetch_add(1, Ordering::SeqCst);
			async move {
				if n == 0 {
					Err("database unavailable")
				} else {
					Ok(Report {
						done: 2,
						skipped: 1,
						failed: 0,
					})
				}
			}
		},
	);
	let now = at("2026-12-11T13:00:00Z");
	assert_eq!(
		tick(&s, &flaky, now).await,
		Tick::Failed("database unavailable")
	);
	assert_eq!(
		tick(&s, &flaky, now).await,
		Tick::Ran(Report {
			done: 2,
			skipped: 1,
			failed: 0
		})
	);
	assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn a_run_that_overstays_its_limit_is_stopped() {
	let s = state(openbudget_db::open_in_memory().await.unwrap(), None);
	let stuck = Job::new(
		"stuck",
		Duration::from_secs(60),
		Duration::from_secs(5),
		|_, _| {
			async {
				std::future::pending::<()>().await;
				Ok(Report::default())
			}
		},
	);
	// The paused clock advances only when every task waits, so this takes
	// no wall-clock time.
	assert_eq!(
		tick(&s, &stuck, at("2026-12-11T13:00:00Z")).await,
		Tick::TimedOut
	);
}

#[tokio::test]
async fn the_instant_a_job_sees_is_the_one_the_runner_passes() {
	let s = state(openbudget_db::open_in_memory().await.unwrap(), None);
	let seen = Arc::new(Mutex::new(None));
	let keep = seen.clone();
	let job = Job::new(
		"clock",
		Duration::from_secs(60),
		Duration::from_secs(5),
		move |_, now| {
			*keep.lock().unwrap() = Some(now);
			async { Ok(Report::default()) }
		},
	);
	let now = at("2031-02-03T04:05:06Z");
	tick(&s, &job, now).await;
	assert_eq!(*seen.lock().unwrap(), Some(now));
}

#[test]
fn lock_keys_are_stable_and_distinct() {
	assert_eq!(lock_key("notice-reminders"), lock_key("notice-reminders"));
	assert_ne!(lock_key("notice-reminders"), lock_key("invoice-reminders"));
	// Fixed so that every instance, of every build, agrees on the key.
	assert_eq!(
		lock_key("notice-reminders"),
		i64::from_be_bytes(
			Sha256::digest(b"openbudget.background.notice-reminders")[..8]
				.try_into()
				.unwrap()
		)
	);
}

#[test]
fn the_first_run_starts_within_five_minutes_or_one_interval() {
	for _ in 0..50 {
		assert!(jitter(Duration::from_secs(3600)) < Duration::from_secs(300));
		assert!(jitter(Duration::from_secs(10)) < Duration::from_secs(10));
	}
}

// ---- Notice reminders ----

#[tokio::test]
async fn a_notice_reminder_goes_once_a_day_from_eight_local_time() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Home", "America/New_York").await;
	let n = notice(&s, owner, &e, "Hackney Council", "HK1").await;

	// 07:59 in New York three days before the 14 Dec deadline: too early.
	let r = notice_reminders(&s, at("2026-12-11T12:59:00Z"))
		.await
		.unwrap();
	assert_eq!(r.done, 0);
	assert!(out.mails().is_empty());

	// 08:00: the reminder goes, to the owner, and the day is stamped.
	let r = notice_reminders(&s, at("2026-12-11T13:00:00Z"))
		.await
		.unwrap();
	assert_eq!(r.done, 1);
	let mails = out.keyed();
	assert_eq!(mails.len(), 1);
	let (mail, key) = &mails[0];
	assert_eq!(mail.to, "owner@example.com");
	assert_eq!(
		mail.subject,
		"Pay the reduced amount by Mon 14 Dec 2026: Hackney Council"
	);
	assert!(mail.text.contains("Pay the reduced amount in 3 days"));
	assert!(mail.text.contains("Due now: £35.00."));
	assert!(mail.text.contains("Reference: HK1."));
	assert!(mail.html.contains("Hackney Council"));
	assert_eq!(key, &format!("notice-reminder:{}:2026-12-11", n.id));
	assert_eq!(
		reload(&s, &n).await.unwrap().last_reminded_on,
		Some(day("2026-12-11"))
	);

	// Later the same day, and again: nothing more.
	for t in ["2026-12-11T14:00:00Z", "2026-12-12T04:59:00Z"] {
		notice_reminders(&s, at(t)).await.unwrap();
	}
	assert_eq!(out.keyed().len(), 1);
	// Two days out is not a reminder day; one day out is.
	notice_reminders(&s, at("2026-12-12T13:00:00Z"))
		.await
		.unwrap();
	assert_eq!(out.keyed().len(), 1);
	notice_reminders(&s, at("2026-12-13T13:00:00Z"))
		.await
		.unwrap();
	let mails = out.keyed();
	assert_eq!(mails.len(), 2);
	assert!(mails[1].0.text.contains("Pay the reduced amount tomorrow"));
	assert_eq!(
		reload(&s, &n).await.unwrap().last_reminded_on,
		Some(day("2026-12-13"))
	);
}

#[tokio::test]
async fn without_mail_no_reminder_is_sent_or_stamped() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let s = state(db, None);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Home", "Europe/London").await;
	let n = notice(&s, owner, &e, "Hackney Council", "HK1").await;
	assert_eq!(
		notice_reminders(&s, at("2026-12-11T09:00:00Z")).await,
		Err("mail is not configured")
	);
	assert_eq!(reload(&s, &n).await.unwrap().last_reminded_on, None);
	// A development log sender is not a mail service either.
	let logged = BackendState::new(
		s.db.clone(),
		"https://openbudget.test",
		b"synthetic-test-key-background-only",
		InvoiceMail::from_env_direct().ok(),
	)
	.unwrap();
	if logged.auth_mailer.is_none() {
		assert!(
			notice_reminders(&logged, at("2026-12-11T09:00:00Z"))
				.await
				.is_err()
		);
		assert_eq!(reload(&s, &n).await.unwrap().last_reminded_on, None);
	}
}

#[tokio::test]
async fn a_refused_reminder_stamps_nothing_and_goes_on_the_next_run() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Home", "Europe/London").await;
	let n = notice(&s, owner, &e, "Hackney Council", "HK1").await;
	out.refuse(true);
	let r = notice_reminders(&s, at("2026-12-11T09:00:00Z"))
		.await
		.unwrap();
	assert_eq!((r.done, r.failed), (0, 1));
	assert_eq!(reload(&s, &n).await.unwrap().last_reminded_on, None);
	out.refuse(false);
	let r = notice_reminders(&s, at("2026-12-11T10:00:00Z"))
		.await
		.unwrap();
	assert_eq!(r.done, 1);
	assert_eq!(out.keyed().len(), 1);
}

#[tokio::test]
async fn paid_cancelled_deleted_or_unwanted_notices_are_never_reminded() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Home", "Europe/London").await;
	let paid = notice(&s, owner, &e, "Paid Council", "P1").await;
	let cancelled = notice(&s, owner, &e, "Cancelled Council", "C1").await;
	let deleted = notice(&s, owner, &e, "Deleted Council", "D1").await;
	let off = notice(&s, owner, &e, "Quiet Council", "Q1").await;
	let id = |n: &Notice| n.id.to_string();
	planning(
		&s,
		owner,
		"update",
		json!({"noticeId": id(&paid), "update": {"status": "paid", "paidMinor": 3500}}),
	)
	.await;
	planning(
		&s,
		owner,
		"update",
		json!({"noticeId": id(&cancelled), "update": {"status": "cancelled"}}),
	)
	.await;
	planning(&s, owner, "delete", json!({"noticeId": id(&deleted)})).await;
	planning(
		&s,
		owner,
		"update",
		json!({"noticeId": id(&off), "update": {"remindByEmail": false}}),
	)
	.await;

	let r = notice_reminders(&s, at("2026-12-11T09:00:00Z"))
		.await
		.unwrap();
	assert_eq!(r.done, 0);
	assert!(out.mails().is_empty());
	for n in [&paid, &cancelled, &off] {
		assert_eq!(reload(&s, n).await.unwrap().last_reminded_on, None);
	}
	assert!(reload(&s, &deleted).await.is_none());
}

#[tokio::test]
async fn an_archived_budget_and_an_owner_without_a_confirmed_address_get_nothing() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let silent = person(&s.db, None).await;
	let e = budget(&s.db, silent, "No address", "Europe/London").await;
	let unaddressed = notice(&s, silent, &e, "Hackney Council", "HK1").await;
	let owner = person(&s.db, Some("owner@example.com")).await;
	let mut archived = budget(&s.db, owner, "Archived", "Europe/London").await;
	let shelved = notice(&s, owner, &archived, "Camden Council", "CA1").await;
	archived.archived_at = Some(at("2026-12-05T00:00:00Z"));
	archived.save(&s.db).await.unwrap();

	notice_reminders(&s, at("2026-12-11T09:00:00Z"))
		.await
		.unwrap();
	assert!(out.mails().is_empty());
	assert_eq!(
		reload(&s, &unaddressed).await.unwrap().last_reminded_on,
		None
	);
	assert_eq!(reload(&s, &shelved).await.unwrap().last_reminded_on, None);
}

#[tokio::test]
async fn each_owner_is_reminded_only_of_their_own_budgets_notices() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let ada = person(&s.db, Some("ada@example.com")).await;
	let bo = person(&s.db, Some("bo@example.com")).await;
	let home = budget(&s.db, ada, "Ada home", "Europe/London").await;
	let other = budget(&s.db, bo, "Bo home", "Europe/London").await;
	notice(&s, ada, &home, "Hackney Council", "ADA-REF").await;
	notice(&s, bo, &other, "Camden Council", "BO-REF").await;

	let r = notice_reminders(&s, at("2026-12-11T09:00:00Z"))
		.await
		.unwrap();
	assert_eq!(r.done, 2);
	let mails = out.keyed();
	let to = |who: &str| mails.iter().find(|(m, _)| m.to == who).unwrap().0.clone();
	let (a, b) = (to("ada@example.com"), to("bo@example.com"));
	assert!(a.text.contains("ADA-REF") && a.subject.contains("Hackney"));
	assert!(
		!a.text.contains("BO-REF") && !a.html.contains("Camden") && !a.subject.contains("Camden")
	);
	assert!(b.text.contains("BO-REF") && b.subject.contains("Camden"));
	assert!(
		!b.text.contains("ADA-REF")
			&& !b.html.contains("Hackney")
			&& !b.subject.contains("Hackney")
	);
}

// ---- Invoice reminders ----

async fn books(
	s: &BackendState,
	owner: Id<AuthAccount>,
	e: &Entity,
	m: &str,
	mut v: Value,
) -> Value {
	v["entityId"] = json!(e.id);
	Box::pin(crate::api::books::invoice::dispatch(s, owner, m, &v))
		.await
		.unwrap_or_else(|err| panic!("{m}: {} {}", err.code, err.message))
}

/// An issued invoice for 1,440.00 GBP, dated 1 Dec 2026 and due 31 Dec, sent
/// to `customer` (the earlier test's invoice).
pub(super) async fn sent_invoice(
	s: &BackendState,
	owner: Id<AuthAccount>,
	e: &Entity,
	customer: &str,
) -> Invoice {
	if books(s, owner, e, "profile", json!({})).await["saved"] != true {
		// The business is named after the budget, so two budgets' emails differ.
		books(s, owner, e, "saveProfile", json!({"input": {"tradingName":e.name,"legalName":"Acme Studio Ltd","address":"1 High Street\nLeeds LS1 1AA","email":"hello@acme.example","taxRegistered":true,"taxNumber":"GB123456789","companyNumber":"01234567","paymentDetails":"Sort code 00-00-00","footer":"Thank you","accentColor":"#7C3AED","paymentTermsDays":30,"defaultTaxRateBasisPoints":2000,"taxRounding":"perLine","numberPrefix":"INV-","numberWidth":4,"nextNumber":1,"remindersEnabled":true}})).await;
	}
	let c = books(s, owner, e, "saveContact", json!({"input": {"name":"Customer Co","email":customer,"addressLines":"2 Low Road","city":"York","postalCode":"YO1 1AA","countryCode":"gb"}})).await;
	let d = books(s, owner, e, "saveDraft", json!({"input": {"contactId":c["id"],"issueDate":"2026-12-01","dueDate":"2026-12-31","lines":[{"description":"Design work","quantityThousandths":1000,"unitPriceMinor":120000,"taxRateBasisPoints":2000}]}})).await;
	let id = d["invoice"]["id"].clone();
	books(s, owner, e, "send", json!({"invoiceId": id})).await;
	let key: Id<Invoice> = crate::api::state::parse_id(id.as_str().unwrap(), "invoiceId").unwrap();
	Invoice::query()
		.filter(|i| i.id.eq(key))
		.one(&s.db)
		.await
		.unwrap()
}

async fn deliveries(s: &BackendState, i: &Invoice) -> Vec<InvoiceDelivery> {
	let mut rows = InvoiceDelivery::query()
		.filter(|d| d.invoice_id.eq(i.id) & d.kind.eq("reminder".to_owned()))
		.all(&s.db)
		.await
		.unwrap();
	rows.sort_by_key(|d| d.created_at);
	rows
}

async fn fresh(s: &BackendState, i: &Invoice) -> Invoice {
	Invoice::query()
		.filter(|r| r.id.eq(i.id))
		.one(&s.db)
		.await
		.unwrap()
}

#[tokio::test]
async fn each_invoice_step_goes_once_from_three_days_before_the_due_date() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Acme Studio", "Europe/London").await;
	let i = sent_invoice(&s, owner, &e, "accounts@customer.example").await;

	invoice_reminders(&s, at("2026-12-27T12:00:00Z"))
		.await
		.unwrap();
	assert!(deliveries(&s, &i).await.is_empty());

	invoice_reminders(&s, at("2026-12-28T12:00:00Z"))
		.await
		.unwrap();
	invoice_reminders(&s, at("2026-12-28T13:00:00Z"))
		.await
		.unwrap();
	let first = deliveries(&s, &i).await;
	assert_eq!(first.len(), 1);
	assert!(
		first[0]
			.subject
			.as_deref()
			.unwrap()
			.starts_with("Reminder: invoice")
	);
	assert!(first[0].succeeded);

	invoice_reminders(&s, at("2027-01-07T12:00:00Z"))
		.await
		.unwrap();
	let late = deliveries(&s, &i).await;
	assert_eq!(late.len(), 2);
	assert!(
		late[1]
			.subject
			.as_deref()
			.unwrap()
			.starts_with("Overdue: invoice")
	);
	// Due day and one week late both reached: one email, both counted.
	assert_eq!(fresh(&s, &i).await.reminders_sent, 3);
	assert_eq!(
		fresh(&s, &i).await.last_reminder_at,
		Some(at("2027-01-07T12:00:00Z"))
	);

	let mails = out.keyed();
	assert_eq!(mails.len(), 2);
	assert_eq!(mails[0].0.to, "accounts@customer.example");
	assert_eq!(mails[0].0.reply_to.as_deref(), Some("hello@acme.example"));
	assert_eq!(
		mails[0].0.subject,
		"Reminder: invoice INV-0001 is due on 31 Dec 2026"
	);
	assert!(mails[0].0.text.contains("is due soon"));
	assert_eq!(
		mails[1].0.subject,
		"Overdue: invoice INV-0001 from Acme Studio"
	);
	assert!(mails[1].0.text.contains("still unpaid"));
	assert!(
		mails[1]
			.0
			.html
			.contains("https://openbudget.test/invoices/")
	);
	assert_eq!(mails[0].1, format!("invoice-reminder:{}:1", i.id));
	assert_eq!(mails[1].1, format!("invoice-reminder:{}:3", i.id));
}

#[tokio::test]
async fn invoice_reminders_that_are_turned_off_never_go() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Acme Studio", "Europe/London").await;
	let i = sent_invoice(&s, owner, &e, "accounts@customer.example").await;
	books(
		&s,
		owner,
		&e,
		"setReminders",
		json!({"invoiceId": i.id, "enabled": false}),
	)
	.await;

	invoice_reminders(&s, at("2027-01-07T12:00:00Z"))
		.await
		.unwrap();
	assert!(deliveries(&s, &i).await.is_empty());
	assert!(out.keyed().is_empty());
	assert_eq!(fresh(&s, &i).await.reminders_sent, 0);
}

#[tokio::test]
async fn paid_void_or_unaddressed_invoices_get_no_reminder() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Acme Studio", "Europe/London").await;
	let paid = sent_invoice(&s, owner, &e, "paid@customer.example").await;
	let void = sent_invoice(&s, owner, &e, "void@customer.example").await;
	let gone = sent_invoice(&s, owner, &e, "gone@customer.example").await;
	books(
		&s,
		owner,
		&e,
		"recordPayment",
		json!({"invoiceId": paid.id, "amountMinor": paid.total_minor, "paidOn": "2026-12-20"}),
	)
	.await;
	assert_eq!(fresh(&s, &paid).await.paid_minor, paid.total_minor);
	books(
		&s,
		owner,
		&e,
		"voidInvoice",
		json!({"invoiceId": void.id, "reason": "Raised in error"}),
	)
	.await;
	// The customer's address is removed from the invoice after it went out.
	let mut unaddressed = fresh(&s, &gone).await;
	unaddressed.customer_email = None;
	unaddressed.save(&s.db).await.unwrap();

	let r = invoice_reminders(&s, at("2026-12-28T12:00:00Z"))
		.await
		.unwrap();
	assert_eq!(r.done, 0);
	assert!(out.keyed().is_empty());
	for i in [&paid, &void, &gone] {
		assert!(deliveries(&s, i).await.is_empty());
		assert_eq!(fresh(&s, i).await.reminders_sent, 0);
	}
}

#[tokio::test]
async fn a_refused_invoice_reminder_is_recorded_and_the_step_stays_due() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("owner@example.com")).await;
	let e = budget(&s.db, owner, "Acme Studio", "Europe/London").await;
	let i = sent_invoice(&s, owner, &e, "accounts@customer.example").await;
	out.refuse(true);
	let r = invoice_reminders(&s, at("2026-12-28T12:00:00Z"))
		.await
		.unwrap();
	assert_eq!((r.done, r.failed), (0, 1));
	let rows = deliveries(&s, &i).await;
	assert_eq!(rows.len(), 1);
	assert!(!rows[0].succeeded);
	assert_eq!(rows[0].failure.as_deref(), Some("Mail delivery failed."));
	assert_eq!(fresh(&s, &i).await.reminders_sent, 0);
	out.refuse(false);
	invoice_reminders(&s, at("2026-12-28T13:00:00Z"))
		.await
		.unwrap();
	assert_eq!(out.keyed().len(), 1);
	assert_eq!(fresh(&s, &i).await.reminders_sent, 1);
}

#[tokio::test]
async fn without_mail_no_invoice_reminder_is_sent_or_counted() {
	let out = Arc::new(Recorder::default());
	let mailed = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&mailed.db, Some("owner@example.com")).await;
	let e = budget(&mailed.db, owner, "Acme Studio", "Europe/London").await;
	let i = sent_invoice(&mailed, owner, &e, "accounts@customer.example").await;
	let s = state(mailed.db.clone(), None);
	assert_eq!(
		invoice_reminders(&s, at("2026-12-28T12:00:00Z")).await,
		Err("mail is not configured")
	);
	assert!(deliveries(&s, &i).await.is_empty());
	assert_eq!(fresh(&s, &i).await.reminders_sent, 0);
}

#[tokio::test]
async fn an_invoice_reminder_carries_only_its_own_budgets_invoice() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let ada = person(&s.db, Some("ada@example.com")).await;
	let bo = person(&s.db, Some("bo@example.com")).await;
	let a = budget(&s.db, ada, "Ada Ltd", "Europe/London").await;
	let b = budget(&s.db, bo, "Bo Ltd", "Europe/London").await;
	let ia = sent_invoice(&s, ada, &a, "ada-customer@example.com").await;
	let ib = sent_invoice(&s, bo, &b, "bo-customer@example.com").await;

	invoice_reminders(&s, at("2026-12-28T12:00:00Z"))
		.await
		.unwrap();
	let mails = out.keyed();
	assert_eq!(mails.len(), 2);
	let to = |who: &str| mails.iter().find(|(m, _)| m.to == who).unwrap().clone();
	let (ma, ka) = to("ada-customer@example.com");
	let (mb, kb) = to("bo-customer@example.com");
	assert_eq!(ka, format!("invoice-reminder:{}:1", ia.id));
	assert_eq!(kb, format!("invoice-reminder:{}:1", ib.id));
	assert!(ma.text.contains("Ada Ltd") && !ma.html.contains("Bo Ltd") && !ma.text.contains("Bo Ltd"));
	assert!(mb.text.contains("Bo Ltd") && !mb.html.contains("Ada Ltd") && !mb.text.contains("Ada Ltd"));
	assert!(!ma.text.contains("bo-customer") && !mb.text.contains("ada-customer"));
	assert_eq!(
		deliveries(&s, &ia).await[0].to_email.as_deref(),
		Some("ada-customer@example.com")
	);
	assert_eq!(
		deliveries(&s, &ib).await[0].to_email.as_deref(),
		Some("bo-customer@example.com")
	);
}

// ---- Usage-hold pruning ----

// The native meter reads the wall clock and takes no instant, so the aged
// reservations are written directly, as the meter would have left them.
#[tokio::test]
async fn pruning_retains_recent_replay_ids_and_all_settled_spend() {
	use openbudget_db::AgentUsageRecord;
	use openbudget_db::AgentUsageReservation;
	use openbudget_db::NewAgentUsageRecord;
	use openbudget_db::NewAgentUsageReservation;
	let s = state(openbudget_db::open_in_memory().await.unwrap(), None);
	let owner = person(&s.db, None).await;
	let now = at("2026-12-20T12:00:00Z");
	let old = now - chrono::Duration::days(32);
	let spend = NewAgentUsageRecord {
		user_id: owner,
		conversation_id: None,
		provider: "zen".into(),
		model: "reader".into(),
		prompt_tokens: 1000,
		cached_tokens: 0,
		completion_tokens: 100,
		cost_micro_usd: 393,
		allowance_period_start: Some(old - chrono::Duration::days(30)),
		allowance_period_end: Some(old + chrono::Duration::days(30)),
	}
	.insert(&s.db)
	.await
	.unwrap();
	let reserve = |attempt: u128, at: DateTime<Utc>, state: &str, record| {
		NewAgentUsageReservation {
			attempt_id: uuid::Uuid::from_u128(attempt),
			user_id: owner,
			purpose: "reader".into(),
			period_start: at - chrono::Duration::days(30),
			period_end: at + chrono::Duration::days(30),
			reserved_micro_usd: 250_000,
			state: state.into(),
			reserved_at: at,
			expires_at: at + chrono::Duration::minutes(5),
			usage_record_id: record,
		}
	};
	reserve(1, old, "settled", Some(spend.id))
		.insert(&s.db)
		.await
		.unwrap();
	reserve(2, old, "active", None).insert(&s.db).await.unwrap();
	reserve(3, now - chrono::Duration::days(1), "active", None)
		.insert(&s.db)
		.await
		.unwrap();

	assert_eq!(prune_usage_holds(&s, now).await.unwrap().done, 2);
	assert_eq!(prune_usage_holds(&s, now).await.unwrap().done, 0);

	let left: Vec<u128> = AgentUsageReservation::query()
		.all(&s.db)
		.await
		.unwrap()
		.into_iter()
		.map(|r| r.attempt_id.as_u128())
		.collect();
	assert_eq!(
		left,
		vec![3],
		"settled and expired holds go, the recent replay id stays"
	);
	let records = AgentUsageRecord::query().all(&s.db).await.unwrap();
	assert_eq!(records.len(), 1, "settled spend is never pruned");
	assert_eq!(records[0].cost_micro_usd, 393);
}

// ---- Charging expired usage holds ----

/// An unsettled privacy or reader hold, `minutes` past its expiry at `now`
/// (negative: still live), as a call whose charge never landed leaves it.
async fn unsettled_hold(
	db: &Db,
	owner: Id<AuthAccount>,
	attempt: u128,
	purpose: &str,
	state: &str,
	expired_minutes: i64,
	now: DateTime<Utc>,
) {
	openbudget_db::NewAgentUsageReservation {
		attempt_id: uuid::Uuid::from_u128(attempt),
		user_id: owner,
		purpose: purpose.into(),
		period_start: now - chrono::Duration::days(1),
		period_end: now + chrono::Duration::days(29),
		reserved_micro_usd: 1_000 * i64::try_from(attempt).unwrap(),
		state: state.into(),
		reserved_at: now - chrono::Duration::minutes(expired_minutes + 5),
		expires_at: now - chrono::Duration::minutes(expired_minutes),
		usage_record_id: None,
	}
	.insert(db)
	.await
	.unwrap();
}

#[tokio::test]
async fn expired_privacy_and_reader_holds_are_charged_once_at_their_whole_amount() {
	use openbudget_db::AgentUsageRecord;
	use openbudget_db::AgentUsageReservation;
	let s = state(openbudget_db::open_in_memory().await.unwrap(), None);
	let owner = person(&s.db, None).await;
	let now = at("2026-12-20T12:00:00Z");
	unsettled_hold(&s.db, owner, 1, "privateAi", "reserved", 1, now).await;
	unsettled_hold(&s.db, owner, 2, "reader", "reserved", 60, now).await;
	// Still live, already finished, a chat turn, or the earlier meter's rows.
	unsettled_hold(&s.db, owner, 3, "privateAi", "reserved", -2, now).await;
	unsettled_hold(&s.db, owner, 4, "privateAi", "released", 10, now).await;
	unsettled_hold(&s.db, owner, 5, "chat", "reserved", 10, now).await;
	unsettled_hold(&s.db, owner, 6, "reader", "active", 10, now).await;

	assert_eq!(charge_expired_holds(&s, now).await.unwrap().done, 2);
	assert_eq!(charge_expired_holds(&s, now).await.unwrap().done, 0, "charged once");
	// A second sweep that selected the hold before the first committed reaches
	// it as a replay of the same charge: recorded once, and not counted.
	let replay = crate::api::guide::usage::settle_once(
		&s.db,
		uuid::Uuid::from_u128(1),
		owner,
		crate::api::guide::usage::Purpose::PrivateAi,
		crate::api::guide::usage::Charge {
			usage: crate::api::guide::completions::CompletionUsage::default(),
			conversation_id: None,
			provider: "enclave",
			model: Some(crate::api::guide::usage::UNREPORTED_MODEL),
			cost_micro_usd: Some(1_000),
		},
		now,
	)
	.await
	.unwrap();
	assert!(!replay.1, "a replay is not a new charge");

	let mut records: Vec<(String, String, i64)> = AgentUsageRecord::query()
		.all(&s.db)
		.await
		.unwrap()
		.into_iter()
		.map(|r| (r.provider, r.model, r.cost_micro_usd))
		.collect();
	records.sort();
	assert_eq!(
		records,
		vec![
			("enclave".to_owned(), "unreported".to_owned(), 1_000),
			("zen".to_owned(), "unreported".to_owned(), 2_000),
		]
	);
	let states: Vec<(u128, String)> = {
		let mut rows: Vec<_> = AgentUsageReservation::query()
			.all(&s.db)
			.await
			.unwrap()
			.into_iter()
			.map(|r| (r.attempt_id.as_u128(), r.state))
			.collect();
		rows.sort();
		rows
	};
	assert_eq!(
		states,
		vec![
			(1, "settled".to_owned()),
			(2, "settled".to_owned()),
			(3, "reserved".to_owned()),
			(4, "released".to_owned()),
			(5, "reserved".to_owned()),
			(6, "active".to_owned()),
		]
	);
}

#[tokio::test]
async fn a_deadline_is_emailed_once_and_told_once_whichever_comes_first() {
	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let owner = person(&s.db, Some("ada@example.com")).await;
	let e = budget(&s.db, owner, "Home", "Europe/London").await;
	let n = notice(&s, owner, &e, "Synthetic council", "PCN-1").await;
	s.db.execute(Statement {
		sql: "UPDATE notice SET created_at = ?1 WHERE id = ?2".into(),
		args: vec![
			openbudget_db::Value::Timestamp(day("2026-12-01")),
			openbudget_db::Value::Uuid(n.id.uuid()),
		],
	})
	.await
	.unwrap();
	let tell = async |now| {
		Box::pin(crate::notifications::sweep::run(&s, now))
			.await
			.unwrap()
	};
	let now = at("2026-12-11T09:00:00Z");

	assert_eq!(tell(now).await.done, 1);
	assert!(out.mails().is_empty(), "nothing here is emailed");
	assert_eq!(reload(&s, &n).await.unwrap().last_reminded_on, None);
	assert_eq!(notice_reminders(&s, now).await.unwrap().done, 1);
	assert_eq!(tell(now).await.done, 0);
	assert_eq!(notice_reminders(&s, now).await.unwrap().done, 0);
	assert_eq!(out.mails().len(), 1);
}

// ---- Invitations ----

#[tokio::test]
async fn an_invitation_is_emailed_and_stands_when_the_mail_fails() {
	use crate::api::guide::tests::support;

	let out = Arc::new(Recorder::default());
	let s = state(
		openbudget_db::open_in_memory().await.unwrap(),
		Some(out.clone()),
	);
	let (owner, token) = support::person(&s, "ada@example.com").await;
	let home = budget(&s.db, owner, "Home", "Europe/London").await;
	let invite = async |s: &BackendState, email: &str| {
		let args = json!({"entityId": home.id.to_string(), "role": "viewer", "email": email});
		let (status, body) = support::call(s, &token, "/member/invite", args).await;
		if status.is_success() { Ok(body) } else { Err(body) }
	};
	let made = invite(&s, " New@Example.com ").await.unwrap();
	assert_eq!(made["emailSent"], true);
	let mails = out.mails();
	assert_eq!(mails.len(), 1);
	let mail = &mails[0].0;
	assert_eq!(mail.to, "new@example.com");
	assert_eq!(
		mail.subject,
		"ada@example.com invited you to Home on OpenBudget"
	);
	let link = format!(
		"https://openbudget.test/join?invite={}",
		made["token"].as_str().unwrap()
	);
	for part in [&mail.text, &mail.html] {
		assert!(part.contains(&link), "{part}");
		assert!(part.contains("you can safely ignore this email"), "{part}");
	}

	assert!(invite(&s, "a@b, c@d.example").await.is_err());
	// Without a delivered email the link can still be shared by hand.
	out.refuse(true);
	let refused = invite(&s, "new@example.com").await.unwrap();
	assert_eq!(refused["emailSent"], false);
	assert!(refused["token"].as_str().unwrap().starts_with("obi_"));
	let off = state(s.db.clone(), None);
	let unconfigured = invite(&off, "new@example.com").await.unwrap();
	assert_eq!(unconfigured["emailSent"], false);
	assert_eq!(out.mails().len(), 1);
}
