# OpenBudget Kit

OpenBudget Kit is the shared LeptosKit app. The Dart Serverpod API remains the system of record for budgets.

Use the LeptosKit CLI built from revision `447e9b5f4d4e8ad0894d8529ad53c49a58e77e5b`, matching the Cargo dependencies. From this directory:

```sh
lk targets
lk build --platform web
lk dev --platform web
cargo test -p openbudget_kit_app
```

CI tests the portable Rust crates with their locked dependencies and checks the
shared app for both browser and native guest WebAssembly. Platform shell builds
still require their respective SDKs.

The router regenerates `openbudget_kit_app/src/routes.rs` from `src/routes/`. Add shared screens there. Native builds target iOS, Android, macOS, Windows and Linux; each needs its platform SDK and native preparation. The Android Gradle wrapper JAR is intentionally not committed; follow the verified wrapper setup below before building Android. Debug APKs use `com.openbudget.app.kitdebug` so they can be installed alongside the existing app; release builds retain `com.openbudget.app`.

`services::configured_serverpod_api_url` sets the client's Serverpod origin at compile time. `OPENBUDGET_API_URL` overrides `API_URL`, which overrides `https://api.openbudget.app/`. The web process reads `OPENBUDGET_API_URL` at startup for the reader's Serverpod authorization calls and defaults to production. Set it consistently for staging builds and deployments. Monosecret injects `opencodeZenApiKey` into the web process. [Reader configuration and API](openbudget_kit_backend/README.md)

To prepare the Android wrapper from a clean checkout, use the pinned CLI to create a temporary scaffold and verify its bundled JAR before copying it. The wrapper scripts and distribution checksum are tracked; the JAR remains local:

```sh
wrapper_dir=$(mktemp -d)
lk new "$wrapper_dir/scaffold" --name wrapper
printf '%s  %s\n' '3b8a25775a69158b5ad2b1d17a80a88dc7b40a352a73eb27d06c612a7ce68e98' "$wrapper_dir/scaffold/android/gradle/wrapper/gradle-wrapper.jar" | shasum -a 256 -c - && \
  cp "$wrapper_dir/scaffold/android/gradle/wrapper/gradle-wrapper.jar" android/gradle/wrapper/gradle-wrapper.jar
lk native build android
```

The checksum applies to the CLI revision above. On systems without `shasum`, use `sha256sum -c -` in its place.
