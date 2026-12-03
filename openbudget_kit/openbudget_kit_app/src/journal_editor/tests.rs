//! Exercise the real Kit route and Serverpod request bodies together.

use std::time::Duration;

use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_serverpod_client::AuthSuccess;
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

use super::*;

const WAIT: Duration = Duration::from_secs(3);
const NEW: &str = "/budgets/book/books/journals/new";
const EDIT: &str = "/budgets/book/books/journals/saved/edit";
const DETAIL: &str = "/budgets/book/books/journals/saved";
const DAY: &str = "2026-12-02";
const DATE: &str = "2026-12-02T00:00:00.000Z";
const LOCK: &str = "2026-11-30T00:00:00.000Z";

struct Fixture {
	session: Session,
	listener: TcpListener,
}

impl Fixture {
	async fn new() -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}", listener.local_addr().unwrap());
		let session = Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
		session.sign_in(credentials("test-token"));
		Self { session, listener }
	}

	async fn expect(&self, path: &str, body: Value) -> TcpStream {
		timeout(WAIT, async {
			let (socket, _) = self.listener.accept().await.unwrap();
			let mut reader = BufReader::new(socket);
			let mut line = String::new();
			reader.read_line(&mut line).await.unwrap();
			assert_eq!(line.trim_end(), format!("POST /{path} HTTP/1.1"));

			let mut length = None;
			let mut auth = None;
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

			assert_eq!(auth.as_deref(), Some("Bearer test-token"));
			let mut contents = vec![0; length.unwrap()];
			reader.read_exact(&mut contents).await.unwrap();
			assert_eq!(serde_json::from_slice::<Value>(&contents).unwrap(), body);
			reader.into_inner()
		})
		.await
		.unwrap_or_else(|_| panic!("request to {path} did not arrive"))
	}

	async fn ledger(&self, method: &str, args: Value) -> TcpStream {
		self.expect(&format!("ledger/{method}"), args).await
	}

	async fn settings(&self) {
		reply(self.expect("entity/get", entity_arg()).await, 200, entity()).await;
		reply(self.ledger("getLockDate", entity_arg()).await, 200, lock()).await;
	}

	async fn chart(&self) {
		reply(
			self.ledger(
				"listAccounts",
				json!({"entityId":"book", "includeArchived":true}),
			)
			.await,
			200,
			accounts(),
		)
		.await;
	}

	async fn lookup(&self, headers: Value) {
		reply(
			self.ledger(
				"listJournals",
				json!({"entityId":"book", "limit":100, "cursor":null}),
			)
			.await,
			200,
			headers,
		)
		.await;
	}

	async fn lines(&self, lines: Value) {
		reply(
			self.ledger("listJournalLines", json!({"journalId":"saved"}))
				.await,
			200,
			lines,
		)
		.await;
	}

	async fn quiet(&self) {
		assert!(
			timeout(Duration::from_millis(75), self.listener.accept())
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
				body.len(),
			)
			.as_bytes(),
		)
		.await
		.unwrap();
}

fn credentials(token: &str) -> AuthSuccess {
	serde_json::from_value(json!({
		"authStrategy":"jwt", "token":token, "authUserId":"user",
		"scopeNames":[], "refreshToken":"test-refresh",
	}))
	.unwrap()
}

fn entity_arg() -> Value {
	json!({"entityId":"book"})
}

fn entity() -> Value {
	json!({
		"id":"book", "ownerId":"owner", "name":"Studio", "kind":"company",
		"countryCode":"GB", "baseCurrencyCode":"GBP", "timeZone":"Europe/London",
		"accountingMode":"ledger", "fiscalYearEndMonth":12, "fiscalYearEndDay":31,
		"includeInNetWorth":true, "sortOrder":0, "createdAt":DATE, "updatedAt":DATE,
	})
}

fn lock() -> Value {
	json!({"entityId":"book", "lockDate":LOCK})
}

fn accounts() -> Value {
	json!([
		{"entityId":"book", "id":"sales", "code":"200", "name":"Sales", "type":"income"},
		{"entityId":"book", "id":"cash", "code":"100", "name":"Cash", "type":"asset"},
		{"entityId":"book", "id":"vat", "code":"300", "name":"VAT", "type":"liability", "systemRole":"vatControl"},
		{"entityId":"book", "id":"old", "code":"400", "name":"Old", "type":"asset", "archivedAt":LOCK},
	])
}

fn journal(status: &str, source: &str, date: &str, reference: &str) -> Value {
	json!({
		"id":"saved", "entityId":"book", "date":date, "status":status,
		"source":source, "reference":reference, "narration":"First payment",
	})
}

fn input(account: &str, dr: i64, cr: i64) -> Value {
	json!({
		"__className__":"JournalLineInput", "ledgerAccountId":account, "currencyCode":"GBP",
		"debitMinor":dr, "creditMinor":cr, "baseDebitMinor":dr, "baseCreditMinor":cr,
		"fxRate":"1", "fxRateSource":"identity",
	})
}

fn header(id: Option<&str>, source: &str, date: &str, reference: &str, lines: Value) -> Value {
	json!({
		"entityId":"book", "journalId":id, "date":date, "reference":reference,
		"narration":"First payment", "source":source, "lines":lines,
	})
}

fn stored(input: &Value, position: u32) -> Value {
	let mut line = input.as_object().unwrap().clone();
	line.remove("__className__");
	line.entry("fxRateDate").or_insert(json!(DATE));
	line.insert("journalId".into(), json!("saved"));
	line.insert("lineNumber".into(), json!(position));
	Value::Object(line)
}

fn mount(session: Session, path: &str) -> (WidgetTester, Navigation) {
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
		1600.0,
	)
	.unwrap();
	(tester, navigation)
}

fn button(label: &str) -> Finder {
	Finder::aria_role(Role::Button, label)
}

fn press(tester: &mut WidgetTester, label: &str) {
	tester.tap(&button(label)).unwrap();
}

fn enter(tester: &mut WidgetTester, label: &str, value: &str) {
	tester.enter_text(&Finder::label(label), value).unwrap();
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

async fn fill(tester: &mut WidgetTester, fixture: &Fixture) {
	fixture.settings().await;
	fixture.chart().await;
	shown(tester, "Journal lines").await;
	enter(tester, "Journal date", DAY);
	enter(tester, "Reference", "  J1 ");
	enter(tester, "Narration", " First payment ");
	press(tester, "Account for line 1");
	assert!(
		tester
			.find(&Finder::aria_role(Role::Radio, "300 · VAT"))
			.is_err()
	);
	assert!(
		tester
			.find(&Finder::aria_role(Role::Radio, "400 · Old"))
			.is_err()
	);
	tester
		.tap(&Finder::aria_role(Role::Radio, "100 · Cash"))
		.unwrap();
	press(tester, "Account for line 2");
	tester
		.tap(&Finder::aria_role(Role::Radio, "200 · Sales"))
		.unwrap();
	enter(tester, "Amount for line 1 (GBP)", "123.45");
	enter(tester, "Amount for line 2 (GBP)", "123.45");
	shown(tester, "Balanced").await;
}

#[tokio::test]
async fn post_confirmation_and_retry_use_the_persisted_draft_once() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
			fill(&mut tester, &fixture).await;

			enter(&mut tester, "Journal date", "2026-11-30");
			shown(
				&mut tester,
				"The period is locked through 2026-11-30. Choose a later date.",
			)
			.await;
			enter(&mut tester, "Journal date", DAY);
			press(&mut tester, "Add line");
			shown(&mut tester, "Line 3 · Choose an account.").await;
			press(&mut tester, "Remove line 3");
			enter(&mut tester, "Amount for line 2 (GBP)", "123.456");
			shown(
				&mut tester,
				"Line 2 · Enter a positive amount within the currency’s precision and allowed range.",
			)
			.await;
			enter(&mut tester, "Amount for line 2 (GBP)", "123.44");
			shown(&mut tester, "Debits and credits must balance in GBP.").await;
			fixture.quiet().await;

			enter(&mut tester, "Amount for line 2 (GBP)", "123.45");
			press(&mut tester, "Post journal");
			shown(&mut tester, "Post this journal?").await;
			fixture.quiet().await;
			press(&mut tester, "Cancel");
			shown(&mut tester, "Balanced").await;
			press(&mut tester, "Post journal");
			press(&mut tester, "Confirm post");

			let lines = json!([input("cash", 12345, 0), input("sales", 0, 12345)]);
			reply(
				fixture
					.ledger(
						"saveDraftJournal",
						header(None, "manual", DATE, "J1", lines.clone()),
					)
					.await,
				200,
				journal("draft", "manual", DATE, "J1"),
			)
			.await;
			reply(
				fixture
					.ledger("postJournal", json!({"journalId":"saved"}))
					.await,
				400,
				json!({"className":"ValidationException","data":{"message":"Test refusal"}}),
			)
			.await;
			shown(
				&mut tester,
				"The draft is saved. The server refused to post it. Review the journal or try posting again.",
			)
			.await;
			fixture.quiet().await;

			press(&mut tester, "Post journal");
			press(&mut tester, "Confirm post");
			reply(
				fixture
					.ledger("postJournal", json!({"journalId":"saved"}))
					.await,
				200,
				journal("posted", "manual", DATE, "J1"),
			)
			.await;

			shown(&mut tester, "Loading journal…").await;
			fixture
				.lookup(json!([journal("posted", "manual", DATE, "J1")]))
				.await;
			fixture.chart().await;
			reply(
				fixture.ledger("getLockDate", entity_arg()).await,
				200,
				lock(),
			)
			.await;
			reply(
				fixture
					.expect("entity/list", json!({"includeArchived":true}))
					.await,
				200,
				json!([entity()]),
			)
			.await;
			fixture
				.lines(json!([stored(&lines[0], 0), stored(&lines[1], 1)]))
				.await;
			shown(&mut tester, "Date: 2026-12-02 · Status: posted").await;
			assert_eq!(navigation.current().href().as_str(), DETAIL);
			assert!(tester.find(&button("Edit draft")).is_err());
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn editing_an_imported_draft_preserves_fx_and_existing_line_metadata() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone(), EDIT);
			let foreign = json!({
				"__className__":"JournalLineInput", "ledgerAccountId":"cash",
				"currencyCode":"JPY", "debitMinor":123, "creditMinor":0,
				"baseDebitMinor":80, "baseCreditMinor":0, "fxRate":"0.0065",
				"fxRateSource":"market", "fxRateDate":LOCK, "description":"Yen deposit", "taxCode":"ZERO"
			});
			let mut functional = input("sales", 0, 80);
			functional["description"] = json!("Original sale");
			functional["fxRateDate"] = json!(DATE);
			fixture.settings().await;
			fixture
				.lookup(json!([journal("draft", "imported", DATE, "Old ref")]))
				.await;
			fixture
				.lines(json!([stored(&functional, 1), stored(&foreign, 0)]))
				.await;
			fixture.chart().await;
			shown(&mut tester, "Balanced").await;
			shown(&mut tester, "JPY · Debit ¥123 · Credit ¥0").await;
			shown(&mut tester, "Rate 0.0065 · market · 2026-11-30").await;
			assert!(
				tester
					.find(&Finder::label("Amount for line 1 (GBP)"))
					.is_err()
			);

			enter(&mut tester, "Journal date", "2026-12-01");
			shown(
				&mut tester,
				"Line 2 · The journal date must be on or after the stored rate date.",
			)
			.await;
			enter(&mut tester, "Journal date", DAY);
			enter(&mut tester, "Amount for line 2 (GBP)", "0.79");
			shown(&mut tester, "Debits and credits must balance in GBP.").await;
			enter(&mut tester, "Amount for line 2 (GBP)", "0.80");
			press(&mut tester, "Save draft");
			reply(
				fixture
					.ledger(
						"saveDraftJournal",
						header(
							Some("saved"),
							"imported",
							DATE,
							"Old ref",
							json!([foreign, functional]),
						),
					)
					.await,
				500,
				json!({}),
			)
			.await;
			shown(
				&mut tester,
				"The save could not be confirmed. Open the journal to check the saved draft.",
			)
			.await;
			assert!(tester.find(&button("Save draft")).is_err());
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn unknown_create_cannot_be_replayed_after_reopening_the_editor() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
			fill(&mut tester, &fixture).await;
			press(&mut tester, "Post journal");
			press(&mut tester, "Confirm post");
			let save = fixture
				.ledger(
					"saveDraftJournal",
					header(
						None,
						"manual",
						DATE,
						"J1",
						json!([input("cash", 12345, 0), input("sales", 0, 12345)]),
					),
				)
				.await;
			// A malformed success can be returned after the server saved the draft.
			reply(save, 200, json!({"id":"saved"})).await;
			shown(&mut tester, UNKNOWN_CREATE).await;
			assert!(tester.find(&button("Post journal")).is_err());
			fixture.quiet().await;

			press(&mut tester, "Journals");
			fixture.lookup(json!([])).await;
			shown(&mut tester, "No journals yet.").await;
			press(&mut tester, "New journal");
			assert_eq!(navigation.current().href().as_str(), NEW);
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, UNKNOWN_CREATE).await;
			assert!(tester.find(&button("Save draft")).is_err());
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn unknown_post_requires_a_read_and_cannot_resubmit() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone(), EDIT);
			fixture.settings().await;
			fixture
				.lookup(json!([journal("draft", "manual", DATE, "J1")]))
				.await;
			fixture
				.lines(json!([
					stored(&input("cash", 1, 0), 0),
					stored(&input("sales", 0, 1), 1)
				]))
				.await;
			fixture.chart().await;
			shown(&mut tester, "Balanced").await;
			press(&mut tester, "Post journal");
			press(&mut tester, "Confirm post");
			drop(
				fixture
					.ledger("postJournal", json!({"journalId":"saved"}))
					.await,
			);
			shown(
				&mut tester,
				"Posting could not be confirmed. Open the journal to check its status.",
			)
			.await;
			assert!(tester.find(&button("Post journal")).is_err());
			assert!(tester.find(&button("View journal")).is_ok());
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn locked_and_posted_drafts_refuse_edit_before_fetching_lines() {
	LocalSet::new()
		.run_until(async {
			for (status, date, message) in [
				(
					"draft",
					LOCK,
					"This draft is in a period locked through 2026-11-30.",
				),
				(
					"posted",
					DATE,
					"Only drafts can be edited. Posted journals are immutable.",
				),
			] {
				let fixture = Fixture::new().await;
				let (mut tester, _) = mount(fixture.session.clone(), EDIT);
				fixture.settings().await;
				fixture
					.lookup(json!([journal(status, "manual", date, "J1")]))
					.await;
				shown(&mut tester, message).await;
				assert!(tester.find(&button("Save draft")).is_err());
				fixture.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn replacing_the_session_during_save_prevents_the_followup_post() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
			fill(&mut tester, &fixture).await;
			press(&mut tester, "Post journal");
			press(&mut tester, "Confirm post");
			let save = fixture
				.ledger(
					"saveDraftJournal",
					header(
						None,
						"manual",
						DATE,
						"J1",
						json!([input("cash", 12345, 0), input("sales", 0, 12345)]),
					),
				)
				.await;
			fixture.session.sign_in(credentials("different-token"));
			reply(save, 200, journal("draft", "manual", DATE, "J1")).await;
			fixture.quiet().await;
			assert_eq!(navigation.current().href().as_str(), NEW);
		})
		.await;
}
