---
openbudget_client: feat
openbudget_server: feat
---

# Store each account's product, terms and charges

`AccountProduct` names what an account is beyond its `AccountKind` (a store card, a PCP, retail finance and 15 more), and `AccountProductRules.kind` maps each product to exactly one kind, mirroring the Rust `openbudget-debt` crate. The new `account_terms` table holds one row of agreed terms per account: APR or AER, a promotional rate with its end date and deferred interest, credit limit or overdraft, a card's minimum-payment rule, payment and statement days, instalment, principal, deposit, term, first payment, final or balloon payment, and a mileage allowance with its excess rate and odometer readings. `account_charge` marks a transaction as a fee or charge, such as a missed payment, damage or excess mileage.

`account.create` takes optional `terms` and writes them with the account in one transaction. New methods: `getTerms`, `listTerms`, `setTerms`, `clearTerms`, `addCharge`, `listCharges` and `deleteCharge`. A charge is an ordinary transaction written by `TransactionWriter`, so balances, FX and change events behave as usual, and deleting the charge deletes its transaction. One migration, `20261204095618474-account-terms-and-charges`.
