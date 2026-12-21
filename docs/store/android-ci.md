# OpenBudget protected Android release CI

The workflow [`.github/workflows/android-store.yml`](../../.github/workflows/android-store.yml)
builds and verifies two separately signed Android artifacts when the existing
[`release` workflow](../../.github/workflows/release.yml) succeeds on `main`
for an actual stable release commit, with a matching peeled tag, published
GitHub release, synchronized version sources and a checked-in build counter:

- a Google Play upload AAB signed with the protected Play key;
- a Solana dApp Store APK signed with a different protected Solana key.

The `release` workflow runs on every push to `main`, so its `workflow_run`
event reaches this workflow for every completed release run. Job gates
skip cleanly when that run is unsuccessful or unrelated, and normal successful
`main` pushes without a matching tag skip signing cleanly without failing the
workflow. The workflow never calls the Google Play or Solana dApp Store APIs,
never uploads a store draft, never submits for review and never
performs a public rollout. Verified signed artifacts are uploaded only as
short-lived GitHub Actions artifacts for an operator to handle manually. The
implementation lives in [`tools/store/android/`](../../tools/store/android):

| File               | Purpose                                                                                                                                                                                                             |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `release.sh`       | Source/tag/origin verification, public dry-run, isolated key material, pinned `lk` build, AAB/APK verification, checksums and cleanup.                                                                              |
| `install-tools.sh` | Verifies/installs pinned LeptosKit `0.5.1`, MonoSecret `0.5.4`, 1Password CLI `2.43.0` (`op` and `op.sig`), Binaryen `132`, bundletool `1.18.3`, Android SDK packages and the checksum-verified Gradle wrapper JAR. |
| `monosecret.toml`  | Standalone `play_aab` and `solana_apk` profiles pointing at separate 1Password items and keys.                                                                                                                      |

All helpers are concise Bash using standard Android SDK/JDK tools (`aapt2`,
`apksigner`, `jarsigner`, `keytool`), checksum-pinned bundletool and the
pinned 1Password CLI required by MonoSecret's 1Password provider. The offline
harness is [`tests/test_android_store.sh`](../../tests/test_android_store.sh).

## Triggers and source verification before repository scripts

- **Automatic signing** runs only on `workflow_run` for the `release` workflow
  completing with `conclusion == 'success'`, `event == 'push'`,
  `head_branch == 'main'` and
  `head_repository.full_name == 'openbudgetfun/openbudget'` from
  `openbudgetfun/openbudget` on `refs/heads/main`, as enforced by job `if:`
  gates. Unsuccessful or unrelated `workflow_run` events skip safely without
  running preflight or signing jobs. The checkout uses the exact triggering
  `github.event.workflow_run.head_sha`, never a branch or tag name. The
  `release` workflow tags and publishes with `GITHUB_TOKEN`, which starts no
  workflows from its token-made tag/release events; this guarded `workflow_run`
  on main at the exact SHA is the single automatic signing path, and the
  workflow has no `push`/`release` trigger, so a published release cannot
  trigger duplicate signing.
- **Manual dispatch** (`workflow_dispatch`) starts on `refs/heads/main` only. Its `dry_run` boolean
  must be `true` (the default); `false` or a non-main ref is rejected. Manual
  dispatch is a public, unsigned, credential-free contract validation only. It
  has no protected environment, no secrets, no MonoSecret step, no `op`
  installation, no build and no signing job.
- Normal successful `main` pushes without a matching release tag skip cleanly:
  preflight outputs `signing=false` and the signing jobs are skipped without
  failing the workflow. For automatic signing, preflight requires all of the
  following before a signing job can run:
  - the origin fields, `refs/remotes/origin/main` ancestry and checkout
    cleanliness, with exact `HEAD` equal to the triggering `head_sha`;
  - stable `X.Y.Z` `leptoskit.toml` `[app].version`,
    `[native].package_id = "com.openbudget.app"` and Android target platform;
  - root `Cargo.toml` `[package].version` matching `leptoskit.toml`
    `[app].version`, and the root `openbudget_kit` entry in `Cargo.lock`
    matching that same version;
  - `build.json` containing a single positive integer `build` (a decimal
    `versionCode` within Android's maximum) consumed from the checked-in
    commit instead of the CI run number;
  - tag `v<app.version>` existing as a peeled tag (`^{commit}`) that resolves
    exactly to `HEAD`;
  - the GitHub release for that tag being published, non-draft and non-prerelease
    (`draft == false`, `prerelease == false` and a non-empty published
    timestamp) through the read-only GitHub API using `GH_TOKEN`. GitHub API
    errors, malformed responses and mismatched release metadata fail closed
    and refuse to sign.
- Manual dispatch dry-run validates the stable version contract and
  `Cargo.toml`/`Cargo.lock`/`leptoskit.toml`/`build.json` agreement on immutable
  `origin/main` without requiring a release tag or calling the GitHub release
  API. An inline Bash guard first verifies the origin fields, ancestry,
  cleanliness, exact `HEAD` and event scope. Only then does
  `scripts/check-release-version.sh` parse and verify the checked-in version,
  lockfile and build counter, using `jq -es` for strict single-document
  `build.json` validation; automatic signing runs continue with the inline
  Cargo/tag/release contract. Each signing job checks out the preflight SHA and
  re-runs the immutable origin/tag/SHA guards before invoking the same checker
  with expected version/build values and before `install-tools.sh` or
  `release.sh` and any protected secret. Only the signed jobs run
  `install-tools.sh`, before any protected secret is exposed, so the pinned `op`
  dependency required by MonoSecret's 1Password provider is installed only for
  signed builds. `release.sh` re-verifies the same source/tag/origin contract
  and reuses the checker.

## Separate protected profiles and keys

Signing jobs use two distinct protected GitHub Environments, each with its own
secret `OP_SERVICE_ACCOUNT_TOKEN` (use a service account scoped to the matching
1Password item) and required reviewers/deployment branches restricted to
`main`:

| Environment          | MonoSecret profile | 1Password item in `openbudget` | Allowed fields                                                      |
| -------------------- | ------------------ | ------------------------------ | ------------------------------------------------------------------- |
| `android-play-aab`   | `play_aab`         | `android-play-aab`             | `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD` |
| `android-solana-apk` | `solana_apk`       | `android-solana-apk`           | `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD` |

The profiles are standalone (`inherit = false`) and never inherit the root
local, deployment or runtime declarations. Their references target
`op://openbudget/android-play-aab/KEYSTORE_BASE64` and the other Play fields
for `play_aab`, and `op://openbudget/android-solana-apk/KEYSTORE_BASE64` and
the other Solana fields for `solana_apk`. Store each item's fields with
base64 keystore material, keystore password, upload key alias and key password.
Use different keys: the Play key signs only the AAB; the Solana key signs only
the APK. Never put key material, passwords, aliases or tokens in Git, workflow
artifacts, logs or chat.

The Play job resolves only `PLAY_KEYSTORE_BASE64`,
`PLAY_KEYSTORE_PASSWORD`, `PLAY_KEY_ALIAS` and `PLAY_KEY_PASSWORD`; the Solana
job resolves only `SOLANA_KEYSTORE_BASE64`, `SOLANA_KEYSTORE_PASSWORD`,
`SOLANA_KEY_ALIAS` and `SOLANA_KEY_PASSWORD`. `release.sh` rejects any
cross-profile variables, rejects the debug alias, decodes the selected keystore
into a private mode-700 directory outside the repository as mode-600
`upload.jks`, checks the alias is a single `PrivateKeyEntry` with one SHA-256
certificate fingerprint, and passes only the mapped `LEPTOSKIT_ANDROID_*`
variables to `lk` for that one child. Base64 material, the 1Password token and
the other profile's variables are removed before the build child starts.
Traps remove the private signing workspace on success, failure and signals, and
remove the staging directory on failure.

## Pinned toolchain and checksums

`install-tools.sh` verifies and installs:

- LeptosKit `0.5.1` SHA-256
  `436c4c0e5c511fc51cf9bb742703c5672de77754ed1ab204b417b64f3664d36f`;
- MonoSecret `0.5.4` SHA-256
  `f7e74c520b04e198f7dd93334beefe8f3e061e346831b0e344469bd58bb7f1e7`;
- 1Password CLI `2.43.0` `op_linux_amd64_v2.43.0.zip` SHA-256
  `bf8618bc435d44f024459f31c7e6c55f7497dcc4f05caf0168c59edd1facc751`,
  checksum-verified before extracting only the exact `op` and `op.sig`
  members, publishing both, and requiring `op --version` to report `2.43.0`;
- Binaryen `132` `wasm-opt` SHA-256
  `195ddc94f9bc89f45abdabb0b9eea86023d727ba90eac8b35b80f2544fc30572`
  (`x86_64`) or
  `c58562417836c5d0493d89bdefc434933bdc097db641b483df86bcfa557a107f`
  (`aarch64`), minimum release `110`;
- bundletool `1.18.3` `bundletool-all-1.18.3.jar` SHA-256
  `a099cfa1543f55593bc2ed16a70a7c67fe54b1747bb7301f37fdfd6d91028e29`,
  published on `PATH` as `bundletool` with the `1.18.3` version check;
- Gradle wrapper JAR SHA-256
  `3b8a25775a69158b5ad2b1d17a80a88dc7b40a352a73eb27d06c612a7ce68e98`
  (existing file verified, or scaffolded by pinned `lk` and verified);
- Android SDK `platforms;android-36`, `build-tools;36.0.0`,
  `ndk;27.1.12297006`, `cmake;3.31.11`, Java 17+, `keytool`, `jarsigner` and
  Rust `1.98.0` targets `wasm32-unknown-unknown` and
  `aarch64-linux-android`.

All workflow actions are pinned to full commit SHAs, checkout uses
`persist-credentials: false` and `fetch-depth: 0`, top-level permissions are
`{}` and each job requests `contents: read`. Preflight also needs
`pull-requests: read` and `actions: read` for [release authentication and retries](release-gate.md).
Only the Play AAB environment can opt into the Google Play planner.
Solana APK signing remains independent. No step enables shell tracing.

## Artifact verification and staging

Each signing job builds with the pinned CLI invocation
`lk build --app-target android --release --platform android --build-number N`
where `N` is the checked-in `build.json` build emitted by preflight and
re-verified before secrets, and stages only its own artifact plus `SHA256SUMS`
under `.leptoskit/android-store-artifacts/`:

- **Play AAB** (`build-play-aab`): stages only
  `openbudget-<version>-build-<build_number>-release.aab`. Verifies with
  checksum-pinned `bundletool validate --bundle=<aab>` and
  `bundletool dump manifest --bundle=<aab> --module=base` that the manifest
  has exactly one package `com.openbudget.app`, `android:versionCode` equal to
  the build number and `android:versionName` equal to `[app].version`; then
  `jarsigner -verify` must report `jar verified.` without unsigned/signer
  errors, and `keytool -printcert -jarfile` must report exactly one `Signer #1`
  SHA-256 certificate matching the selected Play keystore fingerprint.
- **Solana APK** (`build-solana-apk`): stages only
  `openbudget-<version>-build-<build_number>-release.apk`. Verifies with
  `aapt2 dump badging` that there is exactly one package line with the same
  package, versionCode and versionName; then `apksigner verify --verbose
  --print-certs --min-sdk-version 26` must report `Verifies`, one signer and a
  SHA-256 certificate matching the selected Solana keystore fingerprint.

`SHA256SUMS` contains the single artifact line, is checked with
`sha256sum --check --strict --status`, and the staging directory must contain
exactly the artifact and `SHA256SUMS`. The upload step uses pinned
`actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02` (v4.6.2)
with `if-no-files-found: error`, `retention-days: 7`, `overwrite: false`,
`compression-level: 0` and `include-hidden-files: true`. No keystore, log,
password, token, unrelated build output or store submission is uploaded.

## Version synchronization and build counter

- Root `Cargo.toml` `[package].version`, the root `openbudget_kit` entry in
  `Cargo.lock`, and `leptoskit.toml` `[app].version` are the synchronized
  product version sources. The existing monochange product owner
  (`[package.openbudget_kit]`) uses a `versioned_files` format entry for
  `leptoskit.toml` with `fields = ["app.version"]`; releases stamp all three
  together without member crate churn.
- `[package.openbudget_kit.values.build]` declares `build.json` field `build`
  with `on_release = "increment"` and `reset = "never"`. Each release increments
  the checked-in counter once, monotonically across versions; workflows and
  `release.sh` read `build.json` through `scripts/check-release-version.sh` and
  reject any mismatch with their expected build/version sources. CI runs that
  same checker to fail drift across `Cargo.toml`, `Cargo.lock`, `leptoskit.toml`
  and `build.json`; it uses `jq -es` for strict single-document validation of a
  positive integer build no greater than `2100000000`, without whitespace-collapsing
  JSON parsing or normalized exact monochange configuration checks.
- **Apple 1.0 exception and configuration baseline:** OpenBudget iOS and macOS
  1.0 build 1 are already uploaded to Apple, so this configuration PR keeps
  root `Cargo.toml`, `Cargo.lock`, `leptoskit.toml` and the template plists
  (`ios/Info.plist` and `macos/Info.plist`) at their HEAD `0.1.0` baseline while
  seeding `build.json` to build 1 as that consumed Apple build. Do not reuse
  build 1 for a new upload. The explicit version changeset
  (`.changeset/release-1-0-0.md`, `openbudget: { version: "1.0.0" }`) makes
  `monochange prepare` stamp `1.0.0` into the manifests and increment
  `build.json` to build 2; a following synthetic patch yields `1.0.1` build 3.
- **Play history check:** before the first Play upload under this counter (and
  after any manual correction), inspect the Google Play Console release history
  for every track and confirm the checked-in `build.json` value is higher than
  every existing `versionCode` for `com.openbudget.app`. If Play history
  contains a `versionCode` at or above the checked-in value (for example from
  earlier manual or CI run-number uploads), manually raise `build.json` above
  the highest historical `versionCode` in a commit and let CI check it; never
  reuse or lower a Play version code.
- **Manual resubmission increment:** if a store rejects a build and a manual
  resubmission is needed without waiting for a new versioned release, commit
  the next unused positive integer to `build.json` (for example `2` -> `3`),
  verify with `scripts/check-release-version.sh`, and rebuild with that
  checked-in value. Because `reset = "never"`, later releases continue above
  the manual increment.
- **Mac stamping:** the shared counter also feeds macOS distribution: the macOS
  publish flow's `--build-number <checked-in build>` option stamps
  `CFBundleShortVersionString` from `[app].version` and `CFBundleVersion` from
  `build.json` on the signed/notarized copy. Always pass the checked-in value,
  never a CI run number; the checked-in `macos/Info.plist` template keeps the
  `0.1.0` build 1 baseline until release stamping.

## Verification

Run the offline checks from the repository root; the test harness uses synthetic
values, fixture Git repositories and mocked `gh` release API proof including
skip, success and fail-closed paths for mocked tools with no network,
downloads, builds, live credentials or checkout writes:

```sh
actionlint -no-color .github/workflows/android-store.yml
bash tests/test_android_store.sh
bash tests/test_release_versioning.sh
bash scripts/check-release-version.sh
git diff --check
```
