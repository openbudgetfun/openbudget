//! PostgreSQL lock tests run serially in a disposable rehearsal database.
use std::sync::Arc;

use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::Db;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value;
use openbudget_db::Wallet;
use openbudget_db::WalletPreviewRateWindow;
use serde_json::json;

use super::preview_rate_window::EVM_ADDRESS;
use super::preview_rate_window::preview_provider;
use super::support::*;
use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;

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
	openbudget_db::connect_and_migrate(&url, 30).await.unwrap()
}

async fn waiting(db: &Db, pattern: &str, count: i64) {
	let sql = "SELECT count(*) FROM pg_stat_activity
        WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE $1";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db
				.fetch(Statement::new(sql, vec![Value::Text(pattern.into())]))
				.await
				.unwrap();
			if rows[0][0] == Value::Int(count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("PostgreSQL did not observe the expected blocked writers");
}

async fn hold(db: &Db, table: &str, id: uuid::Uuid) -> openbudget_db::Tx {
	let gate = db.begin().await.unwrap();
	gate.fetch(Statement::new(
		format!("SELECT id FROM \"{table}\" WHERE id=$1 FOR UPDATE"),
		vec![Value::Uuid(id)],
	))
	.await
	.unwrap();
	gate
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn twenty_of_twenty_five_blocked_previews_reach_the_reader() {
	let mut book = Book::with_db(database().await).await;
	let provider = preview_provider();
	book.register(ChainFamily::Evm, provider.clone());
	let book = Arc::new(book);
	let gate = book.db.begin().await.unwrap();
	gate.fetch(Statement::new(
		"LOCK TABLE wallet_preview_rate_window IN SHARE MODE",
		vec![],
	))
	.await
	.unwrap();
	let writers: Vec<_> = (0..25)
		.map(|_| {
			let book = book.clone();
			tokio::spawn(async move {
				book.wallets
					.preview(book.user, book.entity.id, EVM_ADDRESS)
					.await
			})
		})
		.collect();
	waiting(&book.db, "%INSERT INTO wallet_preview_rate_window%", 25).await;
	gate.commit().await.unwrap();
	let mut allowed = 0;
	for writer in writers {
		match writer.await.unwrap() {
			Ok(_) => allowed += 1,
			Err(e) => assert_eq!(e.code, "WalletPreviewRateLimitedException"),
		}
	}
	assert_eq!(allowed, 20);
	assert_eq!(provider.calls(), 20);
	let rows = WalletPreviewRateWindow::query()
		.filter(|r| r.user_id.eq(book.user))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].request_count, 25);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_connects_wait_on_the_entity_and_share_one_wallet_and_account() {
	let book = Arc::new(Book::with_db(database().await).await);
	let gate = hold(&book.db, "entity", book.entity.id.uuid()).await;
	let launch = || {
		let book = book.clone();
		tokio::spawn(async move { book.connect_as(WALLET_A, None).await.unwrap() })
	};
	let a = launch();
	let b = launch();
	waiting(&book.db, "%FROM \"entity\"%FOR UPDATE%", 2).await;
	gate.commit().await.unwrap();
	let a = a.await.unwrap();
	let b = b.await.unwrap();
	assert_eq!((a.id, a.account_id), (b.id, b.account_id));
	assert_eq!(
		Wallet::query()
			.filter(|w| w.entity_id.eq(book.entity.id))
			.all(&book.db)
			.await
			.unwrap()
			.len(),
		1
	);
	assert_eq!(
		Account::query()
			.filter(|a| a.entity_id.eq(book.entity.id))
			.all(&book.db)
			.await
			.unwrap()
			.len(),
		1
	);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn sync_and_reconnect_lock_the_account_before_the_wallet_during_delete() {
	for reconnect in [false, true] {
		let book = Arc::new(Book::with_db(database().await).await);
		let wallet = book.connect_as(WALLET_A, None).await.unwrap();
		let gate = hold(&book.db, "wallet", wallet.id.uuid()).await;
		let first = book.clone();
		let writer = tokio::spawn(async move {
			if reconnect {
				first
					.connect_as(WALLET_A, Some("Updated"))
					.await
					.map(|_| ())
			} else {
				first
					.wallets
					.sync(first.caller(), wallet.id, true)
					.await
					.map(|_| ())
			}
		});
		waiting(&book.db, "%FROM \"wallet\"%FOR UPDATE%", 1).await;
		// SKIP LOCKED must omit the account while the writer is waiting on the wallet.
		let rows = book
			.db
			.fetch(Statement::new(
				"SELECT id FROM account WHERE id=$1 FOR UPDATE SKIP LOCKED",
				vec![Value::Uuid(wallet.account_id.uuid())],
			))
			.await
			.unwrap();
		assert!(rows.is_empty());
		let second = book.clone();
		let delete = tokio::spawn(async move {
			super::lock_order::call(
				&second,
				"delete",
				json!({"accountId":wallet.account_id.to_string()}),
			)
			.await
		});
		waiting(&book.db, "%", 2).await;
		gate.commit().await.unwrap();
		if let Err(error) = writer.await.unwrap() {
			assert!(
				reconnect && error.code == "NotFoundException",
				"{}",
				error.code
			);
		}
		delete.await.unwrap().unwrap();
		assert!(book.account(wallet.account_id).await.is_none());
		assert!(book.wallet(wallet.id).await.is_none());
	}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn manual_sync_and_hourly_read_serialize_on_the_account() {
	let book = Arc::new(Book::with_db(database().await).await);
	let wallet = book
		.seed_wallet(Network::SolanaMainnet, WALLET_A, None)
		.await;
	let gate = hold(&book.db, "account", wallet.account_id.uuid()).await;
	let first = book.clone();
	let job = tokio::spawn(async move { crate::wallets::refresh::run(&first.wallets).await });
	let second = book.clone();
	let manual =
		tokio::spawn(async move { second.wallets.sync(second.caller(), wallet.id, true).await });
	waiting(&book.db, "%FROM \"account\"%FOR UPDATE%", 2).await;
	gate.commit().await.unwrap();
	manual.await.unwrap().unwrap();
	assert_eq!(job.await.unwrap().skipped, 0);
	let rows = AccountValuation::query()
		.filter(|v| v.account_id.eq(wallet.account_id))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		rows[0].value_minor
	);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn manual_valuation_and_sync_settle_on_one_daily_balance() {
	let book = Arc::new(Book::with_db(database().await).await);
	let wallet = book.connect_as(WALLET_A, None).await.unwrap();
	let gate = book.db.begin().await.unwrap();
	gate.fetch(Statement::new(
		"LOCK TABLE account_valuation IN SHARE MODE",
		vec![],
	))
	.await
	.unwrap();
	let first = book.clone();
	let sync =
		tokio::spawn(async move { first.wallets.sync(first.caller(), wallet.id, true).await });
	waiting(&book.db, "%account_valuation%", 1).await;
	let second = book.clone();
	let manual = tokio::spawn(async move {
		super::lock_order::call(&second,"setValuation",json!({"accountId":wallet.account_id.to_string(),"valuationDate":"2026-01-01","valueMinor":99900})).await
	});
	waiting(&book.db, "%", 2).await;
	gate.commit().await.unwrap();
	sync.await.unwrap().unwrap();
	let expected = super::lock_order::expected_after_manual(manual.await.unwrap());
	let rows = AccountValuation::query()
		.filter(|v| v.account_id.eq(wallet.account_id))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!((rows[0].value_minor, rows[0].source.as_str()), expected);
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		rows[0].value_minor
	);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_reconnect_waits_for_an_account_delete_and_then_makes_one_replacement() {
	let book = Arc::new(Book::with_db(database().await).await);
	let wallet = book.connect_as(WALLET_A, None).await.unwrap();
	book.clear_events();
	let gate = hold(&book.db, "wallet", wallet.id.uuid()).await;
	// The delete holds the budget and waits on the wallet row for its cascade.
	let first = book.clone();
	let delete = tokio::spawn(async move {
		super::lock_order::call(
			&first,
			"delete",
			json!({"accountId":wallet.account_id.to_string()}),
		)
		.await
	});
	waiting(&book.db, "%", 1).await;
	// A connect looks the wallet up only once it holds the budget, so it
	// cannot find the pair the delete is about to remove.
	let second = book.clone();
	let reconnect = tokio::spawn(async move { second.connect_as(WALLET_A, Some("Updated")).await });
	waiting(&book.db, "%FROM \"entity\"%FOR UPDATE%", 1).await;
	gate.commit().await.unwrap();
	delete.await.unwrap().unwrap();
	let replacement = reconnect.await.unwrap().unwrap();
	assert_ne!(replacement.id, wallet.id);
	assert_ne!(replacement.account_id, wallet.account_id);
	for (_, account) in book.events() {
		if let Some(account) = account {
			assert_eq!(account, replacement.account_id);
		}
	}
	let accounts = Account::query()
		.filter(|a| a.entity_id.eq(book.entity.id))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(accounts.len(), 1);
	assert_eq!(accounts[0].id, replacement.account_id);
	let wallets = Wallet::query()
		.filter(|w| w.entity_id.eq(book.entity.id))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(wallets.len(), 1);
	assert_eq!(wallets[0].id, replacement.id);
}
