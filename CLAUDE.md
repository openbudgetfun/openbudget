# OpenBudget — AI Assistant Context

## Project Overview

OpenBudget is a cross-platform envelope budgeting app. The product is the Rust app in `openbudget_kit/`, built with LeptosKit and backed by Serverpod. Write new app work in Rust. The previous Flutter app is frozen in [archived_flutter/](archived_flutter/README.md). Make Flutter bug fixes only when the owner asks.

## Repository Structure

| Package               | Type             | Description                                         |
| --------------------- | ---------------- | --------------------------------------------------- |
| `openbudget_kit/`     | Rust / LeptosKit | OpenBudget app                                      |
| `openbudget_server/`  | Serverpod server | Backend API and business logic                      |
| `openbudget_client/`  | Dart package     | Generated Serverpod client protocol                 |
| `openbudget_core/`    | Dart package     | Shared models, utilities and tax rules              |
| `openbudget_lints/`   | Dart package     | Centralized Dart lint rules                         |
| `openbudget_scripts/` | Dart package     | Repository tooling                                  |
| `openbudget_site/`    | Jaspr site       | Landing and policy pages                            |
| `archived_flutter/`   | Flutter archive  | App, UI, test helpers and generated wiring metadata |

## Dependency Graph

```
openbudget_kit → openbudget_server (via Serverpod protocol)
openbudget_server → openbudget_core
```

## Key Commands

```bash
# Development environment (requires devenv)
devenv up                    # Start Postgres, Redis and Serverpod

# Rust app (from openbudget_kit/, using the pinned LeptosKit CLI)
lk dev --platform web --no-secrets

# Package management
dart pub get                 # Resolve workspace dependencies

# Code quality
melos run analyze             # Run dart analyze across all packages
melos run test               # Flutter and pure Dart tests (server tests need Postgres; run them in openbudget_server)
melos run format             # Format all Dart code
dprint check                 # Check non-Dart formatting (JSON, YAML, MD, TOML)
dprint fmt                   # Fix non-Dart formatting

# Code generation
melos run generate           # Run build_runner in all packages
melos run generate:watch     # Run build_runner in watch mode
melos run serverpod:generate # Run Serverpod code generation

# Server
server:start                 # Start Serverpod dev server (devenv script)

# Releases (monochange)
monochange run change --package openbudget_app --type user_feat --reason "..."  # Create a changeset
monochange check             # Validate changesets and manifests
monochange preview           # Dry-run the next release (also catches mixed-stream changesets)
monochange run notes         # Render the developer and user release notes
```

## Architecture Decisions

- **Code generation**: Commit generated Serverpod, Riverpod and Freezed code (`*.g.dart`, `*.freezed.dart`).
- **Multi-currency**: First-class concern in every data model and UI component.
- **Cloud-first**: All data lives on Serverpod backend. No offline-first layer.
- **Rust app localization**: Add English messages to `openbudget_kit/crates/messages/catalog/app_en.arb`.

## Archived Flutter Maintenance

These conventions apply when maintaining the archived app.

### Hooks-First Composition — No StatefulWidget, No StatelessWidget

The archived Flutter code must follow the widget ban.

- Widgets that need Riverpod: use `HookConsumerWidget`
- Widgets that don't need Riverpod: use `HookWidget`
- All reusable stateful logic MUST be extracted into custom hooks (`use*` functions)
- Use `useTextEditingController`, `useState`, `useEffect`, `useAnimationController`, `useMemoized`, etc.
- CI enforces this through the `avoid_stateful_widgets` rule in `openbudget_lints`: `dart analyze --fatal-infos` fails on any widget that extends `StatelessWidget`, `StatefulWidget`, or their Riverpod stateful variants

### Provider Pattern

All providers MUST use `riverpod_annotation` (`@riverpod`). No manual `StateNotifierProvider` or `ChangeNotifierProvider`. The generated provider name follows the pattern: class `FooNotifier` → `fooProvider`, function `bar` → `barProvider`.

### Freezed Models

All state objects and DTOs MUST use `@freezed`. Use sealed class union types for states (e.g., `AuthState.authenticated`, `AuthState.unauthenticated`, `AuthState.loading`).

### Localization (i18n)

Use `AppLocalizations` for user-visible strings. ARB files live in `archived_flutter/openbudget_app/lib/l10n/`. Generated code outputs to `archived_flutter/openbudget_app/lib/l10n/generated/`.

### Testing Discipline

The project follows a full testing pyramid:

- **Unit tests**: Every provider and utility function. Located in `test/` mirroring `lib/` structure.
- **Widget tests**: Every screen. Located in `test/`, uses `pumpApp` from `openbudget_test_utils` for consistent wrapping.
- **E2E / Integration tests**: Every major feature flow. Located in `integration_test/`, uses Patrol with the page object pattern.

**No feature is considered complete without Patrol E2E tests** covering the primary user flow. All E2E tests MUST use the page object pattern (selectors centralized in `integration_test/common/patrol_helpers.dart`). Test data lives in `integration_test/common/test_data.dart`.

**AI agents MUST test everything they create.** When implementing a feature or fix — whether frontend UI, backend endpoints, providers, or utilities — the agent MUST also write and run the corresponding tests (unit, widget, and/or integration) before considering the work complete. No code should be committed without verifying it passes `melos run test` and `melos run analyze`. Both frontend and backend changes require test coverage.

### Debugging with MCP Tools

When investigating a bug or verifying a feature, **always use the appropriate MCP tool to visually confirm behavior** rather than relying solely on test output.

- **`mobile-mcp`**: Use when debugging visual behavior on iOS Simulator or Android Emulator. Launch the app, take screenshots, tap elements, inspect accessibility snapshots. Preferred for verifying UI rendering, navigation flows, and platform-specific behavior.
- **`dart-mcp`**: Use when debugging the Flutter widget tree, inspecting widget properties, provider state, and render objects at runtime. Preferred for diagnosing layout issues, state mismatches, and widget hierarchy problems.
- **`playwright` (already available)**: Use when debugging Flutter web behavior. Navigate, screenshot, click, inspect DOM.
- **`peekaboo` (already available)**: Use when debugging macOS desktop builds. Screenshot, click, type, interact with the running desktop app.

### Navigation

Use `GoRouter` for all navigation. Routes are defined in `app_router.dart` with `@riverpod`. Route constants live in `route_names.dart`. Auth redirects are handled in the router's `redirect` callback.

## Accounting and Tax Domain Skills

Bookkeeping, invoicing, payroll and tax-return work follows the researched rules in `.claude/skills/` (also linked at `.agents/skills/`), not memory. Load the matching skill before changing that code: `double-entry-ledger`, `xero-migration`, `uk-personal-tax`, `uk-company-tax`, `uk-vat-payroll`, `us-federal-tax`, `nigeria-tax`, `germany-tax`, `fines-and-fees` for parking, speeding, late and overdraft fee notices and their reminders, and `tax-planning-guardrails` for anything the assistant suggests. Each skill lists the figures it could not verify and when to re-check them. The scope and build order are in `docs/accounting-roadmap.md`. The plan for 20 countries and the universal layer is in `docs/tax-jurisdictions.md`, and the assistant (the Money guide) is designed in `docs/money-guide.md`.

## Version Management & Releases

### Changesets and Audience Streams (monochange)

The project uses [monochange](https://github.com/monochange/monochange) for **changeset-only** version management (`monochange.toml`). Conventional commits do **not** trigger version bumps; only `.changeset/*.md` files do. Every workspace package releases together as the `openbudget` group under one version.

Each changeset targets exactly one audience, chosen by its type:

| Stream                        | Types                                                                                              | Lands in                                                                                                                         |
| ----------------------------- | -------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `default` (developers)        | `breaking`, `native`, `feat`, `fix`, `perf`, `refactor`, `security`, `chore`, `ci`, `docs`, `test` | `CHANGELOG.md` and the GitHub release body                                                                                       |
| `user` (people using the app) | `user_feat`, `user_improve`, `user_fix`                                                            | `WHATS_NEW.md` and `archived_flutter/openbudget_app/assets/release_notes/<version>.json` (the archived app's "What's new" sheet) |

- Every PR that changes a package **must** include a changeset; CI enforces it with `monochange check` and `monochange preview`.
- Write user changesets in product language: the outcome someone notices, never the implementation. Keep developer detail in a developer changeset.
- When one change matters to both audiences, write **two** changesets (one per stream). A single file whose types cross streams fails `monochange preview`.
- On push to `main`, `.github/workflows/release.yml` runs `monochange run release-pr`, which opens or refreshes the release PR on `chore/release/*`. Merging it lands a release commit, which the next run tags and publishes with `monochange run publish-release`.
- All packages are `publish_to: none`; nothing is published to pub.dev.

### Archived App Versioning Rules (`openbudget_app`)

- **Major** bump = full app store release (native dependency changes — iOS Podfile, Android Gradle, etc.)
- **Minor/Patch** bump = Shorebird code push (Dart-only changes)
- CI runs a `native-change-check` job on PRs that warns when native files changed, signaling a major bump is needed

### Pinned App Dependencies

`archived_flutter/openbudget_app/pubspec.yaml` must use **exact versions** for all external dependencies (no `^`, `>=`, or `~` ranges). Exceptions: `intl: any` (Flutter SDK peer), path deps, and SDK deps. The analyzer enforces this rule in CI.

## Commit Conventions

### Conventional Commits (Mandatory)

- Format: `<type>: <description>`
- Types: `feat`, `fix`, `chore`, `docs`, `ci`, `test`, `refactor`
- Code/file references wrapped in backticks (e.g., \`openbudget_core\`)
- Emoji optional, encouraged for significant commits
- Generated code changes go in dedicated commits
- All warnings treated as errors in CI

### Feature Branch Workflow

All work MUST go through feature branches and pull requests. No direct commits to `main`. Branch naming: `feat/short-description`, `fix/short-description`, `chore/short-description`.

### No Secrets (Hard Rule)

- `**/config/passwords.yaml` gitignored for Serverpod secrets
- `.env` gitignored for Docker Compose credentials
- CI runs Gitleaks secrets scan on every push and PR
- If a secret is accidentally committed, rotate immediately

### CI Requirements

CI runs `LeptosKit verification`, `analyze` (`dart analyze --fatal-infos` with the widget, palette and pinned-dependency rules), `format` (dprint), `Ban StatefulWidget and StatelessWidget`, `Secrets Detection` (Gitleaks), `lint` (including Swift, workflow docs, localization and generated assets), `test`, `changesets`, `server-test`, `integration-test`, `Release config guard`, and `Detect native dependency changes`. The `main` ruleset requires `analyze`, `test`, `format`, `integration-test`, the widget ban and `Secrets Detection` by name.

### Database Migrations (Minimize)

- Each PR/feature MUST produce at most **one** Serverpod migration.
- If you modify multiple models in the same PR, run `serverpod create-migration` once after all model changes are complete.
- Never create incremental migrations for iterative tweaks within the same branch — squash into a single migration before opening the PR.
- Migration files (`openbudget_server/migrations/`) are committed alongside the code they support.

## Product Principles

- **Envelope budgeting is zero-sum.** Every unit of income is assigned to a category, and money can move between categories at any time.
- **Multi-currency is native.** Every model, calculation, and screen carries a currency. Conversions show their rate source and staleness and never silently round away value.
- **Cloud-first.** All persistent data lives on the Serverpod backend; the API contract is the single source of truth.
- **AI advice is guidance, not regulated advice.** Surface actionable insights in context and include an appropriate disclaimer.
- **Packages form a DAG.** Shared code lives in workspace packages that never depend on app code.

## Tech Stack

- **Rust** and **LeptosKit** — product app
- **Serverpod** 4.1 — backend with PostgreSQL
- **Flutter**, **Riverpod**, **Flutter Hooks**, **Freezed**, **GoRouter**, **Shorebird** and **Patrol** — archived app
- **Devenv** — reproducible dev environment
- **Melos** 7.x — monorepo tooling (config in root `pubspec.yaml`, no `melos.yaml`)
- **dprint** — non-Dart formatting
- **monochange** — changeset-based versioning with developer and user release-note streams
