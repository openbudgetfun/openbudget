# OpenBudget Kit

This is the early shared LeptosKit client. It currently renders an entry screen; sign-in, budgets and Serverpod transport have not been ported. The Flutter app and Serverpod remain the working product.

Use the LeptosKit CLI built from revision `079db770dcbb47974e5db910e32aa2af74b312bb`, matching the Cargo dependencies. From this directory:

```sh
lk targets
lk build --platform web
lk dev --platform web --no-secrets
cargo test -p openbudget_kit_app
```

The router regenerates `openbudget_kit_app/src/routes.rs` from `src/routes/`. Add shared screens there. Native builds target iOS, Android, macOS, Windows and Linux; each needs its platform SDK and native preparation. The Android Gradle wrapper JAR is intentionally not committed; copy it from the pinned CLI source or supply the standard wrapper locally before building Android. Debug APKs use `com.openbudget.app.kitdebug` so they can be installed alongside the existing app; release builds retain `com.openbudget.app`.

`services::configured_serverpod_api_url` is the transport configuration boundary. At compile time `OPENBUDGET_API_URL` overrides `API_URL`, which overrides `https://api.openbudget.app/`, matching Flutter's URL precedence. Set `API_URL=https://api-staging.openbudget.app` for staging. This is configuration only: there is no Serverpod client, authentication, or request implementation yet. Do not put credentials in these build-time values.
