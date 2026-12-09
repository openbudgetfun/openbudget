---
openbudget_server: feat
---

# `listJournals` returns each journal's debit and credit account names

`Journal` gains `debitAccountNames` and `creditAccountNames` (not stored), filled by `listJournals` in one extra query per page, so the entry list can show the accounts an entry uses.
