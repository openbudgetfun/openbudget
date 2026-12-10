---
openbudget_server: feat
openbudget_client: feat
---

# Entry list pages say which entries want a receipt

`listJournals` fills the new non-persisted `Journal.receiptExpected`. It is true when a debit line uses an expense account, or an asset account with no system role that no budget account links to (equipment rather than the bank). Income, transfers between bank accounts and loan repayments are false.
