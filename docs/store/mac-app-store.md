# Native Mac App Store review

**Disabled by default.** Leave the repository variable `MAC_APP_STORE_ENABLED` unset or
false until the owner has completed onboarding and reviewed the tool pins. The workflow
does not provision Apple resources, runners, signing identities or storage. The existing
Developer ID download, notarization and app defaults are independent.

The only trigger is successful completion of the main push workflow `release`. Ordinary
pushes are skipped. The shared release gate authenticates the bot PR, original base and
tree, first-parent merge, version and incremented build, exact stable tag and published
GitHub release. Each protected job checks out that SHA and repeats the gate. Both jobs
require `LK_RELEASE_PLAN=true` and an exact store plan for `com.openbudget.app`, target
and platform `macos`, distribution `mac-app-store` and that commit, version and build.

## One-time setup before activation

1. Register the macOS platform on the correct numeric App Store Connect app. Confirm
   contracts, bundle ID, team, distribution profile, App Sandbox capabilities, privacy
   and export compliance. Complete the macOS version, listing, required localized
   metadata, Mac screenshots, review contact, notes and any required demo access.
   Select **manual release**. App Review submission leaves public release to the owner.
2. Restrict the dedicated macOS runner groups `openbudget-mac-app-store` and
   `openbudget-mac-app-review` to this workflow on protected main. Use fresh isolated
   machines, trusted PATH and private temporary directories. Destroy local job state
   after use. Install Xcode and its command line tools, Git, gh, Bash, jq, MonoSecret,
   the native Rust build prerequisites and the reviewed LeptosKit binary. Use the
   managed mbx Cargo shim for Rust builds. Verify the binary's provenance against its
   full revision and SHA-256 before installing it as a regular file outside the checkout
   and runner temp on both machines. Keep it read-only. Require support for release
   planning, unsigned Mac builds, Mac App Store packaging and Apple publishing with
   digest checks, credential-free preflight, manual release and upload-free resume.
   Require [approved request planning](release-gate.md#approved-store-plans) with the
   final merge SHA and request digest. No compatible pin is supplied here.
3. Protect the `mac-app-store` and `mac-app-review` environments with main-only rules
   and owner-only changes. To run unattended, permit the approved workflow to proceed
   after merge. Set `LK_RELEASE_PLAN=true` in each. Keep the lock and approvals exclusively
   in these environments. The environment-free gate rejects repository and organization
   fallbacks. Give each environment a distinct `OP_SERVICE_ACCOUNT_TOKEN` scoped to
   its own item. Never supply a shared fallback token or ambient Apple credentials.
4. Provision the exact Apple Distribution and 3rd Party Mac Developer Installer
   certificates and private keys through MonoSecret into an isolated signing keychain
   on the packaging runner only. Arrange noninteractive signing access before use.
   The job requires one valid identity of each approved name. The `mac_store` profile
   resolves only `MAC_STORE_PROFILE_BASE64` and `MAC_STORE_ENTITLEMENTS_BASE64` from
   the `openbudget/mac-app-store` item in one batch. Pin the decoded bytes. Require a
   nonexpired Mac App Store profile for the explicit team and application. The approved
   entitlements dictionary must contain exactly the following entries, with the last
   present only if the owner approves outbound network access.

   | Key                                   | Value                       |
   | ------------------------------------- | --------------------------- |
   | `com.apple.application-identifier`    | `<team>.com.openbudget.app` |
   | `com.apple.developer.team-identifier` | `<team>`                    |
   | `com.apple.security.app-sandbox`      | boolean true                |
   | `com.apple.security.network.client`   | boolean true when approved  |

5. Give the review runner no signing keys. Its `mac_review` profile resolves only
   `LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID`, `LEPTOSKIT_PUBLISH_APPLE_KEY_ID` and
   `LEPTOSKIT_PUBLISH_APPLE_KEY` from `openbudget/mac-app-review` in one batch after
   preflight. Both profiles disable inheritance. Provider tokens stay out of child
   tools. Sensitive command output is suppressed.
6. Mount the same authenticated durable filesystem on both runners, outside checkout
   and runner temp, at a canonical absolute path on a separate device. Provision an
   immutable `.openbudget-mac-volume` file at the root with a unique 32-character
   lowercase hex ID and one newline. The marker detects a wrong mount. The storage
   service must enforce authentication, atomic exclusive directory creation, private
   access, immutability and rollback protection. Support mode 0700 directories and
   0400 files. Allow review to read the original installer and create only attempt
   and completion records. Never expose this volume to other workflows.

## Exact owner approval

Set identical `MAC_STORE_LOCK` JSON bytes in both environments. Replace all placeholders
and decide the category, encryption and network booleans independently. The example is
illustrative and confers no approval.

```json
{
  "root": "/Volumes/OpenBudgetMac",
  "volume_id": "<32 lowercase hex>",
  "lk_revision": "<40 lowercase hex>",
  "lk_sha256": "<64 lowercase hex>",
  "team_id": "<10 uppercase letters or digits>",
  "app_id": "<numeric Apple app ID>",
  "app_identity": "Apple Distribution: <name> (<team>)",
  "installer_identity": "3rd Party Mac Developer Installer: <name> (<team>)",
  "profile_sha256": "<64 lowercase hex>",
  "entitlements_sha256": "<64 lowercase hex>",
  "category": "public.app-category.finance",
  "non_exempt_encryption": false,
  "network_client": true
}
```

Before merging each MonoChange release PR, inspect the exact tree with
`git rev-parse '<reviewed-head>^{tree}'`. Verify its marketing version, build number,
listing, sandbox needs and category and encryption answers. Compute the lowercase lock
digest over the exact stored bytes with `printf '%s' "$MAC_STORE_LOCK" | shasum -a 256`.
Archive the store request and set `STORE_PLAN_SHA256` in both environments using the
[shared runbook](release-gate.md#approved-store-plans). Form the following prefix using
lowercase boolean values.

```text
macos:<tree>:com.openbudget.app:<version>:<build>:<team>:<app-id>:<category>:encryption=<boolean>:sandbox:network-client=<boolean>:<lock-sha256>:<request-sha256>
```

- In `mac-app-store`, set `MAC_STORE_CAPTURE` to `<prefix>:sign:<expiry>` to approve signing.
- In `mac-app-review`, independently set `MAC_STORE_DECLARATIONS` to
  `<prefix>:declarations-confirmed:mac-screenshots:manual-release:<expiry>` after approving
  the declarations, metadata, Mac screenshots and release mode.

Use a future Unix timestamp in seconds at most seven days away for each expiry. A refreshed
tree or changed lock requires fresh approvals. Set repository routing
`MAC_APP_STORE_ENABLED=true` only when ready. Clear it to stop future runs.

## Custody and recovery

The signing job reserves `macos-com.openbudget.app-<build>` and binds the final commit
to the exact approval. It creates an isolated copy of the tracked release and stamps
only that copy's `macos/Info.plist` with the version, build, MacOSX platform, category
and explicit encryption boolean. It validates the unsigned app and approved signing
inputs, claims `signing` exclusively, then invokes the native Mac App Store packager.
The installer signature, app signature, single executable, plist, sandbox entitlements
and embedded profile are checked before recording the installer SHA-256 and readiness.
No sealed app is edited. No GitHub artifact or mutable URL carries the installer.

Review verifies that exact package again and runs Apple preflight. Receipts bind each
step to the current run, attempt, owner approval and identity. Once review credentials
resolve, exclusive creation of `attempted` precedes the first upload. A failure before
this claim leaves the first attempt available. After a claim, a rerun can only use
`--resume` against the same digest. A completed submission suppresses duplicates.
Renew expired approvals only after rechecking the original release and lock.

Never clear a claim, replace a package or reconstruct an empty slot. Incomplete signing,
missing records, storage loss or conflicting hashes require owner reconciliation.
Restore only independently verified original custody and attempt history. If signing or
upload cannot be recovered safely, issue a new release with a new build number.

## Offline verification

Run `bash tests/test_mac_app_store.sh` on macOS for synthetic signing, packaging,
declaration, custody and retry cases. It exercises the system plist utility with
fabricated data. Run `bash tests/test_release_versioning.sh` for the shared release gate
and planner fixtures, and `actionlint -no-color .github/workflows/*.yml` for workflow
validation. These tests cannot establish live Apple acceptance, runner isolation or
storage policy.
