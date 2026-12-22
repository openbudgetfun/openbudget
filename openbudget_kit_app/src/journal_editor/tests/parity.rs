//! The original Studio Budget cases, grouped by journey. The scripted
//! server checks the complete request, including every debit and credit.
use super::*;
use crate::test_api::absent;
use crate::test_api::wait_for_widget;
use openbudget_messages::En;
use openbudget_messages::Messages;

const BOOKS: &str = "/budgets/book/books";
const CHART: &str = "/budgets/book/books?view=chart";
const MORE: &str = "/budgets/book/more";
const MAY: &str = "2026-05-14T00:00:00.000Z";
const OCT: &str = "2026-10-31T00:00:00.000Z";

fn studio(mode: &str) -> Value {
	let mut e = entity();
	e["kind"] = json!("soleTrader");
	e["name"] = json!("Studio Budget");
	e["accountingMode"] = json!(mode);
	e["fiscalYearEndMonth"] = json!(4);
	e["fiscalYearEndDay"] = json!(5);
	e
}
fn chart() -> Value {
	json!([
	{"entityId":"book","id":"cash","code":"1000","name":"Bank","type":"asset"},
	{"entityId":"book","id":"sales","code":"4000","name":"Sales","type":"income"},
	{"entityId":"book","id":"cost","code":"5000","name":"Office costs","type":"expense"},
	{"entityId":"book","id":"pay","code":"2100","name":"Payables","type":"liability"},
	{"entityId":"book","id":"old","code":"1900","name":"Old suspense","type":"asset","archivedAt":"2026-08-01T00:00:00Z"}
	])
}
fn journals() -> Value {
	let mut mirror = entry("mirror", "posted", MAY, "JB-2026-0004", "Reversal");
	mirror["reversalOfJournalId"] = json!("original");
	json!([
		mirror,
		entry(
			"original",
			"reversed",
			MAY,
			"JB-2026-0003",
			"Mistaken entry"
		),
		entry("posted", "posted", MAY, "JB-2026-0001", "Client invoice"),
		entry("saved", "draft", MAY, "JB-2026-0002", "Not finished")
	])
}
fn lines(id: &str) -> Value {
	let mut rows = json!([
		stored(&input("cash", 5000, 0), 0),
		stored(&input("sales", 0, 5000), 1)
	]);
	for row in rows.as_array_mut().unwrap() {
		row["journalId"] = json!(id);
		row["fxRateDate"] = json!(MAY)
	}
	rows
}
fn trial(date: &str, debit: i64) -> Value {
	json!({"entityId":"book","currencyCode":"GBP","asOf":date,"totalDebitMinor":debit,"totalCreditMinor":5000,"rows":[
 {"ledgerAccountId":"cash","accountCode":"1000","accountName":"Bank","accountType":"asset","debitMinor":debit,"creditMinor":0,"netMinor":debit},
 {"ledgerAccountId":"sales","accountCode":"4000","accountName":"Sales","accountType":"income","debitMinor":0,"creditMinor":5000,"netMinor":-5000}]})
}
fn phone(f: &Fixture, path: &str) -> (WidgetTester, Navigation) {
	let (mut t, n) = mount(f.session.clone(), path);
	t.resize(390., 2600.).unwrap();
	(t, n)
}
async fn wait_path(t: &mut WidgetTester, n: &Navigation, path: &str) {
	timeout(WAIT, async {
		while n.current().href().as_str() != path {
			sleep(Duration::from_millis(5)).await;
			t.pump()
		}
	})
	.await
	.unwrap_or_else(|_| {
		panic!(
			"wanted {path}, got {}\n{}",
			n.current().href(),
			t.describe()
		)
	});
}
async fn entity_read(f: &Fixture) {
	reply(
		f.expect("entity/get", entity_arg()).await,
		200,
		studio("ledger"),
	)
	.await
}
async fn read_lock(f: &Fixture, date: Option<&str>) {
	reply(
		f.ledger("getLockDate", entity_arg()).await,
		200,
		date.map_or(
			Value::Null,
			|date| json!({"entityId":"book","lockDate":date}),
		),
	)
	.await
}
async fn report(f: &Fixture, date: &str, debit: i64) {
	let req = f
		.ledger("trialBalance", json!({"entityId":"book","asOf":date}))
		.await;
	reply(req, if debit < 0 { 500 } else { 200 }, trial(date, debit)).await;
}
async fn overview(f: &Fixture, t: &mut WidgetTester, debit: i64, lock: Option<&str>) {
	entity_read(f).await;
	f.chart_with(chart()).await;
	let today = wire_date(entity_today("Europe/London").unwrap());
	report(f, &today, debit).await;
	shown(
		t,
		if debit < 0 {
			En.books_trial_failed()
		} else {
			"Totals"
		},
	)
	.await;
	read_lock(f, lock).await;
	shown(
		t,
		if lock.is_some() {
			"31 Oct 2026"
		} else {
			En.books_no_lock()
		},
	)
	.await;
}
fn choose(t: &mut WidgetTester, from: NaiveDate, to: NaiveDate) {
	let months = (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32;
	for _ in 0..months.abs() {
		press(
			t,
			if months > 0 {
				"Next month"
			} else {
				"Previous month"
			},
		)
	}
	press(t, &to.format("%A, %-d %B %Y").to_string());
	press(t, &format!("Use {}", to.format("%-d %b %Y")));
}

#[tokio::test]
async fn entry_hidden_while_loading_and_for_individuals_or_nonowners() {
	LocalSet::new()
		.run_until(async {
			for (kind, owner) in [("individual", "user"), ("soleTrader", "another")] {
				let f = Fixture::new().await;
				let (mut t, _) = phone(&f, MORE);
				let req = f.expect("entity/get", entity_arg()).await;
				absent(&t, &button(En.books_start()));
				let mut e = studio("envelope");
				e["kind"] = json!(kind);
				e["ownerId"] = json!(owner);
				reply(req, 200, e).await;
				shown(&mut t, "Europe/London").await;
				absent(&t, &button(En.books_start()));
			}
		})
		.await
}

#[tokio::test]
async fn entry_cancel_refusal_and_one_way_enable_then_open() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, MORE);
			reply(
				f.expect("entity/get", entity_arg()).await,
				200,
				studio("envelope"),
			)
			.await;
			shown(&mut t, "Enable double-entry books").await;
			press(&mut t, En.books_start());
			shown(&mut t, En.books_one_way()).await;
			f.quiet().await;
			press(&mut t, En.books_cancel_action());
			f.quiet().await;
			assert_eq!(n.current().href().as_str(), MORE);
			press(&mut t, En.books_start());
			press(&mut t, En.books_enable_now());
			reply(
				f.ledger("enableLedger", entity_arg()).await,
				400,
				json!({
					"code":"ValidationException",
					"message":"No chart of accounts template exists for GB books."
				}),
			)
			.await;
			shown(&mut t, En.books_issue_chart()).await;
			press(&mut t, En.books_enable_now());
			reply(
				f.ledger("enableLedger", entity_arg()).await,
				200,
				studio("ledger"),
			)
			.await;
			wait_path(&mut t, &n, BOOKS).await;
			assert_eq!(
				f.session.budget_entity("book").unwrap().accounting_mode,
				"ledger"
			);
		})
		.await
}

#[tokio::test]
async fn entry_opens_ledger_directly() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, MORE);
			entity_read(&f).await;
			shown(&mut t, "Books").await;
			absent(&t, &button(En.books_start()));
			t.tap(&Finder::aria_role(Role::Link, "Books")).unwrap();
			assert_eq!(n.current().href().as_str(), BOOKS);
			entity_read(&f).await;
		})
		.await
}

#[tokio::test]
async fn books_tabs_totals_no_lock_and_new_entry() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, BOOKS);
			overview(&f, &mut t, 5000, None).await;
			for label in ["Overview", "Chart of accounts", "Entries"] {
				t.find(&button(label)).unwrap();
			}
			for label in [
				"Bank",
				"1000",
				"Balanced",
				"As of",
				"Totals",
				"Trial balance",
				"Lock date",
			] {
				assert!(!t.find_all(&Finder::text(label)).is_empty(), "{label}")
			}
			assert_eq!(t.find_all(&Finder::text("£50.00")).len(), 7);
			press(&mut t, "New entry");
			assert_eq!(n.current().href().as_str(), CHOOSER);
			press(&mut t, "Enter manually");
			assert_eq!(n.current().href().as_str(), NEW);
		})
		.await
}

#[tokio::test]
async fn books_chart_groups_all_five_including_archived_and_survives_report_failure() {
	LocalSet::new()
		.run_until(async {
			for debit in [5000, -1] {
				let f = Fixture::new().await;
				let (mut t, _) = phone(&f, CHART);
				entity_read(&f).await;
				f.chart_with(chart()).await;
				report(
					&f,
					&wire_date(entity_today("Europe/London").unwrap()),
					debit,
				)
				.await;
				shown(&mut t, "Archived").await;
				read_lock(&f, None).await;
				for label in [
					"1000",
					"Bank",
					"4000",
					"Sales",
					"Office costs",
					"Payables",
					"Old suspense",
					"Archived",
				] {
					t.find(&Finder::text(label)).unwrap();
				}
				absent(&t, &Finder::text("4000 Sales"));
				if debit > 0 {
					for label in ["Assets", "Liabilities", "Income", "Expenses"] {
						assert!(!t.find_all(&Finder::text(label)).is_empty(), "{label}");
					}
				} else {
					t.find(&Finder::text(En.books_trial_failed())).unwrap();
				}
			}
		})
		.await
}

#[tokio::test]
async fn accounts_error_keeps_trial_and_lock_error_does_not_invent_an_open_period() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, BOOKS);
			entity_read(&f).await;
			reply(
				f.ledger(
					"listAccounts",
					json!({"entityId":"book","includeArchived":true}),
				)
				.await,
				500,
				json!({}),
			)
			.await;
			report(&f, &wire_date(entity_today("Europe/London").unwrap()), 5000).await;
			shown(&mut t, En.books_chart_failed()).await;
			reply(f.ledger("getLockDate", entity_arg()).await, 500, json!({})).await;
			shown(&mut t, En.books_lock_failed()).await;
			t.find(&Finder::text("Totals")).unwrap();
			absent(&t, &Finder::text(En.books_no_lock()));
		})
		.await
}

#[tokio::test]
async fn trial_unbalanced_and_picker_requests_each_as_of_day() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, BOOKS);
			overview(&f, &mut t, 6000, None).await;
			t.find(&Finder::test_id("books-unbalanced")).unwrap();
			t.find(&Finder::text("Out of balance")).unwrap();
			absent(&t, &Finder::text("Balanced"));
			let mut current = entity_today("Europe/London").unwrap();
			for target in [
				current.with_day(15).unwrap(),
				day(2026, 1, 1),
				day(2026, 11, 5).and_hms_opt(14, 30, 0).unwrap().date(),
				day(2026, 10, 31),
			] {
				if target == current {
					continue;
				}
				press(&mut t, &format!("As of {}", current.format("%-d %b %Y")));
				choose(&mut t, current, target);
				report(&f, &wire_date(target), 5000).await;
				wait_for_widget(
					&mut t,
					&button(&format!("As of {}", target.format("%-d %b %Y"))),
				)
				.await;
				current = target;
			}
		})
		.await
}

#[tokio::test]
async fn lock_reads_october_then_sets_twentieth_and_refreshes() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, BOOKS);
			overview(&f, &mut t, 5000, Some(OCT)).await;
			absent(&t, &Finder::text(En.books_no_lock()));
			for (from, to) in [(31, 20), (20, 31)] {
				press(&mut t, En.books_lock_edit());
				choose(&mut t, day(2026, 10, from), day(2026, 10, to));
				let date = wire_date(day(2026, 10, to));
				press(&mut t, &format!("Save lock date · {to} Oct 2026"));
				reply(
					f.ledger("setLockDate", json!({"entityId":"book","lockDate":date}))
						.await,
					200,
					json!({"entityId":"book","lockDate":date}),
				)
				.await;
				read_lock(&f, Some(&date)).await;
				shown(&mut t, &format!("{to} Oct 2026")).await;
				absent(&t, &Finder::text(format!("{from} Oct 2026")));
			}
		})
		.await
}

#[tokio::test]
async fn register_retries_lists_newest_first_and_opens_entry() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, LIST);
			reply(
				f.ledger(
					"listJournals",
					json!({"entityId":"book","cursor":null,"limit":100}),
				)
				.await,
				500,
				json!({}),
			)
			.await;
			shown(&mut t, "Could not load book entries.").await;
			press(&mut t, "Retry");
			f.lookup(journals()).await;
			shown(&mut t, "Reversal").await;
			let rows = f
				.session
				.books_memory()
				.for_budget("book")
				.get_untracked()
				.journals;
			assert_eq!(rows.len(), 4);
			assert_eq!(rows[0].reference, "JB-2026-0004");
			assert_eq!(
				rows.iter().map(|r| r.status.as_str()).collect::<Vec<_>>(),
				["posted", "reversed", "posted", "draft"]
			);
			for label in [
				"14 May 2026 · Posted · JB-2026-0004",
				"14 May 2026 · Reversed · JB-2026-0003",
				"14 May 2026 · JB-2026-0002",
				"14 May 2026 · Posted · JB-2026-0001",
			] {
				t.find(&Finder::text(label)).unwrap();
			}
			press(&mut t, "Client invoice, 14 May 2026, Posted, JB-2026-0001");
			assert_eq!(
				n.current().href().as_str(),
				"/budgets/book/books/journals/posted"
			);
		})
		.await
}

#[tokio::test]
async fn empty_entries_invites_first_entry() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, LIST);
			f.lookup(json!([])).await;
			shown(&mut t, "No book entries yet.").await;
			press(&mut t, "New entry");
			assert_eq!(n.current().href().as_str(), CHOOSER);
		})
		.await
}

async fn detail_lines(f: &Fixture, id: &str, headers: Value) -> TcpStream {
	f.lookup(headers).await;
	f.chart_with(chart()).await;
	read_lock(f, None).await;
	reply(
		f.expect("entity/list", json!({"includeArchived":true}))
			.await,
		200,
		json!([studio("ledger")]),
	)
	.await;
	f.ledger("listJournalLines", json!({"journalId":id})).await
}
async fn detail(f: &Fixture, t: &mut WidgetTester, id: &str, headers: Value, rows: Value) {
	reply(detail_lines(f, id, headers).await, 200, rows).await;
	reply(
		f.expect(
			"receipt/listForJournal",
			json!({"entityId":"book","journalId":id}),
		)
		.await,
		200,
		json!([]),
	)
	.await;
	shown(t, "Totals").await;
}
fn check_lines(t: &WidgetTester) {
	for label in ["Debit", "Credit", "1000", "Bank", "4000", "Sales", "Totals"] {
		t.find(&Finder::text(label)).unwrap();
	}
	assert_eq!(t.find_all(&Finder::text("£50.00")).len(), 4);
}
#[tokio::test]
async fn posted_read_only_lines_retry_and_reversal_cancel() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, "/budgets/book/books/journals/posted");
			reply(detail_lines(&f, "posted", journals()).await, 500, json!({})).await;
			shown(&mut t, "Could not load book entry.").await;
			press(&mut t, "Retry");
			detail(&f, &mut t, "posted", journals(), lines("posted")).await;
			absent(&t, &button("Retry"));
			for label in [
				"Posted",
				"JB-2026-0001",
				"Client invoice",
				"Posted entries never change. To correct one, reverse it and record the right entry.",
			] {
				t.find(&Finder::text(label)).unwrap();
			}
			check_lines(&t);
			absent(&t, &button(En.books_delete_draft()));
			absent(&t, &button("Edit entry"));
			press(&mut t, "Reverse entry");
			shown(&mut t, En.books_mirror()).await;
			press(&mut t, "Cancel");
			f.quiet().await;
		})
		.await
}

#[tokio::test]
async fn draft_lines_edit_delete_cancel_then_confirm_and_refresh() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, DETAIL);
			detail(&f, &mut t, "saved", journals(), lines("saved")).await;
			t.find(&Finder::text("Draft")).unwrap();
			check_lines(&t);
			t.find(&button("Edit entry")).unwrap();
			absent(&t, &button("Reverse entry"));
			press(&mut t, "Delete draft");
			shown(&mut t, En.books_delete_title()).await;
			press(&mut t, "Cancel");
			f.quiet().await;
			press(&mut t, "Delete draft");
			press(&mut t, "Confirm deletion");
			reply(
				f.ledger("deleteDraftJournal", json!({"journalId":"saved"}))
					.await,
				200,
				Value::Null,
			)
			.await;
			wait_path(&mut t, &n, LIST).await;
			let mut remaining = journals();
			remaining.as_array_mut().unwrap().pop();
			f.lookup(remaining).await;
			shown(&mut t, "Reversal").await;
			absent(&t, &Finder::text("Not finished"));
			assert!(
				!f.session
					.books_memory()
					.for_budget("book")
					.get_untracked()
					.journals
					.iter()
					.any(|j| j.id.as_deref() == Some("saved"))
			);
		})
		.await
}
#[tokio::test]
async fn reversed_entry_links_the_mirror_and_has_no_writes() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, "/budgets/book/books/journals/original");
			detail(&f, &mut t, "original", journals(), lines("original")).await;
			for label in ["Reversed", "Reversed by JB-2026-0004"] {
				t.find(&Finder::text(label)).unwrap();
			}
			check_lines(&t);
			absent(&t, &button("Reverse entry"));
			absent(&t, &button("Delete draft"));
		})
		.await
}

#[tokio::test]
async fn reversal_chosen_dates_update_original_and_reload_lines() {
	LocalSet::new()
		.run_until(async {
			for date in [day(2026, 11, 1), day(2026, 11, 2)] {
				let f = Fixture::new().await;
				let (mut t, n) = phone(&f, "/budgets/book/books/journals/posted");
				detail(&f, &mut t, "posted", journals(), lines("posted")).await;
				press(&mut t, "Reverse entry");
				let today = entity_today("Europe/London").unwrap();
				press(
					&mut t,
					&format!("Reversal date · {}", today.format("%-d %b %Y")),
				);
				choose(&mut t, today, date);
				press(&mut t, "Confirm reversal");
				let mut reversal = entry(
					"reverse",
					"posted",
					&wire_date(date),
					"JB-2026-0001-REV",
					"Reversal of JB-2026-0001",
				);
				reversal["reversalOfJournalId"] = json!("posted");
				reply(
					f.ledger(
						"reverseJournal",
						json!({"journalId":"posted","date":wire_date(date)}),
					)
					.await,
					200,
					reversal.clone(),
				)
				.await;
				wait_path(&mut t, &n, "/budgets/book/books/journals/reverse").await;
				let state = f.session.books_memory().for_budget("book").get_untracked();
				assert_eq!(state.journals.len(), 5);
				assert_eq!(state.journals[0].status, "posted");
				assert_eq!(
					state.journals[0].reversal_of_journal_id.as_deref(),
					Some("posted")
				);
				assert_eq!(state.journals[3].status, "reversed");
				let mut after = journals();
				after[2]["status"] = json!("reversed");
				after.as_array_mut().unwrap().insert(0, reversal);
				let mut swapped = lines("reverse");
				swapped[0]["ledgerAccountId"] = json!("sales");
				swapped[1]["ledgerAccountId"] = json!("cash");
				detail(&f, &mut t, "reverse", after.clone(), swapped).await;
				press(&mut t, "Open the original entry");
				detail(&f, &mut t, "posted", after, lines("posted")).await;
				shown(&mut t, "Reversed").await;
			}
		})
		.await
}

#[tokio::test]
async fn detail_uses_stored_single_line_override() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, DETAIL);
			detail(
				&f,
				&mut t,
				"saved",
				journals(),
				json!([stored(&input("cash", 700, 0), 0)]),
			)
			.await;
			assert_eq!(t.find_all(&Finder::text("£7.00")).len(), 2);
			absent(&t, &Finder::text("Sales"));
			press(&mut t, "Edit entry");
			editor_settings(&f).await;
			f.lookup(journals()).await;
			reply(
				f.ledger("listJournalLines", json!({"journalId":"saved"}))
					.await,
				200,
				json!([stored(&input("cash", 700, 0), 0)]),
			)
			.await;
			f.chart_with(chart()).await;
			shown(&mut t, "A journal needs at least two lines.").await;
			assert!(disabled(&t, "Post entry"));
		})
		.await
}
async fn editor_settings(f: &Fixture) {
	entity_read(f).await;
	read_lock(f, None).await;
}
fn disabled(t: &WidgetTester, name: &str) -> bool {
	t.find(&button(name)).unwrap().props.enabled == Some(false)
}
async fn fill_studio(f: &Fixture, t: &mut WidgetTester, reference: &str) {
	editor_settings(f).await;
	f.chart_with(chart()).await;
	shown(t, "Accounts").await;
	select_date(t, entity_today("Europe/London").unwrap(), day(2026, 5, 14));
	enter(t, "Reference", reference);
	enter(t, "Note", "Client invoice");
	for (n, label) in [(1, "1000 Bank"), (2, "4000 Sales")] {
		press(t, &format!("Account for line {n}"));
		t.tap(&Finder::aria_role(Role::Radio, label)).unwrap();
	}
	amount(t, "Debit for line 1 (GBP)", "50.00");
	amount(t, "Credit for line 2 (GBP)", "50.00");
	shown(t, "Balanced").await;
}
fn payload(reference: &str, existing: bool) -> Value {
	let mut rows = json!([input("cash", 5000, 0), input("sales", 0, 5000)]);
	if existing {
		for row in rows.as_array_mut().unwrap() {
			row["fxRateDate"] = json!(MAY)
		}
	}
	let mut args = header(existing.then_some("saved"), "manual", MAY, reference, rows);
	args["narration"] = json!(if existing {
		"Not finished"
	} else {
		"Client invoice"
	});
	args
}
fn reviewed(args: &Value) -> Value {
	json!({
		"journalId":"saved",
		"confirmation":{"date":MAY,
		"reference":args["reference"],
		"narration":args["narration"],
		"source":"manual",
		"lines":args["lines"]}
	})
}

#[tokio::test]
async fn editor_empty_totals_validation_and_add_remove() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, NEW);
			editor_settings(&f).await;
			f.chart_with(chart()).await;
			shown(&mut t, "Accounts").await;
			for label in ["New entry", "No amounts yet"] {
				assert!(!t.find_all(&Finder::text(label)).is_empty(), "{label}")
			}
			// Two zero totals repeat the sentence, so they are left out.
			absent(&t, &Finder::text("Debits £0.00 · Credits £0.00"));
			// Nothing differs yet, so no difference row repeats the footer.
			absent(&t, &Finder::text("Difference"));
			// Nothing typed yet, so no line is called wrong.
			absent(&t, &Finder::text("Line 1 needs a positive amount on one side."));
			absent(&t, &Finder::text("Balanced"));
			assert!(disabled(&t, "Save draft") && disabled(&t, "Post entry"));
			press(&mut t, "Add line");
			t.find(&button("Account for line 3")).unwrap();
			press(&mut t, "Remove line 3");
			absent(&t, &button("Account for line 3"));
			t.find(&button("Account for line 2")).unwrap();
			assert!(disabled(&t, "Remove line 2"));
		})
		.await
}

#[tokio::test]
async fn editor_balanced_difference_post_cancel_and_precision() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, NEW);
			fill_studio(&f, &mut t, "JB-2026-0099").await;
			assert_eq!(
				figure(&t, "Debit for line 1 (GBP)").as_deref(),
				Some("£50.00")
			);
			assert_eq!(
				figure(&t, "Credit for line 2 (GBP)").as_deref(),
				Some("£50.00")
			);
			t.find(&Finder::text("Debits £50.00 · Credits £50.00"))
				.unwrap();
			t.find(&Finder::text("Balanced")).unwrap();
			absent(&t, &Finder::text("Difference"));
			assert!(!disabled(&t, "Save draft") && !disabled(&t, "Post entry"));
			press(&mut t, "Post entry");
			shown(&mut t, En.books_journal_permanent()).await;
			press(&mut t, "Cancel");
			f.quiet().await;
			amount(&mut t, "Credit for line 2 (GBP)", "40.00");
			shown(&mut t, "Debits are £10.00 more than credits").await;
			t.get_by_text("Debits and credits do not match yet.")
				.unwrap();
			t.find(&Finder::text("Difference")).unwrap();
			assert!(disabled(&t, "Save draft"));
			amount(&mut t, "Credit for line 2 (GBP)", "50.00");
			crate::test_api::resize(&mut t, 1440., 1600.);
			enter(&mut t, "Debit for line 1 (GBP)", "50.001");
			shown(&mut t, "Line 1 needs a positive amount on one side.").await;
			assert!(disabled(&t, "Save draft"));
		})
		.await
}

#[tokio::test]
async fn editor_saves_manual_one_sided_draft_and_refreshes_lines() {
	LocalSet::new()
		.run_until(async {
			for reference in ["JB-2026-0099", "JB-2026-0009", "JB-2026-0011"] {
				let f = Fixture::new().await;
				let (mut t, n) = phone(&f, NEW);
				fill_studio(&f, &mut t, reference).await;
				press(&mut t, "Save draft");
				let saved = entry("saved", "draft", MAY, reference, "Client invoice");
				reply(
					f.ledger("saveDraftJournal", payload(reference, false))
						.await,
					200,
					saved.clone(),
				)
				.await;
				wait_path(&mut t, &n, DETAIL).await;
				detail(&f, &mut t, "saved", json!([saved.clone()]), lines("saved")).await;
				check_lines(&t);
				t.find(&Finder::text("Draft")).unwrap();
				f.quiet().await;
				if reference.ends_with("0011") {
					press(&mut t, "Edit entry");
					editor_settings(&f).await;
					f.lookup(json!([saved.clone()])).await;
					f.lines(lines("saved")).await;
					f.chart_with(chart()).await;
					shown(&mut t, "Balanced").await;
					press(&mut t, "Save draft");
					let mut args = payload(reference, true);
					args["narration"] = json!("Client invoice");
					reply(f.ledger("saveDraftJournal", args).await, 200, saved.clone()).await;
					wait_path(&mut t, &n, DETAIL).await;
					detail(&f, &mut t, "saved", json!([saved]), lines("saved")).await;
				}
			}
		})
		.await
}

#[tokio::test]
async fn editor_posts_after_permanent_confirmation_and_displays_refusals() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, NEW);
			let reference = "JB-2026-0099";
			fill_studio(&f, &mut t, reference).await;
			let args = payload(reference, false);
			for (message, expected) in [
				("Books are locked.", "Books are locked."),
				("boom", "The server refused to save the draft. Review the date, period lock and journal lines."),
				("Journal is locked.", "Journal is locked."),
				(
					"",
					"The server refused to save the draft. Review the date, period lock and journal lines.",
				),
			] {
				press(&mut t, "Save draft");
				reply(
					f.ledger("saveDraftJournal", args.clone()).await,
					400,
					json!({"code":if message=="boom" {"NotFoundException"} else {"ValidationException"},"message":message}),
				)
				.await;
				shown(&mut t, expected).await;
			}
			press(&mut t, "Post entry");
			shown(&mut t, En.books_journal_permanent()).await;
			f.quiet().await;
			press(&mut t, "Confirm post");
			reply(
				f.ledger("saveDraftJournal", args.clone()).await,
				200,
				entry("saved", "draft", MAY, reference, "Client invoice"),
			)
			.await;
			reply(
				f.ledger("postReviewedJournal", reviewed(&args)).await,
				200,
				entry("saved", "posted", MAY, reference, "Client invoice"),
			)
			.await;
			wait_path(&mut t, &n, DETAIL).await;
		})
		.await
}

#[tokio::test]
async fn reopen_draft_loading_retry_prefill_and_replace() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, n) = phone(&f, DETAIL);
			detail(&f, &mut t, "saved", journals(), lines("saved")).await;
			press(&mut t, "Edit entry");
			assert_eq!(n.current().href().as_str(), EDIT);
			for failed in [true, false] {
				editor_settings(&f).await;
				f.lookup(journals()).await;
				let req = f
					.ledger("listJournalLines", json!({"journalId":"saved"}))
					.await;
				shown(&mut t, "Loading journal editor…").await;
				absent(&t, &button("Account for line 1"));
				if failed {
					reply(req, 500, json!({})).await;
					shown(&mut t, "Could not load the journal editor.").await;
					absent(&t, &button("Account for line 1"));
					press(&mut t, "Retry");
				} else {
					reply(req, 200, lines("saved")).await;
					f.chart_with(chart()).await;
				}
			}
			shown(&mut t, "Balanced").await;
			absent(&t, &Finder::text("Loading journal editor…"));
			absent(&t, &button("Retry"));
			t.find(&button("Account for line 1")).unwrap();
			t.find(&button("Date 14 May 2026")).unwrap();
			for (label, value) in [("Reference", "JB-2026-0002"), ("Note", "Not finished")] {
				assert_eq!(
					t.find(&Finder::label(label))
						.unwrap()
						.props
						.value
						.as_deref(),
					Some(value)
				);
			}
			assert_eq!(
				figure(&t, "Debit for line 1 (GBP)").as_deref(),
				Some("£50.00")
			);
			assert_eq!(
				figure(&t, "Credit for line 2 (GBP)").as_deref(),
				Some("£50.00")
			);
			press(&mut t, "Save draft");
			reply(
				f.ledger("saveDraftJournal", payload("JB-2026-0002", true))
					.await,
				200,
				journals()[3].clone(),
			)
			.await;
			wait_path(&mut t, &n, DETAIL).await;
		})
		.await
}

#[tokio::test]
async fn posting_draft_refusal_then_success_reloads_lines() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, DETAIL);
			detail(&f, &mut t, "saved", journals(), lines("saved")).await;
			for failed in [true, false] {
				press(&mut t, "Post entry");
				press(&mut t, "Confirm post");
				let req = f
					.ledger(
						"postReviewedJournal",
						reviewed(&payload("JB-2026-0002", true)),
					)
					.await;
				if failed {
					reply(
						req,
						400,
						json!({"code":"ValidationException","message":"books locked"}),
					)
					.await;
					shown(
						&mut t,
						"The server refused to post this entry. Review it and try again.",
					)
					.await;
				} else {
					let mut after = journals();
					after[3]["status"] = json!("posted");
					reply(req, 200, after[3].clone()).await;
					detail(&f, &mut t, "saved", after, lines("saved")).await;
					shown(&mut t, "Posted").await;
					absent(&t, &button("Edit entry"));
				}
			}
		})
		.await
}

#[tokio::test]
async fn chart_create_archive_and_audit_keep_requests_scoped() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, CHART);
			entity_read(&f).await;
			f.chart_with(chart()).await;
			let today = wire_date(entity_today("Europe/London").unwrap());
			report(&f, &today, 5000).await;
			shown(&mut t, "Archived").await;
			read_lock(&f, None).await;
			shown(&mut t, En.books_no_lock()).await;
			press(&mut t, En.books_audit());
			reply(
				f.ledger(
					"listAuditEvents",
					json!({"entityId":"book","limit":100,"before":null}),
				)
				.await,
				200,
				json!([
					{"id":"one",
					"entityId":"book",
					"actorId":"member",
					"action":"journalPosted",
					"subjectId":"saved",
					"subjectType":"journal",
					"createdAt":MAY,
					"payloadJson":"{}"}
				]),
			)
			.await;
			shown(&mut t, "Journal posted").await;
			t.find(&Finder::text("Changed by · member")).unwrap();
			press(&mut t, En.books_history_close());
			press(&mut t, En.books_account_manage());
			enter(&mut t, "Account code", "1100");
			enter(&mut t, "Account name", "Equipment");
			let body = json!({
				"entityId":"book",
				"code":"1100",
				"name":"Equipment",
				"type":"asset",
				"systemRole":null,
				"currencyCode":null,
				"taxCategoryCode":null
			});
			press(&mut t, En.books_account_save());
			reply(
				f.ledger("createAccount", body.clone()).await,
				400,
				json!({
					"code":"ValidationException",
					"message":"Account code 1100 is already in use."
				}),
			)
			.await;
			shown(&mut t, En.books_issue_code()).await;
			press(&mut t, En.books_account_save());
			let mut new = json!({
				"id":"equipment",
				"entityId":"book",
				"code":"1100",
				"name":"Equipment",
				"type":"asset"
			});
			reply(f.ledger("createAccount", body).await, 200, new.clone()).await;
			for archived in [false, true] {
				let request = f.expect("entity/get", entity_arg()).await;
				t.pump();
				reply(request, 200, studio("ledger")).await;
				let mut accounts = chart();
				accounts.as_array_mut().unwrap().push(new.clone());
				f.chart_with(accounts).await;
				report(&f, &today, 5000).await;
				shown(&mut t, "Equipment").await;
				read_lock(&f, None).await;
				if archived {
					assert_eq!(t.find_all(&Finder::text("Archived")).len(), 2);
					break;
				}
				press(&mut t, En.books_account_manage());
				press(&mut t, "Archive account · 1100 Equipment");
				f.quiet().await;
				press(&mut t, "Confirm archive · 1100 Equipment");
				new["archivedAt"] = json!(OCT);
				reply(
					f.ledger("archiveAccount", json!({"accountId":"equipment"}))
						.await,
					200,
					new.clone(),
				)
				.await;
			}
		})
		.await
}

#[tokio::test]
async fn shared_book_roles_control_direct_editor_access() {
	LocalSet::new()
		.run_until(async {
			for role in ["viewer", "editor", "accountant", "admin"] {
				let f = Fixture::new().await;
				let mut shared = studio("ledger");
				shared["ownerId"] = json!("another");
				f.session
					.remember_entities([serde_json::from_value(shared.clone()).unwrap()]);
				let (mut t, _) = phone(&f, NEW);
				reply(
					f.expect("entity/listSummaries", json!({})).await,
					200,
					json!([{"entity":shared,"month":202605,"role":role}]),
				)
				.await;
				if matches!(role, "editor" | "viewer") {
					shown(&mut t, En.books_read_only()).await;
					absent(&t, &button("Save draft"));
					absent(&t, &button("Post entry"));
					f.quiet().await;
				} else {
					crate::test_api::wait_for_widget(
						&mut t,
						&Finder::text("Loading journal editor…"),
					)
					.await;
					reply(f.expect("entity/get", entity_arg()).await, 200, shared).await;
					read_lock(&f, None).await;
					f.chart_with(chart()).await;
					shown(&mut t, "Accounts").await;
					t.find(&button("Save draft")).unwrap();
				}
			}
		})
		.await
}

#[tokio::test]
async fn bank_follows_server_cursor_and_keeps_the_already_booked_row() {
	LocalSet::new()
		.run_until(async {
			let f = Fixture::new().await;
			let (mut t, _) = phone(&f, BANK);
			reply(
				f.expect("account/list", entity_arg()).await,
				200,
				json!([
					{"entityId":"book",
					"id":"bank",
					"name":"Checking",
					"kind":"checking",
					"currencyCode":"GBP",
					"balanceSource":"transactions",
					"balanceMinor":1200,
					"onBudget":true}
				]),
			)
			.await;
			for (cursor, next, title, booked) in [
				(None, Some("more"), "First", Some("saved")),
				(Some("more"), None, "Next", None),
			] {
				reply(
					f.ledger(
						"listBankTransactions",
						json!({"entityId":"book","accountId":"bank","cursor":cursor}),
					)
					.await,
					200,
					json!({
						"items":[{"transaction":{"id":title,
						"accountId":"bank",
						"revision":1,
						"date":MAY,
						"amountMinor":5000,
						"description":title},
						"accountName":"Checking",
						"accountCurrencyCode":"GBP",
						"payeeName":title,
						"lines":[],
						"bookedJournalId":booked}],
						"nextCursor":next
					}),
				)
				.await;
				shown(&mut t, title).await;
				if next.is_some() {
					press(&mut t, "Load more")
				}
			}
			t.find(&Finder::text("First")).unwrap();
			t.find(&Finder::text("✓ Booked")).unwrap();
			absent(&t, &button("Load more"));
		})
		.await
}

/// Native review errors are local strings. An unrecognised rule such as
/// invalidExchangeRate must keep its explanation in both the view and speech.
#[test]
fn unrecognised_local_review_reason_is_preserved() {
	let tester = WidgetTester::new(
		|| {
			crate::components::calm::primary_with_reason(
				crate::components::sketch::SketchPrimary("Post entry"),
				Some("core text".into()),
			)
		},
		390.,
		844.,
	)
	.unwrap();
	tester.get_by_text("core text").unwrap();
	let button = tester.find(&button("Post entry")).unwrap();
	assert_eq!(button.props.enabled, Some(false));
	assert_eq!(
		button.props.aria().description.as_deref(),
		Some("core text")
	);
}
