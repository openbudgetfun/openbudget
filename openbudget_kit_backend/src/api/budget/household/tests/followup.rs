//! The second review pass, one block per finding, each through the RPC:
//! reassignment under the register's rules, checked totals, account
//! defaults, tax codes, recurring date bounds, membership edges, sweep
//! counts, the company choice, document links on account delete, the
//! nightly balance check and what `entity/listSummaries` answers.

use openbudget_db::AuditEvent;
use openbudget_db::Connection;
use openbudget_db::DocumentLink;
use openbudget_db::EntityInvite;
use openbudget_db::EntityMember;
use openbudget_db::Journal;
use openbudget_db::LedgerAccount;
use openbudget_db::NewAccountValuation;
use openbudget_db::NewDocumentLink;
use openbudget_db::NewEntityMember;
use openbudget_db::NewJournal;
use openbudget_db::NewReceiptAttachment;
use openbudget_db::ReceiptAttachment;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;

use super::*;

async fn join(book: &Book, user: Id<AuthAccount>, role: &str) {
	NewEntityMember {
		entity_id: book.entity.id,
		user_id: user,
		role: role.into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.expect("member");
}

// ---- finding 5: reassignment moves lines under the register's rules ----

/// A transfer of 400 from an on-budget account in the owner's book into an
/// account of a second book of theirs, coded to `source`; `dest` is the
/// reassignment target in the first book.
struct Coded {
	book: Book,
	other: Entity,
	from: Account,
	source: Envelope,
	dest: Envelope,
}

impl Coded {
	async fn new(edit: impl FnOnce(&mut NewEntity)) -> Self {
		let (book, token) = Book::signed_in().await;
		let other = book.add_entity(edit).await;
		let from = book.add_account(|a| a.name = "Current".into()).await;
		let to = account_row(&other).insert(&book.state.db).await.expect("account");
		let source = book.add_envelope("Gifts").await;
		let dest = book.add_envelope("Presents").await;
		call_signed_in(
			&book.state,
			&token,
			"transaction",
			"createTransfer",
			json!({"input": {
				"fromAccountId": from.id.to_string(),
				"toAccountId": to.id.to_string(),
				"date": book.day(0).date_naive().to_string(),
				"fromAmountMinor": 400,
				"envelopeId": source.id.to_string(),
			}}),
		)
		.await
		.expect("transfer");
		Self { book, other, from, source, dest }
	}

	fn args(&self) -> Value {
		json!({"envelopeId": self.source.id.to_string(), "reassignToEnvelopeId": self.dest.id.to_string()})
	}

	async fn coded_to(&self) -> Option<Id<Envelope>> {
		let leg = Transaction::query().filter(|t| t.account_id.eq(self.from.id)).one(&self.book.state.db).await.unwrap();
		TransactionLine::query().filter(|l| l.transaction_id.eq(leg.id)).one(&self.book.state.db).await.unwrap().envelope_id
	}

	async fn expect_unmoved(&self) {
		assert_eq!(self.coded_to().await, Some(self.source.id));
		assert!(Envelope::query().filter(|e| e.id.eq(self.source.id)).exists(&self.book.state.db).await.unwrap());
	}
}

#[tokio::test]
async fn reassigning_a_transfer_into_a_period_locked_book_is_refused() {
	let coded = Coded::new(|e| e.accounting_mode = "ledger".into()).await;
	NewLedgerPeriodLock {
		entity_id: coded.other.id,
		lock_date: coded.book.day(0),
		set_by: coded.book.user,
	}
	.insert(&coded.book.state.db)
	.await
	.unwrap();
	let error = expect_code(coded.book.call("envelope", "delete", coded.args()).await, VALIDATION);
	assert_eq!(error.message, "The entity period lock rejects this date");
	coded.expect_unmoved().await;
}

#[tokio::test]
async fn reassigning_a_transfer_into_an_archived_book_is_refused() {
	let coded = Coded::new(|_| {}).await;
	Entity::update()
		.filter(|e| e.id.eq(coded.other.id))
		.set(|e| e.archived_at, Some(leptoskit_db::now()))
		.run(&coded.book.state.db)
		.await
		.unwrap();
	let error = expect_code(coded.book.call("envelope", "delete", coded.args()).await, VALIDATION);
	assert_eq!(error.message, "An archived entity rejects transfers");
	coded.expect_unmoved().await;
}

#[tokio::test]
async fn an_editor_of_one_book_cannot_reassign_a_transfer_that_reaches_another() {
	let coded = Coded::new(|_| {}).await;
	let editor = coded.book.stranger().await;
	join(&coded.book, editor, "editor").await;
	let error = expect_code(call(&coded.book.state, editor, "envelope", "delete", coded.args()).await, FORBIDDEN);
	assert_eq!(error.message, "Access denied.");
	coded.expect_unmoved().await;
}

#[tokio::test]
async fn the_owner_of_both_books_moves_the_transfer_and_an_envelope_book_keeps_its_revision() {
	let coded = Coded::new(|_| {}).await;
	coded.book.ok("envelope", "delete", coded.args()).await;
	assert_eq!(coded.coded_to().await, Some(coded.dest.id));
	let leg = Transaction::query().filter(|t| t.account_id.eq(coded.from.id)).one(&coded.book.state.db).await.unwrap();
	// The earlier writer stepped the revision only in ledger mode.
	assert_eq!(leg.revision, 0);
	assert_eq!(AuditEvent::query().count(&coded.book.state.db).await.unwrap(), 0);
}

#[tokio::test]
async fn a_ledger_book_records_the_move_and_steps_the_revision_once() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Food").await;
	let dest = book.add_envelope("Groceries").await;
	let spent = book.write(&account, book.day(0), -250, &[(-250, Some(&source))]).await;
	book.ok("envelope", "delete", json!({"envelopeId": source.id.to_string(), "reassignToEnvelopeId": dest.id.to_string()}))
		.await;
	let after = Transaction::query().filter(|t| t.id.eq(spent.id)).one(&book.state.db).await.unwrap();
	assert_eq!(after.revision, spent.revision + 1);
	let audits = AuditEvent::query()
		.filter(|a| a.subject_id.eq(Some(spent.id.uuid())) & a.action.eq("transactionEdited".to_owned()))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(audits, 1);
}

#[tokio::test]
async fn reassigning_a_posted_import_is_refused_until_its_book_entry_is_reversed() {
	let book = Book::with(|e| e.accounting_mode = "ledger".into()).await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Food").await;
	let dest = book.add_envelope("Groceries").await;
	let spent = book.write(&account, book.day(0), -250, &[(-250, Some(&source))]).await;
	Transaction::update()
		.filter(|t| t.id.eq(spent.id))
		.set(|t| t.external_id, Some("bank:1".to_owned()))
		.run(&book.state.db)
		.await
		.unwrap();
	NewJournal {
		entity_id: book.entity.id,
		date: spent.date,
		reference: "BANK-1".into(),
		narration: None,
		status: "posted".into(),
		source: "bankFeed".into(),
		source_transaction_id: Some(spent.id),
		source_revision: Some(spent.revision),
		posted_at: Some(leptoskit_db::now()),
		posted_by: Some(book.user),
		reversal_of_journal_id: None,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let error = expect_code(
		book.call("envelope", "delete", json!({"envelopeId": source.id.to_string(), "reassignToEnvelopeId": dest.id.to_string()}))
			.await,
		VALIDATION,
	);
	assert_eq!(error.message, "Reverse the linked book entry before changing this movement.");
	let line = TransactionLine::query().filter(|l| l.transaction_id.eq(spent.id)).one(&book.state.db).await.unwrap();
	assert_eq!(line.envelope_id, Some(source.id));
	assert!(Journal::query().filter(|j| j.source_transaction_id.eq(Some(spent.id))).exists(&book.state.db).await.unwrap());
}

// ---- finding 7: totals stay inside the safe range or fail ----

#[tokio::test]
async fn two_accounts_of_five_quadrillion_fail_the_plan_and_the_summary_instead_of_overflowing() {
	let book = Book::new().await;
	let five = 5_000_000_000_000_000;
	let first = book.add_account(|a| a.name = "First".into()).await;
	let second = book.add_account(|a| a.name = "Second".into()).await;
	book.write(&first, book.day(-40), five, &[]).await;
	book.write(&second, book.day(0), five, &[]).await;
	let month = clock::month_of(book.day(0));
	let error = expect_code(book.call("budget", "getMonth", json!({"entityId": book.eid(), "month": month})).await, VALIDATION);
	assert!(error.message.contains("safe minor-unit range"), "{}", error.message);
	let error = expect_code(book.call("entity", "listSummaries", json!({})).await, VALIDATION);
	assert!(error.message.contains("safe minor-unit range"), "{}", error.message);
}

// ---- finding 8: the earlier account contract ----

#[tokio::test]
async fn an_omitted_on_budget_flag_leaves_a_new_account_off_the_plan() {
	let book = Book::new().await;
	let created = book
		.ok(
			"account",
			"create",
			json!({"entityId": book.eid(), "name": "Current", "kind": "checking", "currencyCode": "GBP", "openingBalanceMinor": 1000}),
		)
		.await;
	assert_eq!(created["onBudget"], json!(false));
	let month = clock::month_of(book.day(0));
	let plan = book.ok("budget", "getMonth", json!({"entityId": book.eid(), "month": month})).await;
	assert_eq!(n(&plan["summary"], "readyToAssignMinor"), 0);
}

#[tokio::test]
async fn kind_and_currency_are_required_as_before() {
	let book = Book::new().await;
	let error = expect_code(
		book.call("account", "create", json!({"entityId": book.eid(), "name": "Current", "currencyCode": "GBP"})).await,
		VALIDATION,
	);
	assert!(error.message.contains("kind"), "{}", error.message);
	let error = expect_code(
		book.call("account", "create", json!({"entityId": book.eid(), "name": "Current", "kind": "checking"})).await,
		VALIDATION,
	);
	assert!(error.message.contains("currencyCode"), "{}", error.message);
	assert_eq!(Account::query().filter(|a| a.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 0);
}

#[tokio::test]
async fn a_loan_asked_onto_the_budget_is_refused_for_its_kind_before_its_history() {
	let book = Book::new().await;
	let loan = book
		.add_account(|a| {
			a.kind = "loan".into();
			a.on_budget = false;
		})
		.await;
	book.write(&loan, book.day(0), -100, &[]).await;
	let error = expect_code(book.call("account", "update", json!({"accountId": loan.id.to_string(), "onBudget": true})).await, VALIDATION);
	assert_eq!(error.message, "loan accounts cannot be on budget");
}

// ---- finding 9: tax codes come from the catalogue ----

#[tokio::test]
async fn an_invented_country_code_is_refused_and_a_real_or_universal_one_is_kept() {
	let book = Book::new().await;
	let category = book.add_category("Income", 0).await;
	let create = |code: &str| {
		json!({"categoryId": category.id.to_string(), "name": format!("Env {code}"), "taxCategoryCode": code})
	};
	let error = expect_code(book.call("envelope", "create", create("gb.ind.invented")).await, VALIDATION);
	assert_eq!(error.message, "Unknown GB tax category \"gb.ind.invented\" for individual books");
	book.ok("envelope", "create", create("gb.ind.employment")).await;
	book.ok("envelope", "create", create("universal.income.employment")).await;
}

#[tokio::test]
async fn a_country_without_a_rule_pack_names_the_missing_catalogue() {
	let book = Book::with(|e| {
		e.country_code = "KE".into();
		e.base_currency_code = "KES".into();
		e.time_zone = "Africa/Nairobi".into();
	})
	.await;
	let category = book.add_category("Income", 0).await;
	let error = expect_code(
		book.call(
			"envelope",
			"create",
			json!({"categoryId": category.id.to_string(), "name": "Pay", "taxCategoryCode": "ke.ind.salary"}),
		)
		.await,
		VALIDATION,
	);
	assert_eq!(error.message, "No tax catalog exists for KE");
}

// ---- finding 11: recurring dates stay in range ----

#[tokio::test]
async fn posting_a_schedule_further_ahead_than_tomorrow_is_refused() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = book.add_recurring(&account, None, |r| r.next_date = book.day(30)).await;
	let error = expect_code(
		book.call("recurringTransaction", "postOne", json!({"recurringTransactionId": schedule.id.to_string()})).await,
		VALIDATION,
	);
	assert_eq!(error.message, "A transaction cannot be dated after the entity today plus one");
	assert_eq!(Transaction::query().filter(|t| t.account_id.eq(account.id)).count(&book.state.db).await.unwrap(), 0);
}

#[tokio::test]
async fn a_date_past_the_supported_range_is_refused_and_a_stored_one_never_steps() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let error = expect_code(
		book.call(
			"recurringTransaction",
			"create",
			json!({"accountId": account.id.to_string(), "description": "Rent", "amountMinor": -100, "frequency": "daily", "nextDate": "+262142-12-31"}),
		)
		.await,
		VALIDATION,
	);
	assert!(error.message.contains("nextDate"), "{}", error.message);
	let error = expect_code(
		book.call(
			"recurringTransaction",
			"create",
			json!({"accountId": account.id.to_string(), "description": "Rent", "amountMinor": -100, "frequency": "daily", "nextDate": "+10000-01-01T00:00:00Z"}),
		)
		.await,
		VALIDATION,
	);
	assert!(error.message.contains("nextDate"), "{}", error.message);
	assert_eq!(RecurringTransaction::query().count(&book.state.db).await.unwrap(), 0);
	// The last day of the calendar library cannot be stepped past: a stored
	// date from before the bound is refused instead of panicking.
	let last = clock::midnight(chrono::NaiveDate::MAX);
	let error = super::super::recurring::next_occurrence("daily", last).unwrap_err();
	assert_eq!(error.message, "The recurring schedule's next date is after the supported calendar range");
	assert_eq!(super::super::recurring::next_occurrence("daily", date(9999, 12, 31)).unwrap(), date(10_000, 1, 1));
}

#[tokio::test]
async fn a_midnight_written_in_another_offset_is_not_a_utc_date() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let error = expect_code(
		book.call(
			"recurringTransaction",
			"create",
			json!({"accountId": account.id.to_string(), "description": "Rent", "amountMinor": -100, "frequency": "monthly", "nextDate": "2026-01-01T01:00:00+01:00"}),
		)
		.await,
		VALIDATION,
	);
	assert_eq!(error.message, "nextDate must be a UTC calendar date");
}

// ---- finding 13: membership edges ----

#[tokio::test]
async fn two_invites_for_the_last_seat_admit_only_one_person() {
	let (book, _) = Book::signed_in().await;
	for _ in 0..48 {
		let filler = book.stranger().await;
		join(&book, filler, "viewer").await;
	}
	// The owner and 48 members: one seat left under the cap of 50 people,
	// so of two invitations issued now only the first to arrive may join.
	let first = book.ok("member", "invite", json!({"entityId": book.eid(), "role": "viewer"})).await;
	let second = book.ok("member", "invite", json!({"entityId": book.eid(), "role": "viewer"})).await;
	let (a, b) = (book.stranger().await, book.stranger().await);
	call(&book.state, a, "member", "acceptInvite", json!({"token": s(&first, "token")})).await.expect("first joins");
	let error = expect_code(
		call(&book.state, b, "member", "acceptInvite", json!({"token": s(&second, "token")})).await,
		VALIDATION,
	);
	assert_eq!(error.message, "This budget is full.");
	let members = EntityMember::query().filter(|m| m.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap();
	assert_eq!(members, 49);
	let open = EntityInvite::query()
		.filter(|i| i.entity_id.eq(book.entity.id) & i.accepted_at.is_null())
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(open, 1);
}

#[tokio::test]
async fn a_member_row_claiming_owner_is_shown_and_managed_as_a_viewer() {
	let book = Book::new().await;
	let claimed = book.stranger().await;
	join(&book, claimed, "owner").await;
	let people = book.ok("member", "list", json!({"entityId": book.eid()})).await;
	let row = people.as_array().unwrap().iter().find(|p| p["userId"] == json!(claimed.to_string())).unwrap().clone();
	assert_eq!(row["role"], json!("viewer"));
	let admin = book.stranger().await;
	join(&book, admin, "admin").await;
	call(&book.state, admin, "member", "remove", json!({"entityId": book.eid(), "userId": claimed.to_string()}))
		.await
		.expect("an admin manages a viewer");
	assert!(!EntityMember::query().filter(|m| m.user_id.eq(claimed)).exists(&book.state.db).await.unwrap());
}

#[tokio::test]
async fn an_email_bound_invite_needs_a_verified_address() {
	let book = Book::new().await;
	let address = format!("guest-{}@openbudget.test", uuid::Uuid::new_v4().simple());
	let invite = book.ok("member", "invite", json!({"entityId": book.eid(), "role": "viewer", "email": address})).await;
	let guest = new_user_with_email(&book.state, &address).await;
	// The sign-in crate writes its own tables only; an address named but
	// never proved (an earlier sign-up, an abandoned add) is a row with no
	// `verified_at`, made here directly.
	let tx = book.state.db.system("household-test").begin().await.unwrap();
	tx.execute(openbudget_db::Statement {
		sql: "UPDATE auth_emails SET verified_at = NULL WHERE account_id = ?1".into(),
		args: vec![openbudget_db::Value::Uuid(guest.uuid())],
	})
	.await
	.unwrap();
	tx.commit().await.unwrap();
	let error = expect_code(call(&book.state, guest, "member", "acceptInvite", json!({"token": s(&invite, "token")})).await, FORBIDDEN);
	assert_eq!(error.message, "This invitation is for another email address.");
	let people = book.ok("member", "list", json!({"entityId": book.eid()})).await;
	assert_eq!(people.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn an_email_measured_in_utf16_units_like_the_earlier_server() {
	let book = Book::new().await;
	// 120 two-byte characters: 240 bytes but 120 UTF-16 units, plus the domain.
	let local: String = std::iter::repeat_n('é', 120).collect();
	let address = format!("{local}@openbudget.test");
	assert!(address.len() > 254 && address.encode_utf16().count() <= 254);
	book.ok("member", "invite", json!({"entityId": book.eid(), "role": "viewer", "email": address})).await;
}

// ---- finding 18: the sweep says what it left behind ----

#[tokio::test]
async fn the_sweep_counts_a_capped_schedule_and_keeps_counts_from_before_a_failure() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	// A daily schedule 150 days behind posts the cap and stays due.
	book.add_recurring(&account, None, |r| {
		r.frequency = "daily".into();
		r.next_date = book.day(-150);
	})
	.await;
	let report = crate::api::budget::post_due_for_every_entity(&book.state.db).await;
	assert_eq!(report.posted, super::super::recurring::MAX_OCCURRENCES_PER_RUN);
	assert_eq!(report.capped, 1);
	assert_eq!(report.failed, 0);
	// A dollar schedule whose only quote is twenty days old: the first
	// occurrences find it inside the seven-day window and post, the later
	// ones fail. What posted stays posted and counted; the schedule is one
	// failure and stays due.
	let other = Book::new().await;
	let dollars = other
		.add_account(|a| {
			a.currency_code = "USD".into();
			a.name = "Dollars".into();
		})
		.await;
	other.seed_market_rate("USD", "GBP", other.day(-20), "1", "0.8").await;
	let schedule = other
		.add_recurring(&dollars, None, |r| {
			r.frequency = "daily".into();
			r.next_date = other.day(-16);
		})
		.await;
	let report = crate::api::budget::post_due_for_every_entity(&other.state.db).await;
	let written = Transaction::query().filter(|t| t.account_id.eq(dollars.id)).count(&other.state.db).await.unwrap();
	assert!(report.posted > 0, "{report:?}");
	assert_eq!(report.posted as u64, written);
	assert_eq!((report.failed, report.capped, report.failed_entities), (1, 0, 0));
	let left = RecurringTransaction::query().filter(|r| r.id.eq(schedule.id)).one(&other.state.db).await.unwrap();
	assert!(left.next_date < other.day(0) && left.next_date > schedule.next_date);
}

// ---- finding 16: a company starts in ledger mode ----

#[tokio::test]
async fn a_new_company_starts_in_ledger_mode_with_a_chart_and_a_person_in_envelope_mode() {
	let book = Book::new().await;
	let create = |kind: &str| json!({"name": kind, "kind": kind, "countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London"});
	let company = book.ok("entity", "create", create("company")).await;
	assert_eq!(company["accountingMode"], json!("ledger"));
	let id: Id<Entity> = s(&company, "id").parse().unwrap();
	assert!(LedgerAccount::query().filter(|l| l.entity_id.eq(id)).count(&book.state.db).await.unwrap() > 0);
	let person = book.ok("entity", "create", create("individual")).await;
	assert_eq!(person["accountingMode"], json!("envelope"));
	let id: Id<Entity> = s(&person, "id").parse().unwrap();
	assert_eq!(LedgerAccount::query().filter(|l| l.entity_id.eq(id)).count(&book.state.db).await.unwrap(), 0);
}

// ---- account delete removes its document links, keeping the documents ----

#[tokio::test]
async fn deleting_an_account_removes_its_document_links_and_keeps_the_documents() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let keep = book.add_account(|a| a.name = "Savings".into()).await;
	let spent = book.write(&account, book.day(0), -250, &[]).await;
	let kept = book.write(&keep, book.day(0), -10, &[]).await;
	let document = NewReceiptAttachment {
		entity_id: book.entity.id,
		journal_id: None,
		file_name: "receipt.pdf".into(),
		mime_type: "application/pdf".into(),
		size_bytes: 3,
		expires_at: None,
		inbox_upload: true,
		inbox_kept_at: Some(leptoskit_db::now()),
		digest: None,
		storage_path: None,
		optimized: false,
		original_size_bytes: None,
		review: None,
		title: None,
		page_count: None,
		read_date: None,
		read: false,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	for (transaction_id, account_id) in [(Some(spent.id), None), (None, Some(account.id)), (Some(kept.id), None)] {
		NewDocumentLink {
			entity_id: book.entity.id,
			document_id: document.id,
			transaction_id,
			account_id,
			suggested: false,
		}
		.insert(&book.state.db)
		.await
		.unwrap();
	}
	book.ok("account", "delete", json!({"accountId": account.id.to_string()})).await;
	let links = DocumentLink::query().filter(|l| l.entity_id.eq(book.entity.id)).all(&book.state.db).await.unwrap();
	assert_eq!(links.len(), 1);
	assert_eq!(links[0].transaction_id, Some(kept.id));
	assert!(ReceiptAttachment::query().filter(|r| r.id.eq(document.id)).exists(&book.state.db).await.unwrap());
}

// ---- the nightly balance check ----

#[tokio::test]
async fn the_nightly_check_repairs_a_drifted_transactions_balance_and_leaves_other_sources_alone() {
	let book = Book::new().await;
	let current = book.add_account(|_| {}).await;
	book.write(&current, book.day(0), 700, &[]).await;
	let house = book
		.add_account(|a| {
			a.kind = "property".into();
			a.balance_source = "valuations".into();
			a.on_budget = false;
			a.balance_minor = 123;
		})
		.await;
	NewAccountValuation {
		account_id: house.id,
		valuation_date: book.day(-1),
		value_minor: 999,
		source: "manual".into(),
		note: None,
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	// The connection column carries no foreign key; the id alone marks the
	// account as one whose balance a bank reports.
	let linked = book
		.add_account(|a| {
			a.name = "Bank".into();
			a.balance_minor = 5_000;
			a.plaid_account_id = Some("acc".into());
			a.plaid_connection_id = Some(Id::from_uuid(uuid::Uuid::now_v7()));
		})
		.await;
	// Drift: the cache says 1 000 where the movements say 700.
	Account::update()
		.filter(|a| a.id.eq(current.id))
		.set(|a| a.balance_minor, 1_000)
		.run(&book.state.db)
		.await
		.unwrap();
	let at = date(2026, 12, 21) + Duration::hours(3);
	let check = crate::api::budget::register::verify::verify_balances(&book.state, at).await.unwrap();
	assert_eq!(check.repaired, 1);
	assert_eq!(check.failed, 0);
	assert_eq!(book.reload(current.id).await.balance_minor, 700);
	assert_eq!(book.reload(house.id).await.balance_minor, 123);
	assert_eq!(book.reload(linked.id).await.balance_minor, 5_000);
	let audit = AuditEvent::query()
		.filter(|a| a.subject_id.eq(Some(current.id.uuid())) & a.action.eq("balanceRepaired".to_owned()))
		.one(&book.state.db)
		.await
		.unwrap();
	let payload: Value = serde_json::from_str(&audit.payload_json).unwrap();
	assert_eq!((payload["cached"].clone(), payload["actual"].clone()), (json!(1_000), json!(700)));
	// A second run finds nothing to do.
	assert_eq!(crate::api::budget::register::verify::verify_balances(&book.state, at).await.unwrap().repaired, 0);
	// Outside 03:00 UTC the job does nothing.
	Account::update().filter(|a| a.id.eq(current.id)).set(|a| a.balance_minor, 1).run(&book.state.db).await.unwrap();
	let idle = crate::api::budget::nightly_balance_check(&book.state, date(2026, 12, 21) + Duration::hours(9)).await.unwrap();
	assert_eq!(idle, crate::background::Report::default());
	assert_eq!(book.reload(current.id).await.balance_minor, 1);
}

// ---- what `entity/listSummaries` answers ----

/// The app's budget list makes separate reads for counts and converted
/// totals; this pins everything one `listSummaries` call already answers
/// per book, so it can use it instead.
#[tokio::test]
async fn list_summaries_answers_every_headline_figure_per_book_in_one_call() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let envelope = book.add_envelope("Rent").await;
	book.write(&account, book.day(0), 1_000, &[]).await;
	book.write(&account, book.day(0), -300, &[]).await;
	book.write(&account, book.day(0), -50, &[(-50, Some(&envelope))]).await;
	book.add_recurring(&account, None, |r| r.next_date = book.day(0)).await;
	let summaries = book.ok("entity", "listSummaries", json!({})).await;
	let list = summaries.as_array().unwrap();
	assert_eq!(list.len(), 1);
	let one = &list[0];
	let keys: Vec<&str> = one.as_object().unwrap().keys().map(String::as_str).collect();
	let mut sorted = keys.clone();
	sorted.sort_unstable();
	assert_eq!(
		sorted,
		[
			"dueRecurringCount",
			"entity",
			"month",
			"netWorthComplete",
			"netWorthMinor",
			"overspentEnvelopeCount",
			"pendingProposalCount",
			"readyToAssignMinor",
			"role",
			"uncategorizedCount",
		]
	);
	assert_eq!(one["entity"]["id"], json!(book.eid()));
	assert_eq!(n(one, "month"), i64::from(clock::month_of(book.day(0))));
	assert_eq!(n(one, "netWorthMinor"), 650);
	assert_eq!(one["netWorthComplete"], json!(true));
	assert_eq!(n(one, "readyToAssignMinor"), 700);
	assert_eq!(n(one, "overspentEnvelopeCount"), 1);
	assert_eq!(n(one, "uncategorizedCount"), 1);
	assert_eq!(n(one, "dueRecurringCount"), 1);
	assert_eq!(n(one, "pendingProposalCount"), 0);
	assert_eq!(one["role"], json!("owner"));
}

/// A concurrent winner advances the schedule, so the loser re-reads it
/// under its lock and skips. An occurrence already posted while the
/// schedule still names its date is inconsistent data instead: the sweep
/// counts it as a failure every run, and a manual post says why, rather
/// than either writing a second copy or skipping in silence.
#[tokio::test]
async fn an_occurrence_posted_without_its_schedule_advancing_is_reported_not_skipped() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let schedule = book.add_recurring(&account, None, |r| r.next_date = book.day(0)).await;
	let report = crate::api::budget::post_due_for_every_entity(&book.state.db).await;
	assert_eq!((report.posted, report.failed), (1, 0));
	// Put the schedule back on the date it already posted.
	RecurringTransaction::update()
		.filter(|r| r.id.eq(schedule.id))
		.set(|r| r.next_date, schedule.next_date)
		.run(&book.state.db)
		.await
		.unwrap();
	for _ in 0..2 {
		let report = crate::api::budget::post_due_for_every_entity(&book.state.db).await;
		assert_eq!((report.posted, report.failed, report.capped), (0, 1, 0));
	}
	let error = expect_code(
		book.call("recurringTransaction", "postOne", json!({"recurringTransactionId": schedule.id.to_string()})).await,
		VALIDATION,
	);
	assert_eq!(
		error.message,
		"The recurring occurrence was posted concurrently but its schedule did not advance; retry after repairing the schedule"
	);
	let posted = Transaction::query().filter(|t| t.recurring_transaction_id.eq(Some(schedule.id))).count(&book.state.db).await.unwrap();
	assert_eq!(posted, 1);
	assert_eq!(book.reload(account.id).await.balance_minor, -1000);
}
