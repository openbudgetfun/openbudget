//! Puts the OpenBudget Plus plan on chain and prints its address.
//!
//! Reads `SOLANA_BILLING_RPC_URL`, `SOLANA_COLLECTOR_SECRET_KEY` and
//! `SOLANA_USDC_MINT`. The collector's wallet signs and pays, so it needs a
//! little SOL first. Running it again prints the same address and changes
//! nothing. See `docs/solana-subscriptions.md`.

use openbudget_kit_backend::billing::settings;
use openbudget_kit_backend::billing::solana::rpc_chain::RpcBillingChain;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
	let setting = |name: &str| std::env::var(name).map_err(|_| format!("{name} is not set"));
	let plan = RpcBillingChain::create_plan(
		&setting(settings::SOLANA_BILLING_RPC_URL)?,
		&setting(settings::SOLANA_COLLECTOR_SECRET_KEY)?,
		&setting(settings::SOLANA_USDC_MINT)?,
	)
	.await
	.map_err(|error| error.to_string())?;
	println!("{}={plan}", settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS);
	Ok(())
}
