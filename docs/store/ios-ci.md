# OpenBudget iOS CI: source gate, dry run, and signed IPA

The protected workflow [`.github/workflows/ios-store.yml`](../../.github/workflows/ios-store.yml)
covers three things only: the exact stable source gate, a credential-free manual dry run, and
building and validating a signed IPA. App Store Connect upload and submission are a separate layer
and are intentionally not part of this workflow.

The implementation lives in [`tools/store/ios/`](../../tools/store/ios):

| File                | Purpose                                                                                                                          |
| ------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `release.sh`        | Unsigned dry-run build, signed IPA build orchestration, ephemeral keychain lifecycle, validation, cleanup.                       |
| `install-tools.sh`  | Installs pinned, checksum-verified `lk`, `monosecret` and 1Password CLI release binaries when requested and verifies `wasm-opt`. |
| `monosecret.toml`   | Isolated `ios_store` profile sourced only from the `openbudget` 1Password vault's `ios-store` item.                              |
| `validate-xcode.sh` | Shared credential-free Xcode `>= 26` and `iPhoneOS` SDK `>= 26` validation and selection for both macOS jobs.                    |

## Actual lk 0.5.1 build layout

The workflow pins `lk` to LeptosKit `0.5.1`. Its `build` command accepts `--release`, `--platform ios`,
`--app-target ios`, `--unsigned`, `--export-method app-store-connect`, and `--build-number <n>`.
Both the dry run and signed build pass `--app-target ios` explicitly. Release signing reads
`LEPTOSKIT_IOS_TEAM_ID`, `LEPTOSKIT_IOS_SIGNING_STYLE=manual`, `LEPTOSKIT_IOS_CODE_SIGN_IDENTITY`,
and `LEPTOSKIT_IOS_PROVISIONING_PROFILE` from the environment.

For this repository, `lk build --release --platform ios --app-target ios` generates:

- `.leptoskit/ios/Host.xcodeproj` and the shared scheme
  `.leptoskit/ios/Host.xcodeproj/xcshareddata/xcschemes/App.xcscheme`, used by `xcodebuild -scheme App`
  to build target `App` and product `App.app`.
- `project.pbxproj` with `PRODUCT_NAME = App`, `PRODUCT_BUNDLE_IDENTIFIER = com.openbudget.app` from
  `[native].package_id`, `MARKETING_VERSION = 0.1.0` from `[app].version` (a prepared
  `1.0.0` release stamps `MARKETING_VERSION = 1.0.0`), and `INFOPLIST_FILE` pointing at
  `.leptoskit/ios/Info.plist`.
- `.leptoskit/ios/Info.plist` from `ios/Info.plist`, with `CFBundleIdentifier = com.openbudget.app`,
  `CFBundleExecutable = App`, `CFBundleShortVersionString = $(MARKETING_VERSION)`, and
  `CFBundleVersion = $(CURRENT_PROJECT_VERSION)`.
- The unsigned release app at
  `.leptoskit/ios/build/Build/Products/Release-iphoneos/App.app`.
- The signed archive at `.leptoskit/release/ios/App.xcarchive` (app at
  `Products/Applications/App.app`) and the IPA at `.leptoskit/release/ios/openbudget_kit-<version>.ipa`.

`release.sh` uses `plutil`, `security`, and `codesign` to verify the generated project, scheme,
Info.plist values, built/archived `App.app` bundle ID, version, build number, executable `App`,
and the archive code signature with
`codesign --verify --deep --strict`, and the IPA's `Payload/App.app/Info.plist` and
`Payload/App.app/App`. It also checks the decoded provisioning profile (team, explicit bundle ID,
App Store distribution entitlement, no `ProvisionedDevices`, not expired) and requires the embedded
profile UUID to equal the installed profile UUID. This app has no CocoaPods targets or Safari
extension, so the generated project is used directly.

## Triggers and immutable source

- Automatic runs trigger on `workflow_run` for the existing `release` workflow completing on `main`.
  The preflight job requires `conclusion == 'success'`, `event == 'push'`, `head_branch == 'main'`, and
  `head_repository.full_name == 'openbudgetfun/openbudget'`, then checks out only the triggering run's
  immutable `head_sha`.
- The `release` workflow tags and publishes the GitHub release using `GITHUB_TOKEN`. GitHub does not
  start new workflows from those token-made tag/release events, so `ios-store` deliberately has no
  `push`, `release`, `pull_request` or tag trigger: the guarded `workflow_run` on `release` main at
  the exact `head_sha` is the single automatic signing path (with `concurrency` serialization). This
  preserves release-publication ordering and avoids duplicate signing when a tag and release appear.
- Manual dispatch has one boolean input, `dry_run` (`dry_run: true` by default). There is no arbitrary commit
  input: manual runs use `github.sha` from `refs/heads/main` only and are rejected on other refs.
- Non-release pushes to `main` do not have tag `v<version>` pointing at their commit. The preflight
  step records `is_release=false` with a skip notice and succeeds; the signed job is skipped cleanly.
  Automatic runs therefore complete without building unrelated pushes.
- A manual non-dry run (`dry_run: false`) is rejected unless `main` HEAD is the exact published stable
  release. A manual dry run may run on any `main` HEAD whose versions match, even without a release
  tag.

## Inline trusted source verification before checked-out code

The `preflight` job runs on Ubuntu and uses inline trusted workflow Bash after a pinned
`actions/checkout` for the immutable source gates. Only after those gates pass does it invoke the
checked-in `scripts/check-release-version.sh` for synchronized version/build parsing; it never
executes `tools/store/ios/release.sh`, installers, MonoSecret or any signing script. Before either
macOS job can run, the gate verifies:

1. `EXPECTED_SHA` is a lowercase 40-character commit, `HEAD` equals it, and tracked files are
   unmodified.
2. `refs/remotes/origin/main` exists and `git merge-base --is-ancestor "$sha" refs/remotes/origin/main`
   proves exact `main` ancestry.
3. `scripts/check-release-version.sh` verifies root `Cargo.toml` `[package].version` is a stable
   `X.Y.Z` version. Monochange versions this root package, so `leptoskit.toml` `[app].version` must
   be the same stable `X.Y.Z` version (the workflow enforces the match rather than stamping a
   different build version), and the root `openbudget_kit` entry in `Cargo.lock` must match that
   same version. `[native].package_id` must be `com.openbudget.app`, and `[app].name` must be a
   simple name (`openbudget_kit`).
4. `build.json` exists and `jq -es` in the checker requires a strict single JSON object containing
   only a positive integer `build` field no greater than `2100000000`. The workflow reads the
   checked-in counter from this exact commit instead of the CI run number; the signed macOS job
   re-verifies the same version, lockfile and build agreement through the same checker before
   repository scripts or protected secrets run.
5. For signing, tag `v<version>` must peel (`^{commit}`) to exactly the verified SHA, and the GitHub
   release for that tag must be fetched through the API with a read-only token and match:
   `.tag_name == "v<version>"`, `.draft == false`, `.prerelease == false`, and a published timestamp.
   Missing, draft, prerelease, mismatched, or failed release API responses stop the gate.

Only when the inline gate succeeds does it emit the verified `sha`, `version`, `build_number`, `app_name`, `bundle_id`,
and `is_release` outputs consumed by the macOS jobs. The macOS jobs check out exactly
`needs.preflight.outputs.sha`.

## Xcode 26 and iPhoneOS SDK 26 validation

Both macOS jobs run the same shared credential-free
[`tools/store/ios/validate-xcode.sh`](../../tools/store/ios/validate-xcode.sh) script from the
`validate Xcode 26 and iPhoneOS SDK 26` step after the inline trusted release preflight gate has
verified the immutable commit and the job has checked out exactly `needs.preflight.outputs.sha`.
The script requires an installed stable Xcode with major version `>= 26` and an `iPhoneOS` SDK with
major version `>= 26`:

- It reads the active developer directory from `xcode-select -p` and checks `xcodebuild -version`
  (first line exactly `Xcode <version>`) and `xcrun --sdk iphoneos --show-sdk-version` for that
  installation.
- A beta Xcode (beta in the version text or installation path), an unavailable installation, or an
  unrecognized/prerelease version is refused immediately.
- If the default is an older stable Xcode or has an older `iPhoneOS` SDK, the script inspects
  installed `/Applications/Xcode*.app` candidates. It selects the first stable candidate whose Xcode
  version and `iPhoneOS` SDK are both at least 26 and writes `DEVELOPER_DIR=<candidate>` to
  `GITHUB_ENV` so every later step uses that installation. If no candidate qualifies, the script
  fails closed rather than building with an old or beta toolchain.
- Selecting an installed Xcode requires no credentials, `op`, `lk`, `security`, `codesign`, or
  signing environment variables. In `signed-build`, it runs before the signing secret
  `OP_SERVICE_ACCOUNT_TOKEN` is resolved.

## Credential-free dry run

The `dry-run` job runs only for manual dispatch with `inputs.dry_run == true`. It has no `environment`,
references no secrets, never calls `monosecret`, and does not use `security` or `codesign`. It runs:

```sh
lk build --release --platform ios --app-target ios --unsigned --build-number "$BUILD_NUMBER"
```

Here `BUILD_NUMBER` is the checked-in `build.json` value emitted by preflight, never
the CI run number. Then `release.sh dry-run` verifies the generated Xcode project and built
`App.app` bundle ID, version, build number, and executable, and checks that `--build-number`, the
checked-in `build.json`, and the version/lockfile sources agree. Its output is not uploaded as a
workflow artifact.

## Signed IPA build and validation

The `signed-build` job requires `needs.preflight.outputs.is_release == 'true'` and either an automatic
`workflow_run` or a manual dispatch with `dry_run: false`. It runs in the protected GitHub Environment
named `ios-store`; configure required reviewers and deployment branches limited to `main`. The only
workflow secret is `OP_SERVICE_ACCOUNT_TOKEN`, mapped to the one signing step's `env:`.

`tools/store/ios/monosecret.toml` is standalone: it defines only the `ios_store` profile with
`inherit = false`, the `openbudget_1password` provider at `onepassword+token://openbudget`, and exactly
four required references into `op://openbudget/ios-store/`: `IOS_TEAM_ID`,
`IOS_DISTRIBUTION_CERTIFICATE_P12`, `IOS_DISTRIBUTION_CERTIFICATE_PASSWORD`, and
`IOS_PROVISIONING_PROFILE`. `OP_SERVICE_ACCOUNT_TOKEN` is an env-only, optional, ephemeral declaration
in that profile.

The `onepassword+token://openbudget` provider shells out to the 1Password CLI (`op`), so the
`signed-build` job installs pinned, checksum-verified 1Password CLI `2.43.0` in the credential-free
`install pinned iOS build tools` step via `tools/store/ios/install-tools.sh --with-monosecret`
before the step that receives `OP_SERVICE_ACCOUNT_TOKEN` or any other signing secret. The unsigned
`dry-run` job does not install or require `op`, `monosecret`, or 1Password credentials. The workflow
invokes:

```sh
monosecret --file tools/store/ios/monosecret.toml \
  --reason "OpenBudget signed iOS IPA build <version> from immutable main commit <sha>" \
  run --profile ios_store \
  --include IOS_TEAM_ID \
  --include IOS_DISTRIBUTION_CERTIFICATE_P12 \
  --include IOS_DISTRIBUTION_CERTIFICATE_PASSWORD \
  --include IOS_PROVISIONING_PROFILE \
  -- bash tools/store/ios/release.sh signed-build \
    --sha <sha> --version <version> --app-name <name> --bundle-id <bundle> --build-number <n>
```

The build number comes from the checked-in `build.json` counter emitted by preflight (and
re-verified in protected jobs before secrets), not from the CI run number. The signing step does
not receive any App Store Connect API key or uploader credential.

`release.sh signed-build` captures the four values into non-exported shell variables and immediately
unsets the environment variables. It writes decoded secrets only under a mode-700 temporary directory
with mode-600 files, creates a random-password ephemeral keychain, imports only the `.p12`, sets its
partition list, requires exactly one `Apple Distribution`/`iPhone Distribution` identity, adds the
keychain to the user search list and temporary default, and installs the profile at
`~/Library/MobileDevice/Provisioning Profiles/<UUID>.mobileprovision` only when that path does not
already exist (never overwriting an existing profile). `lk build --release --platform ios
--app-target ios --export-method app-store-connect --build-number <n>` runs with only the non-secret
manual signing settings and the child environment scrubbed of the injected secret variables and `OP_SERVICE_ACCOUNT_TOKEN`.
Raw `lk`, `security`, and `codesign` output is suppressed on failure so credential material cannot
reach logs.

Cleanup runs after successful validation (before printing success) and again from `EXIT`/`INT`/`TERM`
traps on any failure. It restores the original keychain search list with
`security list-keychains -d user -s` and default keychain with `security default-keychain -d user -s`,
deletes the ephemeral keychain with `security delete-keychain`, removes the installed profile only if
this run installed it, removes decoded `.p12`/profile files/plists, and removes the private temporary
directory. Cleanup failures never print secret output; no upload or submission occurs in this
workflow.

## Version synchronization and build counter

- The root `Cargo.toml` `[package].version`, root `openbudget_kit` entry in `Cargo.lock`, and
  `leptoskit.toml` `[app].version` are the synchronized product version sources. The existing
  monochange product owner (`[package.openbudget_kit]`) uses a `versioned_files` format entry for
  `leptoskit.toml` with `fields = ["app.version"]`, so a release stamps all three together without
  changing member crate versions.
- `[package.openbudget_kit.values.build]` declares `build.json` field `build` with
  `on_release = "increment"` and `reset = "never"`. Each monochange release increments the checked-in
  counter once, monotonically, across versions. CI runs `scripts/check-release-version.sh` to fail
  drift between `Cargo.toml`, `Cargo.lock`, `leptoskit.toml` and `build.json`; workflows and
  `release.sh` reuse the same checker after trusted source gates so there is one parser and one
  strict `jq -es` `build.json` validation path. The checker does not normalize or string-match
  `monochange.toml`; real monochange fixture tests verify the release policy instead.
- **Explicit 1.0.0 changeset and current baseline:** this configuration PR keeps `Cargo.toml`,
  `Cargo.lock`, `leptoskit.toml` and the template `ios/Info.plist` and `macos/Info.plist` at their
  HEAD `0.1.0` baseline. `build.json` is seeded to build 1. The one explicit version changeset
  (`.changeset/release-1-0-0.md`, `openbudget: { version: "1.0.0" }`) selects the stable `1.0.0`
  release over the historical breaking changesets while preserving all existing release notes;
  `monochange prepare` stamps `1.0.0` into the manifests and increments `build.json` to build 2. A
  following synthetic patch changeset then yields `1.0.1` build 3.
- **Apple 1.0 exception:** OpenBudget iOS and macOS 1.0 build 1 are already uploaded to Apple, so
  the checked-in baseline keeps manifests at `0.1.0` with `build.json` seeded to build 1 to match
  those consumed store builds; this is the one manual baseline seeding exception. Do not reuse build
  `1` for a new upload. The next monochange release bumps to the explicit `1.0.0` version and
  increments `build.json` to `2`.
- **Mac stamping:** `lk build`/`lk publish macos` distribution runs stamp the signed/notarized copy
  through `lk publish macos --build-number <checked-in build>`: `CFBundleShortVersionString` comes
  from `[app].version` and `CFBundleVersion` is the checked-in `build.json` value. Always pass the
  checked-in counter (never a CI run number); the checked-in `macos/Info.plist` template keeps the
  `0.1.0` build 1 baseline until release stamping.
- **Play history check:** because the counter is shared with Android, before the
  first Play upload (and after any manual bump) inspect Google Play Console release
  history across every track and confirm `build.json` is higher than every existing
  `versionCode` for `com.openbudget.app`; raise `build.json` in a commit if needed.
- **Manual resubmission increment:** if Apple rejects an uploaded build and a manual resubmission
  is needed without waiting for a new versioned release, edit and commit `build.json` to the next
  unused positive integer (for example `2` -> `3`), verify with `scripts/check-release-version.sh`,
  and rebuild/re-submit with that checked-in build. Never reuse a rejected build number and never
  rely on a CI run number. Because `reset = "never"`, later monochange releases continue from the
  manually incremented value.

## Pinned tools and isolation

- Workflow permissions are `permissions: {}`. Each job requests `contents: read`. Preflight also
  needs `pull-requests: read` and `actions: read` for [release authentication and retries](release-gate.md).
  The protected `ios-store` environment can opt into the store planner described there. There is no
  `contents: write`, no `id-token`, no artifact upload, no commit/tag push, and no store upload or
  submission step.
- All actions are pinned to full commit SHAs: `actions/checkout@11d5960a326750d5838078e36cf38b85af677262`
  and `dtolnay/rust-toolchain@6bed0761d98439e5a578e2877258200ad565ba87` (Rust `1.98.0`, targets
  `wasm32-unknown-unknown,aarch64-apple-ios`). All checkouts use `persist-credentials: false` and full
  history. No unpinned action installs `op`; the 1Password CLI comes from the pinned verified installer
  below.
- `install-tools.sh` selects the arm64 or x86_64 macOS release asset for `leptoskit` `0.5.1` and, only
  with `--with-monosecret` for the signing job, `monosecret` `0.5.4` plus the 1Password CLI `2.43.0`
  prerequisite for the `onepassword+token://openbudget` provider. `lk` and `monosecret` are downloaded
  from their pinned GitHub release URLs, verified against the `.sha256` checksum published for that
  exact release asset, checked for the expected top-level archive member, and verified with their
  `--version` output (`leptoskit 0.5.1` / `monosecret 0.5.4`). The 1Password CLI archive is downloaded
  only in `--with-monosecret` mode from the official `cache.agilebits.com` release URL
  (`https://cache.agilebits.com/dist/1P/op2/pkg/v2.43.0/op_darwin_arm64_v2.43.0.zip` or
  `op_darwin_amd64_v2.43.0.zip`), verified against the pinned macOS archive SHA-256, checked to contain
  exactly `op` and `op.sig`, and verified with `op --version` (`2.43.0`). The unsigned `dry-run` job
  installs neither `monosecret` nor `op`. `wasm-opt` is reused when present or installed with Homebrew
  `binaryen`, and must report binaryen `>= 110` (LeptosKit 0.5.1 tests binaryen 132).
- No workflow step enables shell command tracing. No build log, report, or signed IPA is uploaded as a GitHub artifact.
  The offline test suite uses synthetic fixture values only and never prints or uploads them.

## Setup checklist

1. Create or rotate the item `ios-store` in the 1Password vault `openbudget` with fields:
   - `IOS_TEAM_ID`: 10-character Apple Developer team ID.
   - `IOS_DISTRIBUTION_CERTIFICATE_P12`: base64 of the Apple Distribution certificate and private key
     exported as `.p12`.
   - `IOS_DISTRIBUTION_CERTIFICATE_PASSWORD`: password chosen when exporting that `.p12`.
   - `IOS_PROVISIONING_PROFILE`: base64 of the App Store distribution `.mobileprovision` for explicit
     App ID `com.openbudget.app` (matching team, no `ProvisionedDevices`, `get-task-allow = false`, not
     expired).
2. Configure GitHub Environment `ios-store` with required reviewers, deployment branches limited to
   `main`, and environment secret `OP_SERVICE_ACCOUNT_TOKEN` whose service account can read only that
   vault item.
3. Never commit certificates, profiles, `.p12`/`.p8` files, or decoded signing material. Rotate or
   revoke credentials in the respective console if exposed.

## Verification and limitations

Run the offline checks from the repository root:

```sh
bash tests/test_ios_store.sh
bash tests/test_release_versioning.sh
bash scripts/check-release-version.sh
actionlint .github/workflows/ios-store.yml
shellcheck tools/store/ios/*.sh
dprint check .github/workflows/ios-store.yml docs/store/ios-ci.md tools/store/ios tests/test_ios_store.sh
git diff --check
```

The test harness uses only Bash, `awk`/`sed`/`grep`, `git`, `jq`, and mocked `gh`, `curl`, `tar`,
`sha256sum`, `lk`, `plutil`, `security`, `codesign`, `base64`, `openssl`, `unzip`, `xcode-select`,
`xcodebuild`, and `xcrun`; it exercises the inline workflow source gate, clean skip of non-release
automatic runs, version/tag/release failures, pinned installer verification including 1Password CLI
`2.43.0` checksum/version/member checks and the unsigned job not installing `op`, credential-free
Xcode selection through the shared `validate-xcode.sh` script with an old default Xcode, old
`iPhoneOS` SDK rejection, beta/unavailable Xcode refusal, the explicit `--app-target ios` `lk`
arguments, credential-free dry run, signed build validation, secret scoping, and cleanup on success
and failure. It requires no network, credentials, installs, or real iOS builds.

Limitations:

- This layer ends at a locally validated signed IPA. It does not upload an IPA, create App Store
  Connect builds, or submit for review; a separate layer must add upload/submission with its own
  protected credentials and artifact handoff.
- The signed IPA is intentionally not uploaded as a workflow artifact. Only validation evidence in the
  job log is emitted, and it contains no fixture or real secret material.
- Monochange releases bump the root `Cargo.toml` version and stamp `Cargo.lock`, `leptoskit.toml`
  `[app].version` and `build.json` together; the explicit `1.0.0` changeset selects that version over
  historical breaking changesets. The gate requires `Cargo.toml`, `Cargo.lock` and `leptoskit.toml`
  versions to match and requires the checked-in build counter; drift fails preflight instead of
  silently stamping or building a mismatched app version.
- Release tool integrity for `lk` and `monosecret` is anchored to the pinned GitHub release tags and
  the `.sha256` checksum assets published for those release archives
  (`leptoskit-<target>-v0.5.1.sha256` and `monosecret-<target>-v0.5.4.sha256`); the script does not
  hardcode separate macOS archive digests for those two. The 1Password CLI release has no checksum
  sidecar, so its installer pins version `2.43.0` and the official macOS archive SHA-256 digests for
  `darwin_arm64` and `darwin_amd64`, then verifies `op --version`.
- Real macOS Xcode archive/export, keychain, provisioning-profile, and code-signing behavior was not
  executed while rescoping this patch. The offline harness verifies command arguments, layout checks,
  parsing, secret handling, and cleanup using mocked tools, including mocked `xcode-select`,
  `xcodebuild`, and `xcrun` for the Xcode 26 / `iPhoneOS` SDK 26 selection guard.
