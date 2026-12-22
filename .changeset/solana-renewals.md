---
openbudget: fix
---

# Charge USDC renewals only once the subscriptions program allows them

Renewals were attempted up to a day before the on-chain period turned over. The program refuses those, which marked a paying subscriber past due. The first paid period now lasts a day longer than the on-chain one, so each renewal falls due just after the program allows it. A subscription cancelled in a wallet is recorded as cancelled, not as a failed payment.

The server now prepares and sends the transactions a wallet approves, using the `solana_kit` clients in place of hand-written account layouts. `examples/create_solana_plan.rs` puts the plan on chain, and `docs/solana-subscriptions.md` explains the setup.
