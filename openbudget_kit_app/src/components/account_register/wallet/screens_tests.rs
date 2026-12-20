//! Wallet settings, network read states, transactions with their notes,
//! tax-year figures, stopping without losing the account, and Reflect's
//! Crypto section, against a stub server.
//!
//! These port the earlier app's wallet settings sheet, holdings section and
//! crypto breakdown widget tests. Every address is public and belongs to no
//! one: Bitcoin's genesis address and a well-known Ethereum contract.

use std::sync::Arc;
use std::sync::Mutex;

use leptoskit::native::Role;
use leptoskit::native::Tristate;
use leptoskit::reactive::Owner;
use leptoskit::remember::ScreenState;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::task::LocalSet;

use crate::routes::Accounts;
use crate::routes::Navigation;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session;
use crate::test_api::*;

const BITCOIN: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";
const ETHEREUM: &str = "0xde0B295669a9FD93d5F28D9Ec85E40f4cb697BAe";

#[derive(Clone)]
enum Reply {
	Json(Value),
	Fail(u16, Value),
}

struct Script {
	accounts: Vec<Value>,
	wallet: Value,
	holdings: Value,
	supported: Value,
	states: Reply,
	preview: Reply,
	/// What setScanNetworks answers; a JSON answer stores the new list and
	/// reports this sync status.
	scan: Reply,
	scan_status: &'static str,
	transactions: Vec<Value>,
	/// The answer to listTransactions when it fails.
	transactions_fail: bool,
	metadata: Reply,
	years: Reply,
	crypto: Reply,
	log: Vec<(String, Value)>,
}

type Shared = Arc<Mutex<Script>>;

fn now_iso(minutes_ago: i64) -> String {
	let now = crate::services::current_unix_ms().unwrap();
	chrono::DateTime::from_timestamp_millis(now - minutes_ago * 60_000)
		.unwrap()
		.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn entity() -> Value {
	json!({"id":"home","ownerId":"test-user","name":"Household","kind":"individual","countryCode":"GB",
		"baseCurrencyCode":"GBP","timeZone":"UTC","accountingMode":"cash",
		"fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,
		"sortOrder":0,"createdAt":"2026-12-01T00:00:00.000Z","updatedAt":"2026-12-01T00:00:00.000Z"})
}

fn wallet_account(name: &str) -> Value {
	json!({"id":"wallet-account","name":name,"currencyCode":"USD","entityId":"home","kind":"crypto",
		"balanceSource":"valuations","balanceMinor":125_000,"onBudget":false})
}

fn evm_wallet() -> Value {
	json!({"id":"wallet-1","entityId":"home","accountId":"wallet-account",
		"network":"ethereumMainnet","address":ETHEREUM,"syncStatus":"synced","lastSyncedAt":now_iso(5),
		"scanNetworks":["ethereumMainnet","baseMainnet"]})
}

fn bitcoin_wallet() -> Value {
	json!({"id":"wallet-1","entityId":"home","accountId":"wallet-account",
		"network":"bitcoinMainnet","address":BITCOIN,"syncStatus":"synced","lastSyncedAt":now_iso(5)})
}

fn holding(id: &str, network: &str, symbol: &str, value: i64, cost: Option<i64>) -> Value {
	json!({"id":id,"walletId":"wallet-1","network":network,"assetId":symbol,
		"position":"available","symbol":symbol,"name":symbol,"decimals":6,"quantityRaw":"1000000",
		"isNft":false,"spamVerdict":"clean","priceCurrencyCode":"USD","valueMinor":value,
		"priceQuality":"live","priceAsOf":now_iso(1),"costBasisMinor":cost})
}

fn state(network: &str, read: Option<String>, error: Option<&str>) -> Value {
	json!({"id":format!("s-{network}"),"walletId":"wallet-1","network":network,
		"lastReadAt":read,"lastError":error})
}

fn transaction(n: usize, minutes_ago: i64) -> Value {
	json!({"id":format!("tx-{n}"),"walletId":"wallet-1","network":"ethereumMainnet",
		"signature":format!("0xsig{n}"),"occurredAt":now_iso(minutes_ago),
		"description":format!("Swap {n}"),"txType":"swap","category":null,"tags":null,"memo":null,
		"pnlCurrencyCode":"USD","costBasisMinor":1_000,"proceedsMinor":1_500,"realizedPnlMinor":500})
}

fn preview(rows: &[(&str, i64)]) -> Value {
	json!({"network":"ethereumMainnet","address":ETHEREUM,"warnings":[],
		"networks": rows.iter().map(|(network, count)| json!({"network":network,
			"holdingCount":count,"pricedHoldingCount":count,
			"valueMinor": (*count > 0).then_some(4_200),
			"valueCurrencyCode": (*count > 0).then_some("USD")})).collect::<Vec<_>>()})
}

fn crypto(grouping: &str, missing: &[&str], stale: bool) -> Value {
	let rows = if grouping == "byChain" {
		json!([
			{"key":"ethereumMainnet","networks":["ethereumMainnet"],"isOther":false,"holdingCount":4,
				"valueMinor":10_000,"shareBasisPoints":5_000},
			{"key":"solanaMainnet","networks":["solanaMainnet"],"isOther":false,"holdingCount":2,
				"valueMinor":7_000,"shareBasisPoints":3_500},
			{"key":"baseMainnet","networks":["baseMainnet"],"isOther":false,"holdingCount":1,
				"valueMinor":3_000,"shareBasisPoints":1_500},
		])
	} else {
		json!([
			{"key":"asset:USDC","networks":["ethereumMainnet","baseMainnet","solanaMainnet"],
				"symbol":"USDC","name":"USD Coin","isOther":false,"holdingCount":3,
				"valueMinor":18_000,"shareBasisPoints":9_000},
			{"key":"other","networks":["baseMainnet"],"isOther":true,"holdingCount":3,
				"valueMinor":2_000,"shareBasisPoints":1_000},
		])
	};
	json!({"currencyCode":"GBP","asOf":"2026-09-05T00:00:00.000Z","grouping":grouping,
		"totalMinor":20_000,"walletCount":2,"isComplete":missing.is_empty(),
		"missingCurrencyCodes":missing,"hasStaleRates":stale,"rows":rows})
}

impl Script {
	fn new() -> Self {
		Self {
			accounts: vec![wallet_account("Ethereum wallet")],
			wallet: evm_wallet(),
			holdings: json!([
				holding("h-eth", "ethereumMainnet", "ETH", 100_000, Some(80_000)),
				holding("h-usdc", "baseMainnet", "USDC", 25_000, None),
			]),
			supported: json!([
				"ethereumMainnet",
				"baseMainnet",
				"arbitrumOne",
				"bitcoinMainnet"
			]),
			states: Reply::Json(json!([
				state("ethereumMainnet", Some(now_iso(5)), None),
				state(
					"baseMainnet",
					Some(now_iso(120)),
					Some("The Base service could not be reached.")
				),
			])),
			preview: Reply::Json(preview(&[("ethereumMainnet", 1), ("arbitrumOne", 0)])),
			scan: Reply::Json(Value::Null),
			scan_status: "synced",
			transactions: (0..3)
				.map(|n| transaction(n, 60 * (n as i64 + 1)))
				.collect(),
			transactions_fail: false,
			metadata: Reply::Json(Value::Null),
			years: Reply::Json(json!([])),
			crypto: Reply::Json(Value::Null),
			log: Vec::new(),
		}
	}
}

fn answer(request: Request, reply: Reply) {
	match reply {
		Reply::Json(body) => request.reply(body),
		Reply::Fail(status, body) => request.fail(status, body),
	}
}

fn serve(fixture: &mut Fixture, script: Shared) {
	let (_, idle) = mpsc::unbounded_channel();
	let mut requests = std::mem::replace(&mut fixture.requests, idle);
	tokio::spawn(async move {
		while let Some(request) = requests.recv().await {
			let mut script = script.lock().unwrap();
			script
				.log
				.push((request.path.clone(), request.body.clone()));
			let body = request.body.clone();
			let reply = match request.path.as_str() {
				"account/list" => Reply::Json(Value::Array(script.accounts.clone())),
				"entity/list" => Reply::Json(json!([entity()])),
				"account/update" => {
					let name = body["name"].clone();
					for account in &mut script.accounts {
						account["name"] = name.clone();
					}
					Reply::Json(script.accounts[0].clone())
				}
				"wallet/getForAccount" => Reply::Json(script.wallet.clone()),
				"wallet/listHoldings" => Reply::Json(script.holdings.clone()),
				"wallet/supportedNetworks" => Reply::Json(script.supported.clone()),
				"wallet/listNetworkStates" => script.states.clone(),
				"wallet/preview" => script.preview.clone(),
				"wallet/setScanNetworks" => {
					match script.scan.clone() {
						Reply::Json(_) => {
							script.wallet["scanNetworks"] = body["networks"].clone();
							script.wallet["syncStatus"] = json!(script.scan_status);
							Reply::Json(script.wallet.clone())
						}
						other => other,
					}
				}
				"wallet/listTransactions" if script.transactions_fail => {
					Reply::Fail(500, Value::Null)
				}
				"wallet/listTransactions" => {
					let limit = body["limit"].as_u64().unwrap_or(100) as usize;
					let before = body["before"].as_str().map(str::to_owned);
					let page: Vec<Value> = script
						.transactions
						.iter()
						.filter(|tx| {
							before
								.as_deref()
								.is_none_or(|before| tx["occurredAt"].as_str().unwrap() < before)
						})
						.take(limit)
						.cloned()
						.collect();
					Reply::Json(Value::Array(page))
				}
				"wallet/updateTransactionMetadata" => {
					match script.metadata.clone() {
						Reply::Json(_) => {
							let id = body["walletTransactionId"].clone();
							let mut answer = Value::Null;
							for tx in &mut script.transactions {
								if tx["id"] == id {
									for field in ["category", "tags", "memo"] {
										if let Some(value) = body.get(field) {
											tx[field] = match value {
												Value::String(text) if text.is_empty() => {
													Value::Null
												}
												other => other.clone(),
											};
										}
									}
									answer = tx.clone();
								}
							}
							Reply::Json(answer)
						}
						other => other,
					}
				}
				"wallet/listTaxYearSummaries" => script.years.clone(),
				"wallet/disconnect" => {
					// As the server does: the wallet goes, the account stays.
					script.wallet = Value::Null;
					Reply::Json(Value::Null)
				}
				"wallet/sync" => {
					Reply::Json(
						json!({"walletId":"wallet-1","holdingCount":2,"pricedHoldingCount":2,
						"unpricedHoldingCount":0,"readNetworks":["ethereumMainnet"],"failedNetworks":[],
						"syncedAt":now_iso(0),"warnings":[]}),
					)
				}
				"report/cryptoBreakdown" => {
					match script.crypto.clone() {
						Reply::Json(Value::Null) => {
							Reply::Json(crypto(body["grouping"].as_str().unwrap(), &[], false))
						}
						other => other,
					}
				}
				"fxRate/quote" => Reply::Fail(400, json!({"code":"FxRateUnavailableException"})),
				_ => Reply::Fail(404, Value::Null),
			};
			answer(request, reply);
		}
	});
}

fn sent(script: &Shared, path: &str) -> Vec<Value> {
	script
		.lock()
		.unwrap()
		.log
		.iter()
		.filter(|(seen, _)| seen == path)
		.map(|(_, body)| body.clone())
		.collect()
}

fn clear(script: &Shared) {
	script.lock().unwrap().log.clear();
}

/// Waits until `path` has been asked at least `count` times.
async fn wait_sent(script: &Shared, path: &str, count: usize) {
	tokio::time::timeout(WAIT, async {
		while sent(script, path).len() < count {
			settle().await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{path} was not asked {count} times"));
}

/// Opens the transactions, on a window tall enough to show all of them.
async fn open_transactions(tester: &mut WidgetTester) {
	resize(tester, 390.0, 9000.0);
	wait_for(tester, "Worth about").await;
	press(tester, &button("Show transactions")).await;
}

async fn open_tax_years(tester: &mut WidgetTester) {
	resize(tester, 390.0, 9000.0);
	wait_for(tester, "Worth about").await;
	press(tester, &button("Show tax-year totals")).await;
}

async fn screen_with(
	setup: impl FnOnce(&mut Script),
) -> (Fixture, Shared, WidgetTester, Navigation) {
	crate::navigation::TEST_WIDTH.set(390.0);
	let mut fixture = Fixture::new().await;
	fixture
		.session
		.remember_entities([serde_json::from_value(entity()).unwrap()]);
	let mut script = Script::new();
	setup(&mut script);
	let script: Shared = Arc::new(Mutex::new(script));
	serve(&mut fixture, script.clone());
	let (mut tester, navigation) = mount(
		fixture.session.clone(),
		Accounts::for_account("home", Some("wallet-account".into())),
	);
	resize(&mut tester, 390.0, 1400.0);
	(fixture, script, tester, navigation)
}

async fn open_settings(tester: &mut WidgetTester) {
	wait_for(tester, "Worth about").await;
	press(tester, &button("Wallet settings")).await;
	wait_for_widget(tester, &Finder::test_id("wallet-settings-sheet")).await;
}

fn check(name: &str) -> Finder {
	Finder::aria_role(Role::Checkbox, name)
}

fn checked(tester: &WidgetTester, name: &str) -> Option<bool> {
	match tester.find(&check(name)).unwrap().props.aria().checked {
		Some(Tristate::True) => Some(true),
		Some(Tristate::False) => Some(false),
		_ => None,
	}
}

fn enabled(tester: &WidgetTester, finder: &Finder) -> bool {
	tester.find(finder).unwrap().props.enabled != Some(false)
}

async fn settle() {
	tokio::time::sleep(std::time::Duration::from_millis(60)).await;
}

// ── Network read states (the earlier holdings section) ──────────────────

#[tokio::test(flavor = "current_thread")]
async fn a_partly_read_wallet_shows_each_networks_state_and_what_counts_there() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|_| {}).await;
			wait_for(&mut tester, "Worth about").await;
			wait_for_widget(&mut tester, &Finder::test_id("wallet-networks")).await;
			wait_for(&mut tester, "Read 5 minutes ago.").await;
			// The failed network says so, with when its amounts are from;
			// the provider's own words aren't shown.
			wait_for(
				&mut tester,
				"Couldn't be read. Showing amounts from 2 hours ago.",
			)
			.await;
			assert!(
				tester
					.query_all_by_text("The Base service could not be reached.")
					.is_empty()
			);
			wait_for(&mut tester, "USD $250.00").await;
			// Unrealised results sit under each value.
			wait_for(&mut tester, "Up USD $200.00 on what it cost").await;
			assert!(tester.query_all_by_text("Cost unknown").is_empty());
			assert_eq!(
				sent(&script, "wallet/listNetworkStates"),
				[json!({"walletId": "wallet-1"})]
			);
			assert_accessible(&tester, "network states");
			guard(&mut tester, "network states");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_network_this_server_cannot_read_is_named_and_failed_states_leave_the_page() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|script| {
				script.supported = json!(["ethereumMainnet"]);
			})
			.await;
			wait_for(&mut tester, "Not set up on this server, so it isn't read.").await;

			// A wallet whose read states can't be loaded keeps its figure.
			script.lock().unwrap().states = Reply::Fail(500, Value::Null);
			press(&mut tester, &button("Read again")).await;
			wait_for(
				&mut tester,
				"When each network was last read couldn't be loaded just now.",
			)
			.await;
			wait_for(&mut tester, "Worth about").await;
			wait_for(&mut tester, "USD $1,000.00").await;
		})
		.await;
}

// ── Rename (the earlier settings sheet) ─────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn renaming_updates_the_account_name_shown_on_the_page_and_a_blank_name_cannot_be_saved() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|_| {}).await;
			open_settings(&mut tester).await;
			let save = button("Save name");
			// Unchanged, then blank: neither can be saved, and each says why.
			assert!(!enabled(&tester, &save));
			tester
				.enter_text(&Finder::label("Wallet name"), "   ")
				.unwrap();
			tester.pump();
			assert!(!enabled(&tester, &save));
			assert_eq!(
				tester
					.find(&save)
					.unwrap()
					.props
					.aria()
					.description
					.as_deref(),
				Some("Type a name to save it.")
			);
			assert!(sent(&script, "account/update").is_empty());

			tester
				.enter_text(&Finder::label("Wallet name"), " Cold storage ")
				.unwrap();
			press(&mut tester, &save).await;
			wait_for(&mut tester, "Wallet renamed.").await;
			assert_eq!(
				sent(&script, "account/update"),
				[
					json!({"accountId":"wallet-account","name":"Cold storage","kind":null,
					"onBudget":null,"institutionId":null,"clearInstitution":null,"note":null,
					"sortOrder":null})
				]
			);
			wait_for(&mut tester, "Cold storage").await;
			assert_accessible(&tester, "wallet settings");
			guard(&mut tester, "wallet settings");
		})
		.await;
}

// ── The network editor ──────────────────────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn removing_a_network_that_holds_value_confirms_in_the_sheet_and_keeping_it_withdraws() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|_| {}).await;
			open_settings(&mut tester).await;
			// What each network holds: read ones their value, others "Not read".
			wait_for(&mut tester, "Always read: this is where the address lives.").await;
			wait_for_widget(&mut tester, &check("Read Arbitrum One")).await;
			assert_eq!(checked(&tester, "Read Base"), Some(true));
			assert_eq!(checked(&tester, "Read Arbitrum One"), Some(false));
			wait_for(&mut tester, "Not read").await;
			wait_for(&mut tester, "2 networks selected").await;
			assert!(!enabled(&tester, &button("Save networks")));

			tester.tap(&check("Read Base")).unwrap();
			tester.pump();
			wait_for(&mut tester, "1 network selected").await;
			press(&mut tester, &button("Save networks")).await;
			wait_for(&mut tester, "Stop reading Base?").await;
			wait_for(
				&mut tester,
				"USD $250.00 on Base will drop out of your net worth. Your assets stay where they are, and you can add the network back any time.",
			)
			.await;
			assert!(sent(&script, "wallet/setScanNetworks").is_empty());

			// Keep reading withdraws the question, with nothing sent.
			press(&mut tester, &button("Keep reading")).await;
			wait_gone(&mut tester, &Finder::test_id("wallet-settings-remove")).await;
			assert!(sent(&script, "wallet/setScanNetworks").is_empty());

			press(&mut tester, &button("Save networks")).await;
			press(&mut tester, &button("Stop reading")).await;
			wait_for(&mut tester, "Networks updated.").await;
			assert_eq!(
				sent(&script, "wallet/setScanNetworks"),
				[json!({"walletId":"wallet-1","networks":["ethereumMainnet"]})]
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn adding_a_network_saves_without_asking_and_says_so_when_it_could_not_be_read() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|script| {
				script.scan_status = "failed";
			})
			.await;
			open_settings(&mut tester).await;
			wait_for_widget(&mut tester, &check("Read Arbitrum One")).await;
			tester.tap(&check("Read Arbitrum One")).unwrap();
			press(&mut tester, &button("Save networks")).await;
			wait_for(
				&mut tester,
				"Saved, but Ethereum, Base and Arbitrum One couldn't be read yet. OpenBudget will keep trying.",
			)
			.await;
			assert_eq!(
				sent(&script, "wallet/setScanNetworks"),
				[json!({"walletId":"wallet-1",
					"networks":["ethereumMainnet","baseMainnet","arbitrumOne"]})]
			);
			// The page reads the wallet again after it.
			wait_sent(&script, "wallet/getForAccount", 2).await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_save_keeps_the_edit_and_says_why() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, _script, mut tester, _navigation) = screen_with(|script| {
				script.scan = Reply::Fail(500, Value::Null);
			})
			.await;
			open_settings(&mut tester).await;
			wait_for_widget(&mut tester, &check("Read Arbitrum One")).await;
			tester.tap(&check("Read Arbitrum One")).unwrap();
			press(&mut tester, &button("Save networks")).await;
			wait_for(&mut tester, "Couldn't update the networks. Try again.").await;
			assert_eq!(checked(&tester, "Read Arbitrum One"), Some(true));
			assert!(enabled(&tester, &button("Save networks")));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_wallet_on_one_network_has_nothing_to_pick() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, _script, mut tester, _navigation) = screen_with(|script| {
				script.wallet = bitcoin_wallet();
				script.states = Reply::Json(json!([]));
			})
			.await;
			open_settings(&mut tester).await;
			wait_for(
				&mut tester,
				"Bitcoin wallets are read on one network, so there's nothing to choose.",
			)
			.await;
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::Checkbox, "Read Base"))
					.is_empty()
			);
			absent(&tester, &button("Look for assets on other networks"));
		})
		.await;
}

// ── Look for assets on other networks ───────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn look_ahead_ticks_the_networks_that_turned_up() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|script| {
				script.preview = Reply::Json(preview(&[
					("ethereumMainnet", 1),
					("baseMainnet", 1),
					("arbitrumOne", 2),
				]));
			})
			.await;
			open_settings(&mut tester).await;
			wait_for_widget(&mut tester, &check("Read Arbitrum One")).await;
			press(&mut tester, &button("Look for assets on other networks")).await;
			wait_for(&mut tester, "Found assets on Arbitrum One").await;
			wait_for(
				&mut tester,
				"They're ticked above. Save the networks to start reading them.",
			)
			.await;
			assert_eq!(checked(&tester, "Read Arbitrum One"), Some(true));
			assert_eq!(
				sent(&script, "wallet/preview"),
				[json!({"entityId":"home","address":ETHEREUM})]
			);
			// What the preview found is shown beside the network.
			wait_for(&mut tester, "USD $42.00").await;
			assert_accessible(&tester, "look ahead");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn look_ahead_says_when_nothing_new_was_found_fails_and_can_be_tried_again() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|script| {
				script.preview =
					Reply::Fail(429, json!({"code":"WalletPreviewRateLimitedException"}));
			})
			.await;
			open_settings(&mut tester).await;
			wait_for_widget(&mut tester, &check("Read Arbitrum One")).await;
			let look = button("Look for assets on other networks");
			press(&mut tester, &look).await;
			// A rate limit gets its own words.
			wait_for(
				&mut tester,
				"You've looked up a lot of wallets. Try again in a little while.",
			)
			.await;

			script.lock().unwrap().preview = Reply::Fail(500, Value::Null);
			press(&mut tester, &look).await;
			wait_for(
				&mut tester,
				"OpenBudget couldn't check the other networks. Try again in a moment.",
			)
			.await;

			// Nothing new, with how many networks it looked at.
			script.lock().unwrap().preview =
				Reply::Json(preview(&[("ethereumMainnet", 1), ("arbitrumOne", 0)]));
			press(&mut tester, &look).await;
			wait_for(&mut tester, "Nothing new found").await;
			wait_for(
				&mut tester,
				"OpenBudget looked at 1 other network and found no assets there.",
			)
			.await;
			assert_eq!(checked(&tester, "Read Arbitrum One"), Some(false));

			// Every network already read.
			tester.tap(&check("Read Arbitrum One")).unwrap();
			press(&mut tester, &button("Save networks")).await;
			wait_for(&mut tester, "Networks updated.").await;
			press(&mut tester, &look).await;
			wait_for(
				&mut tester,
				"OpenBudget already reads every network this address can use here.",
			)
			.await;
		})
		.await;
}

// ── Transactions ────────────────────────────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn transactions_search_filter_and_page_back() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|script| {
				script.transactions = (0..53)
					.map(|n| transaction(n, 60 * (n as i64 + 1)))
					.collect();
				script.transactions[1]["category"] = json!("Trading");
			})
			.await;
			wait_for(&mut tester, "Worth about").await;
			// Nothing is asked for until the transactions are opened.
			settle().await;
			assert!(sent(&script, "wallet/listTransactions").is_empty());
			open_transactions(&mut tester).await;
			wait_for(&mut tester, "Swap 0").await;
			wait_for(&mut tester, "Gain USD $5.00").await;
			assert_eq!(
				sent(&script, "wallet/listTransactions")[0],
				json!({"walletId":"wallet-1","limit":50})
			);
			assert!(tester.query_all_by_text("Swap 52").is_empty());

			clear(&script);
			press(&mut tester, &button("Show older transactions")).await;
			wait_for(&mut tester, "Swap 52").await;
			let before = sent(&script, "wallet/listTransactions")[0]["before"].clone();
			assert_eq!(
				before,
				script.lock().unwrap().transactions[49]["occurredAt"]
			);
			// A short page means there is nothing older.
			wait_gone(&mut tester, &button("Show older transactions")).await;

			tester
				.enter_text(
					&Finder::label("Search description, category, tags or note"),
					"trading",
				)
				.unwrap();
			tester.pump();
			// Both were showing before, so wait for the one that goes.
			wait_gone(&mut tester, &Finder::text("Swap 0")).await;
			wait_for(&mut tester, "Swap 1").await;
			tester
				.enter_text(
					&Finder::label("Search description, category, tags or note"),
					"rent",
				)
				.unwrap();
			wait_for(
				&mut tester,
				"No transactions match. Change the search or show every transaction.",
			)
			.await;
			tester
				.enter_text(
					&Finder::label("Search description, category, tags or note"),
					"",
				)
				.unwrap();
			tester.tap(&check("Only those without a category")).unwrap();
			tester.pump();
			wait_gone(&mut tester, &Finder::text("Swap 1")).await;
			wait_for(&mut tester, "Swap 0").await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn editing_a_transactions_notes_saves_them_and_a_failed_save_keeps_the_edit() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|_| {}).await;
			open_transactions(&mut tester).await;
			wait_for(&mut tester, "Swap 0").await;
			press(&mut tester, &button("Edit notes on Swap 0")).await;
			wait_for_widget(&mut tester, &Finder::test_id("wallet-transaction-editor")).await;
			tester
				.enter_text(&Finder::label("Category"), "Trading")
				.unwrap();
			let too_many = (0..21)
				.map(|n| format!("t{n}"))
				.collect::<Vec<_>>()
				.join(",");
			tester
				.enter_text(&Finder::label("Tags, separated by commas"), &too_many)
				.unwrap();
			press(&mut tester, &button("Save notes")).await;
			wait_for(&mut tester, "Use 20 tags or fewer.").await;
			assert!(sent(&script, "wallet/updateTransactionMetadata").is_empty());

			tester
				.enter_text(
					&Finder::label("Tags, separated by commas"),
					"defi, swap, defi",
				)
				.unwrap();
			tester
				.enter_text(&Finder::label("Note"), " Rebalance ")
				.unwrap();
			script.lock().unwrap().metadata = Reply::Fail(500, Value::Null);
			press(&mut tester, &button("Save notes")).await;
			wait_for(&mut tester, "Those notes weren't saved. Try again.").await;
			// The edit stays to save again.
			assert_eq!(
				tester
					.find(&Finder::label("Category"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("Trading")
			);

			script.lock().unwrap().metadata = Reply::Json(Value::Null);
			press(&mut tester, &button("Save notes")).await;
			wait_for(&mut tester, "Notes saved.").await;
			wait_for(&mut tester, "Tags: defi, swap").await;
			wait_for(&mut tester, "Rebalance").await;
			assert_eq!(
				sent(&script, "wallet/updateTransactionMetadata")
					.last()
					.unwrap(),
				&json!({"walletTransactionId":"tx-0","category":"Trading",
					"tags":["defi","swap"],"memo":"Rebalance"})
			);
			absent(&tester, &Finder::test_id("wallet-transaction-editor"));
			assert_accessible(&tester, "wallet transactions");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn when_transactions_and_tax_years_fail_the_rest_of_the_wallet_stays() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|script| {
				script.transactions_fail = true;
				script.years = Reply::Fail(500, Value::Null);
			})
			.await;
			open_transactions(&mut tester).await;
			press(&mut tester, &button("Show tax-year totals")).await;
			wait_for(&mut tester, "Transactions couldn't be loaded just now.").await;
			wait_for(&mut tester, "Tax-year totals couldn't be loaded just now.").await;
			wait_for(&mut tester, "Worth about").await;
			wait_for(&mut tester, "USD $1,000.00").await;

			script.lock().unwrap().transactions_fail = false;
			press(&mut tester, &Finder::test_id("wallet-transactions-retry")).await;
			wait_for(&mut tester, "Swap 0").await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn an_empty_history_says_so() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, _script, mut tester, _navigation) = screen_with(|script| {
				script.transactions = Vec::new();
			})
			.await;
			open_transactions(&mut tester).await;
			press(&mut tester, &button("Show tax-year totals")).await;
			wait_for(
				&mut tester,
				"No transactions yet. Read again to bring in this wallet's history.",
			)
			.await;
			wait_for(
				&mut tester,
				"No disposals yet. Totals show here once this wallet has sold, swapped or spent something with a known cost.",
			)
			.await;
		})
		.await;
}

// ── Tax years ───────────────────────────────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn tax_years_are_figures_per_year_and_currency_never_advice() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|script| {
				script.years = Reply::Json(json!([
					{"walletId":"wallet-1","taxYear":2026,"transactionCount":3,"pnlCurrencyCode":"USD",
						"realizedPnlMinor":1_500,"proceedsMinor":4_500,"costBasisMinor":3_000},
					{"walletId":"wallet-1","taxYear":2025,"transactionCount":1,"pnlCurrencyCode":"USD",
						"realizedPnlMinor":-200,"proceedsMinor":800,"costBasisMinor":1_000},
				]));
			})
			.await;
			open_tax_years(&mut tester).await;
			wait_for(&mut tester, "Realised by tax year").await;
			wait_for(&mut tester, "Tax year 2026").await;
			wait_for(&mut tester, "Gain USD $15.00").await;
			wait_for(&mut tester, "USD $45.00").await;
			wait_for(&mut tester, "Tax year 2025").await;
			wait_for(&mut tester, "Loss USD $2.00").await;
			wait_for(&mut tester, "USD · 1 transaction").await;
			wait_for(
				&mut tester,
				"Totals from this wallet's own transactions, to check against your records. They aren't a tax return.",
			)
			.await;
			assert_eq!(
				sent(&script, "wallet/listTaxYearSummaries"),
				[json!({"walletId":"wallet-1"})]
			);
		})
		.await;
}

// ── Stopping without losing the account ─────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn stop_watching_can_keep_the_account_and_its_values() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen_with(|_| {}).await;
			wait_for(&mut tester, "Worth about").await;
			press(&mut tester, &button("Stop watching")).await;
			wait_for(
				&mut tester,
				"Or keep the Ethereum wallet account with the values it recorded, and only stop reading the address.",
			)
			.await;
			press(&mut tester, &button("Stop watching, keep the account")).await;
			wait_for(
				&mut tester,
				"This account isn't watching a wallet any more, so there's nothing to read.",
			)
			.await;
			assert_eq!(
				sent(&script, "wallet/disconnect"),
				[json!({"walletId":"wallet-1","deleteAccount":false})]
			);
			settle().await;
		})
		.await;
}

// ── Reflect's Crypto section ────────────────────────────────────────────

async fn crypto_section(setup: impl FnOnce(&mut Script)) -> (Fixture, Shared, WidgetTester) {
	crate::navigation::TEST_WIDTH.set(390.0);
	let mut fixture = Fixture::new().await;
	let mut script = Script::new();
	setup(&mut script);
	let accounts = script.accounts.clone();
	let script: Shared = Arc::new(Mutex::new(script));
	serve(&mut fixture, script.clone());
	let session = fixture.session.clone();
	let accounts = Mutex::new(Some(
		accounts
			.into_iter()
			.map(|account| serde_json::from_value(account).unwrap())
			.collect(),
	));
	let owner = Owner::new();
	let screen = owner.with(ScreenState::new);
	let tester = WidgetTester::new(
		move || {
			owner.with(|| {
				screen.provide();
				session::install(Ok(session.clone()));
				// The screen's own store keeps the budget's accounts, so they are
				// published inside it, once, as Accounts would have.
				if let Some(accounts) = accounts.lock().unwrap().take() {
					BudgetAccounts::for_budget(&session, "home").publish(accounts);
				}
				screen.build(|| {
					leptoskit::prelude::View()
						.class("min-h-0 w-full flex-1")
						.child(
							crate::components::crypto_breakdown::section(&session, "home", "GBP")
								.unwrap_or_else(leptoskit::prelude::View),
						)
				})
			})
		},
		390.0,
		844.0,
	)
	.unwrap();
	(fixture, script, tester)
}

#[tokio::test(flavor = "current_thread")]
async fn the_crypto_section_shows_the_total_a_row_per_network_and_regroups_by_asset() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester) = crypto_section(|_| {}).await;
			wait_for(&mut tester, "Crypto").await;
			wait_for(&mut tester, "£200.00").await;
			wait_for(&mut tester, "Across 2 wallets").await;
			wait_for_widget(
				&mut tester,
				&Finder::aria_role(Role::Img, "By network: Ethereum 50%, Solana 35%, Base 15%"),
			)
			.await;
			wait_for(&mut tester, "4 holdings").await;
			wait_for(&mut tester, "1 holding").await;
			// Both groupings are asked for at once, each once.
			let mut asked: Vec<Value> = sent(&script, "report/cryptoBreakdown");
			asked.sort_by_key(|body| body["grouping"].as_str().unwrap().to_owned());
			assert_eq!(
				asked,
				[
					json!({"entityId":"home","grouping":"byAsset","currencyCode":"GBP"}),
					json!({"entityId":"home","grouping":"byChain","currencyCode":"GBP"}),
				]
			);
			assert_eq!(
				tester
					.find(&button("By network"))
					.unwrap()
					.props
					.aria()
					.pressed,
				Some(Tristate::True)
			);

			press(&mut tester, &button("By asset")).await;
			wait_for(&mut tester, "USDC").await;
			wait_for(&mut tester, "Ethereum, Base +1").await;
			wait_for(&mut tester, "3 smaller holdings").await;
			wait_for(&mut tester, "£200.00").await;
			// The switch used what was already fetched.
			assert_eq!(sent(&script, "report/cryptoBreakdown").len(), 2);
			assert_accessible(&tester, "crypto breakdown");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_crypto_section_names_missing_and_old_rates_and_hides_with_no_wallets() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, _script, mut tester) = crypto_section(|script| {
				script.crypto = Reply::Json(crypto("byChain", &["EUR", "JPY"], true));
			})
			.await;
			wait_for(
				&mut tester,
				"No exchange rate for EUR, JPY, so those holdings are left out of this figure.",
			)
			.await;
			wait_for(
				&mut tester,
				"Some exchange rates used here are old, so this figure may be out of date.",
			)
			.await;

			let (_fixture, _script, mut tester) = crypto_section(|script| {
				let mut none = crypto("byChain", &[], false);
				none["walletCount"] = json!(0);
				none["rows"] = json!([]);
				script.crypto = Reply::Json(none);
			})
			.await;
			settle().await;
			tester.pump();
			absent(&tester, &Finder::test_id("crypto-breakdown"));
			assert!(tester.query_all_by_text("Crypto").is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_crypto_section_says_when_it_failed_and_retries_and_explains_an_empty_one() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester) = crypto_section(|script| {
				script.crypto = Reply::Fail(500, Value::Null);
			})
			.await;
			wait_for(&mut tester, "Couldn't load your crypto breakdown.").await;
			let mut empty = crypto("byChain", &[], false);
			empty["walletCount"] = json!(1);
			empty["rows"] = json!([]);
			script.lock().unwrap().crypto = Reply::Json(empty);
			press(&mut tester, &button("Try again")).await;
			wait_for(&mut tester, "Across 1 wallet").await;
			wait_for(
				&mut tester,
				"Nothing is counted yet. Tokens without a price are left out until one is found.",
			)
			.await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_budget_without_a_watched_wallet_never_asks_for_a_crypto_breakdown() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester) = crypto_section(|script| {
				script.accounts = vec![json!({"id":"bank","name":"Everyday","currencyCode":"GBP",
					"entityId":"home","kind":"checking","balanceSource":"transactions",
					"balanceMinor":12_000,"onBudget":true})];
			})
			.await;
			settle().await;
			tester.pump();
			absent(&tester, &Finder::test_id("crypto-breakdown"));
			assert!(sent(&script, "report/cryptoBreakdown").is_empty());
		})
		.await;
}
