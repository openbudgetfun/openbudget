---
openbudget: perf
---

# Add up only the months that changed, and answer unchanged reads from memory

`budget_month_change` notes which months each write touches, so the server keeps every budget's monthly facts and recounts only the noted months. Answers to the Plan, home, register, report and ledger reads are kept while the budget's change counters and the caller's role stand still. `budget/open` gives the Plan screen everything in one reply, the statements of a screen reach PostgreSQL together, the client keeps reads of a watched budget, and the built client is served under a path that names its contents.
