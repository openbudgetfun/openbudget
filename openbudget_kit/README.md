# Rust workspace

Run commands here with rustup (see rust-toolchain.toml), the **0.5.0** LeptosKit CLI, esbuild 0.28.2 and Binaryen 132 (wasm-opt). The [CI workflow](../.github/workflows/ci.yml) pins the Linux CLI download and checks its digest. The GNU release needs a recent libc. The musl binary works on older Linux distributions.

Use a disposable loopback PostgreSQL instance with a synthetic role, database creation rights and an empty postgres database. Limit access to your user and destroy the instance after testing. Use a mail catcher bound to loopback with delivery disabled. The following example assumes those services on ports 56493 and 52133.

```sh
export SYNTHETIC_DATABASE_URL='postgres://synthetic@127.0.0.1:56493/postgres?sslmode=disable'
lk db check
cargo test --locked -p openbudget_kit
cargo test --locked -p openbudget_kit_backend -p openbudget_kit_app -p openbudget-api-client -p openbudget-money -p openbudget-intake -p openbudget_messages -p openbudget-reader-client -p openbudget-reader-types -p openbudget-scan -p openbudget_kit_db -p openbudget_kit_shared -p openbudget-agent-views
cargo test --locked --test reader_worker -- --ignored
cargo check --locked -p openbudget_kit_app --features native --target wasm32-unknown-unknown
lk build --platform web --release
export OPENBUDGET_TEST_BINARY="$PWD/target/release/openbudget_kit"
cargo test --locked -p openbudget_kit_backend --test cutover -- --ignored --nocapture
export OPENBUDGET_TEST_READER_WORKER="$OPENBUDGET_TEST_BINARY"
cargo test --locked -p openbudget_kit_backend --lib -- --ignored
# Test tools only, in a virtual environment outside the checkout
python -m pip install 'psycopg[binary]>=3.2,<4' aiosmtpd==1.4.6
python recovery/rehearse.py --port 56493
python recovery/rehearse.py --port 56493 --release
```

Keep the web host tests in their own Cargo invocation. The host enables SSR on the shared app crate. Its default UI suite expects the client renderer.

For the browser check, use the same disposable database and a local Chromium installation. Run from a virtual environment outside the project tree. The script launches the release and an in-memory mail catcher on loopback. It uses a synthetic user and blocks requests to other origins. It verifies signup, creation of a budget and travel goal, a pasted CSV, register and sidebar balances across refresh, a dated forecast and private draft reload, the local Guide and logout. These are optional test dependencies.

```sh
python -m pip install playwright==1.62.0 aiosmtpd==1.4.6
python recovery/browser.py
# Also install the rehearsal dependencies above. This uses separate fresh databases.
python recovery/history_browser.py --port 56493
```

The history browser test signs in to a restored synthetic book, opens an overdue invoice, checks VAT, payments and the delivery log, and requests an original from Documents. It then signs in as the second user, switches books and checks a restored JPY split, transfer and balance through a reload. In Historical assets, open Saved portfolio and check the archived $14.35 wallet, its visible holdings and the absence of live controls after reload. The release rehearsal checks the downloaded bytes, revoked access, both users’ permissions, account valuations, historical FX, foreign transfers, wallet transaction history, private usage and a cold restore after writes. See [supported rows and operator decisions](../docs/cutover.md#records-that-need-special-handling) and [remaining recovery decisions](../docs/recovery-decisions.md) before interpreting these results. Run from a checkout that includes the decision table.

To open the release locally, start a mail catcher first, then use a new development-only key. Retain that key securely for the lifetime of this disposable database.

```sh
export DATABASE_URL="$SYNTHETIC_DATABASE_URL"
export AUTH_ENCRYPTION_KEYS="local:$(python3 -c 'import secrets; print(secrets.token_urlsafe(32))')"
export OPENBUDGET_SMTP_URL=smtp://127.0.0.1:52133
export LEPTOS_SITE_ADDR=127.0.0.1:3138
export LEPTOS_SITE_ROOT="$PWD/dist"
export OPENBUDGET_API_URL="http://$LEPTOS_SITE_ADDR"
export OPENBUDGET_MCP_PUBLIC_URL="$OPENBUDGET_API_URL/mcp"
"$OPENBUDGET_TEST_BINARY"
```

Open http://127.0.0.1:3138/register and use an example.com address. Read the verification code locally. Create a budget, sign out, sign in and reopen it. Use synthetic money only. Avoid external integrations. The non-interactive cutover test starts its own isolated mail sink and server.

See the [owner runbook](../docs/cutover.md) before considering any remote environment.
