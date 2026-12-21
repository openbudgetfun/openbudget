//! Synthetic typed PostgreSQL history rehearsal. Run through recovery/rehearse.py.
use openbudget_kit_backend::api::auth::{register_email_password, request_info_from_headers};
use openbudget_kit_backend::{BackendState, api};

#[tokio::test]
#[ignore = "requires the disposable loopback fixture from recovery/rehearse.py"]
async fn typed_history() {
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
	let phase = std::env::var("HISTORY_PHASE").unwrap();
	let db = match phase.as_str() {
		"init" => {
			let schema = leptoskit_db::schema(openbudget_db::Dialect::Postgres).unwrap();
			let file = std::fs::File::create_new(directory.join(format!("{name}.json"))).unwrap();
			serde_json::to_writer(file, &schema).unwrap();
			openbudget_db::connect_and_migrate(&url, 4).await.unwrap()
		}
		"untracked" | "checksum" => {
			let result = openbudget_db::connect_and_migrate(&url, 4).await;
			assert!(matches!(
				result,
				Err(openbudget_db::OpenBudgetDbError::Schema(_))
			));
			return;
		}
		"verify" | "parity" => openbudget_db::connect_and_migrate(&url, 4).await.unwrap(),
		"restart" => {
			openbudget_db::connect_and_migrate(&url, 4)
				.await
				.expect("repeat startup failed");
			return;
		}
		_ => panic!("invalid rehearsal phase"),
	};
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());
	let state = BackendState::new(db, &origin, b"test-only-history-fixture", None).unwrap();
	let app = api::router::<()>(state.clone());
	let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
	if phase == "init" {
		for email in ["alpha@example.com", "beta@example.com"] {
			register_email_password(
				&state,
				email,
				"synthetic-history-only",
				&request_info_from_headers(&Default::default()),
			)
			.await
			.unwrap();
		}
	} else {
		for client in [
			Client::new(Environment::Dev, Some(&origin)).unwrap(),
			Client::new_json(Environment::Dev, Some(&origin)).unwrap(),
		] {
			if phase == "parity" {
				Box::pin(verify_full_parity(client, &origin)).await;
			} else {
				Box::pin(verify_main(client)).await;
			}
		}
	}
	server.abort();
}

use openbudget_api::{Client, Environment, Error, HoldingPosition, SpamVerdict};
use serde_json::{Value, json};

async fn verify_main(client: Client) {
	let alpha = client
		.sign_in("alpha@example.com", "synthetic-history-only")
		.await
		.unwrap()
		.token;
	let beta = client
		.sign_in("beta@example.com", "synthetic-history-only")
		.await
		.unwrap()
		.token;
	let account = "bb000000-0000-4000-8000-000000000002";
	let wallet = "bb000000-0000-4000-8000-000000000004";
	let entity = "bb000000-0000-4000-8000-000000000001";
	let accounts = client.list_accounts(&beta, entity).await.unwrap();
	assert_eq!(accounts.len(), 1);
	assert_eq!(accounts[0].id.as_deref(), Some(account));
	assert_eq!(accounts[0].balance_minor, 1435);
	assert!(!accounts[0].on_budget);
	assert!(matches!(
		client.list_accounts(&alpha, entity).await,
		Err(Error::Server { status: 403, .. })
	));
	let valuations: Vec<Value> = client
		.call(
			"account",
			"listValuations",
			&json!({"accountId":account}),
			Some(&beta),
		)
		.await
		.unwrap();
	assert_eq!(valuations.len(), 1);
	assert_eq!(valuations[0]["valueMinor"], 1435);
	assert_eq!(valuations[0]["source"], "wallet");
	// Read the fields actually exposed by the current native holding endpoint.
	let args = json!({"walletId":wallet});
	let holdings: Vec<Value> = client
		.call("wallet", "listHoldings", &args, Some(&beta))
		.await
		.unwrap();
	assert_eq!(holdings.len(), 4);
	assert!(
		holdings
			.iter()
			.any(|h| h["quantityRaw"] == "1234500000000000000000" && h["valueMinor"] == 1235)
	);
	assert!(matches!(
		client
			.call::<_, Value>("wallet", "listHoldings", &args, Some(&alpha))
			.await,
		Err(Error::Server { status: 403, .. })
	));
	assert!(matches!(
		client
			.call::<_, Value>("wallet", "listHoldings", &args, None)
			.await,
		Err(Error::Server { status: 401, .. })
	));
	let opening = "f0000000-0000-4000-8000-000000000008";
	let lines = client.journal_lines(&alpha, opening).await.unwrap();
	assert_eq!(lines.len(), 2);
	assert_eq!(
		(lines[0].base_debit_minor, lines[1].base_credit_minor),
		(12345, 12345)
	);
	assert!(matches!(
		client.journal_lines(&beta, opening).await,
		Err(Error::Server { status: 403, .. })
	));
	let fx = client
		.journal_lines(&beta, "aa000000-0000-4000-8000-000000000022")
		.await
		.unwrap();
	assert_eq!((fx[0].debit_minor, fx[0].base_debit_minor), (150, 75));
	assert_eq!(fx[0].currency_code, "JPY");
	assert_eq!(fx[0].fx_rate, "0.005");
}

// Keep the stricter contract probe separate and fail on the first mismatch.
// No endpoint overrides or mock responses are installed for either suite.
async fn verify_full_parity(client: Client, origin: &str) {
	let alpha = client
		.sign_in("alpha@example.com", "synthetic-history-only")
		.await
		.unwrap()
		.token;
	let beta = client
		.sign_in("beta@example.com", "synthetic-history-only")
		.await
		.unwrap()
		.token;
	Box::pin(verify_ledger(&client, &alpha, &beta)).await;
	Box::pin(verify_business(&client, origin, &alpha, &beta)).await;
	let account = "bb000000-0000-4000-8000-000000000002";
	let wallet = "bb000000-0000-4000-8000-000000000004";
	let entity = "bb000000-0000-4000-8000-000000000001";
	let accounts = client.list_accounts(&beta, entity).await.unwrap();
	assert_eq!(accounts.len(), 1);
	assert_eq!(accounts[0].id.as_deref(), Some(account));
	assert_eq!(accounts[0].balance_minor, 1435);
	assert!(!accounts[0].on_budget);
	assert!(matches!(
		client.list_accounts(&alpha, entity).await,
		Err(Error::Server { status: 403, .. })
	));
	let balances = client.account_balances(&beta, account).await.unwrap();
	assert_eq!(balances.balance_minor, 1435);
	assert_eq!((balances.cleared_minor, balances.uncleared_minor), (0, 0));
	// A row in a budget the caller cannot see answers like a missing row.
	assert!(matches!(
		client.account_balances(&alpha, account).await,
		Err(Error::Server { status: 404, .. })
	));
	let valuations: Vec<Value> = client
		.call(
			"account",
			"listValuations",
			&json!({"accountId":account}),
			Some(&beta),
		)
		.await
		.unwrap();
	assert_eq!(valuations.len(), 1);
	assert_eq!(valuations[0]["valueMinor"], balances.balance_minor);
	assert_eq!(valuations[0]["source"], "wallet");
	let header = client
		.wallet_for_account(&beta, account)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(header.id.as_deref(), Some(wallet));
	assert_eq!(header.account_id, account);
	assert!(matches!(
		client.wallet_for_account(&alpha, account).await,
		Err(Error::Server { status: 403, .. })
	));
	assert!(matches!(
		client.list_wallet_holdings(&alpha, wallet).await,
		Err(Error::Server { status: 403, .. })
	));
	let holdings = client.list_wallet_holdings(&beta, wallet).await.unwrap();
	assert_eq!(holdings.len(), 4);
	assert_eq!(holdings[0].spam_verdict, SpamVerdict::HiddenByUser);
	assert_eq!(holdings[1].quantity_raw, "1234500000000000000000");
	assert_eq!(holdings[1].value_minor, Some(1235));
	assert_eq!(holdings[2].position, HoldingPosition::Staked);
	assert_eq!(holdings[3].value_minor, None);
	let args = json!({"walletId":wallet});
	assert!(matches!(
		client
			.call::<_, Value>("wallet", "sync", &args, Some(&alpha))
			.await,
		Err(Error::Server { status: 403, .. })
	));
	// Without provider settings a chain read fails closed (503) and writes
	// nothing; a request missing its address is refused (400) before any
	// read; a method the wallet router does not have is not found (404).
	for (method, status) in [("preview", 400), ("connect", 400), ("create", 404), ("sync", 503)] {
		let request = json!({"walletId":wallet, "entityId":entity, "accountId":account});
		let result = client
			.call::<_, Value>("wallet", method, &request, Some(&beta))
			.await;
		assert!(
			matches!(result, Err(Error::Server { status: actual, .. }) if actual == status),
			"{method}"
		);
	}
	let tx: Vec<Value> = client
		.call("wallet", "listTransactions", &args, Some(&beta))
		.await
		.unwrap();
	assert_eq!(
		tx.iter()
			.map(|r| r["slot"].as_i64().unwrap())
			.collect::<Vec<_>>(),
		[10, 9, 11]
	);
	assert_eq!(tx[1]["tags"], json!(["test", "history"]));
	assert_eq!(tx[1]["memo"], "Keep this note");
	assert_eq!(tx[1]["realizedPnlMinor"], -25);
	assert!(tx.iter().all(|r| r.get("rawJson").is_none()));
	let prior: Vec<Value> = client
		.call(
			"wallet",
			"listTransactions",
			&json!({"walletId":wallet,"before":tx[0]["occurredAt"],"limit":1}),
			Some(&beta),
		)
		.await
		.unwrap();
	assert_eq!(prior, tx[1..2]);
	assert!(matches!(
		client
			.call::<_, Value>("wallet", "listTransactions", &args, Some(&alpha))
			.await,
		Err(Error::Server { status: 403, .. })
	));
	for (token, cost) in [(&alpha, 901), (&beta, 204)] {
		let report: Value = client
			.call("agent", "usageHistory", &json!({}), Some(token))
			.await
			.unwrap();
		assert_eq!(report["pageTotals"]["costMicroUsd"], cost);
		assert!(
			report["records"]
				.as_array()
				.unwrap()
				.iter()
				.all(|r| r.get("userId").is_none())
		);
	}
	let first: Value = client
		.call("agent", "usageHistory", &json!({"limit":1}), Some(&alpha))
		.await
		.unwrap();
	let second: Value = client
		.call(
			"agent",
			"usageHistory",
			&json!({"limit":1,"afterId":first["nextAfterId"]}),
			Some(&alpha),
		)
		.await
		.unwrap();
	assert_eq!(first["records"][0]["provider"], "zen");
	assert_eq!(second["records"][0]["provider"], "byo");
	assert!(second["nextAfterId"].is_null());
	assert!(matches!(
		client
			.call::<_, Value>(
				"agent",
				"usageHistory",
				&json!({"userId":"other"}),
				Some(&beta)
			)
			.await,
		Err(Error::Server { status: 400, .. })
	));
	assert!(matches!(
		client
			.call::<_, Value>("agent", "usageHistory", &json!({}), None)
			.await,
		Err(Error::Server { status: 401, .. })
	));
}

async fn verify_ledger(client: &Client, alpha: &str, beta: &str) {
	use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
	let book = "20000000-0000-4000-8000-000000000001";
	let foreign = "aa000000-0000-4000-8000-000000000001";
	let opening = "f0000000-0000-4000-8000-000000000008";
	let accounts = client.ledger_accounts(alpha, book).await.unwrap();
	assert_eq!(accounts.len(), 1);
	assert_eq!(accounts[0].account_type, "asset");
	assert_eq!(
		client
			.ledger_accounts_including_archived(alpha, book)
			.await
			.unwrap()
			.len(),
		2
	);
	let lock = client.ledger_lock(alpha, book).await.unwrap().unwrap();
	assert_eq!(lock.entity_id, book);
	assert!(lock.lock_date.starts_with("2025-12-31"));
	let newest = client.journal_page(alpha, book, 1, None).await.unwrap();
	assert_eq!(newest.len(), 1);
	assert_eq!(newest[0].reversal_of_journal_id.as_deref(), Some(opening));
	let cursor = URL_SAFE_NO_PAD.encode(format!(
		"{}|{}",
		&newest[0].date[..10],
		newest[0].id.as_ref().unwrap()
	));
	let older = client
		.journal_page(alpha, book, 1, Some(&cursor))
		.await
		.unwrap();
	assert_eq!(older[0].id.as_deref(), Some(opening));
	assert_eq!(older[0].base_total_minor, Some(12345));
	assert_eq!(older[0].status, "reversed");
	assert_eq!(older[0].debit_account_names.as_ref().unwrap(), &["asset"]);
	assert_eq!(older[0].credit_account_names.as_ref().unwrap(), &["equity"]);
	let prior = client
		.trial_balance(alpha, book, "2026-01-31")
		.await
		.unwrap();
	assert_eq!(prior.entity_id, book);
	assert_eq!(prior.total_debit_minor, 12345);
	assert_eq!(prior.total_credit_minor, 12345);
	assert_eq!(prior.rows[0].net_minor, 12345);
	assert_eq!(prior.rows[1].net_minor, -12345);
	let after = client
		.trial_balance(alpha, book, "2026-02-01")
		.await
		.unwrap();
	assert_eq!(
		(after.total_debit_minor, after.total_credit_minor),
		(24690, 24690)
	);
	assert_eq!(after.rows.len(), 2);
	assert!(after.rows.iter().all(|r| r.net_minor == 0));
	let fx = client
		.trial_balance(beta, foreign, "2026-01-03")
		.await
		.unwrap();
	assert_eq!(fx.currency_code, "GBP");
	assert_eq!((fx.total_debit_minor, fx.total_credit_minor), (75, 75));
	let lines = client
		.journal_lines(beta, "aa000000-0000-4000-8000-000000000022")
		.await
		.unwrap();
	assert_eq!((lines[0].debit_minor, lines[0].base_debit_minor), (150, 75));
	assert_eq!(lines[0].currency_code, "JPY");
	assert_eq!(lines[0].fx_rate, "0.005");
	assert_eq!(lines[0].fx_rate_source, "manual");
	assert!(matches!(
		client.journal_lines(beta, opening).await,
		Err(Error::Server { status: 403, .. })
	));
	assert!(matches!(
		client.trial_balance(alpha, foreign, "2026-01-03").await,
		Err(Error::Server { status: 403, .. })
	));
	assert!(matches!(
		client.ledger_lock(beta, book).await,
		Err(Error::Server { status: 403, .. })
	));
	assert!(matches!(
		client.trial_balance(alpha, book, "invalid").await,
		Err(Error::Server { status: 400, .. })
	));
	assert!(matches!(
		client.journal_page(alpha, book, 1, Some("bad!")).await,
		Err(Error::Server { status: 400, .. })
	));
	assert!(matches!(
		client
			.call::<_, Value>(
				"ledger",
				"bankJournal",
				&json!({"entityId":foreign,"transactionId":opening}),
				Some(alpha)
			)
			.await,
		Err(Error::Server { status: 403, .. })
	));
}

async fn verify_business(client: &Client, origin: &str, alpha: &str, beta: &str) {
	let book = "20000000-0000-4000-8000-000000000001";
	let shared = "20000000-0000-4000-8000-000000000002";
	let foreign = "aa000000-0000-4000-8000-000000000001";
	let cash = "40000000-0000-4000-8000-000000000001";
	let transfer = "50000000-0000-4000-8000-000000000002";
	let invoice = "ee000000-0000-4000-8000-000000000002";
	let report = client.account_balances(alpha, cash).await.unwrap();
	assert_eq!(
		(
			report.balance_minor,
			report.cleared_minor,
			report.uncleared_minor
		),
		(10345, 10345, 0)
	);
	let peer = client
		.get_transaction(alpha, transfer)
		.await
		.unwrap()
		.transfer_peer
		.unwrap();
	assert_eq!(peer.amount_minor, Some(2000));
	assert_eq!(peer.account_name, "Savings");
	let page = client
		.list_transactions(beta, &openbudget_api::TransactionQuery::new(foreign))
		.await
		.unwrap();
	assert_eq!(page.items.len(), 3);
	let split = page
		.items
		.iter()
		.find(|i| i.transaction.amount_minor == 302)
		.unwrap();
	assert_eq!(split.transaction.base_amount_minor, Some(151));
	assert_eq!(
		split
			.lines
			.iter()
			.map(|l| l.base_amount_minor.unwrap())
			.collect::<Vec<_>>(),
		[150, 1]
	);
	let fx = page
		.items
		.iter()
		.find(|i| i.transaction.amount_minor == -150)
		.unwrap();
	let peer = fx.transfer_peer.as_ref().unwrap();
	assert_eq!(peer.currency_code.as_deref(), Some("GBP"));
	assert_eq!(peer.amount_minor, Some(75));
	assert!(matches!(
		client.get_transaction(beta, transfer).await,
		Err(Error::Server { status: 403, .. })
	));
	// The one explicitly mapped viewer can read the second book, but cannot edit it.
	assert_eq!(
		client.list_accounts(alpha, shared).await.unwrap()[0].balance_minor,
		80000
	);
	assert!(matches!(
		client
			.call::<_, Value>(
				"ledger",
				"setLockDate",
				&json!({"entityId":shared,"lockDate":"2026-01-01"}),
				Some(alpha)
			)
			.await,
		Err(Error::Server { status: 403, .. })
	));
	let detail = client.invoice(alpha, invoice).await.unwrap();
	assert_eq!(
		(
			detail.invoice.total_minor,
			detail.invoice.paid_minor,
			detail.amount_due_minor
		),
		(12000, 3000, 9000)
	);
	assert_eq!(detail.lines[0].tax_minor, 2000);
	assert_eq!(detail.payments[0].amount_minor, 3000);
	assert!(detail.deliveries[0].succeeded);
	assert!(matches!(
		client.invoice(beta, invoice).await,
		Err(Error::Server { status: 403, .. })
	));
	// A kept document: it downloads as a document, and the journal receipt
	// call does not find it.
	let receipt = "ee000000-0000-4000-8000-000000000010";
	assert!(matches!(
		client.inbox_receipt_download_url(beta, book, receipt).await,
		Err(Error::Server { status: 403, .. })
	));
	assert!(matches!(
		client.receipt_download_url(alpha, book, receipt).await,
		Err(Error::Server { status: 404, .. })
	));
	let url = client
		.inbox_receipt_download_url(alpha, book, receipt)
		.await
		.unwrap();
	assert!(url.starts_with(&format!("{origin}/api/storage/v1/blob?")));
	let reply = reqwest::Client::builder()
		.no_proxy()
		.redirect(reqwest::redirect::Policy::none())
		.build()
		.unwrap()
		.get(url)
		.send()
		.await
		.unwrap();
	assert_eq!(reply.status(), 200);
	assert_eq!(
		reply.text().await.unwrap(),
		"Synthetic receipt 1 for private rehearsal only.\n"
	);
}
