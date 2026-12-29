# OpenBudget

[![CI](https://github.com/openbudgetfun/openbudget/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/openbudgetfun/openbudget/actions/workflows/ci.yml)
[![LeptosKit](https://img.shields.io/badge/Built%20with-LeptosKit%20%2B%20Rust-orange)](https://github.com/leptoskit/leptoskit)
[![License](https://img.shields.io/github/license/openbudgetfun/openbudget)](LICENSE)

Multi-currency zero-based envelope budgeting, monthly spending cuts, business bookkeeping, and tax preparation — built 100% natively in **Rust** on **LeptosKit**.

[Website and app](https://openbudget.fun) · [Monthly Spending Cuts](docs/spending-cuts.md) · [MCP & AI Apps](docs/agent-mcp.md) · [Benchmarks](docs/benchmarks.md)

## What it does

- **Envelope budgeting.** Assign income to envelopes month by month, move money between them, set goals, and see what is overspent or underfunded at a glance.
- **Monthly spending cuts ("Saved from spending") + tandem email cross-check.** Set a monthly spending-reduction target anchored to your baseline, spot already-reduced categories, recurring price increases, possible duplicates, overlapping subscriptions, frequent coffee/habit spending, and enjoy-aware envelope trims. OpenBudget **never** connects to your email — connect Claude, ChatGPT, or Gemini over MCP (`cut_spending`) to cross-check merchants and dates against your inbox on your side ([docs/spending-cuts.md](docs/spending-cuts.md)).
- **Every currency, honestly.** Each account keeps its own currency in exact integer minor units. Net worth converts into your base currency with explicit FX rate provenance.
- **All your accounts & fast imports.** Bank, cash, card, loan, and public-address crypto wallets, reconciliation, CSV/YNAB/Xero migration with high-throughput batch inserts.
- **Books for a business.** Separate books for a person, household, sole trade, or company with double-entry journals, chart of accounts, period locks, trial balance, and branded invoicing.
- **Tax preparation.** Rule engines for the UK, US (OBBBA 2025/2026), Germany (§32a EStG), Nigeria (NTA 2025), and universal fallback — with explicit disclaimers and sources.
- **Widgets you describe.** Say what you want to see or do and an AI writes it: charts, lists, sliders, forms and buttons, filled with your own figures. Keep them on dashboards, change them in words, and share them in a gallery. Every change a button asks for waits for your yes ([docs/widgets.md](docs/widgets.md)).
- **Native MCP server (`/mcp`).** Connect Claude, ChatGPT, Gemini, Grok, Claude Code, or Codex via OAuth 2.1 (`leptoskit_idp`) or `obk_` personal access tokens ([docs/agent-mcp.md](docs/agent-mcp.md)).
- **Command line (`openbudget`).** Sign in, connect the AI app you already use with one command, and read or add to your budget from a terminal ([docs/cli.md](docs/cli.md)).

> Tax reports, spending-cut reviews, and the Money guide provide factual guidance, not regulated financial, investment, or tax advice.

## Unified LeptosKit Architecture

OpenBudget runs from a **single native Rust binary** (`openbudget_kit`) with zero external API proxy hops:

- **Database (`openbudget-db` on `leptoskit_db`):** OpenBudget tables + `auth`, `idp`, and `mcp` packs working on PostgreSQL (production) and SQLite (zero-Docker local dev & tests), with chunked multi-row `insert_many_fast`.
- **Wire protocol (`leptoskit_wire` LKW v1 + LZ4):** Columnar Struct-of-Arrays binary serialization with pure-Rust LZ4 compression by default and transparent JSON fallback.
- **Auth & OAuth 2.1 (`leptoskit_auth` + `leptoskit_idp`):** Argon2id passwords, rotating refresh tokens, PKCE S256, dynamic client registration, and Gemini-compatible refresh tokens.
- **In-process MCP & Agent UI (`leptoskit_mcp` + `leptoskit_agent_ui`):** tools, prompts, compile-time embedded knowledge cards, and interactive SVG views served straight from Rust.

## Getting started

The repository root is the LeptosKit project. Install Rust through rustup so
Cargo picks up [the pinned toolchain](rust-toolchain.toml). Use LeptosKit CLI
0.5.2 for web assets, route generation and native builds.

```sh
git clone https://github.com/openbudgetfun/openbudget.git
cd openbudget

# Build the web assets and start the server on localhost:3000.
# A placeholder is enough for local development without document processing.
lk build --platform web
opencodeZenApiKey=placeholder cargo run --locked

# Generate the separate static website in target/site/
cargo run --locked -p openbudget-site
```

The server defaults to a local SQLite database. Set `DATABASE_URL` for
PostgreSQL and `OPENBUDGET_PUBLIC_ORIGIN` for the public origin. Supply the
reader key through the environment for document processing. Set
`OPENBUDGET_API_URL` or `API_URL` at build time to choose the API; the former
wins. Without either, the web app calls the origin that served it, while the
server, native and browser extension builds use
`https://openbudget-ifiok.leptoskit.dev/`.

GitHub can build the web app of a pushed branch instead, for a computer with
x86-64 Ubuntu 24.04 or newer. The branch needs `.github/workflows/web-build.yml`:

```sh
gh workflow run web-build.yml --ref "$(git branch --show-current)"
gh run watch --exit-status "$(gh run list --workflow web-build.yml --commit "$(git rev-parse HEAD)" --limit 1 --json databaseId --jq '.[0].databaseId')"
gh run download --name "web-$(git rev-parse --short=8 HEAD)" --dir "../web-$(git rev-parse --short=8 HEAD)"

# Run it from its folder. The database is made here on the first start.
cd "../web-$(git rev-parse --short=8 HEAD)"
opencodeZenApiKey=placeholder DATABASE_URL=sqlite://app.db LEPTOSKIT_SITE_ADDR=127.0.0.1:3000 ./openbudget_kit
```

The build is kept for three days. Anyone can download it, so it never holds
settings or secrets.

### Google and Apple sign-in

Use one canonical HTTPS origin for the server and web app. Set
`LEPTOSKIT_PUBLIC_ORIGIN` in Cloud or `OPENBUDGET_PUBLIC_ORIGIN` elsewhere.
Build the web client with the same `OPENBUDGET_API_URL` and supply a non-default
`OPENBUDGET_SIGNING_KEY` of at least 32 bytes to the server. Native clients
also require the API origin in the HTTP allowlist in `leptoskit.toml`.

Configure each provider independently at server runtime. For the default origin,
register these exact callbacks, with no trailing slash.

- **Google** uses a Web application OAuth client. Set `GOOGLE_CLIENT_ID` and
  `GOOGLE_CLIENT_SECRET`. Allow GET at
  `https://openbudget-ifiok.leptoskit.dev/auth/callback/google`.
- **Apple** uses a Services ID associated with a Sign in with Apple App ID.
  Register the public domain and allow a form POST at
  `https://openbudget-ifiok.leptoskit.dev/auth/callback/apple`. Set
  `APPLE_SERVICES_ID`, `APPLE_TEAM_ID`, `APPLE_KEY_ID` and `APPLE_PRIVATE_KEY`
  (the complete P-256 `.p8` PEM with real line breaks).

For another origin, replace only the origin in both callbacks. Keep credentials
out of client builds. The server relays the result to the initiating web tab
at `/auth/native/return`, to the Apple system session or Android Auth Tab at
`com.openbudget.app:/auth/native/return`, or to a desktop listener at
`http://127.0.0.1:<port>/auth/native/return`. Android requires a default
browser that supports Auth Tab. For Android debug builds, set
`OPENBUDGET_AUTH_PACKAGE_ID=com.openbudget.app.kitdebug` on a separate backend
to accept `com.openbudget.app.kitdebug:/auth/native/return` in place of the
store app return. Matching emails never link accounts automatically.

## Repository layout

- [Cargo.toml](Cargo.toml), [leptoskit.toml](leptoskit.toml) and [src/main.rs](src/main.rs) define the workspace and its default web, API and MCP server.
- [openbudget_kit_app](openbudget_kit_app/) contains the shared web and native UI. Add screens under [src/routes](openbudget_kit_app/src/routes/). The router generates `routes.rs`.
- [openbudget_kit_backend](openbudget_kit_backend/README.md) implements the API, authentication, MCP, reader and mail services.
- [crates](crates/) contains the domain engines, database, API client, localization, benchmarks and [public website](crates/site/README.md).
- [migrations](migrations/) holds the PostgreSQL registry and schema checkpoints. See the [history rehearsal](docs/native-history.md).
- [integrations](integrations/README.md) contains the MCP plugin bundle.

## Verification

Test the portable app separately so the server's web features stay off during native UI tests.

```sh
cargo test --locked -p openbudget-money -p openbudget_messages -p openbudget-api \
  -p openbudget-core -p openbudget-db -p openbudget_kit_shared -p openbudget_kit_app \
  -p openbudget-agent-views -p openbudget-site -p openbudget-mail
cargo test --locked -p openbudget_kit -p openbudget_kit_backend \
  -p openbudget-reader-client -p openbudget-reader-types -p openbudget-intake
python3 scripts/generate-integrations.py --check
```

See [benchmarks](docs/benchmarks.md) for the release bundle and performance checks.
See [production deployment](docs/production-deploy.md) for the manual, main-only Cloud workflow,
pinned tools, fail-closed prerequisites and explicitly selected secret sync rotation.

## Native builds

The iOS, Android, macOS, Windows and Linux targets each require their own SDK.
The Android Gradle wrapper JAR stays local. Use LeptosKit CLI 0.5.2 to verify
and copy it from a temporary project before building Android.

```sh
wrapper_dir=$(mktemp -d)
lk new "$wrapper_dir/scaffold" --name wrapper
printf '%s  %s\n' '3b8a25775a69158b5ad2b1d17a80a88dc7b40a352a73eb27d06c612a7ce68e98' "$wrapper_dir/scaffold/android/gradle/wrapper/gradle-wrapper.jar" | shasum -a 256 -c - && \
  cp "$wrapper_dir/scaffold/android/gradle/wrapper/gradle-wrapper.jar" android/gradle/wrapper/gradle-wrapper.jar
lk native build android
```

The checksum applies to the CLI revision above. On systems without `shasum`, use `sha256sum -c -` in its place.
