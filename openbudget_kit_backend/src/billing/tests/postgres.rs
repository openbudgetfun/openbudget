//! One transfer per subscription period, under real concurrency on
//! PostgreSQL. Run serially by `recovery/rehearse.py` in its disposable
//! database. Each test holds an uncommitted reservation for the contested
//! key, starts independent writers on a multi-thread runtime, and waits until
//! PostgreSQL itself reports them blocked on that unique key before letting
//! them race; a timed delay could not prove they overlapped.

use openbudget_db::Db;
use openbudget_db::NewSolanaBillingPayment;
use openbudget_db::Read;
use openbudget_db::Statement;

use super::*;

async fn database() -> Db {
	// Sole database transport is the private Unix socket created by the harness.
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	let token = folder.strip_prefix("/tmp/native-history-").unwrap();
	assert!(
		!token.is_empty()
			&& token
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_')
	);
	let directory = std::path::Path::new(&folder);
	assert_eq!(directory.canonicalize().unwrap(), directory);
	let name = std::env::var("HISTORY_DB").unwrap();
	let suffix = name.strip_prefix("synthetic_history_").unwrap();
	assert!(suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()));
	let socket = folder.replace('/', "%2F");
	let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
	openbudget_db::connect_and_migrate(&url, 6).await.unwrap()
}

async fn account(db: &Db, name: &str) -> Id<AuthAccount> {
	account_on(db, &format!("{name}-{}", uuid::Uuid::new_v4().simple())).await
}

/// Waits until `count` sessions are blocked on a lock while writing a
/// Solana charge reservation.
async fn waiting(db: &Db, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query LIKE '%solana_billing_payment%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db
				.fetch(Statement {
					sql: query.into(),
					args: vec![],
				})
				.await
				.unwrap();
			if matches!(&rows[0][0], openbudget_db::Value::Int(n) if *n == count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("writers never waited on the reservation key");
}

/// Opens a transaction holding an uncommitted reservation for
/// `subscription`'s `period_start`, so every writer reserving the same
/// subscription or period blocks on it.
async fn gate(db: &Db, user_id: Id<AuthAccount>, subscription: &str, period_start: DateTime<Utc>) -> openbudget_db::Tx {
	let tx = db.begin().await.unwrap();
	NewSolanaBillingPayment {
		user_id,
		kind: "first".into(),
		subscription_address: subscription.to_owned(),
		subscriber_address: "gate".into(),
		period_start,
		period_end: period_start + Duration::days(30),
		status: "reserved".into(),
		open_key: Some(subscription.to_owned()),
		signature: None,
		transaction_base64: None,
		last_valid_block_height: None,
		lease_holder: None,
		lease_until: None,
	}
	.insert(&tx)
	.await
	.unwrap();
	tx
}

fn start_confirm(
	db: Db,
	service: SolanaBillingService,
	user_id: Id<AuthAccount>,
	seed: u8,
) -> tokio::task::JoinHandle<Result<Entitlement, crate::api::codec::ApiError>> {
	tokio::spawn(async move { confirm_on(&db, &service, user_id, &wallet(seed), base_now()).await })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_confirmations_of_one_subscription_transfer_once() {
	let db = database().await;
	let user_id = account(&db, "pg-confirm").await;
	let seed = 70;
	let chain = Arc::new(FakeChain::with(wallet(seed).snapshot()));
	let service = service(&chain);
	let holder = account(&db, "pg-confirm-gate").await;
	let gate = gate(&db, holder, &wallet(seed).subscription(), base_now() - Duration::days(1)).await;
	let left = start_confirm(db.clone(), service.clone(), user_id, seed);
	let right = start_confirm(database().await, service.clone(), user_id, seed);
	waiting(&db, 2).await;
	gate.rollback().await.unwrap();
	let (left, right) = (left.await.unwrap(), right.await.unwrap());
	assert!(left.is_ok() || right.is_ok());
	for outcome in [&left, &right] {
		if let Err(error) = outcome {
			assert_eq!(error.code, "BillingPaymentInProgressException");
		}
	}
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(chain.transfers().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_accounts_presenting_one_wallet_transfer_once() {
	let db = database().await;
	let owner = account(&db, "pg-owner").await;
	let other = account(&db, "pg-other").await;
	let seed = 71;
	let chain = Arc::new(FakeChain::with(wallet(seed).snapshot()));
	let service = service(&chain);
	let holder = account(&db, "pg-wallet-gate").await;
	let gate = gate(&db, holder, &wallet(seed).subscription(), base_now() - Duration::days(1)).await;
	let left = start_confirm(db.clone(), service.clone(), owner, seed);
	let right = start_confirm(database().await, service.clone(), other, seed);
	waiting(&db, 2).await;
	gate.rollback().await.unwrap();
	let (left, right) = (left.await.unwrap(), right.await.unwrap());
	assert_eq!([&left, &right].iter().filter(|o| o.is_ok()).count(), 1);
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(chain.transfers().len(), 1);
	let subscription = wallet(seed).subscription();
	let rows = Entitlement::query()
		.filter(|t| t.external_id.eq(subscription))
		.all(&db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_instances_collecting_the_same_period_transfer_once() {
	let db = database().await;
	let user_id = account(&db, "pg-collect").await;
	let subscription = format!("solana_pg_{}", uuid::Uuid::new_v4().simple());
	let end = base_now() + Duration::hours(6);
	record(
		&db,
		&SubscriptionUpdate {
			user_id,
			source: EntitlementSource::Solana,
			external_id: subscription.clone(),
			status: EntitlementStatus::Active,
			current_period_start: end - Duration::days(30),
			current_period_end: end,
			plan_id: None,
		},
	)
	.await
	.unwrap();
	let chain = Arc::new(FakeChain::with(snapshot_for(&subscription, "subscriber_pg")));
	let gate = gate(&db, user_id, &subscription, end).await;
	let instance = |db: Db, holder: &'static str| {
		let chain = chain.clone();
		tokio::spawn(async move {
			collector::run(&db, chain.as_ref(), PLAN_ADDRESS, USDC_MINT, holder, base_now())
				.await
				.unwrap()
		})
	};
	let first = instance(db.clone(), "instance-a");
	let second = instance(database().await, "instance-b");
	waiting(&db, 2).await;
	gate.rollback().await.unwrap();
	let (first, second) = (first.await.unwrap(), second.await.unwrap());
	assert_eq!(first.collected + second.collected, 1, "{first:?} {second:?}");
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(chain.transfers().len(), 1);
	let renewed = Entitlement::query()
		.filter(|t| t.external_id.eq(subscription))
		.first(&db)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(renewed.current_period_end, end + Duration::days(30));
}
