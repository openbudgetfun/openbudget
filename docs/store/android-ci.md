# OpenBudget protected Android release CI

The workflow [`.github/workflows/android-store.yml`](../../.github/workflows/android-store.yml)
builds and verifies two separately signed Android artifacts when the existing
[`release` workflow](../../.github/workflows/release.yml) succeeds on `main`
for an actual stable release commit, with a matching peeled tag and published
GitHub release:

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
  `github.event.workflow_run.head_sha`, never a branch or tag name.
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
    `[app].version`;
  - tag `v<app.version>` existing as a peeled tag (`^{commit}`) that resolves
    exactly to `HEAD`;
  - the GitHub release for that tag being published, non-draft and non-prerelease
    (`draft == false`, `prerelease == false` and a non-empty published
    timestamp) through the read-only GitHub API using `GH_TOKEN`. GitHub API
    errors, malformed responses and mismatched release metadata fail closed
    and refuse to sign.
- Manual dispatch dry-run validates the stable version contract on immutable
  `origin/main` without requiring a release tag, root `Cargo.toml` match check
  or calling the GitHub release API. Before any repository script runs, an
  inline Bash guard verifies the origin fields, ancestry, cleanliness, exact
  `HEAD` and `leptoskit.toml` config, plus the Cargo/tag/release contract on
  automatic signing runs. Each signing job checks out the preflight SHA and
  runs the same immutable origin/tag/SHA guard again before `install-tools.sh`
  or `release.sh`. Only the signed jobs run `install-tools.sh`, before any
  protected secret is exposed, so the pinned `op` dependency required by
  MonoSecret's 1Password provider is installed only for signed builds.
  `release.sh` re-verifies the same source/tag/origin contract.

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
`{}`, each job requests only `contents: read`, and no step enables shell
tracing.

## Artifact verification and staging

Each signing job builds with the pinned CLI invocation
`lk build --app-target android --release --platform android --build-number N`
and stages only its own artifact plus `SHA256SUMS` under
`.leptoskit/android-store-artifacts/`:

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

## Verification

Run the offline checks from the repository root; the test harness uses synthetic
values, fixture Git repositories and mocked `gh` release API proof including
skip, success and fail-closed paths for mocked tools with no network,
downloads, builds, live credentials or checkout writes:

```sh
actionlint -no-color .github/workflows/android-store.yml
bash tests/test_android_store.sh
git diff --check
```
