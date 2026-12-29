---
openbudget: fix
---

# Make AI apps show a delete before it happens

An AI app connected to OpenBudget can no longer delete something in one step. The first request shows exactly what would go and deletes nothing. Only a second request with the code from the first one deletes, and the code stops working after 10 minutes, after one use, or if anything it covers has changed. The same goes for replacing the starting figure that spending cuts are measured from. Every amount an AI app reads now comes with the amount written out in its currency, so it is harder to get the size wrong. Tax categories that do not exist for a budget are refused, and a budget with no tax profile says so.
