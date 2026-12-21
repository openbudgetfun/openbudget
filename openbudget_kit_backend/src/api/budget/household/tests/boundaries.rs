//! Review findings on book boundaries, each through the RPC: deleting an
//! account whose transfers reach another budget, a caller whose role went
//! away before the write ran, an envelope deleted under a schedule, and a
//! personal book deleted under a business that links to it.

use openbudget_db::EntityMember;
use openbudget_db::NewEntityMember;
use serde_json::Value;
use serde_json::json;

use super::*;

/// Owner `book` with a second book of their own, a transfer of 400 from an
/// account in the first into an account in the second, and the owner's
/// session for the register.
struct Across {
	book: Book,
	other: Entity,
	from: Account,
	to: Account,
}

impl Across {
	async fn new(edit: impl FnOnce(&mut NewEntity)) -> Self {
		let (book, token) = Book::signed_in().await;
		let other = book.add_entity(edit).await;
		let from = book.add_account(|a| a.name = "Current".into()).await;
		let to = account_row(&other).insert(&book.state.db).await.expect("account");
		let reply = call_signed_in(
			&book.state,
			&token,
			"transaction",
			"createTransfer",
			json!({"input": {
				"fromAccountId": from.id.to_string(),
				"toAccountId": to.id.to_string(),
				"date": book.day(0).date_naive().to_string(),
				"fromAmountMinor": 400,
			}}),
		)
		.await;
		reply.expect("transfer");
		Self { book, other, from, to }
	}

	fn delete_args(&self) -> Value {
		json!({"accountId": self.from.id.to_string()})
	}

	async fn legs(&self) -> Vec<Transaction> {
		Transaction::query()
			.filter(|t| t.account_id.in_list(vec![self.from.id, self.to.id]))
			.all(&self.book.state.db)
			.await
			.expect("legs")
	}

	async fn link_count(&self) -> usize {
		let ids: Vec<Id<Transaction>> = self.legs().await.iter().map(|t| t.id).collect();
		if ids.is_empty() {
			return 0;
		}
		Transfer::query()
			.filter(|t| t.from_transaction_id.in_list(ids.clone()) | t.to_transaction_id.in_list(ids))
			.count(&self.book.state.db)
			.await
			.expect("links") as usize
	}

	/// Nothing moved: both accounts, both legs, the link and both balances.
	async fn expect_untouched(&self) {
		assert_eq!(self.book.reload(self.from.id).await.balance_minor, -400);
		assert_eq!(self.book.reload(self.to.id).await.balance_minor, 400);
		assert_eq!(self.legs().await.len(), 2);
		assert_eq!(self.link_count().await, 1);
		self.book.expect_balances_consistent().await;
	}

	async fn other_leg(&self) -> Transaction {
		Transaction::query()
			.filter(|t| t.account_id.eq(self.to.id))
			.one(&self.book.state.db)
			.await
			.expect("other leg")
	}
}

async fn join(book: &Book, entity: Id<Entity>, user: Id<AuthAccount>, role: &str) {
	NewEntityMember {
		entity_id: entity,
		user_id: user,
		role: role.into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.expect("member");
}

// ---- finding 1: deleting an account never changes a book the caller
// cannot edit, nor one whose rules forbid it ----

#[tokio::test]
async fn an_editor_of_one_book_cannot_delete_an_account_whose_transfer_reaches_another() {
	let across = Across::new(|_| {}).await;
	let editor = across.book.stranger().await;
	join(&across.book, across.book.entity.id, editor, "editor").await;
	let error = expect_code(call(&across.book.state, editor, "account", "delete", across.delete_args()).await, FORBIDDEN);
	assert_eq!(error.message, "Access denied.");
	across.expect_untouched().await;
}

#[tokio::test]
async fn a_period_lock_on_the_other_book_refuses_the_delete() {
	let across = Across::new(|e| e.accounting_mode = "ledger".into()).await;
	NewLedgerPeriodLock {
		entity_id: across.other.id,
		lock_date: across.book.day(0),
		set_by: across.book.user,
	}
	.insert(&across.book.state.db)
	.await
	.expect("lock");
	let error = expect_code(across.book.call("account", "delete", across.delete_args()).await, VALIDATION);
	assert_eq!(error.message, "The entity period lock rejects this date");
	across.expect_untouched().await;
}

#[tokio::test]
async fn a_reconciled_leg_in_the_other_book_refuses_the_delete() {
	let across = Across::new(|_| {}).await;
	let leg = across.other_leg().await;
	Transaction::update()
		.filter(|t| t.id.eq(leg.id))
		.set(|t| t.status, "reconciled".to_owned())
		.run(&across.book.state.db)
		.await
		.expect("reconcile");
	let error = expect_code(across.book.call("account", "delete", across.delete_args()).await, VALIDATION);
	assert_eq!(error.message, "A reconciled transaction unlocks before deletion");
	across.expect_untouched().await;
}

#[tokio::test]
async fn an_archived_other_book_refuses_the_delete() {
	let across = Across::new(|_| {}).await;
	Entity::update()
		.filter(|e| e.id.eq(across.other.id))
		.set(|e| e.archived_at, Some(leptoskit_db::now()))
		.run(&across.book.state.db)
		.await
		.expect("archive");
	expect_code(across.book.call("account", "delete", across.delete_args()).await, VALIDATION);
	across.expect_untouched().await;
}

#[tokio::test]
async fn the_owner_of_both_books_deletes_the_account_and_the_other_leg_with_it() {
	let across = Across::new(|e| e.accounting_mode = "ledger".into()).await;
	across.book.ok("account", "delete", across.delete_args()).await;
	assert!(!Account::query().filter(|a| a.id.eq(across.from.id)).exists(&across.book.state.db).await.unwrap());
	assert_eq!(across.book.reload(across.to.id).await.balance_minor, 0);
	assert!(across.legs().await.is_empty());
	// The other book keeps books: its leg's removal is audited there.
	let audits = openbudget_db::AuditEvent::query()
		.filter(|a| a.entity_id.eq(across.other.id) & a.action.eq("transactionDeleted".to_owned()))
		.count(&across.book.state.db)
		.await
		.unwrap();
	assert_eq!(audits, 1);
	across.book.expect_balances_consistent().await;
}

// ---- finding 2: the role is read again once the write holds the book ----

/// A member removed while their cached access would still say yes. The
/// household check reads the database, so every family refuses at once and
/// writes nothing.
#[tokio::test]
async fn a_removed_admin_is_refused_by_every_household_write_family() {
	let book = Book::new().await;
	let editor = book.stranger().await;
	join(&book, book.entity.id, editor, "admin").await;
	let account = book.add_account(|a| a.name = "Current".into()).await;
	let envelope = book.add_envelope("Rent").await;
	book.add_recurring(&account, None, |_| {}).await;
	// A read first, so any cache holds the editor's role.
	call(&book.state, editor, "account", "list", json!({"entityId": book.eid()})).await.expect("read");
	EntityMember::query()
		.filter(|m| m.entity_id.eq(book.entity.id) & m.user_id.eq(editor))
		.delete(&book.state.db)
		.await
		.expect("remove");
	let writes = [
		("account", "update", json!({"accountId": account.id.to_string(), "name": "Mine"})),
		("category", "create", json!({"entityId": book.eid(), "name": "Planted"})),
		("budget", "setAllocations", json!({"entityId": book.eid(), "month": 202612, "allocations": [
			{"envelopeId": envelope.id.to_string(), "allocatedMinor": 100},
		]})),
		("recurringTransaction", "postDue", json!({"entityId": book.eid()})),
		("member", "invite", json!({"entityId": book.eid(), "role": "viewer"})),
	];
	for (endpoint, method, args) in writes {
		let result = call(&book.state, editor, endpoint, method, args).await;
		assert!(result.is_err(), "/{endpoint}/{method} accepted a removed member");
	}
	assert_eq!(book.reload(account.id).await.name, "Current");
	assert_eq!(Category::query().filter(|c| c.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 1);
	assert_eq!(MonthlyAllocation::query().filter(|m| m.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 0);
	assert_eq!(Transaction::query().filter(|t| t.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 0);
	assert_eq!(
		openbudget_db::EntityInvite::query().filter(|i| i.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(),
		0
	);
}

// ---- finding 3: an envelope deleted under a schedule ----

#[tokio::test]
async fn deleting_the_envelope_of_tomorrows_schedule_posts_it_uncoded_and_the_plan_shows_every_amount() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let envelope = book.add_envelope("Gym").await;
	let tomorrow = book.day(1);
	let schedule = book
		.add_recurring(&account, Some(&envelope), |r| {
			r.next_date = tomorrow;
			r.amount_minor = -3_000;
		})
		.await;
	book.ok("envelope", "delete", json!({"envelopeId": envelope.id.to_string()})).await;
	let stored = RecurringTransaction::query().filter(|r| r.id.eq(schedule.id)).one(&book.state.db).await.unwrap();
	assert_eq!(stored.envelope_id, None, "the schedule still names a deleted envelope");

	let posted = book.ok("recurringTransaction", "postOne", json!({"recurringTransactionId": schedule.id.to_string()})).await;
	let lines = openbudget_db::TransactionLine::query()
		.filter(|l| l.transaction_id.eq(Id::<Transaction>::from_uuid(uuid::Uuid::parse_str(&s(&posted, "id")).unwrap())))
		.all(&book.state.db)
		.await
		.unwrap();
	assert!(lines.iter().all(|l| l.envelope_id.is_none()), "{lines:?}");

	let month = clock::month_of(tomorrow);
	let view = book.ok("budget", "getMonth", json!({"entityId": book.eid(), "month": month})).await;
	let shown: i64 = view["envelopes"].as_array().unwrap().iter().map(|r| n(r, "activityMinor")).sum();
	assert_eq!(n(&view["summary"], "activityMinor"), shown, "the plan totals an envelope it does not show");
	assert_eq!(n(&view["summary"], "uncategorizedMinor"), -3_000);
}

#[tokio::test]
async fn a_schedule_naming_a_missing_or_foreign_payee_or_envelope_posts_without_them() {
	let book = Book::new().await;
	let other = book.sibling().await;
	let account = book.add_account(|_| {}).await;
	let foreign_envelope = other.add_envelope("Theirs").await;
	let gone = book.add_payee("Gone").await;
	let schedule = book.add_recurring(&account, None, |_| {}).await;
	// Rows the API never writes, as left by older data: a foreign envelope
	// and a payee deleted without its schedule.
	RecurringTransaction::update()
		.filter(|r| r.id.eq(schedule.id))
		.set(|r| r.envelope_id, Some(foreign_envelope.id))
		.set(|r| r.payee_id, Some(gone.id))
		.run(&book.state.db)
		.await
		.unwrap();
	Payee::query().filter(|p| p.id.eq(gone.id)).delete(&book.state.db).await.unwrap();

	let posted = book.ok("recurringTransaction", "postOne", json!({"recurringTransactionId": schedule.id.to_string()})).await;
	assert!(posted["payeeId"].is_null());
	let tid = Id::<Transaction>::from_uuid(uuid::Uuid::parse_str(&s(&posted, "id")).unwrap());
	let lines = openbudget_db::TransactionLine::query().filter(|l| l.transaction_id.eq(tid)).all(&book.state.db).await.unwrap();
	assert!(lines.iter().all(|l| l.envelope_id.is_none()), "{lines:?}");
	let stored = RecurringTransaction::query().filter(|r| r.id.eq(schedule.id)).one(&book.state.db).await.unwrap();
	assert_eq!((stored.payee_id, stored.envelope_id), (None, None));
}

#[tokio::test]
async fn deleting_a_schedule_unlinks_only_its_own_books_transactions() {
	let book = Book::new().await;
	let other = book.sibling().await;
	let account = book.add_account(|_| {}).await;
	let schedule = book.add_recurring(&account, None, |_| {}).await;
	let theirs = other.add_account(|_| {}).await;
	let foreign = other.write(&theirs, other.day(0), -100, &[]).await;
	// A malformed foreign row pointing at this schedule keeps its link.
	Transaction::update()
		.filter(|t| t.id.eq(foreign.id))
		.set(|t| t.recurring_transaction_id, Some(schedule.id))
		.run(&book.state.db)
		.await
		.unwrap();
	book.ok("recurringTransaction", "delete", json!({"recurringTransactionId": schedule.id.to_string()})).await;
	let kept = Transaction::query().filter(|t| t.id.eq(foreign.id)).one(&book.state.db).await.unwrap();
	assert_eq!(kept.recurring_transaction_id, Some(schedule.id));
}

// ---- finding 10: a deleted personal book leaves no link behind ----

#[tokio::test]
async fn deleting_a_personal_book_clears_the_link_of_a_business_that_named_it() {
	let book = Book::new().await;
	let business = book
		.ok(
			"entity",
			"create",
			json!({
				"name": "Ltd",
				"kind": "company",
				"countryCode": "GB",
				"baseCurrencyCode": "GBP",
				"timeZone": "Europe/London",
				"linkedPersonalEntityId": book.eid(),
			}),
		)
		.await;
	assert_eq!(s(&business, "linkedPersonalEntityId"), book.eid());
	book.ok("entity", "delete", json!({"entityId": book.eid(), "confirmName": book.entity.name})).await;
	let after = book.ok("entity", "get", json!({"entityId": s(&business, "id")})).await;
	assert!(after["linkedPersonalEntityId"].is_null(), "{after}");
}
