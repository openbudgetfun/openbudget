# `openbudget_kit_backend`

OpenBudget's native LeptosKit backend crate, mounted directly inside the
`openbudget_kit` web server binary with zero external API proxy hops:

- **`api`**: Full first-party RPC API (`POST /{endpoint}/{method}`) speaking
  **LeptosKit Wire v1 (`leptoskit_wire`, LKW v1 columnar SoA + LZ4)** by
  default with transparent JSON negotiation, backed by `openbudget-db`
  (`leptoskit_db`), `openbudget-core`, `leptoskit_auth`, `leptoskit_idp`, and
  native signed blob storage (`/api/storage/v1/blob`).
- **`mcp`**: Native in-process MCP server (`leptoskit_mcp` + `leptoskit_agent_ui`)
  serving all 65 tools (including `review_spending_cuts`,
  `propose_set_spending_cut_target`, and `set_spending_cut_target`), 7 prompts
  (including `cut_spending` for tandem email cross-checks in Claude, ChatGPT,
  and Gemini without OpenBudget ever connecting to email), and 22 compile-time
  embedded knowledge resources.
- **`reader`**: Read-only document intake reader using native `BackendState`
  entity/blob checks and `DbMeter` allowance tracking.
- **`mail`**: Branded invoice email rendering and delivery via `leptoskit_email`
  in-process or over an optional Standard Webhooks route.
- **`private_ai`**: Same-origin relay forwarding client-sealed Tinfoil enclave
  requests without seeing plaintext.
