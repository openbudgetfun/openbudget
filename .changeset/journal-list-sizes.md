---
openbudget_server: feat
---

# Book entry pages carry each entry's size

`Journal` gains `baseTotalMinor`, a non-persisted field that `LedgerService.listJournals` fills with the sum of each journal's base-currency debits, read in one query per page. No migration: the column is not stored. The Kit's Book entries table and phone list show it as an Amount.
