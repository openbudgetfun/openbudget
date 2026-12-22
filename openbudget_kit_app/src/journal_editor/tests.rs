//! Exercise the real Kit route and the API request bodies together.

use std::time::Duration;

use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::NativeKind;
use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_api::AuthSuccess;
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
use tokio::task::LocalSet;
use tokio::time::sleep;
use tokio::time::timeout;

use super::*;
use crate::navigation::handle_system_back;
use crate::routes::Journals;

const WAIT: Duration = Duration::from_secs(3);
const NEW: &str = "/budgets/book/books/journals/new/manual";
const CHOOSER: &str = "/budgets/book/books/journals/new";
const BANK: &str = "/budgets/book/books/journals/new/bank";
const LIST: &str = "/budgets/book/books/journals";
const EDIT: &str = "/budgets/book/books/journals/saved/edit";
const DETAIL: &str = "/budgets/book/books/journals/saved";
const DATE: &str = "2026-12-02T00:00:00.000Z";
const LOCK: &str = "2026-11-30T00:00:00.000Z";
const TALL_VIEWPORT: f32 = 2200.0;

struct Fixture {
	session: Session,
	listener: TcpListener,
}

impl Fixture {
	async fn new() -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}", listener.local_addr().unwrap());
		let session = Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
		session.sign_in(credentials("test-token"));
		session.remember_entities([serde_json::from_value(entity()).unwrap()]);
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
		self.settings_in_zone("Europe/London").await;
	}

	async fn settings_in_zone(&self, zone: &str) {
		let mut payload = entity();
		payload["timeZone"] = json!(zone);
		reply(self.expect("entity/get", entity_arg()).await, 200, payload).await;
		reply(self.ledger("getLockDate", entity_arg()).await, 200, lock()).await;
	}

	async fn chart(&self) {
		self.chart_with(accounts()).await;
	}

	async fn chart_with(&self, accounts: Value) {
		reply(
			self.ledger(
				"listAccounts",
				json!({"entityId":"book", "includeArchived":true}),
			)
			.await,
			200,
			accounts,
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

	async fn detail(&self, header: Value, lines: Value) {
		self.lookup(json!([header])).await;
		self.chart().await;
		reply(self.ledger("getLockDate", entity_arg()).await, 200, lock()).await;
		reply(
			self.expect("entity/list", json!({"includeArchived":true}))
				.await,
			200,
			json!([entity()]),
		)
		.await;
		self.lines(lines).await;
		reply(
			self.expect(
				"receipt/listForJournal",
				json!({"entityId":"book", "journalId":"saved"}),
			)
			.await,
			200,
			json!([]),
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
		"id":"book", "ownerId":"user", "name":"Studio", "kind":"company",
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
		"ledgerAccountId":account, "currencyCode":"GBP",
		"debitMinor":dr, "creditMinor":cr, "baseDebitMinor":dr, "baseCreditMinor":cr,
		"fxRate":"1", "fxRateSource":"identity",
	})
}

fn loaded_input(account: &str, dr: i64, cr: i64) -> Value {
	let mut line = input(account, dr, cr);
	line["fxRateDate"] = json!(DATE);
	line
}

fn post_args(reference: &str, lines: Value) -> Value {
	json!({
		"journalId":"saved", "confirmation":{
			"date":DATE, "reference":reference,
			"narration":"First payment", "source":"manual", "lines":lines,
		},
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
	
	line.entry("fxRateDate").or_insert(json!(DATE));
	line.insert("journalId".into(), json!("saved"));
	line.insert("lineNumber".into(), json!(position));
	Value::Object(line)
}

fn mount(session: Session, path: &str) -> (WidgetTester, Navigation) {
	mount_at_width(session, path, 390.0)
}

fn mount_at_width(session: Session, path: &str, width: f32) -> (WidgetTester, Navigation) {
	let route = Route::parse(path).unwrap();
	assert_eq!(route.href().as_str(), path);
	mount_navigation_at_width(session, Navigation::new(route), width)
}

fn mount_navigation(session: Session, navigation: Navigation) -> (WidgetTester, Navigation) {
	mount_navigation_at_width(session, navigation, 390.0)
}

fn mount_navigation_at_width(
	session: Session,
	navigation: Navigation,
	width: f32,
) -> (WidgetTester, Navigation) {
	let render = navigation.clone();
	let owner = Owner::new();
	let state = owner.with(ScreenState::new);
	let tester = WidgetTester::new(
		move || {
			owner.with(|| {
				state.provide();
				session::install(Ok(session.clone()));
				state.build(|| crate::navigation::render(&render))
			})
		},
		width,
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
		let finder = if label == "Accounts" {
			Finder::aria_role(Role::Heading, label)
		} else {
			Finder::text(label)
		};
		while tester.query(&finder).unwrap().is_none() {
			sleep(Duration::from_millis(5)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{label} not rendered\n{}", tester.describe()));
}

#[tokio::test]
async fn bank_entry_reviews_and_records_the_selected_register_identity() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), CHOOSER);
			press(&mut tester, "Choose a bank transaction");
			assert_eq!(navigation.current().href().as_str(), BANK);
			reply(
				fixture.expect("account/list", entity_arg()).await,
				200,
				json!([{"entityId":"book", "id":"bank", "name":"Checking", "kind":"checking",
					"currencyCode":"GBP", "balanceSource":"transactions", "balanceMinor":1200, "onBudget":true}]),
			).await;
			// One bank account: its transactions come straight away.
			reply(
				fixture.ledger("listBankTransactions", json!({"entityId":"book", "accountId":"bank", "cursor":null})).await,
				200,
				json!({"items":[{"transaction":{"id":"bank-row", "accountId":"bank", "revision":2, "date":DATE,
					"amountMinor":-1250, "description":"Statement text"}, "accountName":"Checking",
					"accountCurrencyCode":"GBP", "payeeName":"Synthetic merchant", "lines":[]},
					{"transaction":{"id":"booked-row", "accountId":"bank", "revision":1, "date":"2026-11-20T00:00:00.000Z",
					"amountMinor":4000, "description":"Paid in"}, "accountName":"Checking",
					"accountCurrencyCode":"GBP", "payeeName":"Client payment", "lines":[],
					"bookedJournalId":"saved"},
					{"transaction":{"id":"likely-row", "accountId":"bank", "revision":1, "date":"2026-11-25T00:00:00.000Z",
					"amountMinor":-999, "description":"Card"}, "accountName":"Checking",
					"accountCurrencyCode":"GBP", "payeeName":"Hale Paper", "lines":[],
					"suggestedJournalId":"hand", "suggestedJournalReference":"HALE-22"}]}),
			).await;
			let bank_date = "2 Dec 2026";
			let row = "Synthetic merchant";
			shown(&mut tester, row).await;
			// Waiting lines first, booked ones after, each tagged; money out
			// carries a minus, money in a plus.
			tester
				.get_by_text("1 line to book, 1 probably booked by hand, 1 already in the books")
				.unwrap();
			tester.get_by_text("Waiting to book").unwrap();
			// A line that matches an entry booked by hand sits apart and
			// names that entry, so nobody books it twice without looking.
			tester.get_by_text("Probably booked by hand").unwrap();
			tester.get_by_text("≈ HALE-22").unwrap();
			let likely = tester.get(&Finder::aria_role(Role::Button, "Hale Paper")).unwrap().frame;
			tester.get_by_text("Already in the books").unwrap();
			tester.get_by_text("✓ Booked").unwrap();
			tester.get_by_text("−£12.50").unwrap();
			tester.get_by_text("+£40.00").unwrap();
			let waiting = tester.get(&Finder::aria_role(Role::Button, row)).unwrap().frame;
			let booked = tester.get(&Finder::aria_role(Role::Button, "Client payment")).unwrap().frame;
			assert!(waiting.y < likely.y && likely.y < booked.y, "waiting lines lead");
			tester.get_by_text(bank_date).unwrap();
			press(&mut tester, row);
			let lookup = json!({"entityId":"book", "accountId":"bank", "transactionId":"bank-row", "revision":2, "categoryId":null});
			reply(fixture.ledger("bankJournal", lookup.clone()).await, 200, Value::Null).await;
			reply(
				fixture.ledger("listAccounts", json!({"entityId":"book", "includeArchived":false})).await,
				200,
				json!([
					{"entityId":"book", "id":"supplies", "code":"500", "name":"Supplies", "type":"expense"},
					{"entityId":"book", "id":"vat", "code":"300", "name":"VAT", "type":"liability", "systemRole":"vatControl"}
				]),
			).await;
			shown(&mut tester, "How should this appear in Books?").await;
			tester.get_by_text("Synthetic merchant").unwrap();
			tester.get_by_text("Checking").unwrap();
			tester.get_by_text(bank_date).unwrap();
			assert!(tester.find(&button("Record in Books")).is_err());
			press(&mut tester, "Expense · Supplies");
			let mut record = lookup.clone();
			record["categoryId"] = json!("supplies");
			press(&mut tester, "Record in Books");
			reply(fixture.ledger("bankJournal", record).await, 200, journal("posted", "transaction", DATE, "")).await;
			shown(&mut tester, "Book entry recorded.").await;
			press(&mut tester, "Back to New entry");
			press(&mut tester, row);
			reply(fixture.ledger("bankJournal", lookup).await, 200, journal("posted", "transaction", DATE, "")).await;
			shown(&mut tester, "This transaction already has a book entry.").await;
			fixture.quiet().await;
			press(&mut tester, "View existing book entry");
			assert_eq!(navigation.current().href().as_str(), DETAIL);
		})
		.await;
}

async fn fill(tester: &mut WidgetTester, fixture: &Fixture) {
	fixture.settings().await;
	fixture.chart().await;
	shown(tester, "Accounts").await;
	let today = entity_today("Europe/London").unwrap();
	select_date(tester, today, day(2026, 12, 2));
	enter(tester, "Reference", "  J1 ");
	enter(tester, "Note", " First payment ");
	fill_accounts(tester).await;
}

async fn fill_accounts(tester: &mut WidgetTester) {
	press(tester, "Account for line 1");
	assert!(
		tester
			.find(&Finder::aria_role(Role::Radio, "300 VAT"))
			.is_err()
	);
	assert!(
		tester
			.find(&Finder::aria_role(Role::Radio, "400 Old"))
			.is_err()
	);
	tester
		.tap(&Finder::aria_role(Role::Radio, "100 Cash"))
		.unwrap();
	press(tester, "Account for line 2");
	tester
		.tap(&Finder::aria_role(Role::Radio, "200 Sales"))
		.unwrap();
	amount(tester, "Debit for line 1 (GBP)", "123.45");
	amount(tester, "Credit for line 2 (GBP)", "123.45");
	shown(tester, "Balanced").await;
}

/// Types `value` into the figure labelled `label` on the app keypad, as a
/// phone does, and puts the keypad away.
fn amount(tester: &mut WidgetTester, label: &str, value: &str) {
	tester
		.tap(&Finder::aria_role(Role::TextBox, label))
		.unwrap();
	for key in value.chars() {
		match key {
			'.' => press(tester, "Decimal point"),
			digit => press(tester, &digit.to_string()),
		}
	}
	press(tester, "Done");
}

/// What the keypad figure labelled `label` reads out as its value.
fn figure(tester: &WidgetTester, label: &str) -> Option<String> {
	tester
		.find(&Finder::aria_role(Role::TextBox, label))
		.unwrap()
		.props
		.aria()
		.description
		.clone()
}

/// Checks the editor sheet at phone sizes: the back action and title stay
/// in its header, the body scrolls between the header and a footer pinned
/// to the sheet's bottom edge, and every target is laid out inside the
/// sheet, the footer's in view without scrolling.
fn assert_scroll_targets(
	tester: &mut WidgetTester,
	title: &str,
	back: &str,
	targets: &[(Option<Role>, &str)],
	overflow: bool,
) {
	// WidgetTester does not emulate native scroll offsets. Check where the host
	// can scroll at mobile sizes, then restore the tall viewport for interaction.
	for height in [844.0, 400.0] {
		tester.resize(390.0, height).unwrap();
		assert!(tester.find(&button(back)).unwrap().frame.height >= 44.0);
		tester
			.find(&Finder::aria_role(Role::Heading, title))
			.unwrap();
		let surface = tester.surface();
		let mut pending: Vec<_> = surface.root().into_iter().collect();
		let mut panel = None;
		while let Some(id) = pending.pop() {
			if surface.props(id).test_id() == Some("journal-editor-panel") {
				panel = Some(id);
				break;
			}
			pending.extend(surface.children(id).iter().copied());
		}
		let panel = panel.expect("the journal editor sheet");
		let panel_frame = surface.frame(panel).unwrap();
		assert!(panel_frame.width <= 390.0 && panel_frame.height <= height);
		// The panel's drawn edge sits under its content and is not part of
		// its layout.
		let children: Vec<_> = surface
			.children(panel)
			.iter()
			.copied()
			.filter(|&id| surface.props(id).test_id() != Some("sheet-edge"))
			.collect();
		let header = surface.frame(children[0]).unwrap();
		let viewport = *children
			.iter()
			.find(|&&id| surface.kind(id) == NativeKind::ScrollView)
			.expect("a scrolling body");
		let viewport_frame = surface.frame(viewport).unwrap();
		assert_eq!(viewport_frame.y, header.height);
		let footer = children
			.iter()
			.copied()
			.find(|&id| surface.props(id).test_id() == Some("sheet-footer"));
		let footer_frame = footer.map(|footer| surface.frame(footer).unwrap());
		let bottom = footer_frame.map_or(panel_frame.height, |frame| frame.y);
		assert!((viewport_frame.y + viewport_frame.height - bottom).abs() < 0.5);
		if let Some(frame) = footer_frame {
			assert!((frame.y + frame.height - panel_frame.height).abs() < 0.5);
		}
		let [content] = surface.children(viewport) else {
			panic!("expected one scrollable journal content column");
		};
		let content_frame = surface.frame(*content).unwrap();

		// Positions are measured from the scroll view's content for the body,
		// and from the sheet's top for the footer.
		let mut pending = vec![(*content, 0.0, 0.0, true)];
		pending.extend(footer.map(|footer| (footer, 0.0, 0.0, false)));
		let mut found = vec![false; targets.len()];
		let mut below_viewport = false;
		while let Some((id, parent_x, parent_y, in_body)) = pending.pop() {
			let kind = surface.kind(id);
			assert_ne!(kind, NativeKind::ScrollView);
			let frame = surface.frame(id).unwrap();
			let x = parent_x + frame.x;
			let y = parent_y + frame.y;
			let props = surface.props(id);
			for (index, &(role, label)) in targets.iter().enumerate() {
				let matched = match role {
					Some(role) => {
						props.aria().effective_role(kind) == Some(role)
							&& props.accessible_name() == Some(label)
					}
					None => props.text.as_deref() == Some(label),
				};
				if !matched {
					continue;
				}
				assert!(!found[index], "duplicate target {label}");
				assert!(
					x >= 0.0 && frame.width > 0.0 && x + frame.width <= panel_frame.width + 0.5,
					"{label}: {frame:?}"
				);
				if in_body {
					assert!(
						frame.height > 0.0 && frame.height <= viewport_frame.height,
						"{label}: {frame:?}"
					);
					assert!(
						y >= 0.0 && y + frame.height <= content_frame.height + 0.5,
						"{label}: {frame:?}"
					);
					below_viewport |= index == targets.len() - 1 && y >= viewport_frame.height;
				} else {
					assert!(
						y >= bottom - 0.5 && y + frame.height <= panel_frame.height + 0.5,
						"{label} is not in view in the footer: {frame:?}"
					);
				}
				found[index] = true;
			}
			pending.extend(
				surface
					.children(id)
					.iter()
					.map(|&child| (child, x, y, in_body)),
			);
		}

		for (found, (_, label)) in found.into_iter().zip(targets) {
			assert!(found, "{label} is missing at height {height}");
		}

		if overflow {
			assert!(below_viewport, "expected a target below height {height}");
		}
	}

	tester.resize(390.0, TALL_VIEWPORT).unwrap();
}

#[tokio::test]
async fn new_journal_keeps_long_forms_and_post_review_in_the_scroll_viewport() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			let mut chart = accounts();
			chart
				.as_array_mut()
				.unwrap()
				.extend((101..=110).map(|code| {
					json!({
						"entityId":"book", "id":code.to_string(), "code":code.to_string(),
						"name":format!("Bank {code}"), "type":"asset",
					})
				}));
			fixture.settings().await;
			fixture.chart_with(chart).await;
			shown(&mut tester, "Accounts").await;
			let today = entity_today("Europe/London").unwrap();
			select_date(&mut tester, today, day(2026, 12, 1));
			enter(&mut tester, "Reference", "J1");
			press(&mut tester, "Account for line 1");
			tester
				.tap(&Finder::aria_role(Role::Radio, "100 Cash"))
				.unwrap();
			amount(&mut tester, "Debit for line 1 (GBP)", "3.75");
			press(&mut tester, "Account for line 2");
			assert_scroll_targets(
				&mut tester,
				"Write an entry",
				"Back to New entry",
				&[
					(Some(Role::Radio), "100 Cash"),
					(Some(Role::Button), "Add line"),
					(Some(Role::Button), "Save draft"),
					(Some(Role::Button), "Post entry"),
					(Some(Role::Radio), "200 Sales"),
				],
				true,
			);

			tester
				.tap(&Finder::aria_role(Role::Radio, "200 Sales"))
				.unwrap();
			amount(&mut tester, "Credit for line 2 (GBP)", "5.00");
			press(&mut tester, "Add line");
			press(&mut tester, "Account for line 3");
			tester
				.tap(&Finder::aria_role(Role::Radio, "100 Cash"))
				.unwrap();
			amount(&mut tester, "Debit for line 3 (GBP)", "1.25");
			shown(&mut tester, "Balanced").await;
			assert_scroll_targets(
				&mut tester,
				"Write an entry",
				"Back to New entry",
				&[
					(Some(Role::Button), "Save draft"),
					(Some(Role::Button), "Post entry"),
					(Some(Role::Heading), "Line 3"),
				],
				true,
			);
			assert_ne!(
				tester.find(&button("Save draft")).unwrap().props.enabled,
				Some(false)
			);
			press(&mut tester, "Post entry");
			tester.get_by_text("1 Dec 2026").unwrap();
			tester.get_by_text("3 lines").unwrap();
			assert_scroll_targets(
				&mut tester,
				"Write an entry",
				"Back to New entry",
				&[
					(Some(Role::Heading), "Post this journal?"),
					(Some(Role::Button), "Confirm post"),
					(Some(Role::Button), "Cancel"),
				],
				false,
			);
			assert!(tester.find(&button("Save draft")).is_err());
			press(&mut tester, "Cancel");
			tester.get_by_text("Balanced").unwrap();
			assert!(tester.find(&button("Confirm post")).is_err());
			assert_eq!(
				tester
					.find(&Finder::label("Reference"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("J1")
			);
			assert_eq!(
				figure(&tester, "Debit for line 3 (GBP)").as_deref(),
				Some("£1.25")
			);
			assert_eq!(navigation.current().href().as_str(), NEW);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn clean_direct_entry_returns_through_the_chooser_from_the_compact_header() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			let today = entity_today("Europe/London").unwrap();
			open_calendar(&mut tester, today);
			press(&mut tester, "Back to New entry");
			assert_eq!(navigation.current().href().as_str(), NEW);
			assert!(tester.find(&button("Next month")).is_err());
			tester.resize(390.0, 400.0).unwrap();
			press(&mut tester, "Back to New entry");
			assert_eq!(navigation.current().href().as_str(), CHOOSER);
			assert!(!navigation.can_go_back());
			tester.resize(390.0, 844.0).unwrap();
			tester.find(&button("Choose a bank transaction")).unwrap();
			tester.find(&button("Enter manually")).unwrap();
			press(&mut tester, "Back to Entries");
			assert_eq!(navigation.current().href().as_str(), LIST);
			assert!(!navigation.can_go_back());
			fixture.lookup(json!([])).await;
			shown(&mut tester, "No book entries yet.").await;
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn dirty_exit_closes_the_picker_and_preserves_edits_until_discarded() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let journal_list = Route::parse(LIST).unwrap();
			let chooser = Route::parse(CHOOSER).unwrap();
			let navigation = Navigation::new(Route::Home);
			navigation.navigate(journal_list.clone());
			navigation.navigate(chooser.clone());
			navigation.navigate(Route::parse(NEW).unwrap());
			let (mut tester, navigation) = mount_navigation(fixture.session.clone(), navigation);
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			enter(&mut tester, "Reference", "Keep this reference");
			let today = entity_today("Europe/London").unwrap();
			open_calendar(&mut tester, today);
			press(&mut tester, "Next month");
			assert!(handle_system_back());
			tester.pump();
			tester
				.find(&button(&format!("Date {}", today.format("%-d %b %Y"))))
				.unwrap();
			assert!(tester.find(&button("Next month")).is_err());
			assert!(tester.get_by_text("Discard unsaved changes?").is_err());
			assert_eq!(navigation.current().href().as_str(), NEW);
			press(&mut tester, "Account for line 1");
			let account = Finder::aria_role(Role::Radio, "100 Cash");
			tester.find(&account).unwrap();
			assert!(handle_system_back());
			tester.pump();
			assert!(tester.find(&account).is_err());
			assert_eq!(navigation.current().href().as_str(), NEW);

			tester.resize(390.0, 400.0).unwrap();
			assert!(handle_system_back());
			tester.pump();
			tester.get_by_text("Discard unsaved changes?").unwrap();
			assert!(handle_system_back());
			tester.pump();
			assert!(tester.get_by_text("Discard unsaved changes?").is_err());

			press(&mut tester, "Back to New entry");
			press(&mut tester, "Keep editing");
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			let reference = tester.find(&Finder::label("Reference")).unwrap();
			assert_eq!(
				reference.props.value.as_deref(),
				Some("Keep this reference")
			);
			assert_eq!(navigation.previous(), Some(chooser.clone()));
			fixture.quiet().await;

			press(&mut tester, "Back to New entry");
			press(&mut tester, "Discard changes");
			assert_eq!(navigation.current(), chooser);
			assert_eq!(navigation.previous(), Some(journal_list.clone()));
			assert!(!handle_system_back());
			press(&mut tester, "Back to Entries");
			assert_eq!(navigation.current(), journal_list);
			assert_eq!(navigation.previous(), Some(Route::Home));
			assert!(!handle_system_back());
			fixture.lookup(json!([])).await;
			shown(&mut tester, "No book entries yet.").await;
			fixture.quiet().await;
		})
		.await;
}

#[test]
fn closing_an_edit_returns_to_its_journal_detail() {
	let detail = Route::JournalDetail(JournalDetail {
		entity_id: "book".into(),
		journal_id: "saved".into(),
	});
	let edit = Route::parse(EDIT).unwrap();
	let navigation = Navigation::new(Journals {
		entity_id: "book".into(),
	});
	let list = navigation.current();
	navigation.navigate(detail.clone());
	navigation.navigate(edit.clone());
	leave_editor(&navigation, "book", Some("saved"));
	assert_eq!(navigation.current(), detail);
	assert_eq!(navigation.previous(), Some(list));

	let direct = Navigation::new(edit);
	leave_editor(&direct, "book", Some("saved"));
	assert_eq!(direct.current(), detail);
	assert!(!direct.can_go_back());
}

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
	NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn open_calendar(tester: &mut WidgetTester, date: NaiveDate) {
	press(tester, &format!("Date {}", date.format("%-d %b %Y")));
}

#[tokio::test]
async fn books_name_bank_money_not_booked_yet_on_the_holds_figure() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), "/budgets/book/books");
			let today = crate::services::entity_today("Europe/London").unwrap();
			reply(fixture.expect("entity/get", entity_arg()).await, 200, entity()).await;
			reply(fixture.ledger("listAccounts", json!({"entityId":"book", "includeArchived":true})).await, 200, accounts()).await;
			reply(
				fixture.ledger("trialBalance", json!({"entityId":"book", "asOf":wire_date(today)})).await,
				200,
				json!({
					"entityId":"book", "currencyCode":"GBP", "asOf": wire_date(today),
					"totalDebitMinor":1189500, "totalCreditMinor":1189500, "rows":[
						{"ledgerAccountId":"cash", "accountCode":"100", "accountName":"Cash", "accountType":"asset", "debitMinor":1189500, "creditMinor":0, "netMinor":1189500},
						{"ledgerAccountId":"sales", "accountCode":"200", "accountName":"Sales", "accountType":"income", "debitMinor":0, "creditMinor":1189500, "netMinor":-1189500},
					]
				}),
			)
			.await;
			shown(&mut tester, "Totals").await;
reply(fixture.ledger("getLockDate",entity_arg()).await,200,Value::Null).await;
			fixture.quiet().await;
			// The wide shell's sidebar lists the bank accounts; Books reads
			// that list instead of asking for it again.
			crate::test_api::resize(&mut tester, 1440.0, 1100.0);
			reply(
				fixture.expect("account/list", entity_arg()).await,
				200,
				json!([{"entityId":"book", "id":"bank", "name":"Starling business", "kind":"checking",
					"currencyCode":"GBP", "balanceSource":"transactions", "balanceMinor":1273000,
					"onBudget":true, "ledgerAccountId":"cash"}]),
			)
			.await;
			shown(&mut tester, "£835.00 to book").await;
			tester
				.find(&Finder::label("Holds £11,895.00. Plus £835.00 at the bank, not booked yet"))
				.unwrap();
			fixture.quiet().await;
			press(&mut tester, "£835.00 to book");
			assert_eq!(navigation.current().href().as_str(), BANK);
		})
		.await;
}

#[tokio::test]
async fn add_entry_cards_say_what_is_waiting_for_each_source() {
	crate::routes::budgets::entity_id::books::journals::new::index::READS_COUNTS.set(true);
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			fixture
				.session
				.remember_entities([serde_json::from_value(entity()).unwrap()]);
			let (mut tester, navigation) = mount_at_width(fixture.session.clone(), CHOOSER, 1440.0);
			crate::test_api::resize(&mut tester, 1440.0, 1100.0);
			let today = crate::services::entity_today("Europe/London").unwrap();
			reply(
				fixture.expect("account/list", entity_arg()).await,
				200,
				json!([{"entityId":"book", "id":"bank", "name":"Starling business", "kind":"checking",
					"currencyCode":"GBP", "balanceSource":"transactions", "balanceMinor":1273000,
					"onBudget":true, "ledgerAccountId":"cash"}]),
			)
			.await;
			reply(
				fixture.ledger("trialBalance", json!({"entityId":"book", "asOf":wire_date(today)})).await,
				200,
				json!({
					"entityId":"book", "currencyCode":"GBP", "asOf": wire_date(today),
					"totalDebitMinor":1189500, "totalCreditMinor":1189500, "rows":[
						{"ledgerAccountId":"cash", "accountCode":"100", "accountName":"Cash", "accountType":"asset", "debitMinor":1189500, "creditMinor":0, "netMinor":1189500},
						{"ledgerAccountId":"sales", "accountCode":"200", "accountName":"Sales", "accountType":"income", "debitMinor":0, "creditMinor":1189500, "netMinor":-1189500},
					]
				}),
			)
			.await;
			fixture.lookup(json!([journal("draft", "manual", DATE, "INV-7")])).await;
			shown(&mut tester, "£835.00").await;
			tester.find(&Finder::text("at the bank, not booked yet")).unwrap();
			tester.find(&Finder::text("draft to finish")).unwrap();
			tester.find(&Finder::text("Drafts to finish")).unwrap();
			fixture.quiet().await;
			press(&mut tester, "Choose a bank transaction");
			assert_eq!(navigation.current().href().as_str(), BANK);
		})
		.await;
	crate::routes::budgets::entity_id::books::journals::new::index::READS_COUNTS.set(false);
}

#[tokio::test]
async fn books_loads_entity_today_and_fetches_only_when_calendar_date_changes() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let path = "/budgets/book/books";
			let (mut tester, navigation) = mount(fixture.session.clone(), path);
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			let now = chrono::Utc::now();
			let (zone, offset) = if now.time() >= chrono::NaiveTime::from_hms_opt(10, 0, 0).unwrap() {
				("Pacific/Kiritimati", 14)
			} else {
				("Pacific/Honolulu", -10)
			};
			let today = (now + chrono::TimeDelta::hours(offset)).date_naive();
			assert_ne!(today, now.date_naive());
			let mut entity = entity();
			entity["timeZone"] = json!(zone);
			reply(fixture.expect("entity/get", entity_arg()).await, 200, entity).await;
			let mut chart = accounts();
			chart.as_array_mut().unwrap().extend((101..=108).map(|code| {
				json!({"entityId":"book", "id":code.to_string(), "code":code.to_string(), "name":format!("Bank {code}"), "type":"asset"})
			}));
			reply(fixture.ledger("listAccounts", json!({"entityId":"book", "includeArchived":true})).await, 200, chart).await;
			let trial = |date: NaiveDate, total: i64| json!({
				"entityId":"book", "currencyCode":"GBP", "asOf": wire_date(date),
				"totalDebitMinor":total, "totalCreditMinor":total, "rows":[
					{"ledgerAccountId":"cash", "accountCode":"100", "accountName":"Cash", "accountType":"asset", "debitMinor":total, "creditMinor":0, "netMinor":total},
					{"ledgerAccountId":"sales", "accountCode":"200", "accountName":"Sales", "accountType":"income", "debitMinor":0, "creditMinor":total, "netMinor":-total},
				]
			});
			let args = |date| json!({"entityId":"book", "asOf":wire_date(date)});
			reply(fixture.ledger("trialBalance", args(today)).await, 200, trial(today, 12345)).await;
			shown(&mut tester, "Totals").await;
reply(fixture.ledger("getLockDate",entity_arg()).await,200,Value::Null).await;
			assert_eq!(tester.find_all(&Finder::text("£123.45")).len(), 7);
			assert!(tester.find(&Finder::label("Trial balance date")).is_err());
			let label = |date: NaiveDate| format!("As of {}", date.format("%-d %b %Y"));
			let current = label(today);

			press(&mut tester, &current);
			press(&mut tester, "Previous month");
			assert!(handle_system_back());
			tester.pump();
			assert_eq!(navigation.current().href().as_str(), path);
			assert!(tester.find(&button("Previous month")).is_err());
			assert!(!handle_system_back());
			press(&mut tester, &current);
			press(&mut tester, "Previous month");
			press(&mut tester, "Cancel");
			press(&mut tester, &current);
			press(&mut tester, &format!("Use {}", today.format("%-d %b %Y")));
			assert_eq!(tester.find_all(&Finder::text("£123.45")).len(), 7);
			fixture.quiet().await;

			let previous = today.pred_opt().unwrap();
			press(&mut tester, &current);
			if today.month() != previous.month() {
				press(&mut tester, "Previous month");
			}
			press(&mut tester, &previous.format("%A, %-d %B %Y").to_string());
			press(&mut tester, &format!("Use {}", previous.format("%-d %b %Y")));
			shown(&mut tester, "Loading trial balance…").await;
			assert_eq!(tester.find_all(&Finder::text("£123.45")).len(), 7);
			reply(fixture.ledger("trialBalance", args(previous)).await, 200, trial(previous, 10000)).await;
			timeout(WAIT, async { while tester.find_all(&Finder::text("£100.00")).len() != 7 { sleep(Duration::from_millis(5)).await; tester.pump(); } }).await.unwrap();
			tester.find(&button(&label(previous))).unwrap();
			// Books tabs sit cleanly under the Books heading on phones instead of
			// stacking a second bar over the bottom tabs.
			for height in [844.0, 400.0] {
				tester.resize(390.0, height).unwrap();
				let chip = tester.find(&button("Overview")).unwrap().frame;
				assert!(chip.height >= 44.0, "{chip:?}");
				assert!(chip.y >= 0.0 && chip.y + chip.height <= height, "{chip:?}");
			}
			fixture.quiet().await;
			// The guard widens the window, where the shell's sidebar loads its
			// own accounts; nothing after it checks for quiet.
			crate::test_api::guard(&mut tester, "Books");
			crate::test_api::assert_accessible(&tester, "Books");
			crate::test_api::resize(&mut tester, 390.0, TALL_VIEWPORT);
			tester.resize(390.0, 400.0).unwrap();
			press(&mut tester, "Back to More");
			assert_eq!(navigation.current().href().as_str(), "/budgets/book/more");
			assert!(!navigation.can_go_back());
		})
		.await;
}

#[tokio::test]
async fn personal_books_deep_link_does_not_request_a_trial_balance() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone(), "/budgets/book/books");
			let mut personal = entity();
			personal["kind"] = json!("individual");
			personal["accountingMode"] = json!("envelope");
			reply(
				fixture.expect("entity/get", entity_arg()).await,
				200,
				personal,
			)
			.await;
			shown(&mut tester, "Books are unavailable for this budget.").await;
			assert!(tester.find(&button("Entries")).is_err());
			fixture.quiet().await;
		})
		.await;
}

fn select_date(tester: &mut WidgetTester, from: NaiveDate, to: NaiveDate) {
	open_calendar(tester, from);
	let months = (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32;
	for _ in 0..months.abs() {
		press(
			tester,
			if months > 0 {
				"Next month"
			} else {
				"Previous month"
			},
		);
	}
	press(tester, &to.format("%A, %-d %B %Y").to_string());
	press(tester, &format!("Use {}", to.format("%-d %b %Y")));
}

#[test]
fn entity_date_uses_local_midnight_and_summer_offset() {
	for (utc, zone, expected) in [
		(
			"2027-12-31T09:59:59Z",
			"Pacific/Kiritimati",
			day(2027, 12, 31),
		),
		(
			"2027-12-31T10:00:00Z",
			"Pacific/Kiritimati",
			day(2028, 1, 1),
		),
		("2028-02-29T04:59:59Z", "America/New_York", day(2028, 2, 28)),
		("2028-02-29T05:00:00Z", "America/New_York", day(2028, 2, 29)),
		("2028-07-31T23:00:00Z", "Europe/London", day(2028, 8, 1)),
	] {
		let now = chrono::DateTime::parse_from_rfc3339(utc).unwrap();
		assert_eq!(
			crate::services::entity_date_at(now.timestamp_millis(), zone),
			Some(expected)
		);
	}
}

#[tokio::test]
async fn date_picker_taps_across_new_year_and_saves_leap_day_without_optional_fields() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount_at_width(fixture.session.clone(), NEW, 320.0);
			let zone = "Pacific/Honolulu";
			fixture.settings_in_zone(zone).await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			for optional in ["Reference", "Note"] {
				let field = tester.find(&Finder::label(optional)).unwrap();
				assert_eq!(field.props.value.as_deref().unwrap_or_default(), "");
			}
			assert!(tester.find(&Finder::label("Journal date")).is_err());
			let today = entity_today(zone).unwrap();
			let december = day(2027, 12, 31);
			select_date(&mut tester, today, december);

			open_calendar(&mut tester, december);
			press(&mut tester, "Next month");
			shown(&mut tester, "January 2028").await;
			press(&mut tester, "Saturday, 1 January 2028");
			press(&mut tester, "Cancel");
			shown(&mut tester, "31 Dec 2027").await;

			open_calendar(&mut tester, december);
			press(&mut tester, "Next month");
			press(&mut tester, "Next month");
			shown(&mut tester, "February 2028").await;
			let sunday = tester
				.find(&button("Sunday, 27 February 2028"))
				.unwrap()
				.frame;
			assert!(
				sunday.width >= 44.0 && sunday.height >= 44.0 && sunday.x + sunday.width <= 320.0,
				"{sunday:?}\n{}",
				tester.describe()
			);
			press(&mut tester, "Tuesday, 29 February 2028");
			press(&mut tester, "Use 29 Feb 2028");
			shown(&mut tester, "29 Feb 2028").await;
			fill_accounts(&mut tester).await;
			press(&mut tester, "Save draft");
			let date = "2028-02-29T00:00:00.000Z";
			let mut request = header(
				None,
				"manual",
				date,
				"",
				json!([input("cash", 12345, 0), input("sales", 0, 12345),]),
			);
			request["narration"] = Value::Null;
			let mut saved = journal("draft", "manual", date, "");
			saved["narration"] = Value::Null;
			reply(
				fixture.ledger("saveDraftJournal", request).await,
				200,
				saved,
			)
			.await;
			shown(&mut tester, "Loading book entry…").await;
			assert_eq!(navigation.current().href().as_str(), DETAIL);
		})
		.await;
}

#[tokio::test]
async fn post_confirmation_and_retry_use_the_persisted_draft_once() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			fill(&mut tester, &fixture).await;

			select_date(&mut tester, day(2026, 12, 2), day(2026, 11, 30));
			shown(
				&mut tester,
				"The period is locked through 30 Nov 2026. Choose a later date.",
			)
			.await;
			select_date(&mut tester, day(2026, 11, 30), day(2026, 12, 2));
			press(&mut tester, "Add line");
			shown(&mut tester, "Line 3 · Choose an account.").await;
			press(&mut tester, "Remove line 3");
			// The keypad stops at the currency's precision.
			amount(&mut tester, "Credit for line 2 (GBP)", "123.456");
			assert_eq!(
				figure(&tester, "Credit for line 2 (GBP)").as_deref(),
				Some("£123.45")
			);
			amount(&mut tester, "Credit for line 2 (GBP)", "0");
			shown(
				&mut tester,
				"Line 2 · Enter a positive amount within the currency’s precision and allowed range.",
			)
			.await;
			amount(&mut tester, "Credit for line 2 (GBP)", "123.44");
			shown(&mut tester, "Debits and credits must balance in GBP.").await;
			shown(&mut tester, "Debits are £0.01 more than credits").await;
			fixture.quiet().await;

			amount(&mut tester, "Credit for line 2 (GBP)", "123.45");
			press(&mut tester, "Post entry");
			shown(&mut tester, "Post this journal?").await;
			fixture.quiet().await;
			press(&mut tester, "Cancel");
			shown(&mut tester, "Balanced").await;
			press(&mut tester, "Post entry");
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
					.ledger("postReviewedJournal", post_args("J1", lines.clone()))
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

			press(&mut tester, "Post entry");
			press(&mut tester, "Confirm post");
			reply(
				fixture
					.ledger(
						"postReviewedJournal",
						post_args(
							"J1",
							json!([
								loaded_input("cash", 12345, 0),
								loaded_input("sales", 0, 12345)
							]),
						),
					)
					.await,
				200,
				journal("posted", "manual", DATE, "J1"),
			)
			.await;

			shown(&mut tester, "Loading book entry…").await;
			fixture
				.detail(
					journal("posted", "manual", DATE, "J1"),
					json!([stored(&lines[0], 0), stored(&lines[1], 1)]),
				)
				.await;
			shown(&mut tester, "2 Dec 2026").await;
			assert_eq!(navigation.current().href().as_str(), DETAIL);
			assert!(tester.find(&button("Edit entry")).is_err());
			assert!(tester.find(&button("Retry")).is_err());
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn journal_detail_offers_retry_after_a_load_error() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone(), DETAIL);
			reply(
				fixture
					.ledger(
						"listJournals",
						json!({"entityId":"book", "limit":100, "cursor":null}),
					)
					.await,
				500,
				json!({}),
			)
			.await;
			shown(&mut tester, "Could not load book entry.").await;
			tester.find(&button("Retry")).unwrap();
			press(&mut tester, "Retry");
			fixture
				.detail(journal("posted", "manual", DATE, "J1"), json!([]))
				.await;
			shown(&mut tester, "2 Dec 2026").await;
			assert!(tester.find(&button("Retry")).is_err());
		})
		.await;
}

#[tokio::test]
async fn journal_detail_offers_retry_after_receipts_fail() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone(), DETAIL);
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
			fixture.lines(json!([])).await;
			reply(
				fixture
					.expect(
						"receipt/listForJournal",
						json!({"entityId":"book", "journalId":"saved"}),
					)
					.await,
				500,
				json!({}),
			)
			.await;
			shown(&mut tester, "Could not load receipts.").await;
			press(&mut tester, "Retry");
			fixture
				.detail(journal("posted", "manual", DATE, "J1"), json!([]))
				.await;
			shown(&mut tester, "2 Dec 2026").await;
			assert!(tester.find(&button("Retry")).is_err());
		})
		.await;
}

#[tokio::test]
async fn a_stale_post_requires_refresh_and_a_fresh_confirmation() {
	LocalSet::new()
		.run_until(async {
			for path in [EDIT, NEW] {
				let fixture = Fixture::new().await;
				let (mut tester, navigation) = mount(fixture.session.clone(), path);
				let lines = if path == EDIT {
					let lines = json!([
						loaded_input("cash", 12345, 0),
						loaded_input("sales", 0, 12345)
					]);
					fixture.settings().await;
					fixture
						.lookup(json!([journal("draft", "manual", DATE, "J1")]))
						.await;
					fixture
						.lines(json!([stored(&lines[0], 0), stored(&lines[1], 1)]))
						.await;
					fixture.chart().await;
					lines
				} else {
					fill(&mut tester, &fixture).await;
					json!([input("cash", 12345, 0), input("sales", 0, 12345)])
				};
				shown(&mut tester, "Balanced").await;
				press(&mut tester, "Post entry");
				press(&mut tester, "Confirm post");
				if path == NEW {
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
				}
				reply(
					fixture
						.ledger("postReviewedJournal", post_args("J1", lines))
						.await,
					400,
					json!({"className":"JournalDraftChangedException","data":{"message":"Draft changed"}}),
				)
				.await;
				shown(&mut tester, DRAFT_CHANGED).await;
				for label in ["Post entry", "Confirm post", "Save draft"] {
					assert!(tester.find(&button(label)).is_err());
				}
				fixture.quiet().await;

				let latest = journal("draft", "manual", DATE, "J2");
				let lines = json!([
					loaded_input("cash", 15000, 0),
					loaded_input("sales", 0, 15000)
				]);
				let stored_lines = json!([stored(&lines[0], 0), stored(&lines[1], 1)]);
				press(&mut tester, "View journal");
				assert_eq!(navigation.current().href().as_str(), DETAIL);
				shown(&mut tester, "Loading book entry…").await;
				fixture.detail(latest.clone(), stored_lines.clone()).await;
				shown(&mut tester, "J2").await;
				press(&mut tester, "Edit entry");
				shown(&mut tester, "Loading journal editor…").await;
				fixture.settings().await;
				fixture.lookup(json!([latest])).await;
				fixture.lines(stored_lines.clone()).await;
				fixture.chart().await;
				shown(&mut tester, "Balanced").await;
				fixture.quiet().await;
				press(&mut tester, "Post entry");
				shown(&mut tester, "Post this journal?").await;
				fixture.quiet().await;
				press(&mut tester, "Confirm post");
				reply(
					fixture
						.ledger("postReviewedJournal", post_args("J2", lines))
						.await,
					200,
					journal("posted", "manual", DATE, "J2"),
				)
				.await;
				shown(&mut tester, "Loading book entry…").await;
				fixture
					.detail(journal("posted", "manual", DATE, "J2"), stored_lines)
					.await;
				shown(&mut tester, "2 Dec 2026").await;
				fixture.quiet().await;
			}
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
				"ledgerAccountId":"cash",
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
			shown(&mut tester, "¥123").await;
			shown(&mut tester, "0.0065").await;
			shown(&mut tester, "market").await;
			shown(&mut tester, "30 Nov 2026").await;
			for side in ["Debit", "Credit"] {
				assert!(
					tester
						.find(&Finder::label(format!("{side} for line 1 (GBP)")))
						.is_err()
				);
			}

			assert!(tester.find(&Finder::label("Reference")).is_ok());
			assert!(tester.find(&Finder::label("Note")).is_ok());
			select_date(&mut tester, day(2026, 12, 2), day(2026, 12, 1));
			shown(
				&mut tester,
				"Line 2 · The journal date must be on or after the stored rate date.",
			)
			.await;
			select_date(&mut tester, day(2026, 12, 1), day(2026, 12, 2));
			amount(&mut tester, "Credit for line 2 (GBP)", "0.79");
			shown(&mut tester, "Debits and credits must balance in GBP.").await;
			amount(&mut tester, "Credit for line 2 (GBP)", "0.80");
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
			press(&mut tester, "Post entry");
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
			assert!(tester.find(&button("Post entry")).is_err());
			fixture.quiet().await;

			press(&mut tester, "Back to New entry");
			assert_eq!(navigation.current().href().as_str(), CHOOSER);
			press(&mut tester, "Back to Entries");
			fixture.lookup(json!([])).await;
			shown(&mut tester, "No book entries yet.").await;
			press(&mut tester, "New entry");
			shown(&mut tester, "New entry").await;
			press(&mut tester, "Enter manually");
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
			press(&mut tester, "Post entry");
			press(&mut tester, "Confirm post");
			drop(
				fixture
					.ledger(
						"postReviewedJournal",
						post_args(
							"J1",
							json!([loaded_input("cash", 1, 0), loaded_input("sales", 0, 1)]),
						),
					)
					.await,
			);
			shown(
				&mut tester,
				"Posting could not be confirmed. Open the journal to check its status.",
			)
			.await;
			assert!(tester.find(&button("Post entry")).is_err());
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
					"This draft is in a period locked through 30 Nov 2026.",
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
			press(&mut tester, "Post entry");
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

#[tokio::test]
async fn typing_on_one_side_clears_the_other_and_the_statement_follows() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _navigation) = mount(fixture.session.clone(), NEW);
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			shown(&mut tester, "No amounts yet").await;

			amount(&mut tester, "Debit for line 1 (GBP)", "5");
			shown(&mut tester, "Debits are £5.00 more than credits").await;
			amount(&mut tester, "Credit for line 1 (GBP)", "7");
			assert_eq!(
				figure(&tester, "Debit for line 1 (GBP)").as_deref(),
				Some("Empty")
			);
			assert_eq!(
				figure(&tester, "Credit for line 1 (GBP)").as_deref(),
				Some("£7")
			);
			shown(&mut tester, "Credits are £7.00 more than debits").await;
			amount(&mut tester, "Debit for line 2 (GBP)", "7");
			assert_eq!(
				figure(&tester, "Credit for line 2 (GBP)").as_deref(),
				Some("Empty")
			);
			shown(&mut tester, "Balanced").await;

			// Balanced is not enough: Post says what still stops it.
			for action in ["Save draft", "Post entry"] {
				let control = tester.find(&button(action)).unwrap();
				assert_eq!(control.props.enabled, Some(false), "{action}");
				assert_eq!(
					control.props.aria().description.as_deref(),
					Some("Line 1 · Choose an account."),
					"{action}"
				);
			}
			tester.get_by_text("Line 1 · Choose an account.").unwrap();
			crate::test_api::assert_accessible(&tester, "the entry editor on a phone");
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_wide_editor_types_columns_finds_accounts_and_saves_lines_in_their_new_order() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			// The wide shell's sidebar lists the budget's accounts once.
			crate::test_api::resize(&mut tester, 1440.0, 1100.0);
			reply(
				fixture.expect("account/list", entity_arg()).await,
				200,
				json!([]),
			)
			.await;
			tester.pump();
			let panel = tester
				.find(&Finder::test_id("journal-editor-panel"))
				.unwrap();
			assert_eq!(panel.frame.width, 720.0);
			assert_eq!(panel.frame.x, 1440.0 - 720.0);

			enter(&mut tester, "Debit for line 1 (GBP)", "12.50");
			enter(&mut tester, "Credit for line 1 (GBP)", "3");
			let debit = tester
				.find(&Finder::label("Debit for line 1 (GBP)"))
				.unwrap();
			assert_eq!(debit.props.value.as_deref().unwrap_or_default(), "");
			enter(&mut tester, "Debit for line 2 (GBP)", "3");
			shown(&mut tester, "Balanced").await;

			press(&mut tester, "Account for line 1");
			enter(&mut tester, "Find an account", "sal");
			tester
				.find(&Finder::aria_role(Role::Radio, "200 Sales"))
				.unwrap();
			assert!(
				tester
					.find(&Finder::aria_role(Role::Radio, "100 Cash"))
					.is_err()
			);
			crate::components::calm_forms::press_enter_in(&mut tester, "Find an account");
			assert!(tester.find(&Finder::label("Find an account")).is_err());
			assert_eq!(
				tester
					.find(&button("Account for line 1"))
					.unwrap()
					.props
					.aria()
					.description
					.as_deref(),
				Some("200 Sales")
			);
			press(&mut tester, "Account for line 2");
			enter(&mut tester, "Find an account", "zzz");
			tester.get_by_text("No account matches “zzz”.").unwrap();
			enter(&mut tester, "Find an account", "10");
			tester
				.tap(&Finder::aria_role(Role::Radio, "100 Cash"))
				.unwrap();
			enter(&mut tester, "Memo for line 1", "Paper");
			crate::test_api::assert_accessible(&tester, "the wide entry editor");

			press(&mut tester, "Move line 2 up");
			// The first line cannot move up: its button is there, dimmed.
			assert_eq!(
				tester.find(&button("Move line 1 up")).unwrap().props.enabled,
				Some(false)
			);
			assert_eq!(
				tester
					.find(&Finder::label("Memo for line 2"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("Paper")
			);
			press(&mut tester, "Save draft");
			let date = crate::services::books::wire_date(entity_today("Europe/London").unwrap());
			let mut sale = input("sales", 0, 300);
			sale["description"] = json!("Paper");
			let mut request = header(
				None,
				"manual",
				&date,
				"",
				json!([input("cash", 300, 0), sale]),
			);
			request["narration"] = Value::Null;
			let mut saved = journal("draft", "manual", &date, "");
			saved["narration"] = Value::Null;
			reply(
				fixture.ledger("saveDraftJournal", request).await,
				200,
				saved,
			)
			.await;
			shown(&mut tester, "Loading book entry…").await;
			assert_eq!(navigation.current().href().as_str(), DETAIL);
		})
		.await;
}

#[tokio::test]
async fn a_new_entry_kept_for_later_comes_back_until_it_is_discarded() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let chooser = Route::parse(CHOOSER).unwrap();
			let navigation = Navigation::new(Route::parse(LIST).unwrap());
			navigation.navigate(chooser.clone());
			navigation.navigate(Route::parse(NEW).unwrap());
			let (mut tester, navigation) = mount_navigation(fixture.session.clone(), navigation);
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			enter(&mut tester, "Reference", "Kept ref");
			amount(&mut tester, "Debit for line 1 (GBP)", "4.20");

			press(&mut tester, "Back to New entry");
			shown(&mut tester, "Discard unsaved changes?").await;
			press(&mut tester, "Keep for later");
			assert_eq!(navigation.current(), chooser);
			fixture.quiet().await;

			press(&mut tester, "Enter manually");
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			let reference = tester.find(&Finder::label("Reference")).unwrap();
			assert_eq!(reference.props.value.as_deref(), Some("Kept ref"));
			assert_eq!(
				figure(&tester, "Debit for line 1 (GBP)").as_deref(),
				Some("£4.20")
			);

			// A kept entry is still unsaved: leaving asks again.
			press(&mut tester, "Back to New entry");
			shown(&mut tester, "Discard unsaved changes?").await;
			press(&mut tester, "Discard changes");
			assert_eq!(navigation.current(), chooser);

			press(&mut tester, "Enter manually");
			fixture.settings().await;
			fixture.chart().await;
			shown(&mut tester, "Accounts").await;
			let reference = tester.find(&Finder::label("Reference")).unwrap();
			assert_eq!(reference.props.value.as_deref().unwrap_or_default(), "");
			assert_eq!(
				figure(&tester, "Debit for line 1 (GBP)").as_deref(),
				Some("Empty")
			);
			press(&mut tester, "Back to New entry");
			assert_eq!(navigation.current(), chooser);
			fixture.quiet().await;
		})
		.await;
}

fn entry(id: &str, status: &str, date: &str, reference: &str, note: &str) -> Value {
	json!({
		"id":id, "entityId":"book", "date":date, "status":status,
		"source":"manual", "reference":reference, "narration":note,
	})
}

/// The register's rows on screen, by their notes.
fn notes_shown(tester: &WidgetTester) -> Vec<&'static str> {
	["Client fee", "New laptop", "October rent"]
		.into_iter()
		.filter(|note| tester.query(&Finder::text(*note)).unwrap().is_some())
		.collect()
}

#[tokio::test]
async fn the_register_searches_note_reference_and_date_and_filters_by_status() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, _) = mount(fixture.session.clone(), LIST);
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			fixture
				.lookup(json!([
					entry(
						"a",
						"posted",
						"2026-11-30T00:00:00.000Z",
						"INV-7",
						"Client fee"
					),
					entry("b", "draft", "2026-11-15T00:00:00.000Z", "", "New laptop"),
					entry(
						"c",
						"posted",
						"2026-10-01T00:00:00.000Z",
						"RENT-10",
						"October rent"
					),
				]))
				.await;
			shown(&mut tester, "Client fee").await;
			assert_eq!(
				notes_shown(&tester),
				["Client fee", "New laptop", "October rent"]
			);

			// The search reads the note, the reference and the date, in any case.
			for (words, kept) in [
				("LAPTOP", &["New laptop"][..]),
				("inv-7", &["Client fee"][..]),
				("2026-10", &["October rent"][..]),
			] {
				enter(&mut tester, "Search book entries", words);
				tester.pump();
				assert_eq!(notes_shown(&tester), kept, "searching {words}");
				tester.find(&Finder::text("1 of 3 entries match.")).unwrap();
			}
			enter(&mut tester, "Search book entries", "");
			tester.pump();
			assert_eq!(
				notes_shown(&tester),
				["Client fee", "New laptop", "October rent"]
			);
			assert!(
				tester
					.query(&Finder::text("3 of 3 entries match."))
					.unwrap()
					.is_none()
			);

			press(&mut tester, "Show drafts");
			assert_eq!(notes_shown(&tester), ["New laptop"]);
			tester.find(&Finder::text("1 of 3 entries match.")).unwrap();
			press(&mut tester, "Show posted");
			assert_eq!(notes_shown(&tester), ["Client fee", "October rent"]);
			tester.find(&Finder::text("2 of 3 entries match.")).unwrap();

			// Search and filter narrow together, and an empty result says
			// how to widen it.
			enter(&mut tester, "Search book entries", "laptop");
			tester.pump();
			assert!(notes_shown(&tester).is_empty());
			tester
				.find(&Finder::text(
					"No entries match. Clear the search or show all.",
				))
				.unwrap();
			press(&mut tester, "Show all");
			assert_eq!(notes_shown(&tester), ["New laptop"]);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn reversing_asks_first_then_sends_the_entry_and_the_budget_date_and_opens_the_reversal() {
	LocalSet::new()
		.run_until(async {
			let fixture = Fixture::new().await;
			let (mut tester, navigation) = mount(fixture.session.clone(), DETAIL);
			tester.resize(390.0, TALL_VIEWPORT).unwrap();
			let lines = json!([
				stored(&input("cash", 12345, 0), 0),
				stored(&input("sales", 0, 12345), 1),
			]);
			fixture
				.detail(journal("posted", "manual", DATE, "J1"), lines)
				.await;
			shown(&mut tester, "2 Dec 2026").await;

			// Asking, and stepping back, sends nothing.
			press(&mut tester, "Reverse entry");
			shown(&mut tester, "Reverse this entry?").await;
			press(&mut tester, "Cancel");
			fixture.quiet().await;
			tester.find(&button("Reverse entry")).unwrap();

			press(&mut tester, "Reverse entry");
			press(&mut tester, "Confirm reversal");
			let today = crate::services::entity_today("Europe/London").unwrap();
			let socket = fixture
				.ledger(
					"reverseJournal",
					json!({"journalId":"saved", "date":wire_date(today)}),
				)
				.await;
			shown(&mut tester, "Reversing…").await;
			reply(
				socket,
				200,
				json!({
					"id":"reversal", "entityId":"book", "date":wire_date(today),
					"status":"posted", "source":"manual", "reference":"J1",
					"narration":"First payment", "reversalOfJournalId":"saved",
				}),
			)
			.await;
			timeout(WAIT, async {
				while navigation.current().href().as_str()
					!= "/budgets/book/books/journals/reversal"
				{
					sleep(Duration::from_millis(5)).await;
					tester.pump();
				}
			})
			.await
			.unwrap_or_else(|_| panic!("the reversal did not open\n{}", tester.describe()));
		})
		.await;
}

mod parity;
mod submission;
