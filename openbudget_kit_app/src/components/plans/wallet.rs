//! Paying with USDC from a Solana wallet in the browser.
//!
//! Wallet extensions announce themselves through the Wallet Standard, and
//! `solana_kit_browser` finds them, connects and checks what they sign. The
//! server prepares each transaction and sends it, so the app only passes it
//! to the wallet. Subscribing takes these steps:
//!
//! 1. read which network the plan is on (`billing/getSolanaPlan`);
//! 2. connect the wallet, which names its address;
//! 3. ask the server what that wallet still has to approve
//!    (`prepareSolanaSubscription`), have the wallet sign it, and hand it
//!    back to be sent (`submitSolanaTransaction`). A wallet that has already
//!    approved the plan skips this;
//! 4. sign the server's one-time message (`solanaSubscriptionChallenge`),
//!    which proves the wallet is the person's;
//! 5. `confirmSolanaSubscription`, after which the server collects the
//!    first month and records the plan.
//!
//! Cancelling is step 3 with `prepareSolanaCancellation`, then
//! `confirmSolanaCancellation`.
//!
//! The app never sees a wallet's key. It sends the server only the wallet's
//! public address and what the wallet signed.

// Only the browser build holds a wallet; tests drive the same steps.
#![cfg_attr(
	not(any(test, all(target_arch = "wasm32", feature = "web"))),
	allow(dead_code)
)]

use std::future::Future;

use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::SolanaApproval;
use openbudget_api::SolanaApprovalStatus;

use crate::services::session::Session;
use crate::services::session::SessionError;

/// How a USDC subscription or cancellation attempt ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
	/// The plan is recorded.
	Confirmed,
	/// The first payment was sent and waits for the chain; the collector
	/// confirms it.
	Sent,
	/// The plan no longer renews.
	Cancelled,
	/// The chosen wallet is no longer in this browser.
	NoWallet,
	/// The wallet cannot sign on this network or cannot sign a message.
	Unsupported,
	/// Another wallet pays for the plan: the one at this address.
	OtherWallet(String),
	/// The wallet pays for another OpenBudget account.
	OtherAccount,
	/// The wallet holds less USDC than a month costs.
	NeedsUsdc,
	/// The wallet holds too little SOL for the deposits and the fee.
	NeedsSol,
	/// The wallet reset an earlier subscription, which has to end first.
	Reset,
	/// The person closed or declined the wallet's prompt.
	Rejected,
	/// The signing request ran out before it was confirmed.
	Expired,
	/// The server or this app cannot take USDC now.
	Unavailable,
	Failed,
}

/// Why a wallet step did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WalletError {
	NoWallet,
	Unsupported,
	Rejected,
	Failed,
}

/// The wallet's side of the steps.
pub(crate) trait Wallet {
	/// Connects on `chain` and answers the wallet's address. Where the wallet
	/// shares several accounts, `prefer` names the one to use.
	fn connect(
		&self,
		chain: &str,
		prefer: Option<&str>,
	) -> impl Future<Output = Result<String, WalletError>>;
	/// Signs a base64 transaction without sending it, and answers it signed.
	fn sign_transaction(
		&self,
		transaction_base64: &str,
	) -> impl Future<Output = Result<String, WalletError>>;
	/// Signs `message` as text and answers the signature in base58.
	fn sign_message(&self, message: &str) -> impl Future<Output = Result<String, WalletError>>;
}

impl From<WalletError> for Outcome {
	fn from(error: WalletError) -> Self {
		match error {
			WalletError::NoWallet => Self::NoWallet,
			WalletError::Unsupported => Self::Unsupported,
			WalletError::Rejected => Self::Rejected,
			WalletError::Failed => Self::Failed,
		}
	}
}

impl From<SessionError> for Outcome {
	fn from(error: SessionError) -> Self {
		let SessionError::Request(Error::Server {
			exception: Some(exception),
			..
		}) = error
		else {
			return Self::Failed;
		};
		match exception {
			ServerException::BillingRailUnavailable => Self::Unavailable,
			ServerException::BillingPaymentPending | ServerException::BillingPaymentInProgress => {
				Self::Sent
			}
			ServerException::Forbidden => Self::OtherAccount,
			// A used or expired challenge is refused as invalid.
			ServerException::Validation | ServerException::NotFound => Self::Expired,
			_ => Self::Failed,
		}
	}
}

/// Asks the server with `text`, which each attempt needs its own copy of.
async fn ask<T, F>(
	session: &Session,
	text: &str,
	call: impl Fn(Client, String, String) -> F + Clone + 'static,
) -> Result<T, SessionError>
where
	F: Future<Output = Result<T, Error>> + 'static,
	T: 'static,
{
	let text = text.to_owned();
	session
		.request(move |client, token| call(client, token, text.clone()))
		.await
}

/// Starts the plan, or starts it again: every step in order, stopping at the
/// first that does not finish.
pub(crate) async fn subscribe(session: &Session, wallet: &impl Wallet) -> Outcome {
	start(session, wallet).await.unwrap_or_else(|stopped| stopped)
}

/// Stops the plan from renewing. What is paid for stays.
pub(crate) async fn cancel(session: &Session, wallet: &impl Wallet) -> Outcome {
	stop(session, wallet).await.unwrap_or_else(|stopped| stopped)
}

async fn chain(session: &Session) -> Result<String, Outcome> {
	let plan = session
		.request(|client, token| async move { client.solana_plan(&token).await })
		.await?;
	Ok(plan.chain)
}

async fn start(session: &Session, wallet: &impl Wallet) -> Result<Outcome, Outcome> {
	let chain = chain(session).await?;
	let address = wallet.connect(&chain, None).await?;
	let approval = ask(session, &address, |client, token, address| async move {
		client.prepare_solana_subscription(&token, &address).await
	})
	.await?;
	if let Some(transaction) = to_sign(approval)? {
		sign_and_send(session, wallet, &transaction).await?;
	}
	let message = ask(session, &address, |client, token, address| async move {
		client.solana_subscription_challenge(&token, &address).await
	})
	.await?;
	let signature = wallet.sign_message(&message).await?;
	ask(session, &message, move |client, token, message| {
		let (address, signature) = (address.clone(), signature.clone());
		async move {
			client
				.confirm_solana_subscription(&token, &address, &message, &signature)
				.await
		}
	})
	.await?;
	Ok(Outcome::Confirmed)
}

async fn stop(session: &Session, wallet: &impl Wallet) -> Result<Outcome, Outcome> {
	let chain = chain(session).await?;
	let approval = session
		.request(|client, token| async move { client.prepare_solana_cancellation(&token).await })
		.await?;
	let payer = approval.subscriber_address.clone();
	if let Some(transaction) = to_sign(approval)? {
		if wallet.connect(&chain, Some(&payer)).await? != payer {
			return Err(Outcome::OtherWallet(payer));
		}
		sign_and_send(session, wallet, &transaction).await?;
	}
	session
		.request(|client, token| async move { client.confirm_solana_cancellation(&token).await })
		.await?;
	Ok(Outcome::Cancelled)
}

/// The transaction the wallet has to sign, `None` when there is nothing left
/// to approve, or why the wallet cannot go on.
fn to_sign(approval: SolanaApproval) -> Result<Option<String>, Outcome> {
	match approval.status {
		SolanaApprovalStatus::Approve => approval
			.transaction_base64
			.map(Some)
			.ok_or(Outcome::Failed),
		SolanaApprovalStatus::Ready => Ok(None),
		SolanaApprovalStatus::NeedsUsdc => Err(Outcome::NeedsUsdc),
		SolanaApprovalStatus::NeedsSol => Err(Outcome::NeedsSol),
		SolanaApprovalStatus::Reset => Err(Outcome::Reset),
		SolanaApprovalStatus::Unknown => Err(Outcome::Unavailable),
	}
}

async fn sign_and_send(
	session: &Session,
	wallet: &impl Wallet,
	transaction: &str,
) -> Result<(), Outcome> {
	let signed = wallet.sign_transaction(transaction).await?;
	ask(session, &signed, |client, token, signed| async move {
		client.submit_solana_transaction(&token, &signed).await
	})
	.await?;
	Ok(())
}

/// Tells `changed` the names of this browser's Solana wallets, now and
/// whenever one appears or goes.
pub(crate) fn watch(changed: impl Fn(Vec<String>) + 'static) {
	#[cfg(test)]
	changed(fake::TEST_WALLETS.with_borrow(|wallets| {
		wallets.iter().map(|wallet| wallet.name.to_owned()).collect()
	}));
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	browser::watch(changed);
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
	drop(changed);
}

#[cfg(test)]
pub(crate) use fake::named;

#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
pub(crate) use browser::named;

#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
pub(crate) use nowhere::named;

/// Builds with no wallets: the server's own render and the native apps.
#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
mod nowhere {
	use super::Wallet;
	use super::WalletError;

	pub(crate) struct NoWallet;

	pub(crate) fn named(_name: &str) -> NoWallet {
		NoWallet
	}

	impl Wallet for NoWallet {
		async fn connect(&self, _chain: &str, _prefer: Option<&str>) -> Result<String, WalletError> {
			Err(WalletError::NoWallet)
		}

		async fn sign_transaction(&self, _transaction: &str) -> Result<String, WalletError> {
			Err(WalletError::NoWallet)
		}

		async fn sign_message(&self, _message: &str) -> Result<String, WalletError> {
			Err(WalletError::NoWallet)
		}
	}
}

/// Wallets this browser's extensions registered.
#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
mod browser {
	use std::cell::RefCell;
	use std::error::Error as _;
	use std::rc::Rc;

	use base64::Engine;
	use base64::engine::general_purpose::STANDARD;
	use solana_kit_browser::BrowserCause;
	use solana_kit_browser::wallet::BrowserWallet;
	use solana_kit_browser::wallet::Connection;
	use solana_kit_browser::wallet::WalletController;
	use solana_kit_browser::wallet::WalletDiscovery;
	use solana_kit_browser::wallet::WalletFailure;
	use solana_kit_core::transaction::Transaction;
	use solana_kit_signers::MessageSigner;
	use solana_kit_signers::SignerConfig;
	use solana_kit_signers::TransactionModifyingSigner;
	use solana_kit_signers::TransactionSignerConfig;
	use solana_kit_wallet::RegistrySubscription;
	use solana_kit_wallet::Wallet as _;
	use solana_kit_wallet::WalletErrorCode;
	use solana_kit_wallet::WalletRegistry;

	use super::Wallet;
	use super::WalletError;

	thread_local! {
		/// Started the first time a page asks, and kept: extensions register
		/// once per page load.
		static DISCOVERY: Option<Rc<WalletDiscovery>> =
			WalletDiscovery::start(WalletRegistry::new()).ok().map(Rc::new);
		/// The page now watching for wallets.
		static WATCHING: RefCell<Option<RegistrySubscription>> = const { RefCell::new(None) };
	}

	fn discovery() -> Option<Rc<WalletDiscovery>> {
		DISCOVERY.with(Option::clone)
	}

	/// The wallets that can sign what a plan needs, in the order they came.
	fn wallets(discovery: &WalletDiscovery) -> Vec<Rc<BrowserWallet>> {
		discovery
			.wallets()
			.into_iter()
			.filter(|wallet| {
				wallet.chains().iter().any(|chain| chain.starts_with("solana:"))
					&& [
						solana_kit_wallet::CONNECT,
						solana_kit_wallet::SIGN_TRANSACTION,
						solana_kit_wallet::SIGN_MESSAGE,
					]
					.iter()
					.all(|feature| wallet.features().supports(feature))
			})
			.collect()
	}

	fn names(discovery: &WalletDiscovery) -> Vec<String> {
		wallets(discovery)
			.iter()
			.map(|wallet| wallet.name().to_owned())
			.collect()
	}

	pub(super) fn watch(changed: impl Fn(Vec<String>) + 'static) {
		let Some(discovery) = discovery() else {
			return;
		};
		changed(names(&discovery));
		let source = Rc::downgrade(&discovery);
		let watching = discovery.registry().on_event(move |_| {
			if let Some(discovery) = source.upgrade() {
				changed(names(&discovery));
			}
		});
		// Dropping the last page's subscription here ends it.
		let last = WATCHING.replace(watching.ok());
		drop(last);
	}

	/// The wallet a person chose, by the name it registered with.
	pub(crate) struct Chosen {
		name: String,
		controller: RefCell<Option<Rc<WalletController>>>,
	}

	pub(crate) fn named(name: &str) -> Chosen {
		Chosen {
			name: name.to_owned(),
			controller: RefCell::new(None),
		}
	}

	impl Chosen {
		fn connected(&self) -> Result<Rc<WalletController>, WalletError> {
			self.controller.borrow().clone().ok_or(WalletError::Failed)
		}
	}

	impl Wallet for Chosen {
		async fn connect(&self, chain: &str, prefer: Option<&str>) -> Result<String, WalletError> {
			let discovery = discovery().ok_or(WalletError::NoWallet)?;
			let wallet = wallets(&discovery)
				.into_iter()
				.find(|wallet| wallet.name() == self.name)
				.ok_or(WalletError::NoWallet)?;
			let controller =
				Rc::new(WalletController::new(discovery, chain.to_owned()).map_err(reason)?);
			controller.connect(wallet.clone(), false).map_err(reason)?.await.map_err(reason)?;
			let preferred = prefer
				.and_then(|address| {
					wallet.accounts().into_iter().find(|account| account.address() == address)
				});
			if let Some(account) = preferred {
				// An account the wallet did not share for this network stays
				// unselected, and the caller sees another address.
				let _ = controller.select_account(account);
			}
			let Connection::Connected { account, .. } = controller.state().connection else {
				return Err(WalletError::Failed);
			};
			self.controller.replace(Some(controller));
			Ok(account.address().to_owned())
		}

		async fn sign_transaction(&self, transaction_base64: &str) -> Result<String, WalletError> {
			let signer = self.connected()?.signer().map_err(reason)?;
			let transaction = STANDARD
				.decode(transaction_base64)
				.ok()
				.and_then(|wire| Transaction::decode(&wire).ok())
				.ok_or(WalletError::Failed)?;
			// Wallets may add their own fee or safety instructions, which the
			// server accepts.
			let signed = signer
				.modify_transaction(&transaction, TransactionSignerConfig::default())
				.await
				.map_err(reason)?;
			let wire = signed.encode(true).map_err(|_| WalletError::Failed)?;
			Ok(STANDARD.encode(wire))
		}

		async fn sign_message(&self, message: &str) -> Result<String, WalletError> {
			let signer = self.connected()?.signer().map_err(reason)?;
			let signed = signer
				.sign_message(message.as_bytes(), SignerConfig::default())
				.await
				.map_err(reason)?;
			Ok(signed.signature().to_string())
		}
	}

	fn reason(failure: WalletFailure) -> WalletError {
		match failure.code() {
			WalletErrorCode::UserRejected => WalletError::Rejected,
			WalletErrorCode::Unavailable => WalletError::NoWallet,
			WalletErrorCode::UnsupportedFeature => WalletError::Unsupported,
			_ if declined(&failure) => WalletError::Rejected,
			_ => WalletError::Failed,
		}
	}

	/// The Wallet Standard has no code for a declined prompt. Most wallets
	/// throw code 4001, and the rest say so in the message.
	fn declined(failure: &WalletFailure) -> bool {
		let Some(thrown) = failure
			.source()
			.and_then(|cause| cause.downcast_ref::<BrowserCause>())
			.map(BrowserCause::value)
		else {
			return false;
		};
		let read = |key: &str| js_sys::Reflect::get(thrown, &key.into()).ok();
		read("code").and_then(|code| code.as_f64()) == Some(4001.0)
			|| read("message")
				.and_then(|message| message.as_string())
				.is_some_and(|message| {
					let message = message.to_lowercase();
					["reject", "declined", "denied", "cancelled", "canceled"]
						.iter()
						.any(|word| message.contains(word))
				})
	}
}

/// Wallets that answer as a test scripts them.
#[cfg(test)]
pub(crate) mod fake {
	use std::cell::RefCell;
	use std::rc::Rc;

	use super::Wallet;
	use super::WalletError;

	pub(crate) const ADDRESS: &str = "Wa11et1111111111111111111111111111111111111";

	thread_local! {
		/// The wallets in the tests' browser.
		pub(crate) static TEST_WALLETS: RefCell<Vec<Fake>> = const { RefCell::new(Vec::new()) };
	}

	#[derive(Clone)]
	pub(crate) struct Fake {
		pub(crate) name: &'static str,
		pub(crate) connect: Result<(), WalletError>,
		pub(crate) approve: Result<(), WalletError>,
		pub(crate) sign: Result<(), WalletError>,
		/// Everything it was asked to do, in order.
		pub(crate) asked: Rc<RefCell<Vec<String>>>,
	}

	impl Default for Fake {
		fn default() -> Self {
			Self {
				name: "Phantom",
				connect: Ok(()),
				approve: Ok(()),
				sign: Ok(()),
				asked: Rc::default(),
			}
		}
	}

	impl Fake {
		pub(crate) fn called(name: &'static str) -> Self {
			Self {
				name,
				..Self::default()
			}
		}
	}

	pub(crate) fn named(name: &str) -> Fake {
		TEST_WALLETS
			.with_borrow(|wallets| wallets.iter().find(|wallet| wallet.name == name).cloned())
			.unwrap_or_else(|| Fake {
				connect: Err(WalletError::NoWallet),
				..Fake::default()
			})
	}

	impl Wallet for Fake {
		async fn connect(&self, chain: &str, _prefer: Option<&str>) -> Result<String, WalletError> {
			self.asked.borrow_mut().push(format!("connect {chain}"));
			self.connect.map(|()| ADDRESS.to_owned())
		}

		async fn sign_transaction(&self, transaction: &str) -> Result<String, WalletError> {
			self.asked.borrow_mut().push(format!("approve {transaction}"));
			self.approve.map(|()| format!("signed-{transaction}"))
		}

		async fn sign_message(&self, message: &str) -> Result<String, WalletError> {
			self.asked.borrow_mut().push(format!("sign {message}"));
			self.sign.map(|()| "5ignature".to_owned())
		}
	}
}

#[cfg(test)]
mod tests {
	use serde_json::Value;
	use serde_json::json;
	use tokio::task::LocalSet;

	use super::fake::ADDRESS;
	use super::fake::Fake;
	use super::*;
	use crate::test_api::Fixture;

	fn plan() -> Value {
		json!({
			"chain": "solana:mainnet",
			"planAddress": "P1an", "programAddress": "Pr0gram", "usdcMint": "Mint",
			"amountBaseUnits": 20_000_000, "periodSeconds": 2_592_000
		})
	}

	fn step(status: &str, transaction: Option<&str>) -> (u16, Value) {
		payer_step(status, transaction, ADDRESS)
	}

	fn payer_step(status: &str, transaction: Option<&str>, payer: &str) -> (u16, Value) {
		(
			200,
			json!({"status": status, "subscriberAddress": payer, "transactionBase64": transaction}),
		)
	}

	fn entitlement(status: &str) -> Value {
		json!({
			"id": "e-1", "userId": "test-user", "source": "solana",
			"externalId": "sub", "status": status,
			"planId": "openbudget_plus_monthly",
			"currentPeriodStart": "2026-12-20T00:00:00.000Z",
			"currentPeriodEnd": "2027-01-20T00:00:00.000Z",
			"createdAt": "2026-12-20T00:00:00.000Z",
			"updatedAt": "2026-12-20T00:00:00.000Z"
		})
	}

	#[derive(Clone, Copy)]
	enum Way {
		Subscribe,
		Cancel,
	}

	/// Runs the steps against a stub server that answers in order with
	/// `answers`, a status and body each, and returns the outcome, the
	/// requests, and what the wallet was asked.
	async fn run(
		way: Way,
		wallet: Fake,
		answers: Vec<(u16, Value)>,
	) -> (Outcome, Vec<String>, Vec<String>) {
		let mut api = Fixture::new().await;
		let session = api.session.clone();
		let asked = wallet.asked.clone();
		let task = tokio::task::spawn_local(async move {
			match way {
				Way::Subscribe => subscribe(&session, &wallet).await,
				Way::Cancel => cancel(&session, &wallet).await,
			}
		});
		let mut paths = Vec::new();
		for (status, body) in answers {
			let request = api.next().await;
			paths.push(format!("{} {}", request.path, request.body));
			if status == 200 {
				request.reply(body);
			} else {
				request.fail(status, body);
			}
		}
		let outcome = task.await.unwrap();
		api.quiet().await;
		let asked = asked.borrow().clone();
		(outcome, paths, asked)
	}

	fn refused(code: &str) -> (u16, Value) {
		(409, json!({"code": code, "message": "No."}))
	}

	#[tokio::test]
	async fn every_step_in_order_confirms_the_plan() {
		LocalSet::new()
			.run_until(async {
				let (outcome, paths, asked) = run(
					Way::Subscribe,
					Fake::default(),
					vec![
						(200, plan()),
						step("approve", Some("dHg=")),
						(200, Value::Null),
						(200, json!("Sign in to OpenBudget: nonce-1")),
						(200, entitlement("active")),
					],
				)
				.await;
				assert_eq!(outcome, Outcome::Confirmed);
				assert_eq!(
					paths,
					[
						"billing/getSolanaPlan {}".to_owned(),
						format!("billing/prepareSolanaSubscription {}", json!({"subscriberAddress": ADDRESS})),
						format!("billing/submitSolanaTransaction {}", json!({"transactionBase64": "signed-dHg="})),
						format!("billing/solanaSubscriptionChallenge {}", json!({"subscriberAddress": ADDRESS})),
						format!(
							"billing/confirmSolanaSubscription {}",
							json!({
								"subscriberAddress": ADDRESS,
								"message": "Sign in to OpenBudget: nonce-1",
								"signatureBase58": "5ignature",
							})
						),
					]
				);
				assert_eq!(
					asked,
					["connect solana:mainnet", "approve dHg=", "sign Sign in to OpenBudget: nonce-1"]
				);
			})
			.await;
	}

	/// Someone who approved the plan and then closed the page picks up where
	/// they stopped, without approving twice.
	#[tokio::test]
	async fn a_wallet_that_already_approved_goes_straight_to_signing() {
		LocalSet::new()
			.run_until(async {
				let (outcome, _, asked) = run(
					Way::Subscribe,
					Fake::default(),
					vec![
						(200, plan()),
						step("ready", None),
						(200, json!("message")),
						(200, entitlement("active")),
					],
				)
				.await;
				assert_eq!(outcome, Outcome::Confirmed);
				assert_eq!(asked, ["connect solana:mainnet", "sign message"]);
			})
			.await;
	}

	#[tokio::test]
	async fn a_wallet_that_cannot_go_on_is_never_asked_to_sign() {
		LocalSet::new()
			.run_until(async {
				for (status, said) in [
					("needsUsdc", Outcome::NeedsUsdc),
					("needsSol", Outcome::NeedsSol),
					("reset", Outcome::Reset),
					("somethingNew", Outcome::Unavailable),
					// An approval without its transaction.
					("approve", Outcome::Failed),
				] {
					let (outcome, _, asked) =
						run(Way::Subscribe, Fake::default(), vec![(200, plan()), step(status, None)]).await;
					assert_eq!(outcome, said, "{status}");
					assert_eq!(asked, ["connect solana:mainnet"], "{status}");
				}
			})
			.await;
	}

	#[tokio::test]
	async fn a_wallet_that_stops_ends_the_steps_with_its_reason() {
		LocalSet::new()
			.run_until(async {
				let stops = |connect, approve, sign| Fake {
					connect,
					approve,
					sign,
					..Fake::default()
				};
				for (wallet, said, asked) in [
					(stops(Err(WalletError::NoWallet), Ok(()), Ok(())), Outcome::NoWallet, 1),
					(stops(Err(WalletError::Rejected), Ok(()), Ok(())), Outcome::Rejected, 1),
					(stops(Err(WalletError::Unsupported), Ok(()), Ok(())), Outcome::Unsupported, 1),
					(stops(Err(WalletError::Failed), Ok(()), Ok(())), Outcome::Failed, 1),
					(stops(Ok(()), Err(WalletError::Rejected), Ok(())), Outcome::Rejected, 2),
					(stops(Ok(()), Ok(()), Err(WalletError::Rejected)), Outcome::Rejected, 4),
				] {
					let answers = [
						(200, plan()),
						step("approve", Some("dHg=")),
						(200, Value::Null),
						(200, json!("message")),
					];
					let (outcome, paths, _) = run(Way::Subscribe, wallet, answers[..asked].to_vec()).await;
					assert_eq!(outcome, said);
					assert_eq!(paths.len(), asked);
				}
			})
			.await;
	}

	#[tokio::test]
	async fn the_servers_refusals_say_what_happened() {
		LocalSet::new()
			.run_until(async {
				let (outcome, _, asked) = run(
					Way::Subscribe,
					Fake::default(),
					vec![(503, json!({"code": "BillingRailUnavailableException", "message": "off"}))],
				)
				.await;
				assert_eq!(outcome, Outcome::Unavailable);
				assert!(asked.is_empty(), "the wallet is not opened");

				let (outcome, _, asked) = run(
					Way::Subscribe,
					Fake::default(),
					vec![(200, plan()), refused("ForbiddenException")],
				)
				.await;
				assert_eq!(outcome, Outcome::OtherAccount);
				assert_eq!(asked, ["connect solana:mainnet"]);

				for (code, said) in [
					("BillingPaymentPendingException", Outcome::Sent),
					("BillingPaymentInProgressException", Outcome::Sent),
					("ValidationException", Outcome::Expired),
					("NotFoundException", Outcome::Expired),
					("BillingProviderException", Outcome::Failed),
					("SomethingElseException", Outcome::Failed),
				] {
					let (outcome, _, _) = run(
						Way::Subscribe,
						Fake::default(),
						vec![(200, plan()), step("ready", None), (200, json!("message")), refused(code)],
					)
					.await;
					assert_eq!(outcome, said, "{code}");
				}
			})
			.await;
	}

	#[tokio::test]
	async fn cancelling_is_approved_by_the_wallet_that_pays() {
		LocalSet::new()
			.run_until(async {
				let (outcome, paths, asked) = run(
					Way::Cancel,
					Fake::default(),
					vec![
						(200, plan()),
						step("approve", Some("Y2FuY2Vs")),
						(200, Value::Null),
						(200, entitlement("canceled")),
					],
				)
				.await;
				assert_eq!(outcome, Outcome::Cancelled);
				assert_eq!(
					paths,
					[
						"billing/getSolanaPlan {}".to_owned(),
						"billing/prepareSolanaCancellation {}".to_owned(),
						format!("billing/submitSolanaTransaction {}", json!({"transactionBase64": "signed-Y2FuY2Vs"})),
						"billing/confirmSolanaCancellation {}".to_owned(),
					]
				);
				assert_eq!(asked, ["connect solana:mainnet", "approve Y2FuY2Vs"]);

				// Another wallet is told which one pays, and signs nothing.
				let (outcome, _, asked) = run(
					Way::Cancel,
					Fake::default(),
					vec![(200, plan()), payer_step("approve", Some("Y2FuY2Vs"), "PayerAddress")],
				)
				.await;
				assert_eq!(outcome, Outcome::OtherWallet("PayerAddress".into()));
				assert_eq!(asked, ["connect solana:mainnet"]);

				// Cancelled in the wallet's own app already: only recorded.
				let (outcome, _, asked) = run(
					Way::Cancel,
					Fake::default(),
					vec![(200, plan()), step("ready", None), (200, entitlement("canceled"))],
				)
				.await;
				assert_eq!(outcome, Outcome::Cancelled);
				assert!(asked.is_empty());
			})
			.await;
	}
}
