# OpenBudget Kit

OpenBudget Kit is the unified Rust + LeptosKit web, native, API, and MCP application. All data models, authentication (`leptoskit_auth`), OAuth 2.1 (`leptoskit_idp`), LKW v1 wire transport (`leptoskit_wire`), MCP tools (`leptoskit_mcp`), and database access (`openbudget-db` on `leptoskit_db`) run natively in Rust.

Use the pinned Rust toolchain and LeptosKit CLI. From this directory:

```sh
cargo run --bin openbudget_kit
cargo test --locked -p openbudget-core -p openbudget-db -p openbudget-api -p openbudget_kit_backend -p openbudget_kit_app -p openbudget_kit
```

CI tests the portable and backend Rust crates with their locked dependencies, checks both browser and native guest WebAssembly, and enforces performance, wire-size, and bundle-size budgets via `openbudget-bench`.

The router generates `openbudget_kit_app/src/routes.rs` from `src/routes/`. Add shared screens there. Native builds target iOS, Android, macOS, Windows and Linux; each needs its platform SDK and native preparation. The Android Gradle wrapper JAR is intentionally not committed; follow the verified wrapper setup below before building Android.

`services::configured_api_url` sets the API origin at compile time. `OPENBUDGET_API_URL` overrides `API_URL`, which overrides `https://api.openbudget.app/`. The unified web server reads `DATABASE_URL` (defaulting to `sqlite://openbudget.db`) and `OPENBUDGET_PUBLIC_ORIGIN` at startup. [Backend configuration and API](openbudget_kit_backend/README.md)

To prepare the Android wrapper from a clean checkout, use the pinned CLI to create a temporary scaffold and verify its bundled JAR before copying it. The wrapper scripts and distribution checksum are tracked; the JAR remains local:

```sh
wrapper_dir=$(mktemp -d)
lk new "$wrapper_dir/scaffold" --name wrapper
printf '%s  %s\n' '3b8a25775a69158b5ad2b1d17a80a88dc7b40a352a73eb27d06c612a7ce68e98' "$wrapper_dir/scaffold/android/gradle/wrapper/gradle-wrapper.jar" | shasum -a 256 -c - && \
  cp "$wrapper_dir/scaffold/android/gradle/wrapper/gradle-wrapper.jar" android/gradle/wrapper/gradle-wrapper.jar
lk native build android
```

The checksum applies to the CLI revision above. On systems without `shasum`, use `sha256sum -c -` in its place.
