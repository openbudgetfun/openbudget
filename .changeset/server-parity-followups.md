---
openbudget: fix
---

# Close gaps left by earlier server ports

- A journal that does not balance names each currency's debit and credit
  totals, as the earlier server did.
- Editing a notice while its reminder is being sent keeps the reminder's
  date, so a notice is still reminded at most once a day.
- A kept document whose reading ran out of time, or whose pages this server
  cannot recognise yet, is read again on the next suggestion.
- Settling an AI allowance hold that no longer exists is refused instead of
  passing silently.
- The earlier server's unique keys are back (invoice numbers, invoice and
  logo links, imported invoices and customers, bank postings, ledger roles,
  linked and bank-fed accounts, usage records). The migration stops and
  names the rows if stored data already shares a key. A duplicate is
  answered as a clear message, and two syncs of one bank connection import
  once.
