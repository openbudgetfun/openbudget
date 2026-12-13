# OpenBudget

[![CI](https://github.com/openbudgetfun/openbudget/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/openbudgetfun/openbudget/actions/workflows/ci.yml)
[![LeptosKit](https://img.shields.io/badge/Built%20with-LeptosKit%20%2B%20Rust-orange)](https://github.com/leptoskit/leptoskit)
[![License](https://img.shields.io/github/license/openbudgetfun/openbudget)](LICENSE)

Multi-currency zero-based envelope budgeting, monthly spending cuts, business bookkeeping, and tax preparation — built 100% natively in **Rust** on **LeptosKit**.

[Website](https://openbudget.app) · [Web app](https://app.openbudget.app) · [Monthly Spending Cuts](docs/spending-cuts.md) · [MCP & AI Apps](docs/agent-mcp.md) · [Benchmarks](docs/benchmarks.md)

## What it does

- **Envelope budgeting.** Assign income to envelopes month by month, move money between them, set goals, and see what is overspent or underfunded at a glance.
- **Monthly spending cuts ("Saved from spending") + tandem email cross-check.** Set a monthly spending-reduction target anchored to your baseline, spot already-reduced categories, recurring price increases, possible duplicates, overlapping subscriptions, frequent coffee/habit spending, and enjoy-aware envelope trims. OpenBudget **never** connects to your email — connect Claude, ChatGPT, or Gemini over MCP (`cut_spending`) to cross-check merchants and dates against your inbox on your side ([docs/spending-cuts.md](docs/spending-cuts.md)).
- **Every currency, honestly.** Each account keeps its own currency in exact integer minor units. Net worth converts into your base currency with explicit FX rate provenance.
- **All your accounts & fast imports.** Bank, cash, card, loan, and public-address crypto wallets, reconciliation, CSV/YNAB/Xero migration with high-throughput batch inserts.
- **Books for a business.** Separate books for a person, household, sole trade, or company with double-entry journals, chart of accounts, period locks, trial balance, and branded invoicing.
- **Tax preparation.** Rule engines for the UK, US (OBBBA 2025/2026), Germany (§32a EStG), Nigeria (NTA 2025), and universal fallback — with explicit disclaimers and sources.
- **Native MCP server (`/mcp`).** Connect Claude, ChatGPT, Gemini, Grok, Claude Code, or Codex via OAuth 2.1 (`leptoskit_idp`) or `obk_` personal access tokens ([docs/agent-mcp.md](docs/agent-mcp.md)).

> Tax reports, spending-cut reviews, and the Money guide provide factual guidance, not regulated financial, investment, or tax advice.

## Unified LeptosKit Architecture

OpenBudget runs from a **single native Rust binary** (`openbudget_kit`) with zero external API proxy hops:

- **Database (`openbudget-db` on `leptoskit_db`):** 62 OpenBudget tables + `auth`, `idp`, and `mcp` packs working on PostgreSQL (production) and SQLite (zero-Docker local dev & tests), with chunked multi-row `insert_many_fast`.
- **Wire protocol (`leptoskit_wire` LKW v1 + LZ4):** Columnar Struct-of-Arrays binary serialization with pure-Rust LZ4 compression by default and transparent JSON fallback.
- **Auth & OAuth 2.1 (`leptoskit_auth` + `leptoskit_idp`):** Argon2id passwords, rotating refresh tokens, PKCE S256, dynamic client registration, and Gemini-compatible refresh tokens.
- **In-process MCP & Agent UI (`leptoskit_mcp` + `leptoskit_agent_ui`):** 65 tools, 7 prompts, 22 compile-time embedded knowledge cards, and interactive SVG views served straight from Rust.

## Getting Started

```bash
git clone https://github.com/openbudgetfun/openbudget.git
cd openbudget/openbudget_kit

# Run the unified LeptosKit server (defaults to local SQLite; set DATABASE_URL for Postgres)
cargo run

# Run the full test suite (zero Docker required)
cargo test --locked -p openbudget-money -p openbudget-messages -p openbudget-api \
  -p openbudget-core -p openbudget-db -p openbudget_kit_shared -p openbudget_kit_app \
  -p openbudget_kit -p openbudget_kit_backend -p openbudget-reader-client \
  -p openbudget-reader-types -p openbudget-intake

# Run Before/After performance & wire/bundle-size benchmarks with emoji regression gate
cargo run --release -p openbudget-bench -- \
  --before ../benchmarks/before-serverpod.json \
  --compare ../benchmarks/baseline.json
```

## Project Structure

```text
openbudget/
├── openbudget_kit/
│   ├── src/main.rs                # Unified LeptosKit web + API + MCP binary
│   ├── openbudget_kit_app/        # Cross-platform LeptosKit UI (SSR + WASM + native)
│   ├── openbudget_kit_backend/    # Native API, MCP (65 tools), reader, mail, Private AI
│   └── crates/
│       ├── openbudget-core/       # Pure-Rust budgeting, spending cuts, ledger, invoicing, tax
│       ├── openbudget-db/         # 62-table leptoskit_db schema & batch inserts
│       ├── openbudget-api/        # LKW v1 + JSON API client (native & wasm32)
│       ├── openbudget-bench/      # Performance & size benchmarks + CI emoji gate
│       └── ...                    # money, messages, intake, reader-*, scan, agent-views
├── integrations/openbudget/       # Claude, ChatGPT, Codex & Gemini MCP plugin bundle
├── benchmarks/                    # Pre-migration baselines & locked CI regression budgets
├── openbudget_site/               # Marketing & legal pages
└── docs/                          # Guides, Spending Cuts, MCP & Benchmarks docs
```
