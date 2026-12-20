//! Watching a wallet against a stub server: the door's every state, typing
//! an address, and the wallet's account with Read again and Stop watching.
//!
//! Every address here is public and belongs to no one: Bitcoin's genesis
//! address, the XRP Ledger's genesis account, Solana's wrapped SOL mint, a
//! well-known Ethereum contract, and Tron's zero address.

use std::sync::Arc;
use std::sync::Mutex;

use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::task::LocalSet;

use crate::components::calm_forms::press_enter_in;
use crate::components::intake;
use crate::routes::Accounts;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::intake::Incoming;
use crate::test_api::*;

const BITCOIN: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";
const XRPL: &str = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
const SOLANA: &str = "So11111111111111111111111111111111111111112";
const ETHEREUM: &str = "0xde0B295669a9FD93d5F28D9Ec85E40f4cb697BAe";
const TRON: &str = "T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb";
const PHRASE: &str =
	"abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

// ── The stub server ─────────────────────────────────────────────────────

#[derive(Clone)]
enum Reply {
	Json(Value),
	Fail(u16, Value),
	HangUp,
	/// Kept unanswered until the test answers it.
	Hold,
}

struct Script {
	supported: Value,
	wallets: Value,
	preview: Reply,
	connect: Reply,
	for_account: Value,
	holdings: Value,
	sync: Reply,
	fx: Reply,
	disconnect: Reply,
	/// The answer to Hide or Count it; a JSON answer also records the call.
	verdict: Reply,
	accounts: Vec<Value>,
	held: Vec<Request>,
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

fn account(id: &str, name: &str, currency: &str) -> Value {
	json!({"id":id,"name":name,"currencyCode":currency,"entityId":"home","kind":"checking",
		"balanceSource":"transactions","balanceMinor":12_000,"onBudget":true})
}

fn wallet_account(name: &str) -> Value {
	json!({"id":"wallet-account","name":name,"currencyCode":"USD","entityId":"home","kind":"crypto",
		"balanceSource":"valuations","balanceMinor":124_000,"onBudget":false})
}

fn wallet(address: &str, network: &str) -> Value {
	json!({"id":"wallet-1","entityId":"home","accountId":"wallet-account",
		"network":network,"address":address,"syncStatus":"synced","lastSyncedAt":now_iso(5),
		"createdAt":now_iso(6)})
}

fn holding(
	name: &str,
	symbol: &str,
	raw: &str,
	value: Option<i64>,
	quality: &str,
	as_of: Option<String>,
) -> Value {
	json!({"id":format!("h-{symbol}"),"walletId":"wallet-1","network":"bitcoinMainnet","assetId":symbol,
		"position":"available","symbol":symbol,"name":name,"decimals":8,"quantityRaw":raw,"isNft":false,
		"spamVerdict":"clean","priceCurrencyCode":value.map(|_| "USD"),"valueMinor":value,
		"priceQuality":quality,"priceAsOf":as_of})
}

fn holdings() -> Value {
	let mut spam = holding(
		"Free tokens",
		"FREE",
		"100000000",
		Some(9_999_900),
		"live",
		Some(now_iso(1)),
	);
	spam["spamVerdict"] = json!("suspected");
	json!([
		holding(
			"Bitcoin",
			"BTC",
			"50000000",
			Some(100_000),
			"live",
			Some(now_iso(1))
		),
		holding(
			"Runes",
			"RUNE",
			"1200000000",
			Some(24_000),
			"cached",
			Some(now_iso(3 * 24 * 60))
		),
		holding("Ordinal", "ORD", "100000000", None, "unpriced", None),
		spam,
	])
}

fn preview(holdings: i64, priced: i64, value: Option<i64>) -> Value {
	json!({"network":"bitcoinMainnet","address":BITCOIN,"networks":[{"network":"bitcoinMainnet",
		"holdingCount":holdings,"pricedHoldingCount":priced,"valueMinor":value,
		"valueCurrencyCode":value.map(|_| "USD")}],"warnings":[]})
}

fn sync(read: &[&str], failed: &[&str]) -> Value {
	json!({"walletId":"wallet-1","holdingCount":3,"pricedHoldingCount":2,"unpricedHoldingCount":1,
		"readNetworks":read,"failedNetworks":failed,"totalValueMinor":124_000,
		"valuationCurrencyCode":"USD","syncedAt":now_iso(0),"warnings":[]})
}

fn exception(name: &str) -> Value {
	json!({"code": name, "message": "Provider text"})
}

impl Script {
	fn new() -> Self {
		Self {
			supported: json!(["bitcoinMainnet", "xrplMainnet"]),
			wallets: json!([]),
			preview: Reply::Json(preview(2, 2, Some(124_000))),
			connect: Reply::Json(wallet(BITCOIN, "bitcoinMainnet")),
			for_account: wallet(BITCOIN, "bitcoinMainnet"),
			holdings: holdings(),
			sync: Reply::Json(sync(&["bitcoinMainnet"], &[])),
			fx: Reply::Fail(400, exception("FxRateUnavailableException")),
			disconnect: Reply::Json(Value::Null),
			verdict: Reply::Json(Value::Null),
			accounts: vec![
				account("bank", "Everyday", "GBP"),
				account("usd", "Travel dollars", "USD"),
			],
			held: Vec::new(),
			log: Vec::new(),
		}
	}
}

fn answer(request: Request, reply: Reply, held: &mut Vec<Request>) {
	match reply {
		Reply::Json(body) => request.reply(body),
		Reply::Fail(status, body) => request.fail(status, body),
		Reply::HangUp => request.hang_up(),
		Reply::Hold => held.push(request),
	}
}

/// Answers every request from `script`, as the server would.
fn serve(fixture: &mut Fixture, script: Shared) {
	let (_, idle) = mpsc::unbounded_channel();
	let mut requests = std::mem::replace(&mut fixture.requests, idle);
	tokio::spawn(async move {
		while let Some(request) = requests.recv().await {
			let mut script = script.lock().unwrap();
			script
				.log
				.push((request.path.clone(), request.body.clone()));
			let reply = match request.path.as_str() {
				"account/list" => Reply::Json(Value::Array(script.accounts.clone())),
				"entity/list" => Reply::Json(json!([entity()])),
				"wallet/supportedNetworks" => Reply::Json(script.supported.clone()),
				"wallet/list" => Reply::Json(script.wallets.clone()),
				"wallet/preview" => script.preview.clone(),
				"wallet/connect" => {
					if matches!(script.connect, Reply::Json(_)) {
						let name = request.body["accountName"]
							.as_str()
							.unwrap_or("Wallet")
							.to_owned();
						script.accounts.push(wallet_account(&name));
					}
					script.connect.clone()
				}
				"wallet/getForAccount" => Reply::Json(script.for_account.clone()),
				"wallet/listHoldings" => Reply::Json(script.holdings.clone()),
				"wallet/sync" => script.sync.clone(),
				"wallet/setHoldingVerdict" => {
					match script.verdict.clone() {
						Reply::Json(_) => {
							let id = request.body["walletHoldingId"].clone();
							let verdict = request.body["verdict"].clone();
							let mut answer = Value::Null;
							for holding in script.holdings.as_array_mut().into_iter().flatten() {
								if holding["id"] == id {
									holding["spamVerdict"] = verdict.clone();
									answer = holding.clone();
								}
							}
							Reply::Json(answer)
						}
						other => other,
					}
				}
				"fxRate/quote" => script.fx.clone(),
				"wallet/disconnect" => {
					if matches!(script.disconnect, Reply::Json(_)) {
						script
							.accounts
							.retain(|account| account["id"] != json!("wallet-account"));
					}
					script.disconnect.clone()
				}
				_ => Reply::Fail(404, Value::Null),
			};
			let mut held = std::mem::take(&mut script.held);
			answer(request, reply, &mut held);
			script.held = held;
		}
	});
}

/// The wallet requests sent so far, in order.
fn sent(script: &Shared) -> Vec<(String, Value)> {
	script
		.lock()
		.unwrap()
		.log
		.iter()
		.filter(|(path, _)| path.starts_with("wallet/"))
		.cloned()
		.collect()
}

fn paths(script: &Shared) -> Vec<String> {
	sent(script).into_iter().map(|(path, _)| path).collect()
}

fn clear(script: &Shared) {
	script.lock().unwrap().log.clear();
}

async fn settle() {
	tokio::time::sleep(std::time::Duration::from_millis(60)).await;
}

async fn screen(route: impl Into<Route>) -> (Fixture, Shared, WidgetTester, Navigation) {
	screen_with(route, |_| {}).await
}

async fn screen_with(
	route: impl Into<Route>,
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
	let (mut tester, navigation) = mount(fixture.session.clone(), route);
	resize(&mut tester, 390.0, 844.0);
	(fixture, script, tester, navigation)
}

fn paste(fixture: &Fixture, navigation: &Navigation, text: &str) {
	intake::arrive(
		&fixture.session,
		navigation,
		Incoming::Text(text.into()),
		0,
		None,
	);
}

fn field_value(tester: &WidgetTester, label: &str) -> String {
	tester
		.find(&Finder::label(label))
		.unwrap()
		.props
		.value
		.clone()
		.unwrap_or_default()
}

fn close_door(tester: &mut WidgetTester) {
	tester.tap(&button("Close")).unwrap();
	tester.pump();
}

// ── The door ────────────────────────────────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn a_pasted_address_is_looked_up_watched_and_opened_as_an_account() {
	LocalSet::new()
		.run_until(async {
			let (fixture, script, mut tester, navigation) = screen(Accounts::new("home")).await;
			wait_for(&mut tester, "Everyday").await;
			script.lock().unwrap().preview = Reply::Hold;
			paste(&fixture, &navigation, &format!("  {BITCOIN}\n"));

			// The lookup is visible while it runs, and the address shows in
			// full so it can be checked.
			wait_for(&mut tester, "Looking up this Bitcoin wallet…").await;
			wait_for(&mut tester, "Watch a wallet").await;
			wait_for_widget(&mut tester, &Finder::label(format!("Address {BITCOIN}"))).await;
			absent(&tester, &button("Watch this wallet"));
			tokio::time::timeout(WAIT, async {
				while script.lock().unwrap().held.is_empty() {
					settle().await;
				}
			})
			.await
			.unwrap();
			assert_eq!(
				sent(&script),
				[
					("wallet/supportedNetworks".into(), json!({})),
					("wallet/list".into(), json!({"entityId": "home"})),
					(
						"wallet/preview".into(),
						json!({"entityId": "home", "address": BITCOIN})
					),
				]
			);
			let held = script.lock().unwrap().held.pop().unwrap();
			held.reply(preview(2, 2, Some(124_000)));

			wait_for(
				&mut tester,
				"This is a Bitcoin wallet holding about USD $1,240.00 in 2 assets.",
			)
			.await;
			assert_eq!(field_value(&tester, "Account name"), "Bitcoin wallet");
			assert!(!tester.query_all_by_text(intake_read_only()).is_empty());
			assert_accessible(&tester, "the wallet door");
			guard(&mut tester, "the wallet door");
			resize(&mut tester, 390.0, 844.0);

			tester
				.enter_text(&Finder::label("Account name"), "Cold storage")
				.unwrap();
			clear(&script);
			press(&mut tester, &button("Watch this wallet")).await;
			wait_for(&mut tester, "Worth about").await;
			assert_eq!(
				sent(&script).first().cloned(),
				Some((
					"wallet/connect".into(),
					json!({"entityId": "home", "network": "bitcoinMainnet", "address": BITCOIN,
						"accountName": "Cold storage"})
				))
			);
			assert_eq!(
				navigation.current(),
				Route::Accounts(Accounts::for_account("home", Some("wallet-account".into())))
			);
			assert!(fixture.session.door().offer().is_none());
			wait_for(&mut tester, "Cold storage").await;
			wait_for(&mut tester, "Read again").await;
		})
		.await;
}

fn intake_read_only() -> &'static str {
	"Kept outside your budget, so Ready to assign won't change. OpenBudget only reads this address: it can't move this money."
}

#[tokio::test(flavor = "current_thread")]
async fn every_door_state_says_what_happened_and_sends_only_what_it_must() {
	LocalSet::new()
		.run_until(async {
			let mut old = wallet_account("Old XRP");
			old["id"] = json!("old-xrp");
			let (fixture, script, mut tester, navigation) =
				screen_with(Accounts::new("home"), |script| script.accounts.push(old)).await;
			wait_for(&mut tester, "Everyday").await;
			let door = |text: &str| paste(&fixture, &navigation, text);

			// A chain with no reader is named, and nothing is sent.
			for (text, said) in [
				(
					ETHEREUM,
					"This is an Ethereum address. OpenBudget can't read Ethereum wallets yet.",
				),
				(
					TRON,
					"This is a Tron address. OpenBudget can't read Tron wallets yet.",
				),
			] {
				clear(&script);
				door(text);
				wait_for(&mut tester, said).await;
				settle().await;
				assert!(paths(&script).is_empty(), "{text}: {:?}", paths(&script));
				absent(&tester, &button("Watch this wallet"));
				close_door(&mut tester);
			}

			// A chain whose reader has no key here: only the server's list of
			// what it can read is asked for.
			clear(&script);
			door(SOLANA);
			wait_for(
				&mut tester,
				"This is a Solana address, but reading Solana wallets isn't set up on this server yet.",
			)
			.await;
			assert_eq!(paths(&script), ["wallet/supportedNetworks"]);
			absent(&tester, &button("Watch this wallet"));
			close_door(&mut tester);

			// An address the budget watches already opens its account, and is
			// never previewed again.
			let mut watched = wallet(XRPL, "xrplMainnet");
			watched["accountId"] = json!("old-xrp");
			script.lock().unwrap().wallets = json!([watched]);
			clear(&script);
			door(XRPL);
			wait_for(
				&mut tester,
				"This XRP Ledger wallet is already watched in this budget, as Old XRP.",
			)
			.await;
			assert_eq!(paths(&script), ["wallet/supportedNetworks", "wallet/list"]);
			press(&mut tester, &button("Open it")).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(Accounts::for_account("home", Some("old-xrp".into())))
			);
			navigation.replace(Accounts::new("home"));
			{
				let mut script = script.lock().unwrap();
				script.wallets = json!([]);
			}

			// An empty wallet can still be watched.
			script.lock().unwrap().preview = Reply::Json(preview(0, 0, None));
			door(BITCOIN);
			wait_for(
				&mut tester,
				"This Bitcoin wallet is empty right now. You can still watch it.",
			)
			.await;
			wait_for_widget(&mut tester, &button("Watch this wallet")).await;
			close_door(&mut tester);

			// Holdings without prices are counted, not valued.
			script.lock().unwrap().preview = Reply::Json(preview(3, 0, None));
			door(BITCOIN);
			wait_for(
				&mut tester,
				"This is a Bitcoin wallet holding 3 assets. Their prices aren't known yet.",
			)
			.await;
			close_door(&mut tester);

			// Failures say what happened, and Try again looks it up again.
			for (reply, offline, said) in [
				(
					Reply::Fail(400, exception("WalletPreviewRateLimitedException")),
					false,
					"That's a lot of wallet lookups in one hour. Wait a little, then try again.",
				),
				(
					Reply::Fail(500, Value::Null),
					false,
					"The Bitcoin network didn't answer in time. Try again in a moment.",
				),
				(
					Reply::Json(
						json!({"network":"bitcoinMainnet","address":BITCOIN,"networks":[{
						"network":"bitcoinMainnet","holdingCount":0,"pricedHoldingCount":0,
						"readError":"timed out"}],"warnings":[]}),
					),
					false,
					"The Bitcoin network didn't answer in time. Try again in a moment.",
				),
				(
					Reply::HangUp,
					false,
					"OpenBudget couldn't reach its server to look up this wallet. Try again in a moment.",
				),
				(
					Reply::HangUp,
					true,
					"You're offline, so this wallet can't be looked up. Try again once you're connected.",
				),
			] {
				intake::wallet_test_offline(offline);
				script.lock().unwrap().preview = reply;
				door(BITCOIN);
				wait_for(&mut tester, said).await;
				assert_accessible(&tester, said);
				script.lock().unwrap().preview = Reply::Json(preview(1, 1, Some(9_950)));
				clear(&script);
				press(&mut tester, &button("Try again")).await;
				wait_for(
					&mut tester,
					"This is a Bitcoin wallet holding about USD $99.50.",
				)
				.await;
				assert_eq!(
					paths(&script),
					["wallet/supportedNetworks", "wallet/list", "wallet/preview"]
				);
				close_door(&mut tester);
			}
			intake::wallet_test_offline(false);

			// Watching can fail too, and keeps what was found.
			script.lock().unwrap().connect = Reply::HangUp;
			door(BITCOIN);
			press(&mut tester, &button("Watch this wallet")).await;
			wait_for(
				&mut tester,
				"OpenBudget couldn't watch this wallet just now. Try again in a moment.",
			)
			.await;
			wait_for_widget(&mut tester, &button("Watch this wallet")).await;
			close_door(&mut tester);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_pasted_secret_is_refused_and_never_sent() {
	LocalSet::new()
		.run_until(async {
			let (fixture, script, mut tester, navigation) = screen(Accounts::new("home")).await;
			wait_for(&mut tester, "Everyday").await;
			for (text, said) in [
				(
					PHRASE,
					"That looks like a recovery phrase. OpenBudget never needs it, so it wasn't kept or sent. Don't share it with anyone.",
				),
				(
					"5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ",
					"That looks like a private key. OpenBudget never needs it, so it wasn't kept or sent. Don't share it with anyone.",
				),
				(
					"1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNb",
					"This looks like a Bitcoin address, but a character is wrong. Check it and try again.",
				),
			] {
				clear(&script);
				paste(&fixture, &navigation, text);
				wait_for(&mut tester, said).await;
				settle().await;
				assert!(paths(&script).is_empty());
				// Nothing to add: only Close.
				absent(&tester, &button("Watch this wallet"));
				absent(&tester, &button("Choose another file"));
				assert!(tester.query_all_by_text(text).is_empty(), "the text is never shown");
				assert_accessible(&tester, said);
				close_door(&mut tester);
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn watch_a_wallet_opens_a_focused_field_and_gives_focus_back() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = screen(Accounts::new("home")).await;
			wait_for(&mut tester, "Everyday").await;
			let opener = Finder::test_id("accounts-watch-wallet");
			wait_for_widget(&mut tester, &opener).await;
			let before = tester.find(&opener).unwrap().props.focus_request;
			press(&mut tester, &button("Watch a wallet")).await;
			wait_for(&mut tester, "Paste or type a wallet address to see what it holds.").await;
			let address = Finder::label("Wallet address");
			assert!(
				tester
					.find(&address)
					.unwrap()
					.props
					.focus_request
					.is_some_and(|serial| serial > 0),
				"the field takes focus"
			);
			// Look it up waits for an address, and says why.
			assert_accessible(&tester, "the empty wallet field");

			// Closing gives focus back to Watch a wallet.
			close_door(&mut tester);
			assert!(tester.find(&opener).unwrap().props.focus_request > before);
			press(&mut tester, &button("Watch a wallet")).await;
			wait_for_widget(&mut tester, &address).await;

			// A typo is caught before anything is sent.
			tester
				.enter_text(&address, "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNb")
				.unwrap();
			press_enter_in(&mut tester, "Wallet address");
			wait_for(
				&mut tester,
				"This looks like a Bitcoin address, but a character is wrong. Check it and try again.",
			)
			.await;
			assert!(paths(&script).is_empty());

			// A secret pasted in is cleared from the field at once.
			tester.enter_text(&address, PHRASE).unwrap();
			tester.pump();
			assert_eq!(field_value(&tester, "Wallet address"), "");
			wait_for(
				&mut tester,
				"That looks like a recovery phrase. OpenBudget never needs it, so it wasn't kept or sent. Don't share it with anyone.",
			)
			.await;
			assert!(paths(&script).is_empty());

			// A whole address pasted in is looked up at once.
			tester.enter_text(&address, BITCOIN).unwrap();
			wait_for(
				&mut tester,
				"This is a Bitcoin wallet holding about USD $1,240.00 in 2 assets.",
			)
			.await;
			assert_eq!(field_value(&tester, "Wallet address"), BITCOIN);
			assert_eq!(
				paths(&script),
				["wallet/supportedNetworks", "wallet/list", "wallet/preview"]
			);

			guard(&mut tester, "the wallet field");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_phone_add_sheet_offers_watch_a_wallet_beside_files() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, _script, mut tester, _navigation) =
				screen(Accounts::new("home").with_sheet("add")).await;
			let opener = Finder::test_id("register-add-wallet");
			wait_for_widget(&mut tester, &opener).await;
			wait_for_widget(&mut tester, &Finder::test_id("register-add-file")).await;
			// The keypad opens with the sheet; Done puts it away.
			press(&mut tester, &button("Done")).await;
			let before = tester.find(&opener).unwrap().props.focus_request;
			press(&mut tester, &opener).await;
			wait_for(
				&mut tester,
				"Paste or type a wallet address to see what it holds.",
			)
			.await;
			assert!(
				tester
					.find(&Finder::label("Wallet address"))
					.unwrap()
					.props
					.focus_request
					.is_some_and(|serial| serial > 0),
				"the field takes focus"
			);
			close_door(&mut tester);
			assert!(tester.find(&opener).unwrap().props.focus_request > before);
		})
		.await;
}

// ── The wallet's account ────────────────────────────────────────────────

async fn wallet_screen() -> (Fixture, Shared, WidgetTester, Navigation) {
	let (fixture, script, tester, navigation) =
		screen(Accounts::for_account("home", Some("wallet-account".into()))).await;
	script
		.lock()
		.unwrap()
		.accounts
		.push(wallet_account("Bitcoin wallet"));
	(fixture, script, tester, navigation)
}

#[tokio::test(flavor = "current_thread")]
async fn the_wallet_account_shows_a_figure_a_list_and_two_actions() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = wallet_screen().await;
			wait_for(&mut tester, "Worth about").await;
			// No rate to pounds: the figure stays in dollars, and says so.
			wait_for(&mut tester, "USD $1,240.00").await;
			wait_for(&mut tester, "Shown in USD: there's no USD to GBP rate yet.").await;
			wait_for(&mut tester, "Read 5 minutes ago.").await;
			wait_for(&mut tester, "0.5 BTC").await;
			wait_for(&mut tester, "Older price, from 3 days ago").await;
			wait_for(&mut tester, "No price, so not counted").await;
			wait_for(&mut tester, "1 more is hidden because it looks like spam.").await;
			assert!(tester.query_all_by_text("Free tokens").is_empty());
			wait_for(&mut tester, "Bitcoin").await;
			wait_for(&mut tester, crate_read_only()).await;
			absent(&tester, &button("Add transaction"));
			// The address is short until asked for in full.
			press(
				&mut tester,
				&button("Address 1A1zP1…DivfNa, show it in full"),
			)
			.await;
			wait_for_widget(
				&mut tester,
				&button(&format!("Address {BITCOIN}, show it shortened")),
			)
			.await;
			assert_eq!(
				sent(&script)[..2],
				[
					(
						"wallet/getForAccount".into(),
						json!({"accountId": "wallet-account"})
					),
					(
						"wallet/listHoldings".into(),
						json!({"walletId": "wallet-1"})
					),
				]
			);
			assert_accessible(&tester, "the wallet account");
			guard(&mut tester, "the wallet account");

			// On a wide screen the sidebar keeps the wallet apart.
			wait_for_widget(&mut tester, &Finder::test_id("budget-sidebar-wallets")).await;
			wait_for(&mut tester, "WALLETS").await;
			wait_for(&mut tester, "Outside budget").await;
		})
		.await;
}

fn crate_read_only() -> &'static str {
	"Watch only. OpenBudget reads what this address holds: it can't move this money, and watching it doesn't prove the wallet is yours. It's kept outside your budget."
}

#[tokio::test(flavor = "current_thread")]
async fn the_wallet_figure_converts_when_there_is_a_rate() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = wallet_screen().await;
			script.lock().unwrap().fx = Reply::Json(json!({"fromCurrencyCode":"USD","toCurrencyCode":"GBP","rate":"0.8",
				"rateDate":"2026-12-02T00:00:00.000Z","source":"market","isStale":true}));
			wait_for(&mut tester, "£992.00").await;
			wait_for(
				&mut tester,
				"Converted from USD $1,240.00 at the 2 Dec 2026 rate. That rate is old.",
			)
			.await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn an_empty_wallet_says_so() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = wallet_screen().await;
			script.lock().unwrap().holdings = json!([]);
			wait_for(&mut tester, "This wallet holds nothing right now.").await;
			guard(&mut tester, "an empty wallet");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn read_again_shows_progress_and_says_what_it_did() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = wallet_screen().await;
			wait_for(&mut tester, "0.5 BTC").await;
			script.lock().unwrap().sync = Reply::Hold;
			clear(&script);
			press(&mut tester, &button("Read again")).await;
			wait_for(&mut tester, "Reading this wallet…").await;
			assert_accessible(&tester, "reading again");
			tokio::time::timeout(WAIT, async {
				while script.lock().unwrap().held.is_empty() {
					settle().await;
				}
			})
			.await
			.unwrap();
			assert_eq!(
				sent(&script),
				[("wallet/sync".into(), json!({"walletId": "wallet-1"}))]
			);
			let held = script.lock().unwrap().held.pop().unwrap();
			held.reply(sync(&["bitcoinMainnet"], &[]));
			wait_for(&mut tester, "Read again just now.").await;
			// The page reads the wallet again after it.
			assert!(paths(&script).contains(&"wallet/listHoldings".to_owned()));

			script.lock().unwrap().sync = Reply::Json(sync(&[], &[]));
			press(&mut tester, &button("Read again")).await;
			wait_for(
				&mut tester,
				"It was read in the last 5 minutes, so these figures are already current.",
			)
			.await;

			script.lock().unwrap().sync = Reply::Fail(500, Value::Null);
			press(&mut tester, &button("Read again")).await;
			wait_for(
				&mut tester,
				"This wallet couldn't be read just now. These figures are from the last read.",
			)
			.await;
			// The figures stay.
			assert!(!tester.query_all_by_text("0.5 BTC").is_empty());
			guard(&mut tester, "a failed read");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn stop_watching_confirms_then_removes_the_wallet_account() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, navigation) = wallet_screen().await;
			wait_for(&mut tester, "0.5 BTC").await;
			press(&mut tester, &button("Stop watching")).await;
			wait_for(&mut tester, "Stop watching this wallet?").await;
			wait_for(
				&mut tester,
				"OpenBudget will stop reading 1A1zP1…DivfNa and remove the Bitcoin wallet account, with its holdings and the values it recorded.",
			)
			.await;
			wait_for(
				&mut tester,
				"Nothing happens to the wallet itself, and your budget doesn't change.",
			)
			.await;
			assert_accessible(&tester, "stop watching");
			guard(&mut tester, "stop watching");
			resize(&mut tester, 390.0, 844.0);

			// Keep watching closes it with nothing sent.
			clear(&script);
			press(&mut tester, &button("Keep watching")).await;
			wait_gone(&mut tester, &Finder::test_id("wallet-stop")).await;
			assert!(paths(&script).is_empty());

			press(&mut tester, &button("Stop watching")).await;
			press(&mut tester, &Finder::test_id("wallet-stop")).await;
			wait_for(&mut tester, "Stopped watching Bitcoin wallet.").await;
			assert_eq!(
				sent(&script),
				[(
					"wallet/disconnect".into(),
					json!({"walletId": "wallet-1", "deleteAccount": true})
				)]
			);
			assert_eq!(navigation.current(), Route::Accounts(Accounts::new("home")));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_holding_can_be_hidden_shown_and_counted_again() {
	LocalSet::new()
		.run_until(async {
			let (_fixture, script, mut tester, _navigation) = wallet_screen().await;
			wait_for(&mut tester, "USD $1,240.00").await;
			clear(&script);
			press(
				&mut tester,
				&button("Hide Bitcoin and leave it out of this wallet's value"),
			)
			.await;
			wait_for(&mut tester, "Hidden by you: 1.").await;
			// Only what is still counted makes up the figure.
			wait_for(&mut tester, "USD $240.00").await;
			assert_eq!(
				sent(&script)[0],
				(
					"wallet/setHoldingVerdict".into(),
					json!({"walletHoldingId": "h-BTC", "verdict": "hiddenByUser"})
				)
			);
			wait_for(&mut tester, "1 more is hidden because it looks like spam.").await;
			assert!(tester.query_all_by_text("0.5 BTC").is_empty());

			// A tall screen keeps the hidden list in view.
			resize(&mut tester, 390.0, 1400.0);
			press(&mut tester, &button("Show hidden holdings")).await;
			wait_for(&mut tester, "Free tokens").await;
			wait_for(&mut tester, "0.5 BTC").await;
			assert_accessible(&tester, "hidden holdings");
			guard(&mut tester, "hidden holdings");

			clear(&script);
			press(&mut tester, &button("Count Free tokens in this wallet's value")).await;
			wait_gone(&mut tester, &button("Count Free tokens in this wallet's value")).await;
			assert_eq!(
				sent(&script)[0],
				(
					"wallet/setHoldingVerdict".into(),
					json!({"walletHoldingId": "h-FREE", "verdict": "allowedByUser"})
				)
			);

			script.lock().unwrap().verdict = Reply::Fail(500, Value::Null);
			press(&mut tester, &button("Count Bitcoin in this wallet's value")).await;
			wait_for(&mut tester, "That change wasn't saved. Try again.").await;
			// Nothing changed on the page.
			wait_for(&mut tester, "Hidden by you: 1.").await;

			press(&mut tester, &button("Hide them again")).await;
			wait_gone(&mut tester, &Finder::test_id("wallet-hidden-holdings")).await;
		})
		.await;
}
