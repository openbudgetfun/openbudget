# Production Cloud deployment and secret sync

Production operations run only through the manual, main-only GitHub Actions workflow
[`.github/workflows/production.yml`](../.github/workflows/production.yml). It never runs on
`push`, `pull_request` or a schedule, and every job also checks the repository, `workflow_dispatch`
and `refs/heads/main` before doing any work. A dispatch from another branch is skipped. The
workflow serializes production runs with `cancel-in-progress: false`, so duplicate in-progress
deployments cannot overlap.

## Resend SMTP setup

Resend is the preferred production email provider, connected through standard SMTP. Verify the
sending domain in Resend, then create a sending-only API key scoped to that domain. Configure
`op://openbudget/runtime/OPENBUDGET_SMTP_URL` with
`smtps://resend:<URL-encoded-Resend-API-key>@smtp.resend.com:465` and
`op://openbudget/runtime/OPENBUDGET_MAIL_FROM` with the project-configured verified sender. See
the [Resend SMTP guide](https://resend.com/docs/send-with-smtp).

## Required GitHub environments

Configure both environments to allow only `main` and require whatever reviewer approval your
repository uses:

| Environment          | Secret                     | Purpose and scope                                                                              |
| -------------------- | -------------------------- | ---------------------------------------------------------------------------------------------- |
| `production`         | `LEPTOSKIT_CLOUD_TOKEN`    | Project-specific deployment token for `openbudget`; used only by the deploy job.               |
| `production-secrets` | `LEPTOSKIT_CLOUD_TOKEN`    | A **separate** project manage-scoped token for `openbudget`; used only by the secret sync job. |
| `production-secrets` | `OP_SERVICE_ACCOUNT_TOKEN` | 1Password service account that can read the `deployment` and `runtime` items in `openbudget`.  |

Do not reuse the deployment token as the project manage token. Do not add a `DATABASE_URL` secret:
LeptosKit Cloud manages the production database, and neither the workflow nor these profiles
declare, resolve, pass or sync a database URL.

## Manual operations

`workflow_dispatch` takes one `operation` choice:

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
  `cancelled` let the deploy proceed. These are the LeptosKit 0.5.1 `DeploymentState` spellings
  (`state.state` in the JSON response).

- **`sync-deployment-secret`.** Runs the independent, optional `sync-secrets` job in the
  `production-secrets` environment. It uses the existing isolated `deployment` profile mapping
  `op://openbudget/deployment/OPENCODE_API_KEY` to `OPENCODE_ZEN_API_KEY`:

  ```sh
  monosecret --reason "..." run --profile deployment --include OPENCODE_ZEN_API_KEY -- \
    lk cloud secret set OPENCODE_ZEN_API_KEY --from-env OPENCODE_ZEN_API_KEY \
      --url https://cloud.leptoskit.dev --project openbudget --environment production
  ```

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
needed to resolve it. The workflow only reads the existing 1Password value; it never generates,
rotates, writes or overwrites the 1Password item. Nothing rotates the signing key automatically:
`deploy` and `sync-deployment-secret` never include `OPENBUDGET_SIGNING_KEY`, and the signing-key
step runs only when the operator explicitly selects `rotate-signing-key`. Never run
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
  LeptosKit `0.5.1` (`leptoskit-x86_64-unknown-linux-musl-v0.5.1.tar.gz`) and Monosecret `0.5.4`
  (`monosecret-x86_64-unknown-linux-gnu-v0.5.4.tar.gz`). Each download is SHA-256 checked and its
  `--version` output is verified before use. Preflight and deploy install only `lk`; the
  `sync-secrets` job passes `--with-monosecret` to install both tools.
- Checkout uses `persist-credentials: false`; preflight and tool installation run without any
  environment or repository secrets.
- Secrets are scoped to the individual `env:` block of the deploy or sync step only. They are
  never interpolated into `run` scripts, command arguments, logs, build steps or files.
- `lk cloud secret set` reads values with `--from-env`; values never appear in argv. Monosecret
  injects only the explicitly included key, and its ephemeral `OP_SERVICE_ACCOUNT_TOKEN` is
  scrubbed from the `lk` child process.
- The workflow runs only its checked-in pinned tool installer and inline verification/validation
  steps; it never builds the application, deploys from a pull request, or runs an app-controlled
  step with credentials.
- No signing key is auto-rotated, and no deployment profile secret overwrites the signing key.
  The only update to `OPENBUDGET_SIGNING_KEY` is the explicitly selected manual rotation step, and
  it rejects a trimmed value shorter than 32 bytes or the development default before calling `lk`.

## Verification

The offline Bash test harness extracts and runs the workflow's actual Bash steps with dummy `lk`,
`monosecret`, `curl`, `tar` and checksum tools, checks the production profile and secret boundaries,
and runs `actionlint` when it is installed:

```sh
bash tests/test_production_workflow.sh
actionlint .github/workflows/production.yml
```

The harness does not contact GitHub, LeptosKit Cloud or 1Password and uses synthetic values only.
It is run by the existing CI workflow without secrets.
