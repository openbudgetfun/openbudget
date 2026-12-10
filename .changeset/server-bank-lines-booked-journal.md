---
openbudget_server: feat
openbudget_client: feat
---

# `listBankTransactions` says which bank lines already have a book entry

`TransactionView.bookedJournalId` (not persisted) carries the id of the posted or draft journal made from each imported bank line, filled only by the Books bank list. A reversed journal no longer counts.
