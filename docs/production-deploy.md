# Production Cloud deployment and secret sync

Production operations run through the main-only GitHub Actions workflow
[`.github/workflows/production.yml`](../.github/workflows/production.yml). Production secret sync
and signing-key rotation are strictly manual `workflow_dispatch` operations. Production web
deployments are either manually dispatched or, for an authenticated release push that actually
publishes a release, called from the release workflow.

`production.yml` has no direct `push`, `pull_request`, `schedule` or `release` event trigger. Its
only triggers are `workflow_dispatch` and `workflow_call`, and every job checks the
`openbudgetfun/openbudget` repository, `refs/heads/main`, `github.event_name` and
`github.workflow_ref` before doing any work. Manual jobs accept only
`.github/workflows/production.yml@refs/heads/main`; the automatic deploy branch accepts only a
`push` call from `.github/workflows/release.yml@refs/heads/main`. A dispatch from another branch or
an ordinary push is skipped.

The workflow serializes production runs on `production-refs/heads/main` with
`cancel-in-progress: false`, so automatic and manual production operations cannot overlap.

## Release-to-production automation

On a successful authenticated release-push publication, [`.github/workflows/release.yml`](../.github/workflows/release.yml)
calls this workflow with `workflow_call`. The release job must finish successfully and report both
`is_release_commit=true` and `published=true` with the exact released commit `sha`; the deploy caller
also requires `github.event_name == 'push'`, the repository and main ref guards, and
`needs.release.outputs.sha == github.sha`. Ordinary pushes, pull requests, invalid release
commits, failed or incomplete publications, manual recovery dispatches and manual secret sync or
rotation operations cannot enter the automatic deploy branch.

The caller passes `release_sha` and names one secret, `LEPTOSKIT_CLOUD_TOKEN`, with no
`secrets: inherit`. GitHub
[only exposes an environment secret to a called workflow when the caller passes it by name](https://docs.github.com/en/actions/how-tos/reuse-automations/reuse-workflows);
the deploy job's `production` environment value takes precedence. Keep that token in the
`production` environment only: do not add a repository or organization secret with the same name.
The caller never receives the project manage token or 1Password service account token. The reusable
deploy still runs the existing credential-free `preflight` job and the `production` environment
`deploy` job with its existing checks, 120-minute timeout and approval rules. Both jobs explicitly
check out `inputs.release_sha || github.sha` and verify the checked-out `HEAD` and `GITHUB_SHA`
equal that expected 40-hex commit before any deployment work.

For automatic deploys only, the `authorize automatic release deploy` step runs inside the `deploy`
job, so after any environment approval:

1. If an earlier attempt of the same release run already completed the deploy job, the deploy is
   skipped. Rerunning a release run reruns the idempotent release gate without creating
   duplicate tags or releases, and does not deploy twice.
2. Otherwise `releases/latest` must be a published stable `vX.Y.Z` release whose tag resolves to the
   released SHA. `target_commitish` is not trusted because it may be `main`. A queued or rerun job
   for a superseded release fails instead of rolling production back.
3. The GitHub deployment history of the `production` environment must show no newer commit. Every
   job in that environment is recorded with its commit, manual dispatches included. Each commit
   recorded since this release run was created must be an ancestor of the released SHA or the SHA
   itself. A record counts even if its job failed, because a failed job may already have rolled
   out. A failed lookup, a malformed response or a history without this job's own record also
   fails.

The check runs after the workflow's serialization lock is held. Unrelated commits on `main` do not
block a release, only recorded production jobs do. Manual dispatches skip this check. To move
production forward after a refusal, dispatch `deploy` from `main` or publish a newer release.

The deploy step keeps the in-flight deployment guard, then runs the pinned
`lk cloud deploy --project openbudget --app-target web --environment production --url https://cloud.leptoskit.dev --json`
command without `--detach`. LeptosKit 0.5.2 follows the rollout and prints the deployment it
created; failure reasons go to the job log, but `--json` does not stream build logs (read them in
the Cloud console). That deployment ID must be new, `live` and for `openbudget` `production`, and a
second `lk cloud deployments --json` listing must show the same deployment ID as the newest and only
`live` deployment with nothing in flight. Anything else fails the job.

The history only covers GitHub Actions. An `lk cloud deploy` run outside this workflow leaves no
record, so do not rerun an older failed release deploy after one.

## Installed client support

Keep accepting headerless JSON, explicit JSON and LKW v1. Preserve field names, types, signed
minor units, pagination and structured JSON error codes and HTTP statuses. Give new request
fields safe defaults when omitted. Run `cargo test --locked -p openbudget_kit_backend legacy_v1`
before deploying API changes. Keep the legacy fixtures independent of current client types.

For a breaking change, deploy a server that supports both contracts first. Ship and announce
the client migration and support deadline. Retire the old contract in a separate review only
after the support and rollback windows close and adoption data confirms no supported client
still needs it.

## Resend SMTP setup

Resend is the preferred production email provider, connected through standard SMTP. Verify the
sending domain in Resend, then create a sending-only API key scoped to that domain. Configure
`op://openbudget/runtime/OPENBUDGET_SMTP_URL` with
`smtps://resend:<URL-encoded-Resend-API-key>@smtp.resend.com:465` and
`op://openbudget/runtime/OPENBUDGET_MAIL_FROM` with the project-configured verified sender. See
the [Resend SMTP guide](https://resend.com/docs/send-with-smtp).

## Required GitHub environments

Configure both environments to allow only `main` and require whatever reviewer approval your
repository uses. The `production` deployment token is also passed by name from the release
workflow's guarded `workflow_call` job; manual secret sync and rotation remain limited to the
explicit `workflow_dispatch` operations below and always use `production-secrets`.

| Environment          | Secret                     | Purpose and scope                                                                                                                               |
| -------------------- | -------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| `production`         | `LEPTOSKIT_CLOUD_TOKEN`    | Project-specific deployment token for `openbudget`; used only by the deploy job.                                                                |
| `production-secrets` | `LEPTOSKIT_CLOUD_TOKEN`    | A **separate** project manage-scoped token for `openbudget`; used only by the secret sync job.                                                  |
| `production-secrets` | `OP_SERVICE_ACCOUNT_TOKEN` | 1Password service account that can read the `deployment` and `runtime` items in `openbudget`; each operation resolves only its selected fields. |

Do not reuse the deployment token as the project manage token. Do not add a `DATABASE_URL` secret:
LeptosKit Cloud manages the production database, and neither the workflow nor these profiles
declare, resolve, pass or sync a database URL.

The 1Password item `leptoskit-cloud-push` in `openbudget` holds LeptosKit Cloud's Apple push key for
Ifiok's own apps in that Apple team: the `.p8` key (`op://openbudget/leptoskit-cloud-push/auth_key`),
its key ID (`op://openbudget/leptoskit-cloud-push/key_id`) and the team ID
(`op://openbudget/leptoskit-cloud-push/team_id`). The isolated `push` profile declares all three.
Nothing reads it yet: no workflow resolves the profile and OpenBudget does not send push
notifications.

## Manual operations

Manual `workflow_dispatch` takes one `operation` choice. The same `deploy` job is also callable
by the guarded release workflow above, while the remaining operations run only on explicit manual
`workflow_dispatch` from `.github/workflows/production.yml@refs/heads/main`:

- **`deploy` (default).** Runs the `deploy` job in the `production` environment with a 120-minute
  timeout and invokes the pinned LeptosKit CLI only:

  ```sh
  lk cloud deploy --project openbudget --app-target web --environment production --url https://cloud.leptoskit.dev
  ```

  Before deploying, the step lists the environment's recent deployments with the pinned CLI and
  parses the response with `jq`:

  ```sh
  lk cloud deployments --project openbudget --environment production --url https://cloud.leptoskit.dev --json --limit 100
  ```

  It fails closed without printing the raw response on request failure, invalid JSON or an
  unexpected response shape, any unknown state, or any deployment in `queued`, `building`,
  `migrating` or `rolling_out`. Only the terminal states `live`, `superseded`, `failed` and
  `cancelled` let the deploy proceed. These are the LeptosKit 0.5.2 `DeploymentState` spellings
  (`state.state` in the JSON response). The deploy command follows the build and rollout to
  `live` without `--detach`; a non-zero result fails the step with a visible error. The deployment
  ID it reports must then head the listing: the newest deployment is `live`, it is the only live
  one, and nothing is in flight, unknown or malformed. The checked-out `HEAD` and workflow SHA must match the expected
  SHA before this step runs.

- **`sync-deployment-secret`.** Runs the independent, optional `sync-secrets` job in the
  `production-secrets` environment. It uses the existing isolated `deployment` profile mapping
  `op://openbudget/deployment/OPENCODE_API_KEY` to `OPENCODE_ZEN_API_KEY`:

  ```sh
  monosecret --reason "..." run --profile deployment --include OPENCODE_ZEN_API_KEY -- \
    lk cloud secret set OPENCODE_ZEN_API_KEY --from-env OPENCODE_ZEN_API_KEY \
      --url https://cloud.leptoskit.dev --project openbudget --environment production
  ```

- **`sync-mail-secrets`.** Explicitly selected manual sync of the existing SMTP mail backend only.
  It reuses the protected `sync-secrets` job in the `production-secrets` environment and uses the
  isolated `runtime_mail` profile, which resolves both fields in one `monosecret run` batch using
  repeated `--include` options:

  ```sh
  monosecret --reason "..." run --profile runtime_mail \
    --include OPENBUDGET_SMTP_URL --include OPENBUDGET_MAIL_FROM -- \
    bash -euo pipefail -c '... validate both, then lk cloud secret set ... --from-env ...'
  ```

  | Cloud secret           | 1Password reference                            |
  | ---------------------- | ---------------------------------------------- |
  | `OPENBUDGET_SMTP_URL`  | `op://openbudget/runtime/OPENBUDGET_SMTP_URL`  |
  | `OPENBUDGET_MAIL_FROM` | `op://openbudget/runtime/OPENBUDGET_MAIL_FROM` |

  Before the first `lk cloud secret set`, the child validates both raw values without trimming or
  normalizing them, rejecting leading/trailing whitespace and any control character. The SMTP URL
  must match one of these narrow production forms with a lowercase scheme:

  - `smtps://user:pass@dns-host[:port]` with an optional trailing `/` and no query (implicit TLS);
  - `smtp://user:pass@dns-host[:port]?tls=required` with an optional trailing `/` before
    `?tls=required` (explicit STARTTLS).

  Plaintext `smtp://` without `tls=required`, `tls=opportunistic`, `tls=none`, extra queries, paths,
  fragments, queries on `smtps://`, IPv6 literals and non-DNS hosts are rejected. Credentials are
  mandatory non-empty ASCII tokens (`A-Za-z0-9._~!$&()*+,;=-`) that may include valid `%HH` percent
  escapes; malformed percent escapes are rejected. A port, when present, must be decimal 1-65535.
  The sender must be a bare `local@domain` or a simple ASCII display name followed by
  `<local@domain>`, with no quotes, commas, angle brackets or controls. Display names use ASCII
  letters/digits plus `.`, `_` and `-`, with words separated by single spaces. Local parts use ASCII
  letters/digits plus `._%+-` with no leading, trailing or consecutive dots; domains use ASCII DNS
  labels and require a dot.

  If either value is empty or invalid, neither secret is written and the job fails. After
  validation, each value is exported alone to `lk cloud secret set ... --from-env ...` through the
  child environment only; values never appear in argv or logs. Raw `monosecret` and `lk` child
  output is suppressed and safe error messages are shown. If the first write fails, the second is
  not attempted; if the second write fails, the safe message distinguishes the partial result:
  `OPENBUDGET_SMTP_URL` was written while `OPENBUDGET_MAIL_FROM` failed. This operation does not
  resolve any other key, does not enable or configure the HTTP mail endpoint or webhook delivery,
  and never deploys on success or failure.

- **`rotate-signing-key`.** Explicitly selected rotation only. It uses the isolated `runtime`
  profile and `op://openbudget/runtime/OPENBUDGET_SIGNING_KEY`. Before the key is passed to `lk`,
  the step trims the value and rejects an empty/under-32-byte result or the public development
  default. The trimmed value is only passed through the child environment, never as an argument or
  log line:

  ```sh
  monosecret --reason "..." run --profile runtime --include OPENBUDGET_SIGNING_KEY -- \
    bash -euo pipefail -c '... validate and trim OPENBUDGET_SIGNING_KEY; exec lk cloud secret set ...'
  ```

The `runtime` profile does not inherit the local `default` profile or the `deployment` profile. It
contains only the signing-key reference and the env-only, ephemeral `OP_SERVICE_ACCOUNT_TOKEN`
needed to resolve it. The separate `runtime_mail` profile also does not inherit the local, deployment
or runtime profiles; it contains only the `OPENBUDGET_SMTP_URL` and `OPENBUDGET_MAIL_FROM`
references and the env-only, ephemeral `OP_SERVICE_ACCOUNT_TOKEN` needed to resolve them. The
workflow only reads the existing 1Password values; it never generates, rotates, writes or overwrites
the 1Password items. Nothing rotates the signing key automatically: `deploy`,
`sync-deployment-secret` and `sync-mail-secrets` never include `OPENBUDGET_SIGNING_KEY`, and the
signing-key step runs only when the operator explicitly selects `rotate-signing-key`. Never run
`rotate-signing-key` unless you intend to replace the Cloud production signing key with the value
already stored at `op://openbudget/runtime/OPENBUDGET_SIGNING_KEY`.

## Preflight prerequisites

The deploy and sync jobs depend on the secret-free `preflight` job, which now checks the production
files already present in this repository and fails closed before any credentialed job starts:

- the root Cloud Dockerfile is a non-empty regular file (not a symlink); a configured
  `[cloud].dockerfile` must be a relative path inside the repository, and absolute paths are
  rejected;
- `lk migrate --check` accepts `leptoskit.toml` at its current schema and validates the manifest;
- the manifest declares `[cloud].project = "openbudget"`, `[targets.web]`, and the Postgres
  `[targets.web.db]` database configuration (`dialect = "postgres"`);
- the production Rust reader implementation in `openbudget_kit_backend/src/reader` wires
  `OPENCODE_ZEN_API_KEY` (the deployment profile exports the uppercase name, while the local reader
  key is `opencodeZenApiKey`). The check ignores comments and test files such as `tests.rs`, and
  the existing Rust reader tests cover the Cloud/local selection behavior.

Preflight installs only the pinned `lk` CLI so it can run `lk migrate --check`; it uses no
environment or repository secrets.

## Security boundaries

- Pinned tools are installed once through the shared checked-in script
  [`.github/scripts/install-production-tools.sh`](../.github/scripts/install-production-tools.sh):
  LeptosKit `0.5.2` (`leptoskit-x86_64-unknown-linux-musl-v0.5.2.tar.gz`) and Monosecret `0.5.4`
  (`monosecret-x86_64-unknown-linux-gnu-v0.5.4.tar.gz`). Each download is SHA-256 checked and its
  `--version` output is verified before use. Preflight and deploy install only `lk`; the
  `sync-secrets` job passes `--with-monosecret` to install both tools.
- Checkout uses `persist-credentials: false`; preflight and tool installation run without any
  environment or repository secrets.
- Secrets are scoped to the individual `env:` block of the deploy or sync step only. They are
  never interpolated into `run` scripts, command arguments, logs, build steps or files.
- `lk cloud secret set` reads values with `--from-env`; values never appear in argv. Monosecret
  injects only the explicitly included key, and its ephemeral `OP_SERVICE_ACCOUNT_TOKEN` is
  scrubbed from the `lk` child process. The mail sync batch includes only `OPENBUDGET_SMTP_URL` and
  `OPENBUDGET_MAIL_FROM` with repeated `--include`, validates both raw values before the first
  write, suppresses raw monosecret and `lk` child errors, scopes one value to each `lk` invocation,
  distinguishes a second-write partial failure with a safe message, and never resolves or rotates
  any other key.
- The mail-only sync does not enable the HTTP mail endpoint or sync HTTP webhook settings; it only
  updates the two existing SMTP backend values. It is an independent manual operation and no job or
  step deploys when it succeeds or fails.
- The workflow runs only its checked-in pinned tool installer and inline verification/validation
  steps; it never builds the application, deploys from a pull request, deploys an ordinary push,
  or runs an app-controlled step with credentials. The automatic release path reuses the same
  `preflight` and `deploy` jobs, environment, pinned tools, exact-SHA checks and serialization as
  the manual path; it does not expose secret sync or rotation.
- No signing key is auto-rotated, and no deployment profile secret overwrites the signing key.
  The only update to `OPENBUDGET_SIGNING_KEY` is the explicitly selected manual rotation step, and
  it rejects a trimmed value shorter than 32 bytes or the development default before calling `lk`.

## Verification

The offline Bash test harness extracts and runs the workflow's actual Bash steps with dummy `lk`,
`monosecret`, `curl`, `tar` and checksum tools, checks the production profile and secret boundaries,
covers mail sync validation and failure paths, and runs `actionlint` when it is installed:

```sh
bash tests/test_production_workflow.sh
bash tests/test_release_gate.sh
actionlint .github/workflows/production.yml .github/workflows/release.yml
```

The harness does not contact GitHub, LeptosKit Cloud or 1Password and uses synthetic values only.
It covers the release-to-production and manual deploy paths, exact-SHA guards, stale releases,
retries, replayed or wrong deployment IDs, rollout verification failures and the negative guards for ordinary pushes, pull requests, invalid or unpublished releases and
manual secret sync/rotation. It is run by the existing CI workflow without secrets.
