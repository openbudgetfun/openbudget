# Store signing readiness

A release pull request should not look ready while a store signing environment has no
`OP_SERVICE_ACCOUNT_TOKEN`. Two pieces report this:

- [`signing-readiness.yml`](../../.github/workflows/signing-readiness.yml) runs on every main push
  and on manual dispatch from main. One job per enabled signing environment receives a boolean
  saying whether the token exists.
- The `Store signing readiness` check in [`ci.yml`](../../.github/workflows/ci.yml) passes at once
  for ordinary pull requests. For `chore/release/release-pr` it requires that the release commit's
  parent is current main and that the newest readiness run for that exact commit succeeded.

| Environment          | Checked when                                    |
| -------------------- | ----------------------------------------------- |
| `android-play-aab`   | always                                          |
| `android-solana-apk` | always                                          |
| `ios-store`          | always                                          |
| `mac-app-store`      | `MAC_APP_STORE_ENABLED` is set to `true`        |
| `desktop-release`    | `MAC_DOWNLOAD_SIGNING_ENABLED` is set to `true` |

## Presence is not validity

A green check means GitHub holds a non-empty secret of the right name in each environment. It does
**not** show that the token works, can read its 1Password item, or that the certificates, keys and
profiles in that item are complete or unexpired. It also does not cover:

- review and submission environments, or internal CodePush environments
- runner availability, such as a hosted macOS job that GitHub never assigns
- a secret changed after the check ran
- the Windows downloads, which are signed without a token: [try those](desktop-signing.md#8-try-it) with
  `windows-signing-check`

GitHub may send the secret to the runner to evaluate the boolean. No step receives its value, and
the workflow has no checkout, third-party actions, outputs or token permissions.

## Rollout

Do these in order. Steps 1, 2 and 5 are repository settings for the owner; no workflow changes them.

1. **Restrict deployment branches** to `main` for every environment in the table, before storing any
   token. An unrestricted environment lets a workflow on any branch use its secrets, and this
   workflow cannot prevent that. Under **Settings → Environments**, choose **Selected branches and
   tags** and add only the branch `main`.
2. Add a distinct `OP_SERVICE_ACCOUNT_TOKEN` to each environment as described for
   [iOS](ios-ci.md), [Android](android-ci.md), [the Mac App Store](mac-app-store.md) and
   [the Mac downloads](desktop-signing.md). Keep no repository or
   organization secret with that name: the first readiness job fails if one exists.
3. Merge the workflows. Run `gh workflow run signing-readiness.yml --ref main` and confirm that
   every enabled job succeeds.
4. Confirm that the next release pull request reports `Store signing readiness`.
5. Add `Store signing readiness` to the required status checks of the `main-protection` ruleset.
   Until then a failure is visible but does not block merging. Open pull requests need a new CI run
   from a push or a reopen to report the check.

Before setting `MAC_APP_STORE_ENABLED=true`, create `mac-app-store` and restrict it. Do the same with
`desktop-release` before `MAC_DOWNLOAD_SIGNING_ENABLED=true`. GitHub creates a
missing environment, without restrictions, when a job first names it.

### Approval rules and deployment history

A required reviewer on a signing environment also holds its readiness job on every main push. The
pull request check waits ten minutes and then fails. Approve the readiness run, then re-run the
failed CI job. Each readiness job also adds an entry to its environment's deployment history.

## Recovering from a failure

1. Read the failed job in the newest `signing-readiness` run and fix that environment.
2. Run `gh workflow run signing-readiness.yml --ref main` and wait for it to finish. Do not use
   **Re-run** on the old run; the check rejects results from re-runs.
3. Re-run the failed `Store signing readiness` job on the release pull request.

If the check says the release base is not current main, wait for the `release` workflow to refresh
the pull request. It dispatches CI again.

Run `bash tests/test_signing_readiness.sh` for the offline fixtures.
