# OpenBudget protected Android release CI

Follow the [store media checklist](media.md) for Nest icons, listing artwork and fresh native screenshots from the reviewed release.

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
workflow. By default, signing ends with short-lived GitHub Actions artifacts
for manual handling. [Private review delivery](#private-review-delivery)
is inactive for both stores until the owner provisions and approves it. The
implementation lives in [`tools/store/android/`](../../tools/store/android):

| File               | Purpose                                                                                                                                                                                                             |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `release.sh`       | Source/tag/origin verification, public dry-run, isolated key material, pinned `lk` build, AAB/APK verification, checksums and cleanup.                                                                              |
| `install-tools.sh` | Verifies/installs pinned LeptosKit `0.5.1`, MonoSecret `0.5.4`, 1Password CLI `2.43.0` (`op` and `op.sig`), Binaryen `132`, bundletool `1.18.3`, Android SDK packages and the checksum-verified Gradle wrapper JAR. |
| `monosecret.toml`  | Separate signing and review profiles for each store.                                                                                                                                                                |
| `review.sh`        | Private capture, verification, automatic submission and recovery.                                                                                                                                                   |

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
  dependency required by MonoSecret's 1Password provider is installed for
  hosted signed builds. Both private runner images must already have it. `release.sh` re-verifies the same source/tag/origin contract
  and reuses the checker.

## Separate protected profiles and keys

Signing jobs use two distinct protected GitHub Environments, each with its own
secret `OP_SERVICE_ACCOUNT_TOKEN` (use a service account scoped to the matching
1Password item). Restrict deployment branches to `main` and require owner
approval as described below.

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
Review jobs also reauthenticate with these read permissions. Default Play signing
can opt into the Google Play planner. Private delivery always requires the plan
for its own store. No step enables shell tracing.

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
exactly the artifact and `SHA256SUMS`. The default signing-only upload uses pinned
`actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02` (v4.6.2)
with `if-no-files-found: error`, `retention-days: 7`, `overwrite: false`,
`compression-level: 0` and `include-hidden-files: true`. No keystore, log,
password, token, unrelated build output or store submission is uploaded.

## First Play release — Closed testing only

Google Play cannot [hold the first release with managed publishing](https://support.google.com/googleplay/android-developer/answer/9859654?hl=en).
The build can reach the selected audience automatically after approval.
**Do not create a production release or promote this build to a public track.**

1. Keep the repository variable `ANDROID_PLAY_REVIEW_ENABLED` unset or
   `false`. Do not approve the `android-play-review` environment. Use the
   signing-only path for the verified release on `main`. The `build-play-aab`
   job signs and verifies the bundle in the protected `android-play-aab`
   environment. Manual dispatch is a dry run.
2. Download the AAB and `SHA256SUMS` from that exact run. Verify the checksum,
   manifest and upload certificate [as above](#artifact-verification-and-staging).
   In Play Console, confirm the existing app is `com.openbudget.app` and the
   signed `versionCode` matches `build.json`, is unused and exceeds every
   code across all tracks. Stop on any mismatch.
3. In Play Console, select [Closed testing](https://support.google.com/googleplay/android-developer/answer/9845334?hl=en)
   and restrict access to the limited tester list approved by the owner.
   If the track is unavailable or you cannot confirm the track and audience,
   **stop**. There is no fallback. Upload only the verified AAB to that track.
4. Check **Publishing overview** before sending for review. Confirm only the
   intended closed test and its required listing changes are pending, with
   no production or unrelated changes. Otherwise stop. Send for review and
   check **Publishing overview** again. Check tester availability separately
   after approval. Access for approved testers is not a public release.

## Private review delivery

**Inactive until owner activation.** Leave repository variables
`ANDROID_PLAY_REVIEW_ENABLED` and `ANDROID_SOLANA_REVIEW_ENABLED` unset or false.
Each switch applies only to its store on a successful automatic release.
Never turn one on midway through a release. Manual dispatch remains a dry run.

### Provision once per store

1. Restrict dedicated ephemeral Linux runners to this workflow on protected
   main. Only the signing group may advertise `openbudget-android-play-custody`
   or `openbudget-android-solana-custody` for its store. The corresponding review
   group is `openbudget-android-play-review` or `openbudget-android-solana-review`
   with the `Linux` label. Deny PRs and other workflows access. Destroy runners
   and workspaces after each job. Use trusted images with Bash, Git, gh, jq,
   GNU coreutils, pinned MonoSecret and op, JDK jarsigner and keytool, bundletool,
   Android SDK build tools (`ANDROID_HOME`, aapt, aapt2 and apksigner on PATH).
2. Supply authenticated durable private storage shared only by the matching
   signing and review runners. Mount it at a canonical absolute path outside
   checkout and runner temp on its own device. Provision a read-only
   `.openbudget-android-volume` containing the random 32-lowercase-hex volume
   ID and a newline. Enforce mount authentication, atomic exclusive creation,
   immutable custody, anti-rollback backups and least privilege on the storage
   service. The marker detects a missing or wrong mount. Support mode 0700
   directories and 0400 artifacts with a shared service UID and storage ACLs.
   Give review read access to custody and write access only to attempt state
   and completion records. Never mount storage for public or PR jobs.
3. Protect each signing environment and its separate `android-play-review` or
   `android-solana-review` environment. Allow only main and owner-controlled
   settings. For unattended handoff, use rules that accept the owner's pre-merge
   approval without another prompt. Each review environment supplies only its
   own item-scoped `OP_SERVICE_ACCOUNT_TOKEN`. The `play_review` profile reads
   `SERVICE_ACCOUNT` from `android-play-review` as
   `LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT` (JSON contents). The `solana_review`
   profile reads `API_KEY` and `KEYPAIR` from `android-solana-review` as
   `LEPTOSKIT_PUBLISH_SOLANA_API_KEY` and `LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR`
   (JSON array of 64 bytes). Never use file paths or include signing fields.
4. **Wait for trusted delivery binaries.** The hosted installer pin is for legacy builds.
   Pin a reviewed compatible `lk` independently in both runner images. Verify
   the planner supports `google-play` and `solana-dapp-store` as separate
   Android distributions with [approved store plans](release-gate.md#approved-store-plans).
   Protected jobs use preinstalled tools. Put the pinned `lk` first on PATH,
   provision `shasum`, Rust targets, Binaryen, SDK, NDK and CMake in the
   runner image and place the pinned `gradle-wrapper.jar` beside `lk` on signing
   runners. The installer verifies the binary and wrapper and skips downloads.
   Require local preflight and safe resume for each artifact command. For
   Solana also pin the hardened Rust publisher from `pina-rs/solana_kit`
   built with `mbx build --release --locked` at the audited full revision.
   Install immutable binaries outside the checkout and runner temp. No delivery
   binaries, credentials, volume or approvals are provisioned by this change.
5. Set `LK_RELEASE_PLAN=true` and an identical single JSON object in
   `ANDROID_REVIEW_LOCK` in both protected environments for that store. Use
   strings for all fields. Include `root`, `volume_id`, `lk` (canonical absolute
   path), `lk_revision`, `lk_sha256`, `play_upload_sha256`. For Solana also
   include `certificate_sha256` (APK signer, distinct from both Play certs),
   `play_app_signing_sha256`, `app_mint`, `publisher` (address), `whats_new`
   (public single-line notes), `publisher_bin` (canonical absolute path),
   `publisher_sha256`, `publisher_version` (X.Y.Z), `publisher_revision`.
   Use 40 lowercase hex digits for revisions and 64 for SHA-256 digests.
   Obtain pins from trusted build provenance. The runner hashes both binaries
   before use. Keep locks, capture and declarations out of repo and org variables.

### Owner approval before each merge

Review the actual MonoChange PR. Obtain the tree with
`git rev-parse '<reviewed-head>^{tree}'`, check its version and build, then
hash the exact lock text with `printf '%s' "$ANDROID_REVIEW_LOCK" | sha256sum`.
Archive the distribution's approved request and set `STORE_PLAN_SHA256` in
both environments using the [shared runbook](release-gate.md#approved-store-plans).
Set `ANDROID_REVIEW_CAPTURE` in the signing environment to
`<store>:<tree>:com.openbudget.app:<version>:<build>:<lock-sha256>:<request-sha256>`, where
`<store>` is `play` or `solana`. A refreshed tree or changed pin needs fresh approval.

Independently set `ANDROID_REVIEW_DECLARATIONS` in the review environment to
the capture value followed by the applicable suffix below. Replace `<expires>`
with a Unix timestamp in seconds within the next seven days. Reconfirm before
renewing. Never generate consent automatically.

- **Play** requires a previously published production release verified
  independently in Play Console. Closed testing never satisfies this gate.
  Keep automated review off without that history. Confirm the package,
  declarations and version history. Turn managed publishing **ON** and keep
  it **ON** through approval until the owner deliberately releases in Play Console.
  Append `:production-existing:managed-publishing-on:declarations-confirmed:<expires>`.
  Only a temporary copy of the config beside the verified `build.json`
  adds `[publish.play]` with only `track = "production"` for `lk publish play-artifact`. Supply the
  `bundletool` executable on PATH. Submission to production is for review only.
  Require a pinned CLI with private observation receipts and read-only
  `--resume`. The workflow never initiates public rollout.
- **Solana** requires the first listing, KYB, funded wallet and app NFT.
  Verify the publisher, mint and public notes. Approve spend for this exact
  release and understand that **approval makes it public automatically**.
  Append `:first-listing:kyb:wallet-funded:spend-approved:app-nft:release-approved:public-on-approval:<expires>`
  to authorize `lk publish solana-artifact`.

Only then set the corresponding repository switch to `true`. Remove it after
delivery. On merge the authenticated tree binds to one final commit. The
signing job verifies the signed bytes and SHA256SUMS before private capture
in `<root>/<store>-<package>-<build>/custody`. A different tree or commit
cannot reuse that store's reserved versionCode. Both preflight and submission
set `LEPTOSKIT_APP_TARGET=android`. Signing skips GitHub artifact upload. The
independent review job reauthenticates the release, checks the store plan,
binding, digest, signer and manifest and runs credential-free `--preflight`.
Only a matching receipt for this run and attempt permits one MonoSecret call.
The Play preflight binds the declaration to the exact final commit and AAB
digest through the custody identity. The submit step checks the seven-day
expiry window before credential resolution and rechecks the absolute expiry
after resolution, before claiming an upload or resuming an existing attempt.

### Play observations

After a successful SDK command the job verifies the private
`attempted/state/com.openbudget.app-production-<build>.json` in the reserved
slot. Keep the directory at 0700 and the runner-owned regular file at 0600
with no links. It must contain one object matching the production track,
package, version, numeric build and exact AAB SHA-256, with a nonempty edit,
`confirming` set to true and one recognized observation. Keep this receipt
private. Never paste it, its edit or provider logs into release evidence.

- `IN_REVIEW` means review is pending. Keep managed publishing on.
- `APPROVED_NOT_PUBLISHED` means approval is complete and publication is on
  manual hold. Only the owner should release it in Play Console.
- `PUBLISHED` means the build is already live. Check Play Console immediately.
  A matching receipt triggers a warning even if the SDK failed. A failed
  command always fails the job and leaves the attempt unconfirmed.

A duplicate run reports the last verified observation without contacting
Play. Check Play Console for subsequent changes.

### Recovery

Rerun the original release with the same lock and valid declarations. Completed
signing jobs can be skipped. The captured bytes remain authoritative across
run IDs. Failures before credential validation leave the first attempt available.
The resolved child creates `attempted/state` exclusively before `--submit`.
After an uncertain result only `--resume` on the identical digest and persistent
state is permitted. Play resume may only observe the existing release. Never
upload again or repeat an edit commit. A missing, unsafe or mismatched Play
receipt cannot confirm completion, even after a zero exit. A matching
`submitted` record suppresses duplicate delivery.
An incomplete capture, missing binding or damaged attempt stops the job. Reconcile
with the store and restore the exact authenticated snapshot if necessary.
Never clear state, replace signed bytes or retry a spend as a fresh submission.
Use a new release and build if safe recovery is impossible.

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
