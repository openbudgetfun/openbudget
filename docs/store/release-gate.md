# Store release authentication and retries

Follow the [store media checklist](media.md) for Nest icons, listing artwork and fresh native screenshots from the reviewed release.

The [release workflow](../../.github/workflows/release.yml) refreshes the release PR on ordinary
main pushes. A release must add one MonoChange record on main's first-parent history.
[The shared gate](../../scripts/release-gate.sh) checks GitHub's merged PR association for that
exact SHA, the GitHub Actions bot identity, the same repository on both sides and the branch
`chore/release/release-pr` targeting `main`. The bot branch must contain one commit on the
merge's first parent with the same tree as the merge. Refresh a stale PR before merging.

The stable version, tag and build in the record must match the checked-in files. The build
must advance by one. Publication also checks the record resolved by MonoChange at that SHA.
The release tag must peel to the commit, even when GitHub reports `main` as the release target.

## Recovery

The workflow groups commits that change release records by exact SHA. Reruns for that SHA
serialize, and newer pushes cannot replace a pending publication. Ordinary PR refreshes
share a separate group and fetch the current main tip before updating the PR.

Rerun the original main push after a transient publication failure. A matching tag with no
release resumes at publication. A matching published release and tag need no writes.
GitHub's release list can briefly omit a release it just created, so the gate rechecks an absent
release up to ten times, three seconds apart. Conflicting tags, ambiguous releases, drafts,
prereleases, missing provenance or API failures stop the workflow immediately. Investigate the
conflict before retrying.

Only a successful push run of `.github/workflows/release.yml` on main can start automatic
signing. Both store preflights authenticate the upstream SHA independently. Runs serialize
per platform and SHA. Preflight looks up earlier attempts by the store workflow's run title
and skips each successful signing job independently while GitHub retains its history.
Keep the workflow run title and signing job names in sync with the gate. A manual iOS
signed rebuild still requires the current main release. Android dispatch remains dry-run only.

The release pull request also reports [store signing readiness](signing-readiness.md), which
checks that each enabled signing environment has its token before the release merges.

## Command and app downloads

After a successful release run, [`downloads`](../../.github/workflows/downloads.yml)
authenticates the same commit with `release-gate.sh downloads`. It builds the `openbudget` command
through [`cli-build`](../../.github/workflows/cli-build.yml) and the desktop apps through
[`desktop`](../../.github/workflows/desktop.yml), which also installs and starts each app and
removes it again. Linux and Windows do that on a second runner. GitHub often has no Apple silicon Mac free,
so one of them builds the app and the Apple silicon command, uploads both and then checks the app, with the
build moved out of reach. Once every build has passed, one job attests the files and one attaches them with
[`attach-downloads.sh`](../../scripts/attach-downloads.sh), so a release goes from no files to all of
them. Only that last job can write to the release. The website's deployment does not wait for any of
this.

`attach-downloads.sh` holds the full list of files. A missing or extra file, or one that differs from
its checksum, stops the run. A release build restores nothing from a cache.

The Mac and Windows files can also be [signed](desktop-signing.md) between the build and that check, each
with a switch of its own. Once one is switched on, a release never falls back to unsigned files for it.

A pull request that changes the desktop apps or the packaging runs the same builds and the same check of the whole set,
with no secret, and attaches nothing.

The `release` run also deploys the website. When only that deployment fails, the release is published but
the run is not successful, so `downloads` builds nothing and the release has no files:

1. Fix the cause and rerun the failed job of the `release` run. Once the run passes, `downloads` starts by
   itself.
2. If the run cannot pass, do not wait for the website. Run `downloads` on `main` with the release's tag:
   `gh workflow run downloads.yml --ref main --field tag=v<version>`.

Rerun the failed jobs after a transient failure. The upload continues with the files that are missing
and stops if an attached file differs, so a fresh build cannot replace one people may already have.
To build an existing release, run the workflow on `main` with its tag. Releases from before these
scripts are refused. If releases are made immutable in the repository settings, files can no longer be
added after publication and this workflow has to run before it.

The attestation names the workflow's own commit on `main`, which can be newer than the release.
The commit that was built is in the run's title or its preflight job.

## Approved store plans

**Keep review disabled until onboarding is complete.** Each destination needs a
reviewed, pinned runner CLI supporting the command below, full Git history, the
store-specific signing and publishing tools and authenticated private storage.
Never download or replace the CLI during a protected run. The existing optional
signing-only bootstrap check on hosted iOS and Play runners remains separate.
It cannot approve a submission.

| Platform and target | Distribution        | Signing environment  | Review environment      |
| ------------------- | ------------------- | -------------------- | ----------------------- |
| `ios`               | `app-store`         | `ios-store`          | `ios-review`            |
| `macos`             | `mac-app-store`     | `mac-app-store`      | `mac-app-review`        |
| `android`           | `google-play`       | `android-play-aab`   | `android-play-review`   |
| `android`           | `solana-dapp-store` | `android-solana-apk` | `android-solana-review` |

### Before each merge

1. Check what users of **this distribution** actually received. Record the full Git
   commit, marketing version and build of the shipped native app. Include the previous
   delivered guest when applicable. Verify the ancestry from native through guest to
   the candidate using a full repository. A tag, signed package, successful upload,
   pending review or approval awaiting manual publication cannot establish shipment.
   Never promote the latest job or another store's baseline automatically.
2. Review the exact MonoChange PR and use `git rev-parse '<reviewed-head>^{tree}'`.
   Prepare one ordinary planner request per destination with that tree, the approved
   version and numeric build. Select the intended change (`patch`, `minor`, `major`
   or `breaking`). Only for a confirmed first release, explicitly choose
   `"intent":"bootstrap"`, `"shipped":null` and omit `previous`. Missing history,
   evidence or approvals never trigger a reset to bootstrap.
3. Preserve the complete directory produced by `lk release evidence --out shipped`
   for the shipped revision. If the previous guest has evidence, use a separate
   directory such as `previous`. Keep both directories beside `request.json`.
   Each contains `receipt.json` and the original SDK inputs, including
   `native/inputs.json`, `host.json`, `runtime.json`, `app.wasm`, `data.json` and
   `codepush.json`. Copy the SDK's relative path and lowercase receipt SHA-256
   into each revision's evidence object. The gate checks the receipt bytes and
   rejects links throughout the archive. The pinned CLI verifies the other files
   against the receipt.

   Use one directory component followed by literal `/receipt.json`. Start each
   dot-separated part of the directory name with an ASCII letter or digit.
   Use only ASCII letters, digits, underscores and hyphens within each part.
   Names must differ even when compared without regard to case. Omit unavailable
   optional evidence and omit `previous` when no guest has shipped. The SDK may
   omit optional fields supplied as null. A supplied receipt pin must survive
   planning unchanged. Unknown compatibility can still require a store release.

Example for a subsequent native release, with placeholder values to replace.

```json
{
  "app_id": "com.openbudget.app",
  "target": "android",
  "platform": "android",
  "distribution": "google-play",
  "intent": "minor",
  "candidate": {
    "commit": "tree:<40-hex-approved-tree>",
    "version": "1.3.0",
    "build": 47
  },
  "shipped": {
    "commit": "<40-hex-shipped-native-commit>",
    "version": "1.2.0",
    "build": 42,
    "evidence": {
      "path": "shipped/receipt.json",
      "sha256": "<64-hex-native-receipt-digest>"
    }
  },
  "previous": {
    "commit": "<40-hex-previous-guest-commit>",
    "version": "1.2.1",
    "evidence": {
      "path": "previous/receipt.json",
      "sha256": "<64-hex-guest-receipt-digest>"
    }
  }
}
```

4. Hash the final request with `shasum -a 256 <request.json`. Provision it at
   `<private-volume>/plans/<distribution>/<request-sha256>/request.json` with its
   complete evidence directories. Enforce read-only, immutable access for both runners. Use the verified
   custody mount outside the checkout and runner temp. No symlinks, network URLs,
   mutable aliases or directory traversal are allowed.
5. Set `LK_RELEASE_PLAN=true` and `STORE_PLAN_SHA256` to the appropriate values in
   **both protected environments** for this destination. Keep them out of organization
   and repository defaults. Include the digest in the matching signing approval and
   review declarations as described for [iOS](ios-ci.md#optional-automatic-review-handoff),
   [Mac](mac-app-store.md#exact-owner-approval) and [Android](android-ci.md#owner-approval-before-each-merge).
   The app owner still approves the actual store declarations separately.

### Verification and retries

Each protected signing and review job rechecks the release and runs
[the shared gate](../../scripts/store-plan.sh) before resolving store credentials.

```sh
lk release plan --input "$request" --request-sha256 "$STORE_PLAN_SHA256" --merged-commit "$EXPECTED_SHA"
```

The CLI verifies the approved bytes and substitutes the authenticated final merge
SHA for the PR tree. Accept exactly one `store` plan with matching request fields,
a nonblank release ID and a reasons array. The planner decides compatibility,
including whether a proposed patch is invalid. Rejection, OTA routing, a stale
candidate or different baseline stops submission. No automatic OTA action follows.

The digest is part of the existing private source binding, artifact identity and
attempt receipt. Rerun only with the same approved request, pins and original custody.
A changed request requires new approval and cannot replace an existing reservation.
If the actual baseline changes while a release is pending, disable delivery and
reconcile the old attempt before approving a new release. Never clear private state
to force a retry. Only advance the baseline after confirming real availability.

Run `bash tests/test_release_gate.sh` for the offline event, publication and planner fixtures.
