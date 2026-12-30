---
openbudget: fix
---

# Count Monzo payments made around midnight

An account opened from Monzo's balance counts from the earlier of the budget's day and London's, and the balance is dated from before Monzo is asked for it. A payment made after that balance is no longer taken for one it already had, whichever time zone the budget keeps. Found before Monzo was ever released.
