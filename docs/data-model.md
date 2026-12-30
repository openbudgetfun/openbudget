# OpenBudget Data Model (`leptoskit_db`)

OpenBudget persists all domain, authentication, OAuth 2.1, MCP, and binary blob
data natively through [`openbudget-db`](../crates/openbudget-db/src/lib.rs),
built 100% on `leptoskit_db`.

The same schema compiles and runs identically against:

- **PostgreSQL** in production and local Docker/devenv setups
- **SQLite (`sqlite::memory:` / file)** for zero-Docker unit tests, integration tests, and benchmarks

## 1. Schema Packs

`openbudget-db` registers three LeptosKit schema packs via
`leptoskit_db::packs!(leptoskit_auth, leptoskit_idp, leptoskit_mcp)`:

1. **`leptoskit_auth`** — accounts, Argon2id password credentials, 256-bit opaque
   session tokens, rotating refresh tokens, device sessions, and audit rows.
2. **`leptoskit_idp`** — OAuth 2.1 dynamic client registration, client metadata
   documents, authorization requests/codes, PKCE challenges, consent grants,
   access tokens, and refresh token families for MCP clients (Claude, ChatGPT,
   Gemini, Cursor).
3. **`leptoskit_mcp`** — native MCP personal access token (PAT) and server state.

## 2. OpenBudget Domain Tables

All tables use time-ordered UUIDv7 typed primary keys (`leptoskit_db::Id<T>`),
integer minor-unit amounts (`i64`, never floating point), explicit ISO 4217
currency codes, and UTC `Timestamp` columns.

### Budgeting & Spending Cuts (`crates/openbudget-db/src/budgeting.rs`)

- `user_settings`, `entity`, `entity_member`
- `institution`, `plaid_connection`, `monzo_connection` (a person's own Monzo developer client and its tokens, sealed), `simplefin_connection` (banks reached with a pasted setup token, and the address they are read at, sealed), `account`, `account_valuation`
- `bank_feed` (a bank account seen through a connection, and the account it updates) and `bank_entry` (each transaction as the bank last reported it, and the register row it became)
- `category`, `envelope`, `envelope_goal`, `monthly_allocation`
- `budget_template`, `budget_template_line`
- `payee`, `transaction_rule`, `recurring_transaction`
- `transaction`, `transaction_line`, `transfer`, `fx_rate_cache`
- **`spending_cut_target`** — entity monthly expenditure-reduction goal
  (`monthly_target_minor`, `currency_code`, `baseline_monthly_spend_minor`,
  `baseline_window_days`, `baseline_set_at`, `note`) powering OpenBudget's
  "Saved from spending" progress and tandem MCP + email reviews.

### Notifications (`crates/openbudget-db/src/notifications.rs`)

- `notification` (what each person was told: a topic, the budget, the id of the
  bill, notice, envelope, connection, invitation or member it is about, and a
  key made of ids and dates, unique for each person so nothing is told twice).
  It holds no words, amounts or names. `read_at` is when they read it: the app's
  inbox is this table. Each read checks what the person may see now, so someone
  removed from a budget finds none of its rows. Rows go with their budget, and
  after 90 days
- `notification_choice` (a person's switch for one kind of notification, once
  they have set it. They are per person, not per budget)
- `over_budget_look` (which of a budget's envelopes were over when the server
  last looked, so going over can be told from being over)

### Planning, Fines & Tax (`crates/openbudget-db/src/planning.rs`)

- `life_goal`, `life_preference` ("Do you enjoy this?" signals for spending cuts),
  `imagined_scenario`
- `notice` (UK parking PCNs, private parking charges, speeding notices, late fees
  with conservative deadline schedules and savings tracking)
- `tax_country` (where a budget pays tax, one row for each stay in a country's
  tax system: the country, `resident` or `liable` once the person has said
  which, and optional first and last days). The main one is the budget's own
  `country_code`. Until someone has said, `entity.tax_country_known` is false
  and there are no rows: read `Entity::tax_country()`, never `country_code`,
  for anything that names a country's tax
- `tax_profile` (a budget's tax answers for one country, unique by budget and
  country code)

### Double-Entry Ledger, Invoicing & Storage (`crates/openbudget-db/src/ledger.rs`)

- `ledger_account`, `journal`, `journal_line`, `ledger_period_lock`
- `contact`, `invoice_profile`, `invoice`, `invoice_line`, `invoice_payment`,
  `invoice_delivery`
- `receipt_attachment`, `document_link`
- `data_import`, `data_import_blob`, `data_import_link`
- `object_blob` (native signed capability storage served at `/api/storage/v1/blob`)

### Money Guide & MCP (`crates/openbudget-db/src/agent.rs`)

- `agent_access_token` (`obk_` personal access tokens with 60s debounced `last_used_at`)
- `agent_conversation`, `agent_message`, `agent_proposal` (including
  `setSpendingCutTarget`)
- `agent_provider_settings`, `agent_usage_record`, `agent_usage_reservation`
- `widget` (a widget someone keeps: its document, queries and settings, never a figure), `widget_revision` (how it was before each change), `dashboard` (which widgets are on a page, and how wide) and `widget_edit` (a change a widget's button asked for, applied at most once)
- `gallery_listing` (a widget or dashboard shared with everyone), `gallery_report` and `gallery_block` (whose shared widgets someone hides)
- `agent_view` (saved `leptoskit_agent_ui` interactive views served at `/views/:id`)

### Billing & Multichain Wallets (`crates/openbudget-db/src/billing_wallets.rs`)

- `subscription`, `webhook_event`
- `wallet`, `wallet_holding`, `wallet_transaction`, `wallet_network_state`, `asset_price`

## 3. High-Throughput Persistence & Migrations

- **Idempotent schema setup:** `openbudget_db::ensure_schema(&db)` diffs from an
  empty schema using `leptoskit_db_schema`, applies idempotent `CREATE TABLE/INDEX/TRIGGER IF NOT EXISTS`
  DDL for both Postgres and SQLite, and tunes SQLite analytical PRAGMAs
  (`foreign_keys = ON`, `temp_store = MEMORY`, `cache_size = -16000`).
- **Chunked multi-row batch inserts:** `openbudget_db::insert_many_fast(&db, rows)`
  batches inserts into dialect-safe chunks (900 bind params on SQLite, 60,000 on
  Postgres) for ~10x–30x faster CSV/Xero/YNAB imports, starter chart-of-accounts
  seeding, and multi-line journal/invoice writes.
- **Concurrent reads:** Backend endpoints (`budget/getMonth`, `spendingCut/review`,
  `ledger/trialBalance`) fan out independent indexed queries concurrently via
  `tokio::try_join!`.
