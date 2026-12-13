# OpenBudget MCP tools

The server also provides the Kit view guide. Levels are cumulative.

| Tool | Purpose | Minimum access |
| --- | --- | --- |
| `list_entities` | List budgets | read |
| `list_envelopes` | Read the envelope plan | read |
| `search_transactions` | Search transactions | read |
| `search_knowledge` | Search OpenBudget knowledge | read |
| `get_net_worth` | Read net worth | read |
| `get_spending_summary` | Summarise spending | read |
| `propose_move_money` | Suggest moving money | propose |
| `list_accounts` | List accounts | read |
| `get_account` | Read an account | read |
| `list_categories` | List categories and envelopes | read |
| `list_payees` | List payees | read |
| `get_transaction` | Read a transaction | read |
| `list_goals` | List envelope goals | read |
| `list_proposals` | List suggested changes | read |
| `dismiss_proposal` | Dismiss a suggested change | propose |
| `apply_proposal` | Apply a suggested change | write |
| `create_transaction` | Add a transaction | write |
| `update_transaction` | Edit a transaction | write |
| `delete_transaction` | Delete a transaction | write |
| `set_transaction_status` | Mark transactions cleared | write |
| `create_transfer` | Move money between accounts | write |
| `create_account` | Add an account | write |
| `update_account` | Edit an account | write |
| `close_account` | Close an account | write |
| `reopen_account` | Reopen an account | write |
| `create_category` | Add a category | write |
| `create_envelope` | Add an envelope | write |
| `update_envelope` | Edit an envelope | write |
| `delete_envelope` | Delete an envelope | write |
| `assign_money` | Assign money to envelopes | write |
| `move_money` | Move money between envelopes | write |
| `set_envelope_goal` | Set an envelope goal | write |
| `delete_envelope_goal` | Remove an envelope goal | write |
| `show_view` | Show a view | read |
| `forecast_what_if` | Forecast a what-if | read |
| `list_recurring` | List scheduled transactions | read |
| `create_recurring` | Schedule a transaction | write |
| `delete_recurring` | Stop a scheduled transaction | write |
| `list_notices` | Read fines, penalties and fee notices | read |
| `list_preferences` | list_preferences | read |
| `project_baseline` | Read starting cash and private project names | read |
| `forecast_project` | Compare dated paths or reopen a private draft | read |
| `save_project` | Save a new draft or replace its current revision on request | propose |
