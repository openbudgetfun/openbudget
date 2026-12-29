---
openbudget: feat
---

# Turn a pasted SimpleFIN setup token into banks that keep up to date

`simplefin/connect` spends a one-time setup token and keeps what it was exchanged for sealed under the new `SIMPLEFIN_TOKEN_ENCRYPTION_KEY`. The bank accounts it covers join the shared list of linked bank accounts. The provider does not say what type each one is, so a person says it when they make an account for one, and has to confirm before one updates an account they already have. Up to two years of history arrives first, and new payments follow every six hours, within twelve requests a day for each connection. A bank or account that fails is reported on its own and the others go on.

Disconnecting, leaving the budget, or deleting the budget or the account deletes the sealed address, and what was imported stays. The routes stay off until both settings are there, no plan is needed, and no screen uses them yet.

An opening balance made from a bank's figure no longer takes off payments made after the day that figure was true, and Reconcile no longer counts them as part of it.
