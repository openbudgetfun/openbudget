//! Paying with USDC from a Solana wallet in the browser.
//!
//! The browser's own wallet extension (Phantom, Solflare, Backpack and
//! others put a provider on `window.solana`) does every step that needs a
//! key; the app bundles no wallet library. The steps, as the earlier app
//! took them:
//!
//! 1. read the server's plan terms (`billing/getSolanaPlan`);
//! 2. connect the wallet, which names its address;
//! 3. approve the on-chain subscription (a monthly USDC allowance for the
//!    plan) in the wallet;
//! 4. sign the server's one-time message (`solanaSubscriptionChallenge`),
//!    which proves the wallet is the person's;
//! 5. `confirmSolanaSubscription`, after which the server collects the
//!    first month and records the plan.
//!
//! Step 3's transaction is not built here yet: its account layout has to be
//! checked against the deployed subscriptions program first, and a wrong
//! transaction would ask a person to approve something that cannot work.
//! Until then [`SUBSCRIBE_BUILT`] keeps the button off with its reason, even
//! where the server offers USDC.
//!
//! The app never sees a wallet's key. It sends the server only the wallet's
//! public address and the signature over the server's own message.

// Only the browser build holds a wallet; tests drive the same steps.
#![cfg_attr(
	not(any(test, all(target_arch = "wasm32", feature = "web"))),
	allow(dead_code)
)]

use std::future::Future;

use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::SolanaPlanView;

use crate::services::session::Session;
use crate::services::session::SessionError;

/// Whether this app can build step 3. See the module notes.
// PARITY-SEAM: build the subscribe transaction (create the USDC token
// account and subscription authority when missing, then `subscribe`) once
// its layout is checked against the deployed program, and turn this on.
pub(crate) const SUBSCRIBE_BUILT: bool = false;

/// How a USDC subscription attempt ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
	/// The plan is recorded.
	Confirmed,
	/// The first payment was sent and waits for the chain; the collector
	/// confirms it.
	Sent,
	/// No wallet in this browser.
	NoWallet,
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
	Rejected,
	/// This app cannot build the step yet.
	NotBuilt,
	Failed,
}

/// The wallet's side of the steps.
pub(crate) trait Wallet {
	/// Connects and answers the wallet's public address.
	fn connect(&self) -> impl Future<Output = Result<String, WalletError>>;
	/// Approves the on-chain subscription to `plan` from `subscriber`.
	fn subscribe(
		&self,
		plan: &SolanaPlanView,
		subscriber: &str,
	) -> impl Future<Output = Result<(), WalletError>>;
	/// Signs `message` as text and answers the signature in base58.
	fn sign_message(&self, message: &str) -> impl Future<Output = Result<String, WalletError>>;
}

fn wallet_outcome(error: WalletError) -> Outcome {
	match error {
		WalletError::NoWallet => Outcome::NoWallet,
		WalletError::Rejected => Outcome::Rejected,
		WalletError::NotBuilt => Outcome::Unavailable,
		WalletError::Failed => Outcome::Failed,
	}
}

fn server_outcome(error: &SessionError) -> Outcome {
	match error {
		SessionError::Request(Error::Server { exception, .. }) => match exception {
			Some(ServerException::BillingRailUnavailable) => Outcome::Unavailable,
			Some(
				ServerException::BillingPaymentPending | ServerException::BillingPaymentInProgress,
			) => Outcome::Sent,
			// A used or expired challenge is refused as invalid.
			Some(ServerException::Validation | ServerException::NotFound) => Outcome::Expired,
			_ => Outcome::Failed,
		},
		_ => Outcome::Failed,
	}
}

/// Takes every step in order and stops at the first that does not finish.
pub(crate) async fn subscribe(session: &Session, wallet: &impl Wallet) -> Outcome {
	let plan = match session
		.request(|client, token| async move { client.solana_plan(&token).await })
		.await
	{
		Ok(plan) => plan,
		Err(error) => return server_outcome(&error),
	};
	let address = match wallet.connect().await {
		Ok(address) => address,
		Err(error) => return wallet_outcome(error),
	};
	if let Err(error) = wallet.subscribe(&plan, &address).await {
		return wallet_outcome(error);
	}
	let challenge = {
		let address = address.clone();
		session
			.request(move |client, token| {
				let address = address.clone();
				async move {
					client
						.solana_subscription_challenge(&token, &address)
						.await
				}
			})
			.await
	};
	let message = match challenge {
		Ok(message) => message,
		Err(error) => return server_outcome(&error),
	};
	let signature = match wallet.sign_message(&message).await {
		Ok(signature) => signature,
		Err(error) => return wallet_outcome(error),
	};
	let confirmed = session
		.request(move |client, token| {
			let (address, message, signature) =
				(address.clone(), message.clone(), signature.clone());
			async move {
				client
					.confirm_solana_subscription(&token, &address, &message, &signature)
					.await
			}
		})
		.await;
	match confirmed {
		Ok(_) => Outcome::Confirmed,
		Err(error) => server_outcome(&error),
	}
}

#[cfg(test)]
thread_local! {
	/// Whether the tests' browser has a wallet.
	pub(crate) static TEST_WALLET_PRESENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this browser has a Solana wallet provider.
#[allow(clippy::needless_return)]
pub(crate) fn present() -> bool {
	#[cfg(test)]
	return TEST_WALLET_PRESENT.get();
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return browser::provider().is_some();
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
	return false;
}

/// The wallet extension in this browser.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) struct Injected;

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod browser {
	use js_sys::Function;
	use js_sys::Object;
	use js_sys::Promise;
	use js_sys::Reflect;
	use js_sys::Uint8Array;
	use wasm_bindgen::JsCast;
	use wasm_bindgen::JsValue;
	use wasm_bindgen_futures::JsFuture;

	use super::Injected;
	use super::Wallet;
	use super::WalletError;

	/// The wallet standard's older injected provider: `window.phantom.solana`
	/// first, as Phantom asks, then `window.solana`.
	pub(super) fn provider() -> Option<Object> {
		let window: JsValue = web_sys::window()?.into();
		let phantom = Reflect::get(&window, &"phantom".into())
			.ok()
			.filter(JsValue::is_object)
			.and_then(|phantom| Reflect::get(&phantom, &"solana".into()).ok());
		let found = phantom
			.filter(JsValue::is_object)
			.or_else(|| Reflect::get(&window, &"solana".into()).ok())
			.filter(JsValue::is_object)?;
		let connect = Reflect::get(&found, &"connect".into()).ok()?;
		connect.is_function().then(|| found.unchecked_into())
	}

	/// Calls `provider[method](...args)` and waits for its promise.
	async fn call(provider: &Object, method: &str, args: &[JsValue]) -> Result<JsValue, WalletError> {
		let function: Function = Reflect::get(provider, &method.into())
			.ok()
			.and_then(|value| value.dyn_into().ok())
			.ok_or(WalletError::Failed)?;
		let array = js_sys::Array::new();
		for arg in args {
			array.push(arg);
		}
		let returned = function
			.apply(provider, &array)
			.map_err(|error| rejection(&error))?;
		let promise: Promise = returned.dyn_into().map_err(|_| WalletError::Failed)?;
		JsFuture::from(promise)
			.await
			.map_err(|error| rejection(&error))
	}

	/// Wallets answer a declined prompt with EIP-1193's code 4001.
	fn rejection(error: &JsValue) -> WalletError {
		let code = Reflect::get(error, &"code".into())
			.ok()
			.and_then(|code| code.as_f64());
		if code == Some(4001.0) {
			WalletError::Rejected
		} else {
			WalletError::Failed
		}
	}

	impl Wallet for Injected {
		async fn connect(&self) -> Result<String, WalletError> {
			let provider = provider().ok_or(WalletError::NoWallet)?;
			let reply = call(&provider, "connect", &[]).await?;
			let key = Reflect::get(&reply, &"publicKey".into())
				.ok()
				.filter(JsValue::is_object)
				.or_else(|| Reflect::get(&provider, &"publicKey".into()).ok())
				.ok_or(WalletError::Failed)?;
			let text = call_sync(&key, "toBase58")
				.or_else(|| call_sync(&key, "toString"))
				.ok_or(WalletError::Failed)?;
			(32..=44).contains(&text.len()).then_some(text).ok_or(WalletError::Failed)
		}

		async fn subscribe(
			&self,
			_plan: &openbudget_api::SolanaPlanView,
			_subscriber: &str,
		) -> Result<(), WalletError> {
			// PARITY-SEAM: see `SUBSCRIBE_BUILT`.
			Err(WalletError::NotBuilt)
		}

		async fn sign_message(&self, message: &str) -> Result<String, WalletError> {
			let provider = provider().ok_or(WalletError::NoWallet)?;
			let bytes = Uint8Array::from(message.as_bytes());
			let reply = call(&provider, "signMessage", &[bytes.into(), "utf8".into()]).await?;
			let signature = Reflect::get(&reply, &"signature".into())
				.ok()
				.and_then(|value| value.dyn_into::<Uint8Array>().ok())
				.ok_or(WalletError::Failed)?
				.to_vec();
			if signature.len() != 64 {
				return Err(WalletError::Failed);
			}
			Ok(super::base58(&signature))
		}
	}

	fn call_sync(target: &JsValue, method: &str) -> Option<String> {
		let function: Function = Reflect::get(target, &method.into()).ok()?.dyn_into().ok()?;
		function.call0(target).ok()?.as_string()
	}
}

/// Bitcoin-alphabet base58, as Solana writes keys and signatures.
#[cfg_attr(not(any(test, all(target_arch = "wasm32", feature = "web"))), allow(dead_code))]
pub(crate) fn base58(bytes: &[u8]) -> String {
	const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
	let mut digits: Vec<u8> = Vec::with_capacity(bytes.len() * 138 / 100 + 1);
	for &byte in bytes {
		let mut carry = u32::from(byte);
		for digit in &mut digits {
			carry += u32::from(*digit) << 8;
			*digit = (carry % 58) as u8;
			carry /= 58;
		}
		while carry > 0 {
			digits.push((carry % 58) as u8);
			carry /= 58;
		}
	}
	let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
	std::iter::repeat_n(b'1', zeros)
		.chain(digits.iter().rev().map(|digit| ALPHABET[usize::from(*digit)]))
		.map(char::from)
		.collect()
}

#[cfg(test)]
mod tests {
	use serde_json::Value;
	use serde_json::json;
	use tokio::task::LocalSet;

	use super::*;
	use crate::test_api::Fixture;

	const ADDRESS: &str = "Wa11et1111111111111111111111111111111111111";

	/// A wallet that answers each step as scripted and records what it was
	/// asked to sign.
	struct Fake {
		connect: Result<(), WalletError>,
		subscribe: Result<(), WalletError>,
		sign: Result<(), WalletError>,
		signed: std::cell::RefCell<Vec<String>>,
	}

	impl Default for Fake {
		fn default() -> Self {
			Self {
				connect: Ok(()),
				subscribe: Ok(()),
				sign: Ok(()),
				signed: std::cell::RefCell::default(),
			}
		}
	}

	impl Wallet for Fake {
		async fn connect(&self) -> Result<String, WalletError> {
			self.connect.map(|()| ADDRESS.to_owned())
		}

		async fn subscribe(&self, plan: &SolanaPlanView, subscriber: &str) -> Result<(), WalletError> {
			assert_eq!(plan.amount_base_units, 20_000_000);
			assert_eq!(subscriber, ADDRESS);
			self.subscribe
		}

		async fn sign_message(&self, message: &str) -> Result<String, WalletError> {
			self.signed.borrow_mut().push(message.to_owned());
			self.sign.map(|()| "5ignature".to_owned())
		}
	}

	fn plan() -> Value {
		json!({
			"planAddress": "P1an", "programAddress": "Pr0gram", "usdcMint": "Mint",
			"amountBaseUnits": 20_000_000, "periodSeconds": 2_592_000
		})
	}

	/// Runs the steps against a stub server that answers in order with
	/// `answers`, a status and body each, and returns the outcome and the
	/// paths asked.
	async fn run(wallet: Fake, answers: Vec<(u16, Value)>) -> (Outcome, Vec<String>, Fake) {
		let mut api = Fixture::new().await;
		let session = api.session.clone();
		let task = tokio::task::spawn_local(async move {
			let outcome = subscribe(&session, &wallet).await;
			(outcome, wallet)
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
		let (outcome, wallet) = task.await.unwrap();
		api.quiet().await;
		(outcome, paths, wallet)
	}

	fn refused(code: &str) -> (u16, Value) {
		(409, json!({"code": code, "message": "No."}))
	}

	#[tokio::test]
	async fn every_step_in_order_confirms_the_plan() {
		LocalSet::new()
			.run_until(async {
				let (outcome, paths, wallet) = run(
					Fake::default(),
					vec![
						(200, plan()),
						(200, json!("Sign in to OpenBudget: nonce-1")),
						(200, json!({
							"id": "e-1", "userId": "test-user", "source": "solana",
							"externalId": "sub", "status": "active",
							"planId": "openbudget_plus_monthly",
							"currentPeriodStart": "2026-12-20T00:00:00.000Z",
							"currentPeriodEnd": "2027-01-20T00:00:00.000Z",
							"createdAt": "2026-12-20T00:00:00.000Z",
							"updatedAt": "2026-12-20T00:00:00.000Z"
						})),
					],
				)
				.await;
				assert_eq!(outcome, Outcome::Confirmed);
				assert_eq!(
					paths,
					[
						"billing/getSolanaPlan {}".to_owned(),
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
				assert_eq!(*wallet.signed.borrow(), ["Sign in to OpenBudget: nonce-1"]);
			})
			.await;
	}

	#[tokio::test]
	async fn a_wallet_that_stops_ends_the_steps_with_its_reason() {
		LocalSet::new()
			.run_until(async {
				for (wallet, said, asked) in [
					(
						Fake { connect: Err(WalletError::NoWallet), ..Fake::default() },
						Outcome::NoWallet,
						1,
					),
					(
						Fake { connect: Err(WalletError::Rejected), ..Fake::default() },
						Outcome::Rejected,
						1,
					),
					(
						Fake { connect: Err(WalletError::Failed), ..Fake::default() },
						Outcome::Failed,
						1,
					),
					(
						Fake { subscribe: Err(WalletError::NotBuilt), ..Fake::default() },
						Outcome::Unavailable,
						1,
					),
					(
						Fake { sign: Err(WalletError::Rejected), ..Fake::default() },
						Outcome::Rejected,
						2,
					),
				] {
					let answers = [(200, plan()), (200, json!("message"))];
					let (outcome, paths, _) = run(wallet, answers[..asked].to_vec()).await;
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
				let (outcome, _, wallet) =
					run(Fake::default(), vec![(503, json!({"code": "BillingRailUnavailableException", "message": "off"}))])
						.await;
				assert_eq!(outcome, Outcome::Unavailable);
				assert!(wallet.signed.borrow().is_empty(), "nothing is signed");

				for (code, said) in [
					("BillingPaymentPendingException", Outcome::Sent),
					("BillingPaymentInProgressException", Outcome::Sent),
					("ValidationException", Outcome::Expired),
					("NotFoundException", Outcome::Expired),
					("SomethingElseException", Outcome::Failed),
				] {
					let (outcome, _, _) = run(
						Fake::default(),
						vec![(200, plan()), (200, json!("message")), refused(code)],
					)
					.await;
					assert_eq!(outcome, said, "{code}");
				}
			})
			.await;
	}

	#[test]
	fn base58_matches_solana_addresses() {
		assert_eq!(base58(&[0; 32]), "11111111111111111111111111111111");
		assert_eq!(base58(&[0, 0, 1]), "112");
		assert_eq!(base58(b"hello world"), "StV1DL6CwTryKyV");
		assert_eq!(base58(&[]), "");
	}
}
