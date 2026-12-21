---
openbudget: feat
---

# Bring the Money guide to the native server

- `agent/chat` and `agent/chatComplete` run guide turns again: the included
  Zen provider for Plus and Private plans, or the person's own provider with a
  key sealed at rest. Nothing configured means the guide refuses to run.
- Usage is held before each model call and settled or released after it,
  within the $5 allowance per plan period. Stale holds are released hourly.
- `agent/getUsage`, `agent/deleteConversation` and the provider settings
  methods (`save`, `get`, `clear`) are back. A saved key is never returned.
- Proposals are claimed once and applied in one transaction; a failed effect
  leaves the proposal pending. Goal and preference proposals are saved by the
  planning module's own writers, exactly as `goal/save` would save them.
- The guide's goal, imagine, purchase and notice tools answer through the
  planning module, `search_transactions` reads the register's own query (date
  range, text, lines and base currency again), and `get_spending_summary`
  is built from the spending report.
- The guide's tax report, summary, calendar and category tools read the tax
  screen's own methods. A report or summary lists its sources and can be
  cited, and the calendar lists the next ten deadlines. Tax coding proposals
  are applied through the tax writer, which checks the code and writes the
  audit.
- The system prompt, knowledge cards, citations and the context budget match
  the earlier server byte for byte.
- `openbudget-api` gains `guide_chat`, `guide_usage`, the provider settings
  calls and `delete_agent_conversation`.
