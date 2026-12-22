//! Runs the USDC rail against the real subscriptions program on a local
//! validator: the same JSON-RPC client, transactions and collector as
//! production, with nothing mocked but time.
//!
//! `docs/solana-subscriptions.md` says how to get the two files it needs:
//!
//! - `SOLANA_TEST_VALIDATOR`: the `solana-test-validator` program;
//! - `SOLANA_SUBSCRIPTIONS_PROGRAM`: the built `subscriptions_program.so`.
//!
//! A validator's clock cannot be moved, so to pass a month the test copies
//! every account, moves the subscription's own dates back, and starts a new
//! validator from the copies.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration as Wait;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Db;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_kit_backend::billing::solana::ApprovalStatus;
use openbudget_kit_backend::billing::solana::SolanaBillingChain;
use openbudget_kit_backend::billing::solana::SolanaBillingService;
use openbudget_kit_backend::billing::solana::TransferRequest;
use openbudget_kit_backend::billing::solana::TransferStatus;
use openbudget_kit_backend::billing::solana::address;
use openbudget_kit_backend::billing::solana::address::Address;
use openbudget_kit_backend::billing::solana::collector;
use openbudget_kit_backend::billing::solana::rpc_chain::RpcBillingChain;
use serde_json::Value;
use serde_json::json;
use solana_kit_core::AccountMeta;
use solana_kit_core::AccountRole;
use solana_kit_core::Signature;
use solana_kit_core::codecs::Decoder;
use solana_kit_core::codecs::Encoder;
use solana_kit_core::codecs::Limits;
use solana_kit_core::crypto::Keypair;
use solana_kit_core::transaction::Lifetime;
use solana_kit_core::transaction::Message;
use solana_kit_core::transaction::Transaction;
use solana_kit_core::transaction::Version;
use solana_kit_subscriptions::PROGRAM;
use solana_kit_subscriptions::SubscriptionDelegation;
use solana_kit_subscriptions::SubscriptionDelegationCodec;
use solana_kit_subscriptions::SubscriptionsError;
use solana_kit_token::AccountState;
use solana_kit_token::Mint;
use solana_kit_token::MintCodec;
use solana_kit_token::Revoke;
use solana_kit_token::Token;
use solana_kit_token::TokenCodec;

const USDC: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
const ORIGIN: &str = "https://app.openbudget.test";
const LIMITS: Limits = Limits::new(4096, 4096);
const SOL: u64 = 1_000_000_000;
/// `SubscriptionsError::AmountExceedsPeriodLimit`.
const AMOUNT_EXCEEDS_PERIOD_LIMIT: u64 = SubscriptionsError::AmountExceedsPeriodLimit.code() as u64;
/// Two deposits, one signature and what the wallet itself has to keep.
const LEAST_LAMPORTS: u64 = 1_628_640 + 1_969_680 + 5_000 + 890_880;

#[derive(Clone, Debug)]
struct Stored {
	lamports: u64,
	owner: Address,
	data: Vec<u8>,
}

/// A running validator, stopped when dropped.
struct Validator {
	process: Child,
	url: String,
	ledger: tempfile::TempDir,
}

impl Drop for Validator {
	fn drop(&mut self) {
		let _ = self.process.kill();
		let _ = self.process.wait();
	}
}

impl Validator {
	async fn start(accounts: &BTreeMap<Address, Stored>) -> Self {
		let ledger = tempfile::tempdir().unwrap();
		let free = || std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
		let port = free();
		let setting = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
		let mut command = Command::new(setting("SOLANA_TEST_VALIDATOR"));
		command
			.args(["--reset", "--bind-address", "127.0.0.1", "--faucet-port", "0"])
			.args(["--rpc-port", &port.to_string()])
			.args(["--gossip-port", &free().to_string()])
			.arg("--ledger")
			.arg(ledger.path().join("ledger"))
			.args(["--bpf-program", &PROGRAM.to_string()])
			.arg(Path::new(&setting("SOLANA_SUBSCRIPTIONS_PROGRAM")).canonicalize().unwrap())
			.stdout(std::fs::File::create(ledger.path().join("output.log")).unwrap())
			.stderr(Stdio::inherit());
		for (address, stored) in accounts {
			let file = ledger.path().join(format!("{address}.json"));
			let dump = json!({
				"pubkey": address.to_string(),
				"account": {
					"lamports": stored.lamports,
					"data": [STANDARD.encode(&stored.data), "base64"],
					"owner": stored.owner.to_string(),
					"executable": false,
					"rentEpoch": u64::MAX,
				},
			});
			std::fs::write(&file, dump.to_string()).unwrap();
			command.args(["--account", &address.to_string()]).arg(file);
		}
		let validator = Self {
			process: command.spawn().unwrap(),
			url: format!("http://127.0.0.1:{port}"),
			ledger,
		};
		for _ in 0..120 {
			// Wait until it confirms blocks, not only until it answers.
			if validator
				.call("getSlot", json!([{"commitment": "confirmed"}]))
				.await
				.and_then(|slot| slot.as_u64())
				.is_some_and(|slot| slot > 2)
			{
				return validator;
			}
			tokio::time::sleep(Wait::from_millis(500)).await;
		}
		let output = std::fs::read_to_string(validator.ledger.path().join("output.log")).unwrap();
		panic!("the validator did not start: {output}");
	}

	async fn call(&self, method: &str, params: Value) -> Option<Value> {
		let reply: Value = reqwest::Client::new()
			.post(&self.url)
			.json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
			.send()
			.await
			.ok()?
			.json()
			.await
			.ok()?;
		reply.get("result").cloned()
	}

	async fn account(&self, address: Address) -> Option<Stored> {
		let reply = self
			.call(
				"getAccountInfo",
				json!([address.to_string(), {"encoding": "base64", "commitment": "confirmed"}]),
			)
			.await
			.unwrap();
		let value = reply["value"].as_object()?;
		Some(Stored {
			lamports: value["lamports"].as_u64().unwrap(),
			owner: value["owner"].as_str().unwrap().parse().unwrap(),
			data: STANDARD.decode(value["data"][0].as_str().unwrap()).unwrap(),
		})
	}
}

fn secret(keypair_seed: u8) -> String {
	let seed = [keypair_seed; 32];
	let mut bytes = [0; 64];
	bytes[..32].copy_from_slice(&seed);
	bytes[32..].copy_from_slice(Keypair::from_seed(&seed).address().as_bytes());
	Signature::from_bytes(bytes).to_string()
}

fn holding(owner: Address, amount: u64) -> Stored {
	let token = Token {
		mint: USDC.parse().unwrap(),
		owner,
		amount,
		delegate: None,
		state: AccountState::Initialized,
		is_native: None,
		delegated_amount: 0,
		close_authority: None,
	};
	Stored {
		lamports: 2_039_280,
		owner: solana_kit_token::PROGRAM,
		data: TokenCodec.encode(&token, 4096).unwrap(),
	}
}

fn funded(lamports: u64) -> Stored {
	Stored {
		lamports,
		owner: Address::from_bytes([0; 32]),
		data: Vec::new(),
	}
}

/// One wallet, one account and the rail between them.
struct World {
	validator: Validator,
	db: Db,
	user: Id<AuthAccount>,
	wallet: Keypair,
	collector: Address,
	plan: Address,
}

impl World {
	async fn chain(&self) -> RpcBillingChain {
		RpcBillingChain::new(&self.validator.url, &secret(40), &self.plan.to_string(), USDC).unwrap()
	}

	async fn service(&self) -> SolanaBillingService {
		SolanaBillingService::new(
			Arc::new(self.chain().await),
			&self.plan.to_string(),
			USDC,
			ORIGIN,
		)
		.unwrap()
	}

	fn sign(&self, transaction_base64: &str) -> (usize, String) {
		let bytes = STANDARD.decode(transaction_base64).unwrap();
		let transaction = Transaction::decode(&bytes).unwrap();
		let signed = transaction.sign(&self.wallet).unwrap();
		(
			transaction.message().instructions().len(),
			STANDARD.encode(signed.encode(true).unwrap()),
		)
	}

	/// Asks for the next step, which must be a transaction of `instructions`
	/// instructions, and has the wallet approve it.
	async fn approve(&self, instructions: usize) {
		let service = self.service().await;
		let view = service
			.prepare_subscription(&self.db, self.user, &self.wallet.address().to_string(), Utc::now())
			.await
			.unwrap();
		assert_eq!(view.status, ApprovalStatus::Approve);
		let (count, signed) = self.sign(&view.transaction_base64.unwrap());
		assert_eq!(count, instructions);
		service.submit(&signed).await.unwrap();
		assert_eq!(self.status().await, ApprovalStatus::Ready);
	}

	async fn status(&self) -> ApprovalStatus {
		self.service()
			.await
			.prepare_subscription(&self.db, self.user, &self.wallet.address().to_string(), Utc::now())
			.await
			.unwrap()
			.status
	}

	/// Signs the server's message and confirms, which pays when due.
	async fn confirm(&self) -> Entitlement {
		let service = self.service().await;
		let address = self.wallet.address().to_string();
		let message = service.create_challenge(&self.db, self.user, &address, Utc::now()).await.unwrap();
		let signature = self.wallet.sign(message.as_bytes()).to_string();
		service
			.confirm_subscription(&self.db, self.user, &address, &message, &signature, Utc::now())
			.await
			.unwrap()
	}

	async fn cancel(&self) -> Entitlement {
		let service = self.service().await;
		let view = service.prepare_cancellation(&self.db, self.user).await.unwrap();
		assert_eq!(view.status, ApprovalStatus::Approve);
		assert_eq!(view.subscriber_address, self.wallet.address().to_string());
		// Not recorded until the chain says so.
		assert!(service.confirm_cancellation(&self.db, self.user).await.is_err());
		let (_, signed) = self.sign(&view.transaction_base64.unwrap());
		service.submit(&signed).await.unwrap();
		service.confirm_cancellation(&self.db, self.user).await.unwrap()
	}

	async fn collect(&self) -> collector::CollectionReport {
		collector::run(
			&self.db,
			&self.chain().await,
			&self.plan.to_string(),
			USDC,
			"rehearsal",
			Utc::now(),
		)
		.await
		.unwrap()
	}

	/// The program's error code for charging the wallet now, if it refuses.
	async fn program_error(&self) -> Option<u64> {
		let wallet = self.wallet.address();
		let prepared = self
			.chain()
			.await
			.prepare_transfer(&TransferRequest {
				subscription_address: address::subscription(&self.plan, &wallet).unwrap().to_string(),
				plan_address: self.plan.to_string(),
				subscriber_address: wallet.to_string(),
				mint_address: USDC.to_owned(),
				amount_base_units: 20_000_000,
			})
			.await
			.unwrap();
		let reply = self
			.validator
			.call(
				"simulateTransaction",
				json!([prepared.transaction_base64, {"encoding": "base64", "commitment": "confirmed"}]),
			)
			.await
			.unwrap();
		reply["value"]["err"]["InstructionError"][1]["Custom"].as_u64()
	}

	async fn usdc(&self, owner: Address) -> u64 {
		let account = address::token_account(&owner, &USDC.parse().unwrap()).unwrap();
		match self.validator.account(account).await {
			Some(stored) => TokenCodec.decode(&stored.data, LIMITS).unwrap().amount / 1_000_000,
			None => 0,
		}
	}

	/// What the wallet still holds and what the collector has received.
	async fn balances(&self) -> (u64, u64) {
		(self.usdc(self.wallet.address()).await, self.usdc(self.collector).await)
	}

	async fn entitlement(&self) -> Entitlement {
		let user = self.user;
		Entitlement::query().filter(|t| t.user_id.eq(user)).first(&self.db).await.unwrap().unwrap()
	}

	/// Lets `days` pass, on chain and in the database, after `change` has
	/// edited the subscription.
	async fn pass(&mut self, days: i64, change: impl FnOnce(&mut SubscriptionDelegation)) {
		let mint: Address = USDC.parse().unwrap();
		let wallet = self.wallet.address();
		let subscription = address::subscription(&self.plan, &wallet).unwrap();
		let mut accounts = BTreeMap::new();
		for address in [
			mint,
			wallet,
			self.collector,
			self.plan,
			subscription,
			address::authority(&wallet, &mint).unwrap(),
			address::token_account(&wallet, &mint).unwrap(),
			address::token_account(&self.collector, &mint).unwrap(),
		] {
			if let Some(stored) = self.validator.account(address).await {
				accounts.insert(address, stored);
			}
		}
		let seconds = days * 24 * 60 * 60;
		let held = accounts.get_mut(&subscription).unwrap();
		let mut state = SubscriptionDelegationCodec.decode(&held.data, LIMITS).unwrap();
		state.current_period_start_ts -= seconds;
		if state.expires_at_ts != 0 {
			state.expires_at_ts -= seconds;
		}
		change(&mut state);
		held.data = SubscriptionDelegationCodec.encode(&state, 4096).unwrap();
		self.validator = Validator::start(&accounts).await;

		let mut entitlement = self.entitlement().await;
		entitlement.current_period_start -= Duration::days(days);
		entitlement.current_period_end -= Duration::days(days);
		entitlement.save(&self.db).await.unwrap();
	}
}

async fn world(usdc: u64, lamports: u64) -> World {
	let mint: Address = USDC.parse().unwrap();
	let wallet = Keypair::from_seed(&[21; 32]);
	let collector = Keypair::from_seed(&[40; 32]).address();
	let validator = Validator::start(&BTreeMap::from([
		(
			mint,
			Stored {
				lamports: 1_461_600,
				owner: solana_kit_token::PROGRAM,
				data: MintCodec
					.encode(
						&Mint {
							mint_authority: None,
							supply: usdc * 1_000_000,
							decimals: 6,
							is_initialized: true,
							freeze_authority: None,
						},
						4096,
					)
					.unwrap(),
			},
		),
		(wallet.address(), funded(lamports)),
		(collector, funded(SOL)),
		(
			address::token_account(&wallet.address(), &mint).unwrap(),
			holding(wallet.address(), usdc * 1_000_000),
		),
	]))
	.await;
	let plan = RpcBillingChain::create_plan(&validator.url, &secret(40), USDC).await.unwrap();
	// Creating it again finds the same plan.
	assert_eq!(
		RpcBillingChain::create_plan(&validator.url, &secret(40), USDC).await.unwrap(),
		plan
	);
	let db = openbudget_db::open_in_memory().await.unwrap();
	let email = leptoskit_db::Email::parse("wallet@billing.openbudget.test").unwrap();
	let user = leptoskit_auth::ensure_verified_email_account(&db.system("openbudget-auth"), &email)
		.await
		.unwrap();
	World {
		validator,
		db,
		user,
		wallet,
		collector,
		plan,
	}
}

#[tokio::test]
async fn a_wallet_subscribes_renews_cancels_resumes_and_returns() {
	let mut world = world(100, SOL).await;

	// Subscribe: open the authority and join the plan in one approval. No
	// money moves until the person has proved the wallet is theirs.
	world.approve(2).await;
	assert_eq!(world.balances().await, (100, 0));
	let entitlement = world.confirm().await;
	assert_eq!(entitlement.status, "active");
	assert_eq!(world.balances().await, (80, 20));

	// The program allows one payment per period, so an early sweep waits
	// and changes nothing.
	world.pass(29, |_| {}).await;
	assert_eq!(world.program_error().await, Some(AMOUNT_EXCEEDS_PERIOD_LIMIT));
	let mut due = world.entitlement().await;
	due.current_period_end = Utc::now() + Duration::hours(1);
	due.save(&world.db).await.unwrap();
	let report = world.collect().await;
	assert_eq!((report.processed, report.collected, report.deferred, report.failed), (1, 0, 1, 0));
	assert_eq!(world.entitlement().await.status, "active");
	due.current_period_end = Utc::now() + Duration::days(2);
	due.save(&world.db).await.unwrap();

	// Two days later the period has turned over and the renewal is paid,
	// while the plan is still running.
	world.pass(1, |_| {}).await;
	assert!(world.entitlement().await.current_period_end > Utc::now());
	let report = world.collect().await;
	assert_eq!((report.collected, report.failed), (1, 0));
	assert_eq!(world.balances().await, (60, 40));
	let renewed = world.entitlement().await;
	assert_eq!(renewed.status, "active");
	assert!(renewed.current_period_end > Utc::now() + Duration::days(29));
	assert_eq!(world.collect().await.processed, 0);

	// Cancel: the paid period stays, and nothing more is taken.
	let cancelled = world.cancel().await;
	assert_eq!(cancelled.status, "canceled");
	assert_eq!(world.entitlement().await.status, "canceled");

	// Resume before it ends: approved once, and not charged again.
	world.approve(1).await;
	assert_eq!(world.confirm().await.status, "active");
	assert_eq!(world.balances().await, (60, 40));

	// Cancel again and let it end. Coming back closes the old subscription,
	// opens a new one and pays for a new period.
	world.cancel().await;
	world.pass(32, |_| {}).await;
	assert_eq!(world.collect().await.processed, 0);
	assert_eq!(world.balances().await, (60, 40));
	world.approve(2).await;
	let returned = world.confirm().await;
	assert_eq!(returned.status, "active");
	assert!(returned.current_period_end > Utc::now() + Duration::days(29));
	assert_eq!(world.balances().await, (40, 60));
}

/// A wallet holding exactly what the server asks for can subscribe and pay,
/// so the amounts it checks are the program's own.
#[tokio::test]
async fn a_wallet_with_exactly_enough_can_subscribe() {
	let short = world(19, LEAST_LAMPORTS).await;
	assert_eq!(short.status().await, ApprovalStatus::NeedsUsdc);
	drop(short);
	let short = world(20, LEAST_LAMPORTS - 1).await;
	assert_eq!(short.status().await, ApprovalStatus::NeedsSol);
	drop(short);
	let world = world(20, LEAST_LAMPORTS).await;
	world.approve(2).await;
	assert_eq!(world.confirm().await.status, "active");
	assert_eq!(world.balances().await, (0, 20));
}

/// Revoking the approval in a wallet app stops payments. The next step asks
/// for that approval alone, and keeps the subscription.
#[tokio::test]
async fn a_revoked_approval_is_asked_for_again() {
	let world = world(100, SOL).await;
	world.approve(2).await;
	let mint: Address = USDC.parse().unwrap();
	let wallet = world.wallet.address();
	let blockhash = world.chain().await.latest_blockhash().await.unwrap();
	let revoke = Revoke {}
		.instruction(
			&[
				AccountMeta {
					address: address::token_account(&wallet, &mint).unwrap(),
					role: AccountRole::Writable,
				},
				AccountMeta {
					address: wallet,
					role: AccountRole::ReadonlySigner,
				},
			],
			LIMITS,
		)
		.unwrap();
	let lifetime = Lifetime::Blockhash {
		blockhash: blockhash.hash,
		last_valid_block_height: blockhash.last_valid_block_height,
	};
	let message = Message::compile(Version::Legacy, wallet, lifetime, &[revoke], &[]).unwrap();
	let signed = Transaction::new(message).sign(&world.wallet).unwrap();
	let sent = world.chain().await.send_signed(&signed).await.unwrap();
	assert_eq!(sent, TransferStatus::Confirmed);
	assert!(world.program_error().await.is_some());
	world.approve(1).await;
	assert_eq!(world.program_error().await, None);
	assert_eq!(world.confirm().await.status, "active");
}
