# OpenBudget — AI Assistant Context

## Project Overview

OpenBudget is a cross-platform envelope budgeting, bookkeeping, and tax-preparation app built 100% natively in **Rust** on **LeptosKit** at the repository root. One unified LeptosKit binary serves SSR + WASM web, native mobile/desktop APIs (`leptoskit_wire` LKW v1 + LZ4 binary with JSON fallback), `leptoskit_db` (Postgres & SQLite), `leptoskit_auth`, `leptoskit_idp` (OAuth 2.1), `leptoskit_mcp` + `leptoskit_agent_ui`, `leptoskit_email`, document reader, and Private AI enclave relay.

## Repository Structure

| Path                       | Type                       | Description                                                                                                                                       |
| -------------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `.`                        | Rust / LeptosKit workspace | Unified web/native app, native backend, DB schema, domain engines, MCP, and benchmarks                                                            |
| `crates/openbudget-db/`    | Rust (`leptoskit_db`)      | Native OpenBudget schema + `auth`, `idp`, `mcp` packs & `insert_many_fast`                                                                        |
| `crates/openbudget-core/`  | Pure Rust                  | Integer minor-unit engines: budgeting fold, spending cuts, notices/fines, ledger, invoicing, tax (GB/US/DE/NG), planning, CSV/YNAB/Xero migration |
| `crates/openbudget-api/`   | Rust + WASM                | First-party API client speaking LKW v1 (`leptoskit_wire` + LZ4) and JSON                                                                          |
| `crates/mail/`             | Pure Rust                  | Every email OpenBudget sends, laid out with `leptoskit_email`; no database, so it tests in seconds                                                |
| `crates/cli/`              | Rust CLI                   | `openbudget`: OAuth sign-in, connecting AI apps, and reads and adds through `/mcp`                                                                |
| `crates/terminal-setup/`   | Pure Rust                  | The line that puts the desktop app's `openbudget` command on a person's path                                                                      |
| `crates/openbudget-bench/` | Rust CLI                   | Before/After performance, wire-size, and bundle-size benchmarks + CI emoji regression gate                                                        |
| `openbudget_kit_backend/`  | Rust / Axum                | Native API router, in-process MCP server, reader, mail, Private AI                                                                                |
| `openbudget_kit_app/`      | Rust / LeptosKit           | Cross-platform UI (web SSR/hydrate + native guest)                                                                                                |
| `integrations/openbudget/` | MCP plugin bundle          | Generated from `catalog.json` via `scripts/generate-integrations.py`                                                                              |
| `benchmarks/`              | JSON + reports             | Pre-migration `before-serverpod.json` and locked `baseline.json` regression thresholds                                                            |
| `crates/site/`             | LeptosKit static site      | Landing and policy pages                                                                                                                          |
| `docs/`                    | Markdown                   | Guides, spending cuts, MCP, accounting roadmap, benchmarks                                                                                        |

## Key Commands

```bash
# Run all portable & backend tests (zero Docker needed — uses in-memory SQLite!)
cargo test --locked -p openbudget-money -p openbudget_messages -p openbudget-api \
  -p openbudget-core -p openbudget-db -p openbudget_kit_shared -p openbudget_kit_app \
  -p openbudget-agent-views -p openbudget-site -p openbudget-mail
cargo test --locked -p openbudget_kit -p openbudget_kit_backend -p openbudget-reader-client \
  -p openbudget-reader-types -p openbudget-intake

# Check browser & native WASM targets
cargo check --locked -p openbudget_kit_app -p openbudget-reader-client \
  --target wasm32-unknown-unknown --features openbudget_kit_app/hydrate
cargo check --locked -p openbudget_kit_app -p openbudget-reader-client \
  --target wasm32-unknown-unknown --features openbudget_kit_app/native,openbudget-reader-client/leptoskit-guest

# Run performance, wire-size & bundle-size benchmarks with emoji regression gate
cargo run --release -p openbudget-bench -- \
  --before benchmarks/before-serverpod.json \
  --compare benchmarks/baseline.json

# See every email, light and dark, with invented data, on one page
cargo run --locked -p openbudget-mail --example gallery

# Generate the public site in target/site/
cargo run --locked -p openbudget-site

# Sync & verify MCP plugin docs
python3 scripts/generate-integrations.py --check
```

## Architecture & Product Principles

- **100% LeptosKit (Zero Serverpod).** Never re-introduce Serverpod dependencies, `__className__` tags, or external API proxy hops.
- **LKW v1 (`leptoskit_wire` + LZ4) default wire format.** First-party RPCs negotiate `application/vnd.leptoskit.wire.v1` with transparent `application/json` fallback.
- **Integer minor units + explicit currencies.** Never use floating-point arithmetic for money and never sum amounts across currencies.
- **Monthly Spending Cuts & Email Privacy Boundary.** OpenBudget tracks "Saved from spending" relative to a baseline snapshot and **never** connects to Gmail or reads email. Instead, `review_spending_cuts` and the `cut_spending` MCP prompt emit clean merchant search hints so email-enabled AI apps (Claude, ChatGPT, Gemini) cross-check the user's inbox on the user's side.
- **Guidance, not regulated financial/tax advice.** Avoid prescriptive wording (`you should`, `you must`, `we recommend`, `best`, `optimal`, `guaranteed`, `loophole`). Keep user strings inside view `data`, never interpolated into view markdown.
- **Rust app localization:** Add English messages to `crates/messages/catalog/app_en.arb`.
- **Accounting & Tax Domain Skills:** Load matching skills from `.claude/skills/` / `.agents/skills/` (`double-entry-ledger`, `xero-migration`, `uk-personal-tax`, `uk-company-tax`, `uk-vat-payroll`, `us-federal-tax`, `nigeria-tax`, `germany-tax`, `fines-and-fees`, `tax-planning-guardrails`) before changing domain logic.
- **Performance & Size Lock:** Every PR runs `openbudget-bench` against `benchmarks/baseline.json`; regressions fail CI with clear emoji feedback (`🔴`).
- **No Secrets:** Never commit `.env` or secret keys; CI runs Gitleaks on every PR.
