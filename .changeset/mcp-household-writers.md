---
openbudget: fix
---

# MCP write tools run the app's own writers

Every MCP tool that changes a budget now runs the handler of the route the app calls for the same change, so a tool call makes the same rows the app makes and is refused where the app refuses.

- Transactions, transfers and statuses go through the register: exchange-rate pricing, line sums, status rules, period locks, cached balances, transfer pairs and audit entries.
- Accounts, valuations, categories, envelopes, goals, the monthly plan and recurring schedules go through the household writers: the book's lock, the role checked again under it, the archived-book check, name, kind, month, date and amount rules, positions and tax-catalogue checks.
- `apply_proposal` moves money through the plan's writer, and `dismiss_proposal` changes only a pending proposal.
- Arguments follow the tool catalog. `assign_money` and `move_money` need `month`, `create_transaction` needs `date`, `set_envelope_goal` needs `kind`, and an omitted transaction status is uncleared.
