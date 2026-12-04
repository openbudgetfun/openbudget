---
openbudget_app: feat
---

# Product picker, account panels, fees and payoff planner in the Rust app

The account sheet chooses an `openbudget-debt` product in two steps (family, then product) and shows the terms fields that product asks for; a debt's opening balance is typed as what is owed and stored negative, and loans are created off budget. The account is created with its `AccountTermsInput` in one write.

`services::account_terms::BudgetTerms` reads `account.listTerms` once per budget for the accounts screen (behind `read_in_tests` in screen tests). Above each register a panel shows the product and its figures from `debt::facts`; **Edit details** opens a terms sheet limited to products of the account's kind, and **Add a fee** adds a charge with Undo that deletes its transaction. The overview lists off-budget debts and opens a payoff planner that runs `plan::compare` per currency, naming assumed rates and repayments, final-payment lumps and deferred interest charged back.

Jot turns `set_up_account`, `update_account` and `add_charge` into a note whose action opens the matching sheet, filled from the read (`terms_from_intake` dates promotions and first payments from months), so nothing is saved until the person saves it.
