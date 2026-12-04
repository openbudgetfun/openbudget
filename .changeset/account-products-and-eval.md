---
openbudget_app: feat
---

# Read account products, terms and fees, with a live eval on the reader's model

`openbudget-debt` is a new pure crate: 18 account products mapped onto the server's `AccountKind`, the terms and fees each product asks for, and exact payoff arithmetic in minor units (monthly interest, card minimums, annuity instalments with a final payment, promotional and deferred-interest rates, mileage projections, and minimum, avalanche, snowball and custom-order plans).

The reader's `Intake` schema gains the `account_details` kind and three changes: `set_up_account`, `update_account` and `add_charge`. The money-intake skill says how to tell PCP, hire purchase, auto loans, leases, retail finance, store cards and BNPL apart, and how to write rates, minimums, balloons and mileage in exact units. The prompt now lists each account with its product, so "my car finance" can match a PCP by type, and hints that name no listed account are dropped.

`crates/intake/fixtures/accounts.jsonl` holds 48 sentences with their expected change, product, screen, terms, charge, account and question. `account_eval` scores readings deterministically, and `account-eval` (feature `live-eval`) sends each fixture through the production prompt and correction to DeepSeek V4.1 Flash on OpenCode Zen and writes a report.
