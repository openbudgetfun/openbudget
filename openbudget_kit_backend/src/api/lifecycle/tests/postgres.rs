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

// A delay proves nothing. Ask PostgreSQL on another connection until it
// reports `count` sessions waiting on a lock while running a statement like
// `pattern`.
async fn waiting(state: &BackendState, pattern: &str, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query LIKE $1 AND query NOT LIKE '%pg_stat_activity%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = state
				.db
				.fetch(Statement {
					sql: query.into(),
					args: vec![Sql::Text(pattern.to_owned())],
				})
				.await
				.unwrap();
			if matches!(&rows[0][0], Sql::Int(n) if *n == count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the requests never waited on the held row");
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
	waiting(&state, "%FROM \"entity\"%FOR UPDATE%", 2).await;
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
	waiting(&state, "%FOR%UPDATE%", 2).await;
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
	waiting(&state, "%FOR%UPDATE%", 2).await;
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
	waiting(&state, "%FROM \"entitlement\"%FOR UPDATE%", 1).await;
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
