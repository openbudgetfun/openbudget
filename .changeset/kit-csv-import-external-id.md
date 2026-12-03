---
openbudget_app: fix
---

# Post the Rust app's CSV import through `importRows` so rows keep their external ID

`openbudget_kit_app`'s register import sent one `transaction.create` per reviewed row. `TransactionInput` has no `externalId`, so those rows were never marked as imported and Books' bank chooser (`ledger.listBankTransactions`, which lists rows with a non-null `externalId`) never offered them. The import now sends the selected rows as one `importRows` batch, carrying the reviewed payee (`payeeName`), the bank text in `memo` when the payee reads differently, and the statement's external ID (the server derives `csv:<sha256>` when the file has none). It lists the account over the batch's date range before and after, pairs each new transaction with its reviewed line by day, amount and description, applies the chosen category with `transaction.update` (which keeps `externalId`), and keeps the exact IDs for "Remove these". Rows the server skips as already imported are reported as "already here". No server change.

`openbudget-serverpod-client`: `ImportRow` gains the server model's optional `payeeName` and `memo`.
