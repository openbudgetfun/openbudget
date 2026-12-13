---
openbudget_kit: minor
---

#### Native LeptosKit 0.5 backend, Monthly Spending Cuts, and CI benchmarks

- Replaced Serverpod completely with a unified native Rust LeptosKit backend (`openbudget-db`, `openbudget-core`, `leptoskit_auth`, `leptoskit_idp`, `leptoskit_mcp`, `leptoskit_agent_ui`, `leptoskit_email`, `leptoskit_wire`) and renamed `openbudget-serverpod-client` to `openbudget-api` speaking LKW v1 columnar binary + LZ4 by default.
- Added Monthly Spending Cuts ("Saved from spending") across core, DB, API, UI (`/budgets/:entity_id/more/cut-spending`), and MCP (`review_spending_cuts`, `propose_set_spending_cut_target`, `set_spending_cut_target`, `cut_spending` prompt) designed to work in tandem with email-enabled AI apps without OpenBudget ever connecting to Gmail or reading email.
- Added automated Before/After performance, wire-size, and bundle-size benchmarks (`openbudget-bench`) with emoji reports and CI regression locks (`benchmarks/baseline.json`).
