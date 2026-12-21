# Store release authentication and retries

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

Rerun the original main push after a transient publication failure. A matching tag with no
release resumes at publication. A matching published release and tag need no writes.
Conflicting tags, ambiguous releases, drafts, prereleases, missing provenance or API failures
stop the workflow. Investigate the conflict before retrying.

Only a successful push run of `.github/workflows/release.yml` on main can start automatic
signing. Both store preflights authenticate the upstream SHA independently. Runs serialize
per platform and SHA. Preflight looks up earlier attempts by the store workflow's run title
and skips each successful signing job independently while GitHub retains its history.
Keep the workflow run title and signing job names in sync with the gate. A manual iOS
signed rebuild still requires the current main release. Android dispatch remains dry-run only.

## Optional LeptosKit planner

Leave `LK_RELEASE_PLAN` unset or set it to `false` for the existing store bootstrap.
Once the pinned CLI supports the planner, set this environment variable in GitHub Actions
under the protected environment's **Variables** for `ios-store`, `android-play-aab` and
`android-solana-apk` to `true`. Each job runs [the planner](../../scripts/store-plan.sh)
after installing the pinned CLI and before passing credentials to MonoSecret.

`lk release plan --input FILE` receives `com.openbudget.app`, the platform and target
(`ios` or `android`), distribution (`app-store` or `google-play`), intent `bootstrap`,
the verified commit, version and numeric build, and `shipped: null`. Both Android packages
use the Android bootstrap decision. Only a single JSON response with a nonblank
`release_id` and route `store` permits signing. A missing command, invalid setting,
malformed response, `ota` or `reject` stops the job. No route uploads or submits an app.

Run `bash tests/test_release_gate.sh` for the offline event, publication and planner fixtures.
