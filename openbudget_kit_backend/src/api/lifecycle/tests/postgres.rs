//! Account deletion races on PostgreSQL. `recovery/rehearse.py` runs them
//! serially in a disposable database. Each test holds a row with a separate
//! transaction, starts the racing requests on a multi-thread runtime, waits
//! until PostgreSQL reports them blocked on that lock, then releases them.

use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::Entitlement;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::NewEntityMember;
use openbudget_db::NewPlaidConnection;
use openbudget_db::ObjectBlob;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::Tx;
use openbudget_db::Value as Sql;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::api::lifecycle::deletion::RENEWING_SUBSCRIPTION;

async fn database() -> Db {
	// The harness's private Unix socket is the only transport.
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	let token = folder.strip_prefix("/tmp/native-history-").unwrap();
	assert!(!token.is_empty() && token.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
	let directory = std::path::Path::new(&folder);
	assert_eq!(directory.canonicalize().unwrap(), directory);
	let name = std::env::var("HISTORY_DB").unwrap();
	let suffix = name.strip_prefix("synthetic_history_").unwrap();
	assert!(suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()));
	let socket = folder.replace('/', "%2F");
	let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
	openbudget_db::connect_and_migrate(&url, 6).await.unwrap()
}

async fn pg_state() -> BackendState {
	state_in(database().await, |_| None)
}

/// Holds `sql` (a locking statement on one row) until committed.
async fn hold(state: &BackendState, sql: &str, id: uuid::Uuid) -> Tx {
	let tx = state.db.begin().await.unwrap();
	tx.execute(Statement {
		sql: sql.into(),
		args: vec![Sql::Uuid(id)],
	})
	.await
	.unwrap();
	tx
}

/// Whether `text` matches a SQL `LIKE` pattern made of `%` and literals.
fn like(text: &str, pattern: &str) -> bool {
	let parts: Vec<&str> = pattern.split('%').collect();
	let mut rest = text;
	for (i, part) in parts.iter().enumerate() {
		if part.is_empty() {
			continue;
		}
		if i == 0 {
			let Some(after) = rest.strip_prefix(part) else {
				return false;
			};
			rest = after;
		} else if let Some(at) = rest.find(part) {
			rest = &rest[at + part.len()..];
		} else {
			return false;
		}
	}
	parts.last().is_some_and(|last| last.is_empty() || text.ends_with(last))
}

// A delay proves nothing. Ask PostgreSQL on another connection until, for
// each `(pattern, count)`, exactly `count` sessions wait on a lock while
// running a statement like `pattern`. A request in `pending` that finishes
// first fails the test at once: it never waited on the held lock.
async fn waiting<T>(state: &BackendState, expected: &[(&str, usize)], pending: &[&tokio::task::JoinHandle<T>]) {
	let query = "SELECT query FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query NOT LIKE '%pg_stat_activity%'";
	let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
	loop {
		for request in pending {
			assert!(
				!request.is_finished(),
				"a request finished while the lock was held: it did not wait for it"
			);
		}
		let rows = state
			.db
			.fetch(Statement {
				sql: query.into(),
				args: vec![],
			})
			.await
			.unwrap();
		let queries: Vec<String> = rows
			.iter()
			.filter_map(|row| match &row[0] {
				Sql::Text(text) => Some(text.clone()),
				_ => None,
			})
			.collect();
		if expected
			.iter()
			.all(|(pattern, count)| queries.iter().filter(|q| like(q, pattern)).count() == *count)
		{
			return;
		}
		assert!(
			std::time::Instant::now() < deadline,
			"the requests never waited as expected {expected:?}; waiting now: {queries:?}"
		);
		tokio::time::sleep(std::time::Duration::from_millis(10)).await;
	}
}

type Pending = tokio::task::JoinHandle<Result<Value, Refusal>>;

fn start(state: &BackendState, token: &str, endpoint: &'static str, method: &'static str, args: Value) -> Pending {
	let (state, token) = (state.clone(), token.to_owned());
	tokio::spawn(async move { rpc(&state, Some(&token), endpoint, method, args).await })
}

fn delete(state: &BackendState, person: &Person) -> Pending {
	start(state, &person.token, "settings", "deleteAccount", json!({}))
}

const ENTITY_LOCK: &str = "SELECT id FROM entity WHERE id=$1 FOR UPDATE";

/// The Money guide's per-owner lock, which a deletion takes first.
const GUIDE_LOCK: &str = "%pg_advisory_xact_lock%";

async fn transactions_in(state: &BackendState, entity: Id<Entity>) -> Vec<Transaction> {
	Transaction::query()
		.filter(|t| t.entity_id.eq(entity))
		.all(&state.db)
		.await
		.unwrap()
}

async fn checking(state: &BackendState, entity: Id<Entity>) -> Id<openbudget_db::Account> {
	openbudget_db::Account::query()
		.filter(|a| a.entity_id.eq(entity))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap()
		.id
}

/// Two deletions of one account that start together both end with the
/// account deleted; the bank link is queued for revocation once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_deletions_racing_both_end_with_the_account_deleted() {
	let state = pg_state().await;
	let leaver = sign_up(&state).await;
	let mine = create_book(&state, &leaver, "Mine", "individual").await;
	let mine_id: Id<Entity> = id_of(&mine);
	let link = NewPlaidConnection {
		entity_id: mine_id,
		plaid_item_id: format!("item-{}", uuid::Uuid::new_v4()),
		access_token_ciphertext: Some("ciphertext".into()),
		access_token_nonce: Some("nonce".into()),
		plaid_institution_id: None,
		institution_name: None,
		transactions_cursor: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.unwrap();

	let gate = hold(&state, ENTITY_LOCK, mine_id.uuid()).await;
	let first = delete(&state, &leaver);
	let second = delete(&state, &leaver);
	// One deletion waits on the budget, the other behind it on the
	// person's own lock: neither has removed anything yet.
	waiting(
		&state,
		&[(GUIDE_LOCK, 1), ("%FROM \"entity\"%FOR UPDATE%", 1)],
		&[&first, &second],
	)
	.await;
	assert!(account_exists(&state, leaver.user).await);
	gate.commit().await.unwrap();

	assert_eq!(ok(first.await.unwrap()), Value::Null);
	assert_eq!(ok(second.await.unwrap()), Value::Null);
	assert!(!account_exists(&state, leaver.user).await);
	assert!(transactions_in(&state, mine_id).await.is_empty());
	let queued = ObjectBlob::query()
		.filter(|b| b.storage_path.eq(format!("internal/plaid-revocations/{}", link.id)))
		.count(&state.db)
		.await
		.unwrap();
	assert_eq!(queued, 1, "the revocation is queued once and kept for the retry job");
}

/// A deletion racing a write to the person's own budget: whichever goes
/// first, nothing of the budget remains and the write is never half-applied.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_deletion_racing_a_write_to_an_owned_budget_leaves_nothing_behind() {
	let state = pg_state().await;
	let leaver = sign_up(&state).await;
	let mine = create_book(&state, &leaver, "Mine", "individual").await;
	let mine_id: Id<Entity> = id_of(&mine);
	let account = checking(&state, mine_id).await;

	let gate = hold(&state, ENTITY_LOCK, mine_id.uuid()).await;
	let write = start(
		&state,
		&leaver.token,
		"transaction",
		"create",
		json!({"input": {
			"accountId": account,
			"date": "2026-06-10",
			"amountMinor": -4500,
			"description": "Groceries",
			"lines": [{"amountMinor": -4500}],
		}}),
	);
	let deletion = delete(&state, &leaver);
	waiting(&state, &[("%FOR%UPDATE%", 2)], &[&write, &deletion]).await;
	assert!(account_exists(&state, leaver.user).await);
	gate.commit().await.unwrap();

	let written = write.await.unwrap();
	ok(deletion.await.unwrap());
	if let Err(refusal) = &written {
		// The deletion went first: the budget or the session is gone.
		assert!(
			["NotFoundException", "ForbiddenException", AUTH_REQUIRED].contains(&refusal.code.as_str()),
			"{refusal:?}"
		);
	}
	assert!(!account_exists(&state, leaver.user).await);
	assert!(transactions_in(&state, mine_id).await.is_empty());
	assert_eq!(
		Entity::query()
			.filter(|e| e.id.eq(mine_id))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
}

/// A deletion racing the person's own write in someone else's budget: the
/// write either lands whole before the deletion or is refused after it; the
/// other owner's budget stays and the membership ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_deletion_racing_a_write_in_a_shared_budget_keeps_the_other_owners_data() {
	let state = pg_state().await;
	let leaver = sign_up(&state).await;
	let friend = sign_up(&state).await;
	let theirs = create_book(&state, &friend, "Friend's", "individual").await;
	let theirs_id: Id<Entity> = id_of(&theirs);
	NewEntityMember {
		entity_id: theirs_id,
		user_id: leaver.user,
		role: "editor".into(),
		invited_by_id: Some(friend.user),
	}
	.insert(&state.db)
	.await
	.unwrap();
	let account = checking(&state, theirs_id).await;
	let before = transactions_in(&state, theirs_id).await.len();

	let gate = hold(&state, ENTITY_LOCK, theirs_id.uuid()).await;
	let write = start(
		&state,
		&leaver.token,
		"transaction",
		"create",
		json!({"input": {
			"accountId": account,
			"date": "2026-06-10",
			"amountMinor": -700,
			"description": "Shared shop",
			"lines": [{"amountMinor": -700}],
		}}),
	);
	let deletion = delete(&state, &leaver);
	waiting(&state, &[("%FOR%UPDATE%", 2)], &[&write, &deletion]).await;
	assert!(account_exists(&state, leaver.user).await);
	gate.commit().await.unwrap();

	let written = write.await.unwrap();
	ok(deletion.await.unwrap());
	let after = transactions_in(&state, theirs_id).await;
	match written {
		Ok(_) => assert_eq!(after.len(), before + 1),
		Err(refusal) => {
			assert!(
				["ForbiddenException", "NotFoundException", AUTH_REQUIRED].contains(&refusal.code.as_str()),
				"{refusal:?}"
			);
			assert_eq!(after.len(), before);
		}
	}
	assert!(!account_exists(&state, leaver.user).await);
	assert!(account_exists(&state, friend.user).await);
	assert_eq!(
		EntityMember::query()
			.filter(|m| m.user_id.eq(leaver.user))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		Entity::query()
			.filter(|e| e.id.eq(theirs_id))
			.count(&state.db)
			.await
			.unwrap(),
		1
	);
}

/// A subscription that starts renewing while the deletion waits is seen:
/// the deletion locks the person's subscriptions before it checks them, so
/// it refuses instead of deleting someone who will be charged again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_renewal_landing_during_the_deletion_refuses_it() {
	let state = pg_state().await;
	let leaver = sign_up(&state).await;
	create_book(&state, &leaver, "Mine", "individual").await;
	let now = chrono::Utc::now();
	crate::billing::record(
		&state.db,
		&crate::billing::SubscriptionUpdate {
			user_id: leaver.user,
			source: crate::billing::EntitlementSource::Stripe,
			external_id: format!("sub_{}", leaver.user),
			status: crate::billing::EntitlementStatus::Canceled,
			current_period_start: now - chrono::Duration::days(1),
			current_period_end: now + chrono::Duration::days(29),
			plan_id: None,
		},
	)
	.await
	.unwrap();
	let entitlement = Entitlement::query()
		.filter(|e| e.user_id.eq(leaver.user))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();

	// A webhook reactivating the plan holds its row while it commits.
	let renewal = state.db.begin().await.unwrap();
	renewal
		.execute(Statement {
			sql: "UPDATE entitlement SET status='active' WHERE id=$1".into(),
			args: vec![Sql::Uuid(entitlement.id.uuid())],
		})
		.await
		.unwrap();
	let deletion = delete(&state, &leaver);
	waiting(&state, &[("%FROM \"entitlement\"%FOR UPDATE%", 1)], &[&deletion]).await;
	renewal.commit().await.unwrap();

	let refused = deletion.await.unwrap().unwrap_err();
	assert_eq!(refused.code, VALIDATION);
	assert_eq!(refused.message, RENEWING_SUBSCRIPTION);
	assert!(account_exists(&state, leaver.user).await);
	assert_eq!(
		Entity::query()
			.filter(|e| e.owner_id.eq(leaver.user))
			.count(&state.db)
			.await
			.unwrap(),
		1
	);
}

/// `entity/delete` on PostgreSQL, through the real route: the books, a
/// posted journal, the stored files, another member's saved view and the
/// bank link all go, and the link is revoked once after the commit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn deleting_a_budget_on_postgres_removes_its_books_files_views_and_bank_links() {
	let (base, removals) = plaid_server().await;
	let state = plaid_state_in(database().await, base);
	let owner = sign_up(&state).await;
	let member = sign_up(&state).await;
	let full = super::budget::full_budget(&state, &owner, &member).await;

	assert_eq!(ok(super::budget::delete_budget(&state, &owner, &full).await), Value::Null);

	let removals = removals.lock().unwrap().clone();
	super::budget::assert_erased(&state, &full, &removals).await;
}

/// A Money guide turn holding the person's usage lock finishes metering
/// before the deletion erases anything: the deletion waits on the same
/// lock, then removes the account and the turn's reservation with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_deletion_racing_a_guide_turn_waits_for_its_usage_lock() {
	let state = pg_state().await;
	let leaver = sign_up(&state).await;
	create_book(&state, &leaver, "Mine", "individual").await;

	let turn = state.db.begin().await.unwrap();
	turn.fetch(Statement {
		sql: "SELECT true FROM pg_advisory_xact_lock(hashtextextended($1, 0))".into(),
		args: vec![Sql::Text(crate::api::guide::usage::owner_lock_key(leaver.user))],
	})
	.await
	.unwrap();
	let deletion = delete(&state, &leaver);
	waiting(&state, &[(GUIDE_LOCK, 1)], &[&deletion]).await;

	// The turn reserves usage while it holds the lock, as `reserve` does.
	// The account is still there, so the row is accepted.
	let now = chrono::Utc::now();
	openbudget_db::NewAgentUsageReservation {
		attempt_id: uuid::Uuid::new_v4(),
		user_id: leaver.user,
		purpose: "chat".into(),
		period_start: now - chrono::Duration::days(1),
		period_end: now + chrono::Duration::days(29),
		reserved_micro_usd: 1_000,
		state: crate::api::guide::usage::RESERVED.into(),
		reserved_at: now,
		expires_at: now + chrono::Duration::minutes(10),
		usage_record_id: None,
	}
	.insert(&turn)
	.await
	.expect("the account is still there while the turn holds its lock");
	assert!(account_exists(&state, leaver.user).await);
	turn.commit().await.unwrap();

	assert_eq!(ok(deletion.await.unwrap()), Value::Null);
	assert!(!account_exists(&state, leaver.user).await);
	assert_eq!(
		openbudget_db::AgentUsageReservation::query()
			.filter(|r| r.user_id.eq(leaver.user))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
}

/// A first subscription a webhook records while the deletion runs: the
/// webhook's row names the account, so the deletion waits on the account's
/// lock until it commits, then sees the plan and refuses.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_first_subscription_recorded_during_the_deletion_refuses_it() {
	let state = pg_state().await;
	let leaver = sign_up(&state).await;
	create_book(&state, &leaver, "Mine", "individual").await;
	// The checkout the webhook completes started long enough ago that only
	// the subscription row can refuse this deletion.
	openbudget_db::NewStripeCheckout {
		session_id: format!("cs_{}", uuid::Uuid::new_v4().simple()),
		user_id: leaver.user,
		customer_id: format!("cus_{}", uuid::Uuid::new_v4().simple()),
		plan_id: crate::billing::PLUS_PLAN_ID.into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	state
		.db
		.execute(Statement {
			sql: "UPDATE stripe_checkout SET created_at = now() - interval '1 day' WHERE user_id=$1".into(),
			args: vec![Sql::Uuid(leaver.user.uuid())],
		})
		.await
		.unwrap();

	let now = chrono::Utc::now();
	let webhook = state.db.begin().await.unwrap();
	openbudget_db::NewEntitlement {
		user_id: leaver.user,
		source: crate::billing::EntitlementSource::Stripe.as_str().into(),
		external_id: format!("sub_{}", uuid::Uuid::new_v4().simple()),
		status: crate::billing::EntitlementStatus::Active.as_str().into(),
		plan_id: None,
		current_period_start: now,
		current_period_end: now + chrono::Duration::days(30),
		provider_event_at: Some(now),
	}
	.insert(&webhook)
	.await
	.unwrap();
	let deletion = delete(&state, &leaver);
	waiting(&state, &[("%\"auth\".\"accounts\"%FOR UPDATE%", 1)], &[&deletion]).await;
	webhook.commit().await.unwrap();

	let refused = deletion.await.unwrap().unwrap_err();
	assert_eq!(refused.code, VALIDATION);
	assert_eq!(refused.message, RENEWING_SUBSCRIPTION);
	assert!(account_exists(&state, leaver.user).await);
}

/// Receipts belong to a budget's books.
async fn books_on(state: &BackendState, owner: &Person, budget: Id<Entity>) {
	ok(rpc(state, Some(&owner.token), "ledger", "enableLedger", json!({"entityId": budget})).await);
}

async fn stored(state: &BackendState, path: &str) -> bool {
	ObjectBlob::query()
		.filter(|b| b.storage_path.eq(path.to_owned()))
		.count(&state.db)
		.await
		.unwrap()
		> 0
}

/// A receipt upload reaching a budget part way through its deletion waits
/// for it, then finds its stage gone and stores nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_receipt_upload_racing_a_budget_deletion_leaves_no_file() {
	let state = pg_state().await;
	let owner = sign_up(&state).await;
	let budget: Id<Entity> = id_of(&create_book(&state, &owner, "Mine", "individual").await);
	books_on(&state, &owner, budget).await;
	let (signed, bytes, path) = super::budget::begin_receipt(&state, &owner, budget).await;

	// The deletion, part way: the budget's files and rows are gone but not
	// yet committed.
	let deletion = hold(&state, ENTITY_LOCK, budget.uuid()).await;
	crate::api::lifecycle::budget::erase_budget(&deletion, budget).await.unwrap();
	let upload = {
		let state = state.clone();
		tokio::spawn(async move { super::budget::upload_status(&state, &signed, bytes).await })
	};
	waiting(&state, &[("%FOR NO KEY UPDATE%", 1)], &[&upload]).await;
	deletion.commit().await.unwrap();

	assert_eq!(upload.await.unwrap(), axum::http::StatusCode::NOT_FOUND);
	assert!(!stored(&state, &path).await);
}

/// A receipt upload that reaches the budget first lands, and the deletion
/// queued behind it deletes the file with the budget.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_receipt_upload_ahead_of_a_budget_deletion_is_deleted_with_it() {
	let state = pg_state().await;
	let owner = sign_up(&state).await;
	let book = create_book(&state, &owner, "Mine", "individual").await;
	let budget: Id<Entity> = id_of(&book);
	books_on(&state, &owner, budget).await;
	let (signed, bytes, path) = super::budget::begin_receipt(&state, &owner, budget).await;

	// Another writer of the budget holds it; the upload queues first, the
	// deletion after it.
	let writer = hold(&state, ENTITY_LOCK, budget.uuid()).await;
	let upload = {
		let state = state.clone();
		tokio::spawn(async move { super::budget::upload_status(&state, &signed, bytes).await })
	};
	waiting(&state, &[("%FOR NO KEY UPDATE%", 1)], &[&upload]).await;
	let deletion = start(
		&state,
		&owner.token,
		"entity",
		"delete",
		json!({"entityId": budget, "confirmName": "Mine"}),
	);
	waiting(&state, &[("%FOR NO KEY UPDATE%", 1), ("%FOR UPDATE%", 1)], &[&deletion]).await;
	assert!(!upload.is_finished());
	writer.commit().await.unwrap();

	assert_eq!(upload.await.unwrap(), axum::http::StatusCode::OK);
	assert_eq!(ok(deletion.await.unwrap()), Value::Null);
	assert!(!stored(&state, &path).await);
	assert!(Entity::query().filter(|e| e.id.eq(budget)).first(&state.db).await.unwrap().is_none());
}

/// A saved view of a budget written while the budget is being deleted
/// waits for the deletion, then finds the budget gone and saves nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_view_saved_during_a_budget_deletion_does_not_outlive_it() {
	let state = pg_state().await;
	let owner = sign_up(&state).await;
	let budget: Id<Entity> = id_of(&create_book(&state, &owner, "Mine", "individual").await);

	let deletion = hold(&state, ENTITY_LOCK, budget.uuid()).await;
	crate::api::lifecycle::budget::erase_budget(&deletion, budget).await.unwrap();
	let saving = {
		let (state, user) = (state.clone(), owner.user);
		tokio::spawn(async move {
			crate::api::agent::save_agent_view(&state, user, Some(budget), "Plan", "chart", &json!({}), None)
				.await
				.map(|(id, _)| id)
		})
	};
	waiting(&state, &[("%FOR KEY SHARE%", 1)], &[&saving]).await;
	deletion.commit().await.unwrap();

	let refused = saving.await.unwrap().expect_err("the budget is gone");
	assert_eq!(refused.status, axum::http::StatusCode::NOT_FOUND);
	assert_eq!(
		openbudget_db::AgentView::query()
			.filter(|v| v.entity_id.eq(Some(budget)))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
}
