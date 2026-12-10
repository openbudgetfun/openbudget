---
openbudget_server: feat
openbudget_client: feat
---

# Books bank list suggests a hand-booked entry that is probably each unbooked line

`BankJournalService.list` fills the new non-persisted `TransactionView.suggestedJournalId` and `suggestedJournalReference` fields. It matches a posted, unlinked, unreversed entry that moves the bank's book account by the line's exact base amount within 7 days, preferring the nearest date. Each entry is suggested for one line at most. Nothing is linked or changed.
