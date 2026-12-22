//! What a wallet is asked to approve, and the routes that prepare it, send it
//! and record a cancellation. `tests/solana.rs` runs the same steps against
//! the real program.

use solana_kit_associated_token_account::TOKEN_PROGRAM;
use solana_kit_core::Address;
use solana_kit_core::Hash;
use solana_kit_core::Instruction;
use solana_kit_core::transaction::Transaction;
use solana_kit_subscriptions::Header;
use solana_kit_subscriptions::Plan;
use solana_kit_subscriptions::PlanData;
use solana_kit_subscriptions::PlanTerms;
use solana_kit_subscriptions::SubscriptionAuthority;
use solana_kit_subscriptions::SubscriptionDelegation;
use solana_kit_token::AccountState;
use solana_kit_token::Token;

use super::super::solana::accounts::WalletAccounts;
use super::super::solana::approval;
use super::super::solana::approval::Step;
use super::super::solana::chain::Blockhash;
use super::super::solana::chain::fake::SendMode;
use super::super::solana::service::ApprovalStatus;
use super::*;

const NOW: i64 = 1_800_000_000;
const DAY: i64 = 24 * 60 * 60;
const SOL: u64 = 1_000_000_000;
const USDC: u64 = 1_000_000;

fn bytes(byte: u8) -> Address {
	Address::from_bytes([byte; 32])
}

fn plan_address() -> Address {
	PLAN_ADDRESS.parse().unwrap()
}

fn mint() -> Address {
	USDC_MINT.parse().unwrap()
}

fn plan_terms() -> PlanTerms {
	PlanTerms {
		amount: 20 * USDC,
		period_hours: 720,
		created_at: 1_700_000_000,
	}
}

fn sold_plan() -> Plan {
	Plan {
		discriminator: 1,
		owner: bytes(5),
		bump: 255,
		status: 1,
		data: PlanData {
			plan_id: 1,
			mint: mint(),
			terms: plan_terms(),
			end_ts: 0,
			destinations: vec![bytes(0); 4],
			pullers: vec![bytes(0); 4],
			metadata_uri: String::new(),
		},
	}
}

/// A wallet with money that has never used the program.
fn new_wallet(wallet: &Wallet) -> WalletAccounts {
	WalletAccounts {
		lamports: SOL,
		usdc: Some(Token {
			mint: mint(),
			owner: wallet.key.address(),
			amount: 50 * USDC,
			delegate: None,
			state: AccountState::Initialized,
			is_native: None,
			delegated_amount: 0,
			close_authority: None,
		}),
		authority: None,
		subscription: None,
		plan: Some(sold_plan()),
	}
}

/// The same wallet after subscribing and paying at [`NOW`].
fn subscribed(wallet: &Wallet) -> WalletAccounts {
	let me = wallet.key.address();
	let authority = address::authority(&me, &mint()).unwrap();
	let mut accounts = new_wallet(wallet);
	let usdc = accounts.usdc.as_mut().unwrap();
	usdc.delegate = Some(authority);
	usdc.delegated_amount = u64::MAX;
	accounts.authority = Some(SubscriptionAuthority {
		discriminator: 0,
		user: me,
		token_mint: mint(),
		payer: me,
		bump: 255,
		init_id: 7,
	});
	accounts.subscription = Some(SubscriptionDelegation {
		header: Header {
			discriminator: 4,
			version: 1,
			bump: 254,
			delegator: me,
			delegatee: plan_address(),
			payer: me,
			init_id: 7,
		},
		terms: plan_terms(),
		amount_pulled_in_period: 20 * USDC,
		current_period_start_ts: NOW,
		expires_at_ts: 0,
	});
	accounts
}

fn step(wallet: &Wallet, accounts: &WalletAccounts, now: i64) -> Step {
	approval::subscribe(&plan_address(), &mint(), &wallet.key.address(), accounts, now).unwrap()
}

/// The program's names for the instructions a step asks for.
fn asked(step: &Step) -> Vec<&'static str> {
	let Step::Approve(instructions) = step else {
		panic!("{step:?}");
	};
	instructions.iter().map(name).collect()
}

fn name(instruction: &Instruction) -> &'static str {
	assert_eq!(instruction.program_address, solana_kit_subscriptions::PROGRAM);
	match instruction.data[0] {
		0 => "open authority",
		3 => "revoke",
		11 => "subscribe",
		12 => "cancel",
		13 => "resume",
		other => panic!("instruction {other}"),
	}
}

#[test]
fn a_new_wallet_opens_the_authority_and_subscribes_in_one_approval() {
	let wallet = wallet(60);
	let step = step(&wallet, &new_wallet(&wallet), NOW);
	assert_eq!(asked(&step), ["open authority", "subscribe"]);
	let Step::Approve(instructions) = step else {
		unreachable!()
	};
	// Only the wallet signs, and only its own accounts change.
	let me = wallet.key.address();
	for instruction in &instructions {
		for account in &instruction.accounts {
			assert!(!account.role.is_signer() || account.address == me);
		}
	}
	assert!(instructions[0].accounts.iter().any(|a| a.address == TOKEN_PROGRAM));
}

#[test]
fn a_wallet_is_asked_only_for_what_is_missing() {
	let wallet = wallet(61);
	let held = subscribed(&wallet);
	assert_eq!(step(&wallet, &held, NOW + 60), Step::Done);

	let mut revoked = held.clone();
	revoked.usdc.as_mut().unwrap().delegate = None;
	assert_eq!(asked(&step(&wallet, &revoked, NOW + 60)), ["open authority"]);
	let mut spent = held.clone();
	spent.usdc.as_mut().unwrap().delegated_amount = 20 * USDC - 1;
	assert_eq!(asked(&step(&wallet, &spent, NOW + 60)), ["open authority"]);

	let mut other_plan_only = held;
	other_plan_only.subscription = None;
	assert_eq!(asked(&step(&wallet, &other_plan_only, NOW + 60)), ["subscribe"]);
}

#[test]
fn a_cancelled_wallet_resumes_until_its_period_ends_and_then_starts_again() {
	let wallet = wallet(62);
	let mut accounts = subscribed(&wallet);
	let ends = NOW + 30 * DAY;
	accounts.subscription.as_mut().unwrap().expires_at_ts = ends;
	// This period is paid, so resuming needs no USDC.
	accounts.usdc.as_mut().unwrap().amount = 0;
	assert_eq!(asked(&step(&wallet, &accounts, ends - 1)), ["resume"]);
	assert_eq!(step(&wallet, &accounts, ends), Step::NeedsUsdc);
	accounts.usdc.as_mut().unwrap().amount = 20 * USDC;
	assert_eq!(asked(&step(&wallet, &accounts, ends)), ["revoke", "subscribe"]);
}

#[test]
fn a_wallet_that_reset_its_authority_waits_for_the_old_subscription_to_end() {
	let wallet = wallet(63);
	let mut accounts = subscribed(&wallet);
	accounts.authority.as_mut().unwrap().init_id = 8;
	assert_eq!(step(&wallet, &accounts, NOW + 60), Step::Reset);
	accounts.authority = None;
	assert_eq!(step(&wallet, &accounts, NOW + 60), Step::Reset);
}

#[test]
fn a_wallet_without_enough_money_is_told_which() {
	let wallet = wallet(64);
	let mut accounts = new_wallet(&wallet);
	accounts.usdc.as_mut().unwrap().amount = 20 * USDC - 1;
	assert_eq!(step(&wallet, &accounts, NOW), Step::NeedsUsdc);
	accounts.usdc = None;
	assert_eq!(step(&wallet, &accounts, NOW), Step::NeedsUsdc);
	let mut accounts = new_wallet(&wallet);
	accounts.lamports = 4_000_000;
	assert_eq!(step(&wallet, &accounts, NOW), Step::NeedsSol);
	// Someone who has subscribed before pays only the network fee.
	let mut held = subscribed(&wallet);
	held.lamports = 1_000_000;
	held.subscription.as_mut().unwrap().expires_at_ts = NOW + DAY;
	assert_eq!(asked(&step(&wallet, &held, NOW + 60)), ["resume"]);
}

#[test]
fn a_plan_that_is_not_the_one_on_offer_is_never_put_to_a_wallet() {
	let wallet = wallet(65);
	let refuse = |change: fn(&mut Plan)| {
		let mut accounts = new_wallet(&wallet);
		change(accounts.plan.as_mut().unwrap());
		approval::subscribe(&plan_address(), &mint(), &wallet.key.address(), &accounts, NOW).unwrap_err();
	};
	refuse(|plan| plan.data.terms.amount += 1);
	refuse(|plan| plan.data.terms.period_hours = 24);
	refuse(|plan| plan.data.mint = bytes(9));
	refuse(|plan| plan.status = 0);
	refuse(|plan| plan.data.end_ts = NOW);
	let mut accounts = new_wallet(&wallet);
	accounts.plan = None;
	approval::subscribe(&plan_address(), &mint(), &wallet.key.address(), &accounts, NOW).unwrap_err();
}

#[test]
fn cancelling_asks_once() {
	let wallet = wallet(66);
	let me = wallet.key.address();
	let mut accounts = subscribed(&wallet);
	let cancel = |accounts: &WalletAccounts| approval::cancel(&plan_address(), &me, accounts).unwrap();
	assert_eq!(asked(&cancel(&accounts)), ["cancel"]);
	accounts.subscription.as_mut().unwrap().expires_at_ts = NOW + DAY;
	assert_eq!(cancel(&accounts), Step::Done);
	assert_eq!(cancel(&new_wallet(&wallet)), Step::Done);
}

// ── The service ─────────────────────────────────────────────────────────────

fn decoded(transaction: &str) -> Transaction {
	use base64::Engine as _;
	let wire = base64::engine::general_purpose::STANDARD.decode(transaction).unwrap();
	Transaction::decode(&wire).unwrap()
}

fn encoded(transaction: &Transaction) -> String {
	use base64::Engine as _;
	base64::engine::general_purpose::STANDARD.encode(transaction.encode(true).unwrap())
}

#[tokio::test]
async fn a_prepared_transaction_is_paid_and_signed_by_the_wallet_alone() {
	let state = state().await;
	let user_id = user(&state, "sol-prepare").await;
	let wallet = wallet(67);
	let chain = Arc::new(FakeChain::default());
	*chain.accounts.lock().unwrap() = new_wallet(&wallet);
	let service = service(&chain);
	let view = service.prepare_subscription(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	assert_eq!(view.status, ApprovalStatus::Approve);
	assert_eq!(view.subscriber_address, wallet.address);
	let transaction = decoded(view.transaction_base64.as_deref().unwrap());
	assert_eq!(transaction.message().signers(), [wallet.key.address()]);
	assert_eq!(transaction.signatures(), [None]);

	// Unsigned, it is not sent.
	let unsigned = service.submit(&view.transaction_base64.unwrap()).await.unwrap_err();
	assert_eq!(unsigned.code, "ValidationException");
	assert!(chain.approvals.lock().unwrap().is_empty());
	let signed = transaction.sign(&wallet.key).unwrap();
	service.submit(&encoded(&signed)).await.unwrap();
	assert_eq!(
		*chain.approvals.lock().unwrap(),
		[signed.signatures()[0].unwrap().to_string()]
	);
}

#[tokio::test]
async fn a_wallet_that_cannot_subscribe_gets_no_transaction() {
	let state = state().await;
	let user_id = user(&state, "sol-poor").await;
	let wallet = wallet(68);
	let chain = Arc::new(FakeChain::default());
	let service = service(&chain);
	let mut poor = new_wallet(&wallet);
	poor.usdc = None;
	*chain.accounts.lock().unwrap() = poor;
	let view = service.prepare_subscription(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	assert_eq!(
		serde_json::to_value(&view).unwrap(),
		json!({"status": "needsUsdc", "subscriberAddress": wallet.address, "transactionBase64": null})
	);
	for unusable in ["", "not-an-address-0OIl"] {
		let error = service.prepare_subscription(&state.db, user_id, unusable, base_now()).await.unwrap_err();
		assert_eq!(error.code, "ValidationException");
	}
	*chain.fetch_error.lock().unwrap() = Some("https://rpc.example.test/?key=secret".into());
	let error = service.prepare_subscription(&state.db, user_id, &wallet.address, base_now()).await.unwrap_err();
	assert_eq!(error.code, "BillingProviderException");
	assert!(!error.message.contains("secret"), "{}", error.message);
}

/// A wallet pays for one account. Asked from another, it is refused before it
/// approves anything.
#[tokio::test]
async fn a_wallet_that_pays_for_another_account_is_not_asked() {
	let state = state().await;
	let wallet = wallet(72);
	let owner = seed(&state, "sol-owner", &wallet.subscription(), base_now(), base_now() + Duration::days(9)).await;
	let chain = Arc::new(FakeChain::default());
	*chain.accounts.lock().unwrap() = new_wallet(&wallet);
	let service = service(&chain);
	let other = user(&state, "sol-not-owner").await;
	let error = service
		.prepare_subscription(&state.db, other, &wallet.address, base_now())
		.await
		.unwrap_err();
	assert_eq!(error.code, "ForbiddenException");
	service.prepare_subscription(&state.db, owner, &wallet.address, base_now()).await.unwrap();
}

/// Only what a wallet signed for the subscriptions program is sent: this
/// route is not a way to send any transaction through the server's RPC.
#[tokio::test]
async fn other_transactions_are_not_sent() {
	let state = state().await;
	let user_id = user(&state, "sol-other-tx").await;
	let wallet = wallet(69);
	let chain = Arc::new(FakeChain::default());
	let service = service(&chain);
	let blockhash = Blockhash {
		hash: Hash::from_bytes([1; 32]),
		last_valid_block_height: 1,
	};
	let elsewhere = Instruction {
		program_address: TOKEN_PROGRAM,
		accounts: Vec::new(),
		data: vec![1],
	};
	let transfer = approval::transaction(wallet.key.address(), &[elsewhere], blockhash)
		.unwrap()
		.sign(&wallet.key)
		.unwrap();
	for refused in [encoded(&transfer), "A".repeat(2_000), "!!".into(), String::new()] {
		let error = service.submit(&refused).await.unwrap_err();
		assert_eq!(error.code, "ValidationException");
	}
	assert!(chain.approvals.lock().unwrap().is_empty());

	*chain.accounts.lock().unwrap() = new_wallet(&wallet);
	let view = service.prepare_subscription(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let signed = decoded(&view.transaction_base64.unwrap()).sign(&wallet.key).unwrap();
	for uncertain in [SendMode::Fail, SendMode::TimeoutBeforeLanding] {
		chain.set_mode(uncertain);
		let error = service.submit(&encoded(&signed)).await.unwrap_err();
		assert_eq!(error.code, "BillingProviderException");
	}
}

/// Cancelling stops renewals and keeps the paid period. Subscribing again
/// inside it renews the same plan without another charge.
#[tokio::test]
async fn cancelling_keeps_the_paid_period_and_resuming_costs_nothing() {
	let state = state().await;
	let wallet = wallet(70);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let user_id = user(&state, "sol-cancel").await;
	let missing = service.prepare_cancellation(&state.db, user_id).await.unwrap_err();
	assert_eq!(missing.code, "NotFoundException");

	let confirm = async || {
		let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
		let signature = wallet.sign(&message);
		service
			.confirm_subscription(&state.db, user_id, &wallet.address, &message, &signature, base_now())
			.await
			.unwrap()
	};
	let paid = confirm().await;
	assert_eq!(chain.transfers().len(), 1);

	*chain.accounts.lock().unwrap() = subscribed(&wallet);
	let view = service.prepare_cancellation(&state.db, user_id).await.unwrap();
	assert_eq!(view.status, ApprovalStatus::Approve);
	assert_eq!(view.subscriber_address, wallet.address);
	// Nothing is recorded until the chain says so.
	let early = service.confirm_cancellation(&state.db, user_id).await.unwrap_err();
	assert_eq!(early.code, "ValidationException");
	assert_eq!(row(&state, &paid.external_id).await.status, "active");

	let mut cancelled = wallet.snapshot();
	cancelled.subscription_active = false;
	chain.add(cancelled);
	let ended = service.confirm_cancellation(&state.db, user_id).await.unwrap();
	assert_eq!(ended.status, "canceled");
	assert_eq!(ended.current_period_end, paid.current_period_end);
	assert_eq!(row(&state, &paid.external_id).await.status, "canceled");
	let again = service.confirm_cancellation(&state.db, user_id).await.unwrap_err();
	assert_eq!(again.code, "NotFoundException");

	chain.add(wallet.snapshot());
	let resumed = confirm().await;
	assert_eq!(resumed.status, "active");
	assert_eq!(resumed.current_period_end, paid.current_period_end);
	assert_eq!(row(&state, &paid.external_id).await.status, "active");
	assert_eq!(chain.transfers().len(), 1, "the period was already paid");
}

#[tokio::test]
async fn a_subscription_closed_on_chain_can_still_be_cancelled_here() {
	let state = state().await;
	let wallet = wallet(71);
	let user_id = seed(&state, "sol-closed", &wallet.subscription(), base_now(), base_now() + Duration::days(9)).await;
	let service = service(&Arc::new(FakeChain::default()));
	let view = service.prepare_cancellation(&state.db, user_id).await.unwrap();
	assert_eq!(view.status, ApprovalStatus::Ready);
	assert_eq!(service.confirm_cancellation(&state.db, user_id).await.unwrap().status, "canceled");
}

// ── The collector ───────────────────────────────────────────────────────────

#[tokio::test]
async fn a_subscription_cancelled_in_the_wallet_is_not_charged() {
	let state = state().await;
	let id = "solana_collect_cancelled";
	let end = base_now() + Duration::hours(12);
	seed(&state, "collect-cancelled", id, end - Duration::days(30), end).await;
	let mut snapshot = snapshot_for(id, "subscriber_cancelled");
	snapshot.subscription_active = false;
	let chain = FakeChain::with(snapshot);
	let report = collect(&state, &chain).await;
	assert_eq!((report.cancelled, report.failed), (1, 0));
	assert!(chain.transfers().is_empty());
	let row = row(&state, id).await;
	assert_eq!(row.status, "canceled");
	assert_eq!(row.current_period_end, end);
}

/// The program refuses a second payment in one of its periods. Trying would
/// mark someone who has paid as past due.
#[tokio::test]
async fn a_renewal_waits_until_the_program_allows_it() {
	let state = state().await;
	let id = "solana_collect_early";
	let end = base_now() + Duration::hours(12);
	seed(&state, "collect-early", id, end - Duration::days(30), end).await;
	let mut snapshot = snapshot_for(id, "subscriber_early");
	snapshot.period_open = false;
	let chain = FakeChain::with(snapshot);
	let report = collect(&state, &chain).await;
	assert_eq!((report.deferred, report.failed), (1, 0));
	assert!(chain.transfers().is_empty());
	assert_eq!(row(&state, id).await.status, "active");

	chain.add(snapshot_for(id, "subscriber_early"));
	assert_eq!(collect(&state, &chain).await.collected, 1);
}

// ── The routes ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_wallet_routes_need_the_whole_rail_and_usable_arguments() {
	let args = json!({"subscriberAddress": PLAN_ADDRESS, "transactionBase64": "AA=="});
	let unconfigured = state().await;
	let (_, token) = signed_in(&unconfigured, "sol-routes-off").await;
	for method in [
		"prepareSolanaSubscription",
		"prepareSolanaCancellation",
		"submitSolanaTransaction",
		"confirmSolanaCancellation",
	] {
		let (status, body) = rpc(&unconfigured, method, Some(&token), args.clone()).await;
		assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method}");
		assert_eq!(body["code"], "BillingRailUnavailableException", "{method}");
	}

	let state = solana_state("http://127.0.0.1:9").await;
	let (_, token) = signed_in(&state, "sol-routes-on").await;
	for (method, status, code) in [
		("prepareSolanaSubscription", StatusCode::BAD_GATEWAY, "BillingProviderException"),
		("prepareSolanaCancellation", StatusCode::NOT_FOUND, "NotFoundException"),
		("submitSolanaTransaction", StatusCode::BAD_REQUEST, "ValidationException"),
		("confirmSolanaCancellation", StatusCode::NOT_FOUND, "NotFoundException"),
	] {
		let (answered, body) = rpc(&state, method, Some(&token), args.clone()).await;
		assert_eq!((answered, body["code"].as_str()), (status, Some(code)), "{method}: {body}");
	}
}
