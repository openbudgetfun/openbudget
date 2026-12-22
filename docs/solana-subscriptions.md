# Paying for Plus with USDC on Solana

People can pay for OpenBudget Plus with 20 USDC every 30 days from a Solana wallet in their
browser. The payments run on the
[Solana Foundation's subscriptions program](https://github.com/solana-foundation/subscriptions)
(`De1egAFMkMWZSN5rYXRj9CAdheBamobVNubTsi9avR44`), through the clients in
[`solana_kit`](https://github.com/pina-rs/solana_kit).

Only the web app offers it. The phone apps sell plans through their stores.

## How a payment works

1. The person chooses **Pay with USDC** and one of their wallets. The app finds wallets through
   the [Wallet Standard](https://github.com/wallet-standard/wallet-standard), so any wallet that
   can sign Solana transactions and messages works.
2. The server reads the wallet's accounts and prepares one transaction for it to sign. For a new
   wallet that transaction opens the program's authority over its USDC and subscribes it to the
   OpenBudget plan. The app hands it to the wallet, and the server sends what comes back.
3. The wallet signs a one-time message, which proves it belongs to the person signed in.
4. The server charges the first month and turns the plan on.

The approval a wallet shows is for an unlimited amount of USDC. That is how the program works: the
approval goes to an authority only the program controls, and the plan the wallet subscribed to
lets OpenBudget take 20 USDC in each 30 days and no more.

A wallet needs 20 USDC and about 0.005 SOL for two account deposits and the network fee.

## Renewing, cancelling and coming back

- The server checks for due payments every hour. The program allows one payment in each 30 days,
  counted from when the wallet subscribed, so the first paid period lasts 31 days. Every renewal
  then falls due just after the program allows it, with a day to retry before the plan would lapse.
- **Cancel plan** on the plan page asks the wallet that pays to cancel. Cancelling in the wallet's
  own app works too, and the server notices when the next payment is due. Either way the plan stays
  until the paid period ends.
- **Keep the plan** undoes a cancellation before then, with nothing to pay.
- After a subscription has ended, paying again closes the old one and starts a new one.
- A failed payment marks the plan past due. It is retried for three days, then the plan ends.

## Setting it up

The rail stays off until all four settings are present. The app then says that USDC is not set up.

| Setting                            | What it holds                                                                       |
| ---------------------------------- | ----------------------------------------------------------------------------------- |
| `SOLANA_BILLING_RPC_URL`           | A Solana RPC endpoint over HTTPS. It often contains an API key, so it is a secret.   |
| `SOLANA_COLLECTOR_SECRET_KEY`      | The base58 secret key of the wallet that receives the payments and signs charges.   |
| `SOLANA_USDC_MINT`                 | `EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v`, USDC on Solana's main network.      |
| `SOLANA_SUBSCRIPTION_PLAN_ADDRESS` | The plan's address, printed by the command below.                                   |

1. Create a wallet only for collecting payments. Its key lives on the server, so move what it
   receives to a safer wallet regularly.
2. Send it a little SOL. It pays for the plan account once, for its own USDC account once, and a
   small fee for every charge. 0.05 SOL covers the setup and thousands of charges.
3. Put the plan on chain. Running it again changes nothing and prints the same address:

   ```sh
   SOLANA_BILLING_RPC_URL=… SOLANA_COLLECTOR_SECRET_KEY=… \
     SOLANA_USDC_MINT=EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v \
     cargo run --locked -p openbudget_kit_backend --example create_solana_plan
   ```

4. Give the server all four settings. For LeptosKit Cloud, set each with
   `lk cloud secret set NAME --from-env NAME --project openbudget --environment production --url https://cloud.leptoskit.dev`
   and deploy.

To try it with test money first, use `4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU` (USDC on
devnet) and a devnet RPC endpoint. The app then asks wallets for devnet.

Whoever holds the collector's key can charge subscribers what the plan allows, once in each
period, and can spend what the wallet has collected. It cannot take more than that. To replace the
key, create a new collector and plan. People on the old plan have to subscribe again, because a
subscription belongs to one plan.

## Testing against the real program

`openbudget_kit_backend/tests/solana.rs` runs the whole life of a subscription against the program
itself on a local validator: subscribing, an early and a due renewal, cancelling, resuming,
ending, coming back, a revoked approval, and wallets with exactly enough and slightly too little.
It needs [Agave's tools](https://github.com/anza-xyz/agave/releases) and a copy of the program:

```sh
solana program dump --url mainnet-beta De1egAFMkMWZSN5rYXRj9CAdheBamobVNubTsi9avR44 program.so
SOLANA_TEST_VALIDATOR=solana-test-validator SOLANA_SUBSCRIPTIONS_PROGRAM=program.so \
  cargo test --locked -p openbudget_kit_backend --features solana-rehearsal --test solana -- \
  --test-threads 1
```

The [`solana` workflow](../.github/workflows/solana.yml) does the same for every change to
billing, with the program as it is on the main network that day. It sends nothing to that network.
