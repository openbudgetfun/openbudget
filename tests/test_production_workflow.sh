#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORKFLOW="$ROOT/.github/workflows/production.yml"
RELEASE_WORKFLOW="$ROOT/.github/workflows/release.yml"
INSTALLER="$ROOT/.github/scripts/install-production-tools.sh"
MONOSECRET="$ROOT/monosecret.toml"
DOCS="$ROOT/docs/production-deploy.md"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/openbudget-production-test.XXXXXXXX")"
trap 'rm -rf "$TMP"' EXIT

fail() {
	echo "FAIL: $*" >&2
	exit 1
}
contains() {
	case "$1" in
	*"$2"*) return 0 ;;
	*) return 1 ;;
	esac
}
need() {
	contains "$1" "$2" || fail "$3: missing [$2]"
}
forbid() {
	! contains "$1" "$2" || fail "$3: unexpected [$2]"
}
file_has() {
	grep -Fq -- "$2" "$1" || fail "$3: missing [$2] in $1"
}
file_lacks() {
	! grep -Fq -- "$2" "$1" || fail "$3: unexpected [$2] in $1"
}
expect_args() {
	local label="$1" expected="$2" actual
	shift 2
	actual="$(
		IFS='|'
		printf '%s' "$*"
	)"
	[ "$actual" = "$expected" ] || fail "$label argv mismatch: $actual"
}

step_run() {
	awk -v name="$1" '
    $0 == "      - name: " name { s = 1; next }
    s && /^      - / { exit }
    s && $0 == "        run: |" { r = 1; next }
    r {
      if ($0 == "") { print ""; next }
      if (substr($0, 1, 10) == "          ") { print substr($0, 11); next }
      exit
    }
    END { if (!s) exit 2 }
  ' "$WORKFLOW"
}
job_block() {
	awk -v job="$1" '
    $0 == "  " job ":" { on = 1 }
    on && /^  [A-Za-z0-9_-]+:/ && $0 != "  " job ":" { exit }
    on { print }
  ' "${2:-$WORKFLOW}"
}
record_args() {
	awk -v p="$1" -v w="$2" '
    $0 == "BEGIN " p { n++; on = (n == w); next }
    $0 == "END " p { on = 0; next }
    on && substr($0, 1, 4) == "ARG " { print substr($0, 5) }
    END { if (n < w) exit 3 }
  ' "$3"
}
record_env() {
	awk -v p="$1" -v w="$2" -v k="$3" '
    BEGIN { pre = "ENV " k "=" }
    $0 == "BEGIN " p { n++; on = (n == w); next }
    $0 == "END " p { on = 0; next }
    on && substr($0, 1, length(pre)) == pre { print substr($0, length(pre) + 1) }
    END { if (n < w) exit 3 }
  ' "$4"
}
blocks() {
	awk -v p="$1" '$0 == "BEGIN " p { n++ } END { print n + 0 }' "$2" 2>/dev/null || echo 0
}

# Static workflow, profile, installer and docs boundaries.
file_has "$WORKFLOW" "  workflow_dispatch:" "manual trigger"
file_has "$WORKFLOW" "  workflow_call:" "release deploy reusable call trigger"
file_has "$WORKFLOW" "      release_sha:" "reusable release SHA input"
file_has "$WORKFLOW" "        required: true" "reusable required inputs"
file_has "$WORKFLOW" "      LEPTOSKIT_CLOUD_TOKEN:" "reusable deploy token secret contract"
for bad in "  pull_request:" "  push:" "  schedule:" "  release:" "DATABASE_URL"; do
	file_lacks "$WORKFLOW" "$bad" "workflow guard"
done
file_has "$WORKFLOW" "default: deploy" "default operation"
file_has "$WORKFLOW" "          - deploy" "deploy operation preserved"
file_has "$WORKFLOW" "          - sync-deployment-secret" "deployment sync operation preserved"
file_has "$WORKFLOW" "          - sync-mail-secrets" "mail sync operation"
file_has "$WORKFLOW" "          - rotate-signing-key" "rotation operation preserved"
file_has "$WORKFLOW" "https://cloud.leptoskit.dev" "pinned cloud URL"
file_has "$WORKFLOW" "cancel-in-progress: false" "serialized production runs"
file_has "$WORKFLOW" "group: production-\${{ github.ref }}" "shared production serialization group"
file_has "$WORKFLOW" "inputs.operation == 'sync-mail-secrets'" "mail sync dispatch guard"
file_has "$WORKFLOW" "inputs.operation == 'sync-deployment-secret'" "deployment sync dispatch guard"
file_has "$WORKFLOW" "inputs.operation == 'rotate-signing-key'" "rotation dispatch guard"
file_has "$WORKFLOW" "bash .github/scripts/install-production-tools.sh" "shared installer"
[ "$(grep -Fc "bash .github/scripts/install-production-tools.sh" "$WORKFLOW")" -eq 3 ] || fail "all jobs must use shared installer"
for job in preflight deploy sync-secrets; do
	block="$(job_block "$job")"
	need "$block" "github.repository == 'openbudgetfun/openbudget'" "$job repo guard"
	need "$block" "github.ref == 'refs/heads/main'" "$job main guard"
	need "$block" "github.event_name == 'workflow_dispatch'" "$job dispatch guard"
done
[ "$(grep -Fc "needs: preflight" "$WORKFLOW")" -eq 2 ] || fail "environment jobs must need preflight"
[ "$(grep -Fc 'ref: ${{ inputs.release_sha || github.sha }}' "$WORKFLOW")" -eq 2 ] || fail "preflight and deploy must check out the exact release SHA"
[ "$(grep -Fc 'EXPECTED_SHA: ${{ inputs.release_sha || github.sha }}' "$WORKFLOW")" -eq 2 ] || fail "preflight and deploy must verify the expected release SHA"
[ "$(grep -Fc 'verify preflight checkout SHA' "$WORKFLOW")" -eq 1 ] || fail "preflight exact SHA verification step"
[ "$(grep -Fc 'verify deploy checkout SHA' "$WORKFLOW")" -eq 1 ] || fail "deploy exact SHA verification step"
for step in "verify preflight checkout SHA" "verify deploy checkout SHA"; do
	sha_script="$(step_run "$step")"
	for needle in '[[ ! $EXPECTED_SHA =~ ^[0-9a-f]{40}$ ]]' '$(git rev-parse HEAD)' 'expected production commit SHA is missing or malformed' 'checked out commit does not match expected production SHA' 'production deployment SHA must equal the workflow SHA'; do
		need "$sha_script" "$needle" "$step guard"
	done
done
deploy_job="$(job_block deploy)"
preflight_job="$(job_block preflight)"
sync_job="$(job_block sync-secrets)"
deploy_timeout="$(printf '%s\n' "$deploy_job" | awk '/timeout-minutes:/ { print $2; exit }')"
[ "$deploy_timeout" -gt 60 ] || fail "deploy timeout must exceed 60 minutes"
for bad in "monosecret" "OPENCODE_ZEN_API_KEY" "OPENBUDGET_SIGNING_KEY" "OPENBUDGET_SMTP_URL" "OPENBUDGET_MAIL_FROM" "OP_SERVICE_ACCOUNT_TOKEN" "sync-mail-secrets"; do
	forbid "$deploy_job" "$bad" "deploy scope"
done
forbid "$preflight_job" "monosecret" "preflight installs only lk"
forbid "$preflight_job" "OP_SERVICE_ACCOUNT_TOKEN" "preflight has no 1Password token"
need "$sync_job" "--with-monosecret" "sync installs monosecret"
need "$deploy_job" "name: production" "deploy environment"
need "$deploy_job" "inputs.operation == 'deploy'" "deploy operation guard preserved"
need "$deploy_job" "github.workflow_ref == 'openbudgetfun/openbudget/.github/workflows/production.yml@refs/heads/main'" "manual deploy workflow guard"
need "$deploy_job" "github.event_name == 'push'" "automatic deploy push guard"
need "$deploy_job" "github.workflow_ref == 'openbudgetfun/openbudget/.github/workflows/release.yml@refs/heads/main'" "automatic deploy release workflow guard"
need "$deploy_job" "inputs.release_sha != ''" "automatic deploy exact SHA input guard"
need "$deploy_job" "lk cloud deployments --project openbudget --environment production --url https://cloud.leptoskit.dev --json --limit 100" "deploy deployment-state check"
[ "$(printf '%s\n' "$deploy_job" | grep -Fc "lk cloud deployments --project openbudget --environment production --url https://cloud.leptoskit.dev --json --limit 100")" -eq 2 ] || fail "deploy must check deployment state before and after rollout"
need "$deploy_job" "production web rollout failed; release is not verified live" "deploy rollout failure visibility"
need "$deploy_job" "is not the newest and only live production deployment" "deploy rollout verification failure"
need "$deploy_job" "jq" "deploy deployment-state parser"
forbid "$deploy_job" "--detach" "deploy must follow rollout"
need "$preflight_job" "github.workflow_ref == 'openbudgetfun/openbudget/.github/workflows/production.yml@refs/heads/main'" "manual preflight workflow guard"
need "$preflight_job" "github.event_name == 'push'" "automatic preflight push guard"
need "$preflight_job" "github.workflow_ref == 'openbudgetfun/openbudget/.github/workflows/release.yml@refs/heads/main'" "automatic preflight release workflow guard"
need "$preflight_job" "inputs.release_sha != ''" "automatic preflight exact SHA input guard"
need "$sync_job" "name: production-secrets" "secret environment"
need "$sync_job" "inputs.operation == 'sync-mail-secrets'" "mail sync reuses sync-secrets job"
need "$sync_job" "github.workflow_ref == 'openbudgetfun/openbudget/.github/workflows/production.yml@refs/heads/main'" "manual secret workflow guard"
for bad in "lk cloud deploy --project" "github.event_name == 'push'" "inputs.release_sha" "github.workflow_ref == 'openbudgetfun/openbudget/.github/workflows/release.yml@refs/heads/main'"; do
	forbid "$sync_job" "$bad" "sync job stays manual-only"
done
for needle in "lk migrate --check" "absolute Dockerfile paths are rejected" "[targets.web.db]" "tests.rs"; do
	need "$preflight_job" "$needle" "preflight check"
done

# Release workflow calls production only after a verified release-push publication.
file_has "$RELEASE_WORKFLOW" "  push:" "release push trigger preserved"
file_has "$RELEASE_WORKFLOW" "    branches: [main]" "release main-only trigger"
file_lacks "$RELEASE_WORKFLOW" "  pull_request:" "release has no pull request trigger"
release_job="$(job_block release "$RELEASE_WORKFLOW")"
deploy_production_job="$(job_block deploy-production "$RELEASE_WORKFLOW")"
need "$release_job" "is_release_commit: \${{ steps.release_record.outputs.is_release_commit }}" "release output is_release_commit"
need "$release_job" "published: \${{ steps.release_record.outputs.published }}" "release output published"
need "$release_job" "sha: \${{ steps.release_record.outputs.sha }}" "release output exact SHA"
need "$deploy_production_job" "needs: release" "production deploy requires release publication job"
need "$deploy_production_job" "github.repository == 'openbudgetfun/openbudget'" "production deploy repo guard"
need "$deploy_production_job" "github.ref == 'refs/heads/main'" "production deploy main guard"
need "$deploy_production_job" "github.event_name == 'push'" "production deploy release-push guard"
need "$deploy_production_job" "needs.release.outputs.is_release_commit == 'true'" "production deploy authenticated release guard"
need "$deploy_production_job" "needs.release.outputs.published == 'true'" "production deploy successful publication guard"
need "$deploy_production_job" "needs.release.outputs.sha != ''" "production deploy nonempty SHA guard"
need "$deploy_production_job" "needs.release.outputs.sha == github.sha" "production deploy exact released SHA guard"
need "$deploy_production_job" "uses: ./.github/workflows/production.yml" "production deploy reuses production workflow"
need "$deploy_production_job" "release_sha: \${{ needs.release.outputs.sha }}" "production deploy passes released SHA"
need "$deploy_production_job" "LEPTOSKIT_CLOUD_TOKEN: \${{ secrets.LEPTOSKIT_CLOUD_TOKEN }}" "production deploy passes only deploy token secret"
need "$deploy_production_job" "permissions:" "production deploy least privilege permissions"
need "$deploy_production_job" "contents: read" "production deploy read-only repository permission"
need "$deploy_production_job" "actions: read" "production deploy retry history permission"
[ "$(printf '%s\n' "$deploy_production_job" | grep -Fc 'secrets.')" -eq 1 ] || fail "production deploy names exactly one secret"
forbid "$deploy_production_job" "github.token" "production deploy forwards no repository token"
need "$deploy_job" "actions: read" "deploy retry history permission"
need "$deploy_job" "deployments: read" "deploy deployment history permission"
need "$deploy_production_job" "deployments: read" "production deploy deployment history permission"
need "$deploy_job" "if: github.event_name == 'push'" "release authorization is automatic-only"
need "$deploy_job" "if: steps.release.outputs.skip != 'true'" "deploy honours a prior success"
[ "$(grep -n -F -- '- name: authorize automatic release deploy' "$WORKFLOW" | cut -d: -f1)" -lt \
	"$(grep -n -F -- '- name: deploy web production' "$WORKFLOW" | cut -d: -f1)" ] || fail "release must be authorized before deploy"
for bad in "workflow_dispatch" "recover_1_0_0" "OP_SERVICE_ACCOUNT_TOKEN" "secrets: inherit" "environment:" "monosecret"; do
	forbid "$deploy_production_job" "$bad" "production deploy guard scope"
done
[ "$(grep -Fc "uses: ./.github/workflows/production.yml" "$RELEASE_WORKFLOW")" -eq 1 ] || fail "only one production call in release workflow"
[ "$(grep -Fc "production.yml" "$RELEASE_WORKFLOW")" -eq 1 ] || fail "production workflow referenced once in release workflow"
for workflow in "$WORKFLOW" "$RELEASE_WORKFLOW"; do
	while IFS= read -r line; do
		case "$line" in
		*": \${{ secrets."*) ;;
		*) fail "secret interpolation outside a mapping in $workflow: $line" ;;
		esac
	done < <(grep -E "\$\{\{[[:space:]]*secrets\." "$workflow")
done
while IFS= read -r line; do
	case "$line" in
	*": \${{ secrets."*) ;;
	*) fail "secret interpolation outside a step env mapping: $line" ;;
	esac
done < <(grep -E "\$\{\{[[:space:]]*secrets\." "$WORKFLOW")
for pinned in \
	"https://github.com/leptoskit/leptoskit/releases/download/v0.5.2/leptoskit-x86_64-unknown-linux-musl-v0.5.2.tar.gz" \
	"2596a88f88cd434d5bed6408b0700a2a5ead84c65d40504611248bdc3a8e2cc1" \
	"https://github.com/ifiokjr/monosecret/releases/download/v0.5.4/monosecret-x86_64-unknown-linux-gnu-v0.5.4.tar.gz" \
	"f7e74c520b04e198f7dd93334beefe8f3e061e346831b0e344469bd58bb7f1e7" \
	"leptoskit 0.5.2" "monosecret 0.5.4"; do
	file_has "$INSTALLER" "$pinned" "installer pin"
done
[ "$(grep -Fc 'sha256sum --check --status' "$INSTALLER")" -eq 2 ] || fail "both archives need SHA checks"
runtime_section="$(awk '/^\[profiles\.runtime\.defaults\]$/ { f = 1 } /^\[profiles\.runtime_mail\.defaults\]$/ { f = 0 } f { print }' "$MONOSECRET")"
mail_section="$(awk '/^\[profiles\.runtime_mail\.defaults\]$/ { f = 1 } f { print }' "$MONOSECRET")"
deployment_section="$(awk '/^\[profiles\.deployment\.defaults\]$/ { f = 1 } /^\[profiles\.push\.defaults\]$/ { f = 0 } f { print }' "$MONOSECRET")"
push_section="$(awk '/^\[profiles\.push\.defaults\]$/ { f = 1 } /^\[profiles\.runtime\.defaults\]$/ { f = 0 } f { print }' "$MONOSECRET")"
need "$runtime_section" "inherit = false" "runtime isolation"
need "$runtime_section" 'ref = { item = "runtime", field = "OPENBUDGET_SIGNING_KEY" }' "runtime key ref"
for bad in "OPENCODE_ZEN_API_KEY" "DATABASE_URL" "OPENBUDGET_SMTP_URL" "OPENBUDGET_MAIL_FROM"; do
	forbid "$runtime_section" "$bad" "runtime isolation"
done
need "$mail_section" "inherit = false" "mail profile isolation"
need "$mail_section" "required = true" "mail profile required fields"
need "$mail_section" 'providers = ["openbudget_1password"]' "mail profile provider"
need "$mail_section" 'ref = { item = "runtime", field = "OPENBUDGET_SMTP_URL" }' "mail profile SMTP ref"
need "$mail_section" 'ref = { item = "runtime", field = "OPENBUDGET_MAIL_FROM" }' "mail profile sender ref"
need "$mail_section" 'providers = ["env"]' "mail profile env-only token"
need "$mail_section" "ephemeral = true" "mail profile ephemeral token"
for bad in "OPENCODE_ZEN_API_KEY" "OPENBUDGET_SIGNING_KEY" "DATABASE_URL" \
	"OPENBUDGET_MAIL_SECRET" "OPENBUDGET_MAIL_WEBHOOK_URL" "OPENBUDGET_MAIL_WEBHOOK_SECRET"; do
	forbid "$mail_section" "$bad" "mail profile isolation"
done
[ "$(printf '%s\n' "$mail_section" | grep -Fc "ref = {")" -eq 2 ] || fail "mail profile must resolve exactly two 1Password refs"
need "$deployment_section" "inherit = false" "deployment isolation"
need "$deployment_section" 'ref = { item = "deployment", field = "OPENCODE_API_KEY" }' "deployment reader ref"
for bad in "OPENBUDGET_SIGNING_KEY" "DATABASE_URL" "OPENBUDGET_SMTP_URL" "OPENBUDGET_MAIL_FROM"; do
	forbid "$deployment_section" "$bad" "deployment isolation"
done
need "$push_section" "inherit = false" "push profile isolation"
need "$push_section" "required = true" "push profile required fields"
need "$push_section" 'providers = ["openbudget_1password"]' "push profile provider"
need "$push_section" 'ref = { item = "leptoskit-cloud-push", field = "auth_key" }' "push profile key ref"
need "$push_section" 'ref = { item = "leptoskit-cloud-push", field = "key_id" }' "push profile key ID ref"
need "$push_section" 'ref = { item = "leptoskit-cloud-push", field = "team_id" }' "push profile team ref"
need "$push_section" 'providers = ["env"]' "push profile env-only token"
need "$push_section" "ephemeral = true" "push profile ephemeral token"
[ "$(printf '%s\n' "$push_section" | grep -Fc "ref = {")" -eq 3 ] || fail "push profile must resolve exactly three 1Password refs"
for bad in "until they exist" "separate work" "still needs runtime tests"; do
	file_lacks "$DOCS" "$bad" "docs prerequisites/tooling"
done
for needle in "lk migrate --check" "120-minute" "install-production-tools.sh" \
	"lk cloud deployments" "queued" "building" "migrating" "rolling_out" \
	"live" "superseded" "failed" "cancelled" "jq" "sync-mail-secrets" \
	"op://openbudget/runtime/OPENBUDGET_SMTP_URL" "op://openbudget/runtime/OPENBUDGET_MAIL_FROM" \
	"runtime_mail" "HTTP mail endpoint" "before the first" \
	"smtps://user:pass@dns-host[:port]" "smtp://user:pass@dns-host[:port]?tls=required" \
	"malformed percent escapes" "tls=opportunistic" "tls=none" 'repeated `--include`' \
	"partial result" 'Raw `monosecret` and `lk` child' \
	"Release-to-production automation" "workflow_call" "published=true" \
	"inputs.release_sha || github.sha" "github.workflow_ref" \
	"ordinary pushes" "failed or incomplete publications" \
	"without \`--detach\`" "newest deployment is \`live\`" \
	"authorize automatic release deploy" "releases/latest" "deployment ID" \
	"deployment history" "lk cloud deploy\` run outside" \
	"duplicate tags or releases" "tests/test_release_gate.sh"; do
	file_has "$DOCS" "$needle" "docs preflight/security"
done
if command -v actionlint >/dev/null 2>&1; then
	actionlint -no-color "$WORKFLOW" "$RELEASE_WORKFLOW" || fail "actionlint rejected production or release workflow"
fi

# Shared installer with dummy download/checksum/archive tools.
mkdir -p "$TMP/install-bin" "$TMP/install-runner"
cat >"$TMP/install-bin/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
out=""
url=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --output) out="${2:-}"; shift 2 ;;
    --retry | --proto) shift 2 ;;
    --fail | --silent | --show-error | --location | --tlsv1.2) shift ;;
    *) url="$1"; shift ;;
  esac
done
printf '%s\n' "$url" >> "${MOCK_LOG:?}"
printf 'dummy archive\n' > "$out"
EOF
cat >"$TMP/install-bin/sha256sum" <<'EOF'
#!/usr/bin/env bash
cat >/dev/null
exit "${MOCK_SHA_EXIT:-0}"
EOF
cat >"$TMP/install-bin/tar" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
dir=""
member=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    -xzf) shift 2 ;;
    -C) dir="${2:-}"; shift 2 ;;
    *) member="$1"; shift ;;
  esac
done
case "$member" in
  lk) printf '%s\n' '#!/usr/bin/env bash' "printf 'leptoskit 0.5.2\\n'" > "$dir/lk" ;;
  monosecret) printf '%s\n' '#!/usr/bin/env bash' "printf 'monosecret 0.5.4\\n'" > "$dir/monosecret" ;;
  *) exit 3 ;;
esac
EOF
chmod +x "$TMP/install-bin/curl" "$TMP/install-bin/sha256sum" "$TMP/install-bin/tar"

run_installer() {
	local label="$1"
	shift
	: >"$TMP/urls"
	: >"$TMP/github-path"
	if ! (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/github-path" RUNNER_TEMP="$TMP/install-runner" MOCK_LOG="$TMP/urls" bash "$INSTALLER" "$@") >"$TMP/install.out" 2>&1; then
		cat "$TMP/install.out" >&2
		fail "installer failed for $label"
	fi
	install_bin="$(tail -n 1 "$TMP/github-path")"
	[ -d "$install_bin" ] || fail "installer did not publish tools for $label"
}
run_installer "deploy lk only"
install_out="$(cat "$TMP/install.out")"
need "$install_out" "leptoskit 0.5.2" "installer lk version"
forbid "$install_out" "monosecret" "deploy installer output"
urls="$(cat "$TMP/urls")"
need "$urls" "leptoskit-x86_64-unknown-linux-musl-v0.5.2.tar.gz" "deploy lk download"
forbid "$urls" "monosecret" "deploy monosecret download"
[ "$(wc -l <"$TMP/urls")" -eq 1 ] || fail "deploy must fetch one archive"
deploy_bin="$install_bin"
[ -x "$deploy_bin/lk" ] || fail "lk not installed"
[ ! -e "$deploy_bin/monosecret" ] || fail "monosecret installed for deploy"
run_installer "sync tools" --with-monosecret
need "$(cat "$TMP/install.out")" "monosecret 0.5.4" "sync installer output"
file_has "$TMP/urls" "leptoskit-x86_64-unknown-linux-musl-v0.5.2.tar.gz" "sync lk download"
file_has "$TMP/urls" "monosecret-x86_64-unknown-linux-gnu-v0.5.4.tar.gz" "sync monosecret download"
[ "$(wc -l <"$TMP/urls")" -eq 2 ] || fail "sync must fetch two archives"
[ -x "$install_bin/monosecret" ] || fail "monosecret not installed for sync"
: >"$TMP/fail-github-path"
if (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/fail-github-path" RUNNER_TEMP="$TMP/install-runner" MOCK_LOG="$TMP/bad-urls" MOCK_SHA_EXIT=1 bash "$INSTALLER") >"$TMP/bad.out" 2>&1; then
	fail "installer accepted failed checksum"
fi
need "$(cat "$TMP/bad.out")" "SHA-256 verification failed" "installer checksum failure"
[ ! -s "$TMP/fail-github-path" ] || fail "installer published after checksum failure"

# Dummy lk and monosecret that record calls and execute monosecret's child.
mock_bin="$TMP/mock-bin"
mkdir -p "$mock_bin"
cat >"$mock_bin/lk" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
{
  printf 'BEGIN lk\n'
  for arg in "$@"; do printf 'ARG %s\n' "$arg"; done
  for name in LEPTOSKIT_CLOUD_TOKEN OPENCODE_ZEN_API_KEY OPENBUDGET_SIGNING_KEY OPENBUDGET_SMTP_URL OPENBUDGET_MAIL_FROM OPENBUDGET_MAIL_SECRET OPENBUDGET_MAIL_WEBHOOK_URL OPENBUDGET_MAIL_WEBHOOK_SECRET OP_SERVICE_ACCOUNT_TOKEN DATABASE_URL; do
    printf 'ENV %s=%s\n' "$name" "${!name-}"
  done
  printf 'END lk\n'
} >> "${MOCK_RECORD:?}"
if [ "${MOCK_MIGRATE_FAIL:-0}" = 1 ] && [ "${1:-} ${2:-}" = "migrate --check" ]; then exit 7; fi
if [ "${MOCK_SECRET_SET_FAIL:-0}" = 1 ] && [ "${1:-} ${2:-} ${3:-}" = "cloud secret set" ]; then
  printf 'RAW_LK_CHILD_ERROR_SENTINEL %s %s %s\n' "${LEPTOSKIT_CLOUD_TOKEN-}" "${OPENBUDGET_SMTP_URL-}" "${OPENBUDGET_MAIL_FROM-}" >&2
  printf 'RAW_LK_CHILD_STDOUT_SENTINEL\n'
  exit 8
fi
if [ -n "${MOCK_SECRET_SET_FAIL_NAME:-}" ] && [ "${1:-} ${2:-} ${3:-} ${4:-}" = "cloud secret set ${MOCK_SECRET_SET_FAIL_NAME}" ]; then
  printf 'RAW_LK_CHILD_ERROR_SENTINEL %s %s %s\n' "${LEPTOSKIT_CLOUD_TOKEN-}" "${OPENBUDGET_SMTP_URL-}" "${OPENBUDGET_MAIL_FROM-}" >&2
  printf 'RAW_LK_CHILD_STDOUT_SENTINEL\n'
  exit 8
fi
if [ "${1:-} ${2:-}" = "cloud deployments" ]; then
  if [ -f "$MOCK_RECORD.deployed" ] && [ "${MOCK_POST_DEPLOYMENTS_OUTPUT+set}" = set ]; then
    printf '%s\n' "$MOCK_POST_DEPLOYMENTS_OUTPUT"
  elif [ -f "$MOCK_RECORD.deployed" ] && [ "${MOCK_DEPLOYMENTS_OUTPUT+set}" != set ]; then
    printf '%s\n' '[{"id":"synthetic-new-id","state":{"state":"live"}},{"id":"synthetic-deployment-id","state":{"state":"superseded"}}]'
  elif [ "${MOCK_DEPLOYMENTS_OUTPUT+set}" = set ]; then
    printf '%s\n' "$MOCK_DEPLOYMENTS_OUTPUT"
  else
    printf '%s\n' '[{"id":"synthetic-deployment-id","number":1,"state":{"state":"live"}}]'
  fi
  if [ -n "${MOCK_DEPLOYMENTS_STDERR:-}" ]; then
    printf '%s\n' "$MOCK_DEPLOYMENTS_STDERR" >&2
  fi
  exit "${MOCK_DEPLOYMENTS_EXIT:-0}"
fi
if [ "${1:-} ${2:-}" = "cloud deploy" ]; then
  if [ "${MOCK_DEPLOY_FAIL:-0}" = 1 ]; then
    printf 'RAW_DEPLOY_FAILURE_SENTINEL\n' >&2
    exit 9
  fi
  : >"$MOCK_RECORD.deployed"
  if [ "${MOCK_DEPLOY_RESULT+set}" = set ]; then
    printf '%s\n' "$MOCK_DEPLOY_RESULT"
  else
    printf '%s\n' '{"deployment":{"id":"synthetic-new-id","project":"openbudget","environment":"production","state":{"state":"live"}},"url":null}'
  fi
  exit 0
fi
exit 0
EOF
cat >"$mock_bin/monosecret" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
{
  printf 'BEGIN monosecret\n'
  for arg in "$@"; do printf 'ARG %s\n' "${arg//$'\n'/\\n}"; done
  printf 'END monosecret\n'
} >> "${MOCK_RECORD:?}"
args=("$@")
separator=-1
profile=""
reason=""
includes=()
for ((i = 0; i < ${#args[@]}; i++)); do
  case "${args[$i]}" in
    --) separator=$i; break ;;
    --profile) profile="${args[$((i + 1))]:-}"; i=$((i + 1)) ;;
    --include)
      raw="${args[$((i + 1))]:-}"
      IFS=, read -r -a parts <<< "$raw"
      includes+=("${parts[@]}")
      i=$((i + 1))
      ;;
    --reason) reason="${args[$((i + 1))]:-}"; i=$((i + 1)) ;;
  esac
done
[ "$separator" -gt 0 ] && [ -n "$reason" ] && [ -n "$profile" ] && [ "${#includes[@]}" -gt 0 ] || exit 4
command=("${args[@]:$((separator + 1))}")
[ "${#command[@]}" -gt 0 ] || exit 4
if [ "${MOCK_MONOSECRET_FAIL:-0}" = 1 ]; then
  printf 'RAW_MONOSECRET_ERROR_SENTINEL %s %s %s\n' "${OP_SERVICE_ACCOUNT_TOKEN-}" "${MOCK_SMTP_URL-}" "${MOCK_MAIL_FROM-}" >&2
  printf 'RAW_MONOSECRET_STDOUT_SENTINEL\n'
  exit 9
fi
case "$profile" in
  deployment)
    [ "${#includes[@]}" -eq 1 ] && [ "${includes[0]}" = "OPENCODE_ZEN_API_KEY" ] || exit 5
    value="${MOCK_DEPLOYMENT_KEY-synthetic-deployment-reader-key}"
    (
      unset OP_SERVICE_ACCOUNT_TOKEN OPENCODE_ZEN_API_KEY OPENBUDGET_SIGNING_KEY OPENBUDGET_SMTP_URL OPENBUDGET_MAIL_FROM OPENBUDGET_MAIL_SECRET OPENBUDGET_MAIL_WEBHOOK_URL OPENBUDGET_MAIL_WEBHOOK_SECRET
      export "${includes[0]}=$value"
      exec "${command[@]}"
    )
    ;;
  runtime)
    [ "${#includes[@]}" -eq 1 ] && [ "${includes[0]}" = "OPENBUDGET_SIGNING_KEY" ] || exit 5
    if [ "${MOCK_SIGNING_KEY+set}" = set ]; then value="$MOCK_SIGNING_KEY"; else value="synthetic-runtime-signing-key-0123456789abcdef"; fi
    (
      unset OP_SERVICE_ACCOUNT_TOKEN OPENCODE_ZEN_API_KEY OPENBUDGET_SIGNING_KEY OPENBUDGET_SMTP_URL OPENBUDGET_MAIL_FROM OPENBUDGET_MAIL_SECRET OPENBUDGET_MAIL_WEBHOOK_URL OPENBUDGET_MAIL_WEBHOOK_SECRET
      export OPENBUDGET_SIGNING_KEY="$value"
      exec "${command[@]}"
    )
    ;;
  runtime_mail)
    [ "${#includes[@]}" -eq 2 ] || exit 5
    [ "${includes[0]}" = "OPENBUDGET_SMTP_URL" ] || exit 5
    [ "${includes[1]}" = "OPENBUDGET_MAIL_FROM" ] || exit 5
    smtp_value="${MOCK_SMTP_URL-smtps://mailer:synthetic-smtp-password@smtp.example.com}"
    from_value="${MOCK_MAIL_FROM-OpenBudget Invoices <invoices@openbudget.fun>}"
    (
      unset OP_SERVICE_ACCOUNT_TOKEN OPENCODE_ZEN_API_KEY OPENBUDGET_SIGNING_KEY OPENBUDGET_SMTP_URL OPENBUDGET_MAIL_FROM OPENBUDGET_MAIL_SECRET OPENBUDGET_MAIL_WEBHOOK_URL OPENBUDGET_MAIL_WEBHOOK_SECRET DATABASE_URL
      export OPENBUDGET_SMTP_URL="$smtp_value"
      export OPENBUDGET_MAIL_FROM="$from_value"
      exec "${command[@]}"
    )
    ;;
  *) exit 5 ;;
esac
EOF
chmod +x "$mock_bin/lk" "$mock_bin/monosecret"

preflight_script="$(step_run "verify production prerequisites")"
preflight_sha_script="$(step_run "verify preflight checkout SHA")"
deploy_sha_script="$(step_run "verify deploy checkout SHA")"
deploy_script="$(step_run "deploy web production")"
sync_script="$(step_run "sync deployment reader key from deployment profile")"
mail_sync_script="$(step_run "explicitly sync SMTP mail settings from isolated runtime mail profile")"
rotate_script="$(step_run "explicitly rotate signing key from isolated runtime profile")"
for script_name in preflight_script preflight_sha_script deploy_sha_script deploy_script sync_script mail_sync_script rotate_script; do
	[ -n "${!script_name}" ] || fail "could not extract $script_name from workflow"
done

# Exact release SHA checkout verification: positive and negative failure modes.
sha_repo="$TMP/sha-repo"
mkdir -p "$sha_repo"
git -C "$sha_repo" init -q -b main
git -C "$sha_repo" config user.name "OpenBudget Test"
git -C "$sha_repo" config user.email "test@example.invalid"
printf 'synthetic release\n' >"$sha_repo/release.txt"
git -C "$sha_repo" add release.txt
git -C "$sha_repo" commit -qm "synthetic release"
good_sha="$(git -C "$sha_repo" rev-parse HEAD)"
for sha_script in "$preflight_sha_script" "$deploy_sha_script"; do
	if ! (
		cd "$sha_repo"
		EXPECTED_SHA="$good_sha" GITHUB_SHA="$good_sha" bash -c "$sha_script"
	) >"$TMP/sha-ok.out" 2>&1; then
		cat "$TMP/sha-ok.out" >&2
		fail "exact SHA verification rejected matching release SHA"
	fi
	[ ! -s "$TMP/sha-ok.out" ] || fail "exact SHA verification printed unexpected output"
	expect_sha_failure() {
		local label="$1" needle="$2" expected_sha="$3" github_sha="$4"
		if (
			cd "$sha_repo"
			EXPECTED_SHA="$expected_sha" GITHUB_SHA="$github_sha" bash -c "$sha_script"
		) >"$TMP/sha-fail.out" 2>&1; then
			fail "exact SHA verification unexpectedly passed: $label"
		fi
		need "$(cat "$TMP/sha-fail.out")" "$needle" "exact SHA verification failure: $label"
	}
	expect_sha_failure "missing expected SHA" "missing or malformed" "" "$good_sha"
	expect_sha_failure "malformed expected SHA" "missing or malformed" "not-a-sha" "$good_sha"
	expect_sha_failure "wrong checkout SHA" "checked out commit does not match" "0123456789abcdef0123456789abcdef01234567" "0123456789abcdef0123456789abcdef01234567"
	expect_sha_failure "workflow SHA mismatch" "must equal the workflow SHA" "$good_sha" "0123456789abcdef0123456789abcdef01234567"
done
for bad in "OPENCODE_ZEN_API_KEY" "OPENBUDGET_SIGNING_KEY" "DATABASE_URL" \
	"OPENBUDGET_MAIL_SECRET" "OPENBUDGET_MAIL_WEBHOOK_URL" "OPENBUDGET_MAIL_WEBHOOK_SECRET" \
	"lk cloud deploy"; do
	forbid "$mail_sync_script" "$bad" "mail sync step scope"
done
[ "$(printf '%s\n' "$mail_sync_script" | grep -Fc "lk cloud secret set")" -eq 2 ] || fail "mail sync must write exactly two secrets"
[ "$(printf '%s\n' "$mail_sync_script" | grep -Fc -- "--from-env")" -eq 2 ] || fail "mail sync must use --from-env for both writes"

# Preflight against actual repository files and fail-closed fixtures.
if ! (cd "$ROOT" && PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/actual.record" bash -c "$preflight_script") >"$TMP/actual.out" 2>&1; then
	cat "$TMP/actual.out" >&2
	fail "preflight failed on actual repository files"
fi
need "$(cat "$TMP/actual.out")" "OPENCODE_ZEN_API_KEY production reader wiring" "actual preflight success"
mapfile -t migrate_args < <(record_args lk 1 "$TMP/actual.record")
expect_args "preflight migrate check" "migrate|--check" "${migrate_args[@]}"

make_fixture() {
	local dir="$1"
	rm -rf "$dir"
	mkdir -p "$dir/openbudget_kit_backend/src/reader"
	printf 'FROM scratch\n' >"$dir/Dockerfile"
	cat >"$dir/leptoskit.toml" <<'EOF'
schema_version = 0

[cloud]
project = "openbudget"
dockerfile = "Dockerfile"

[targets.web]
frontend = "product"
platform = "web"

[targets.web.db]
dialect = "postgres"
crate = "openbudget-db"
features = ["postgres"]
migrations = "migrations"
url_env = "DATABASE_URL"
EOF
	printf 'const CLOUD_OPENCODE_KEY: &str = "OPENCODE_ZEN_API_KEY";\n' >"$dir/openbudget_kit_backend/src/reader/mod.rs"
}
fixture="$TMP/fixture"
run_fixture_preflight() {
	(cd "$fixture" && PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/fixture.record" bash -c "$preflight_script")
}
make_fixture "$fixture"
if ! run_fixture_preflight >"$TMP/fixture.out" 2>&1; then
	cat "$TMP/fixture.out" >&2
	fail "preflight rejected valid fixture"
fi
need "$(cat "$TMP/fixture.out")" "OPENCODE_ZEN_API_KEY production reader wiring" "fixture success"
expect_failure() {
	local label="$1" needle="$2" mutation="$3"
	make_fixture "$fixture"
	(cd "$fixture" && eval "$mutation")
	: >"$TMP/fixture.record"
	if run_fixture_preflight >"$TMP/fixture.out" 2>&1; then
		fail "preflight unexpectedly passed: $label"
	fi
	need "$(cat "$TMP/fixture.out")" "$needle" "preflight failure: $label"
}
expect_failure "missing Dockerfile" "root Cloud Dockerfile" "rm Dockerfile"
expect_failure "empty Dockerfile" "root Cloud Dockerfile" ": > Dockerfile"
expect_failure "symlink Dockerfile" "symlink" "rm Dockerfile && printf 'FROM scratch\n' > real && ln -s real Dockerfile"
expect_failure "absolute Dockerfile" "absolute Dockerfile" "sed -i 's#dockerfile = \"Dockerfile\"#dockerfile = \"/Dockerfile\"#' leptoskit.toml"
expect_failure "traversal Dockerfile" "stay inside the repository" "sed -i 's#dockerfile = \"Dockerfile\"#dockerfile = \"../Dockerfile\"#' leptoskit.toml"
expect_failure "missing cloud table" "missing [cloud]" "sed -i '/^\[cloud\]$/,/^$/d' leptoskit.toml"
expect_failure "wrong project" "project" "sed -i 's#project = \"openbudget\"#project = \"other\"#' leptoskit.toml"
expect_failure "missing web target" "[targets.web]" "sed -i '/^\[targets.web\]$/,/^$/d' leptoskit.toml"
expect_failure "missing postgres target" "[targets.web.db]" "sed -i '/^\[targets.web.db\]$/,/^$/d' leptoskit.toml"
expect_failure "sqlite target" "postgres" "sed -i 's#dialect = \"postgres\"#dialect = \"sqlite\"#' leptoskit.toml"
expect_failure "missing reader wiring" "OPENCODE_ZEN_API_KEY reader wiring" "printf 'const OPENCODE_KEY: &str = \"opencodeZenApiKey\";\n' > openbudget_kit_backend/src/reader/mod.rs"
expect_failure "reader wiring only in tests" "OPENCODE_ZEN_API_KEY reader wiring" "printf 'const OPENCODE_KEY: &str = \"opencodeZenApiKey\";\n' > openbudget_kit_backend/src/reader/mod.rs && printf 'const TEST_KEY: &str = \"OPENCODE_ZEN_API_KEY\";\n' > openbudget_kit_backend/src/reader/tests.rs"
expect_failure "commented reader wiring" "OPENCODE_ZEN_API_KEY reader wiring" "printf '// const CLOUD_OPENCODE_KEY: &str = \"OPENCODE_ZEN_API_KEY\";\n' > openbudget_kit_backend/src/reader/mod.rs"
make_fixture "$fixture"
rm "$fixture/Dockerfile"
printf 'FROM scratch\n' >"$fixture/Containerfile"
sed -i 's#dockerfile = "Dockerfile"#dockerfile = "Containerfile"#' "$fixture/leptoskit.toml"
run_fixture_preflight >"$TMP/fixture.out" 2>&1 || {
	cat "$TMP/fixture.out" >&2
	fail "preflight rejected relative custom Dockerfile"
}
make_fixture "$fixture"
: >"$TMP/fixture.record"
if (cd "$fixture" && PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/fixture.record" MOCK_MIGRATE_FAIL=1 bash -c "$preflight_script") >"$TMP/fixture.out" 2>&1; then
	fail "preflight ignored lk migrate --check failure"
fi
need "$(cat "$TMP/fixture.out")" "lk migrate --check" "migrate check failure"

# Deploy: deployment-state guard, scoped token, pinned explicit command, rollout verification.
deployment_list_expectation="cloud|deployments|--project|openbudget|--environment|production|--url|https://cloud.leptoskit.dev|--json|--limit|100"
deployment_deploy_expectation="cloud|deploy|--project|openbudget|--app-target|web|--environment|production|--url|https://cloud.leptoskit.dev|--json"
deploy_record="$TMP/deploy.record"
# Usage: run_deploy [VAR=value ...]. Runs as a manual dispatch would: no release inputs or gh.
run_deploy() {
	rm -f "$deploy_record" "$deploy_record.deployed"
	: >"$deploy_record"
	(
		cd "$TMP"
		env PATH="$mock_bin:$PATH" MOCK_RECORD="$deploy_record" LEPTOSKIT_CLOUD_TOKEN="synthetic-deploy-token" \
			MOCK_DEPLOYMENTS_STDERR="RAW_STDERR_SENTINEL" "$@" bash -c "$deploy_script"
	) >"$TMP/deploy.out" 2>&1
}
# Usage: expect_deploy_failure label needle lk_calls [VAR=value ...]
expect_deploy_failure() {
	local label="$1" needle="$2" calls="$3" output raw
	shift 3
	if run_deploy "$@"; then
		fail "deploy unexpectedly passed: $label"
	fi
	output="$(cat "$TMP/deploy.out")"
	need "$output" "$needle" "$label"
	for raw in "RAW_PAYLOAD_SENTINEL" "RAW_STDERR_SENTINEL" "synthetic-deploy-token" "verified live."; do
		forbid "$output" "$raw" "deploy output: $label"
	done
	[ "$(blocks lk "$deploy_record")" -eq "$calls" ] || fail "$label: expected $calls lk calls"
}
state_of() {
	printf '{"id":"%s","state":{"state":"%s"}}' "$1" "$2"
}
result_of() {
	printf '{"deployment":{"id":"%s","project":"%s","environment":"%s","state":{"state":"%s"}}}' "$@"
}

run_deploy || {
	cat "$TMP/deploy.out" >&2
	fail "deploy step failed"
}
need "$(cat "$TMP/deploy.out")" "Production deployment synthetic-new-id verified live." "deploy success"
for raw in "synthetic-deploy-token" "RAW_STDERR_SENTINEL"; do
	forbid "$(cat "$TMP/deploy.out")" "$raw" "deploy output"
done
[ "$(blocks lk "$deploy_record")" -eq 3 ] || fail "deploy must list deployments, deploy once, then verify rollout"
mapfile -t list_args < <(record_args lk 1 "$deploy_record")
expect_args "deploy list" "$deployment_list_expectation" "${list_args[@]}"
mapfile -t deploy_args < <(record_args lk 2 "$deploy_record")
expect_args "deploy" "$deployment_deploy_expectation" "${deploy_args[@]}"
mapfile -t post_list_args < <(record_args lk 3 "$deploy_record")
expect_args "deploy rollout verification list" "$deployment_list_expectation" "${post_list_args[@]}"
for block in 1 2 3; do
	[ "$(record_env lk "$block" LEPTOSKIT_CLOUD_TOKEN "$deploy_record")" = "synthetic-deploy-token" ] || fail "deploy token env block $block"
	[ -z "$(record_env lk "$block" OPENBUDGET_SIGNING_KEY "$deploy_record")" ] || fail "deploy signing key leak block $block"
done
expect_deploy_failure "missing token" "must provide LEPTOSKIT_CLOUD_TOKEN" 0 LEPTOSKIT_CLOUD_TOKEN=

expect_deploy_failure "list request failure" "failed to list production deployments" 1 \
	MOCK_DEPLOYMENTS_OUTPUT="[$(state_of RAW_PAYLOAD_SENTINEL live)]" MOCK_DEPLOYMENTS_EXIT=7
expect_deploy_failure "invalid list JSON" "not valid JSON" 1 MOCK_DEPLOYMENTS_OUTPUT='[{"RAW_PAYLOAD_SENTINEL":'
expect_deploy_failure "unexpected list shape" "unexpected response shape" 1 \
	MOCK_DEPLOYMENTS_OUTPUT='{"RAW_PAYLOAD_SENTINEL":{"state":{"state":"live"}}}'
expect_deploy_failure "malformed list entry" "unexpected response shape" 1 \
	MOCK_DEPLOYMENTS_OUTPUT='[{"id":"RAW_PAYLOAD_SENTINEL","state":"live"}]'
expect_deploy_failure "unknown state" "unknown state" 1 \
	MOCK_DEPLOYMENTS_OUTPUT="[$(state_of RAW_PAYLOAD_SENTINEL paused)]"
for state in queued building migrating rolling_out; do
	expect_deploy_failure "in-flight $state" "in-flight deployment" 1 \
		MOCK_DEPLOYMENTS_OUTPUT="[$(state_of old live),$(state_of RAW_PAYLOAD_SENTINEL "$state")]"
done

# lk failures stay visible and stop before verification.
expect_deploy_failure "lk deploy failure" "production web rollout failed; release is not verified live" 2 MOCK_DEPLOY_FAIL=1
need "$(cat "$TMP/deploy.out")" "RAW_DEPLOY_FAILURE_SENTINEL" "lk failure reason remains visible"

# The deploy result must name a live openbudget production deployment made by this run.
for result in \
	'not json' '{}' \
	"$(result_of "" openbudget production live)" \
	"$(result_of synthetic-new-id openbudget production superseded)" \
	"$(result_of synthetic-new-id openbudget staging live)" \
	"$(result_of synthetic-new-id other production live)"; do
	expect_deploy_failure "deploy result $result" "did not report a live openbudget production deployment" 2 \
		MOCK_DEPLOY_RESULT="$result"
done
expect_deploy_failure "replayed deployment ID" "which existed before this run" 2 \
	MOCK_DEPLOY_RESULT="$(result_of synthetic-deployment-id openbudget production live)"

new_live="$(state_of synthetic-new-id live)"
for post in \
	'[{"RAW_PAYLOAD_SENTINEL":' \
	'[]' \
	"[$(state_of other-id live),$(state_of synthetic-new-id superseded)]" \
	"[$(state_of other-id live)]" \
	"[$(state_of synthetic-new-id failed),$(state_of synthetic-deployment-id live)]" \
	"[$(state_of newer-id failed),$new_live]" \
	"[$new_live,$(state_of other-id live)]" \
	"[$new_live,$(state_of other-id queued)]" \
	"[$new_live,$(state_of other-id paused)]"; do
	expect_deploy_failure "post-deploy $post" "is not the newest and only live production deployment" 3 \
		MOCK_POST_DEPLOYMENTS_OUTPUT="$post"
done
run_deploy MOCK_POST_DEPLOYMENTS_OUTPUT="[$new_live,$(state_of a superseded),$(state_of b failed),$(state_of c cancelled)]" || {
	cat "$TMP/deploy.out" >&2
	fail "deploy rejected healthy terminal history"
}

# Automatic release authorization: retries never deploy twice; stale releases never roll back.
authorize_script="$(step_run "authorize automatic release deploy")"
[ -n "$authorize_script" ] || fail "could not extract release authorization step"
cat >"$mock_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"${MOCK_RECORD:?}"
repo=repos/openbudgetfun/openbudget
case "$*" in
  "api --paginate --slurp $repo/actions/runs/77/jobs?filter=all&per_page=100")
    printf '%s\n' "$MOCK_JOBS"; exit "${MOCK_JOBS_EXIT:-0}" ;;
  "api $repo/releases/latest")
    printf '%s\n' "$MOCK_LATEST"; exit "${MOCK_LATEST_EXIT:-0}" ;;
  "api $repo/commits/tags/v1.2.3 --jq .sha")
    printf '%s\n' "$MOCK_TAG_SHA"; exit "${MOCK_TAG_EXIT:-0}" ;;
  "api $repo/actions/runs/77 --jq .created_at")
    printf '%s\n' "$MOCK_RUN_CREATED"; exit "${MOCK_RUN_EXIT:-0}" ;;
  "api --paginate --slurp $repo/deployments?environment=production&per_page=100")
    printf '%s\n' "$MOCK_HISTORY"; exit "${MOCK_HISTORY_EXIT:-0}" ;;
  "api $repo/compare/0123456789abcdef0123456789abcdef01234567..."*"?per_page=1 --jq .status")
    printf '%s\n' "$MOCK_RELATION"; exit "${MOCK_COMPARE_EXIT:-0}" ;;
  *) exit 2 ;;
esac
EOF
chmod +x "$mock_bin/gh"
release_sha=0123456789abcdef0123456789abcdef01234567
newer_sha=89abcdef0123456789abcdef0123456789abcdef
release_of() {
	printf '{"tag_name":"%s","draft":%s,"prerelease":%s,"published_at":%s,"target_commitish":"main"}' "$@"
}
job_of() {
	printf '[{"jobs":[{"run_attempt":%s,"conclusion":"%s","name":"%s"}]}]' "$@"
}
published='"2026-01-01T00:00:00Z"'
older_sha=fedcba9876543210fedcba9876543210fedcba98
run_created=2026-01-01T00:00:00Z
record_of() {
	printf '{"sha":"%s","created_at":"%s"}' "$1" "$2"
}
# This job's own record, as GitHub creates it when the job starts.
own="$(record_of "$release_sha" 2026-01-01T03:00:00Z)"
manual="$(record_of "$newer_sha" 2026-01-01T02:00:00Z)"
current="$(release_of v1.2.3 false false "$published")"
deploy_name="Deploy published release to web production / Deploy OpenBudget Cloud production"
run_authorize() {
	: >"$TMP/gh.record"
	: >"$TMP/authorize.output"
	env PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/gh.record" GITHUB_OUTPUT="$TMP/authorize.output" \
		GITHUB_RUN_ID=77 GITHUB_RUN_ATTEMPT=2 EXPECTED_SHA="$release_sha" MOCK_JOBS='[{"jobs":[]}]' \
		MOCK_LATEST="$current" MOCK_TAG_SHA="$release_sha" MOCK_RUN_CREATED="$run_created" \
		MOCK_HISTORY="[[$own]]" MOCK_RELATION=behind "$@" bash -c "$authorize_script" >"$TMP/authorize.out" 2>&1
}
expect_authorized() {
	local label="$1"
	shift
	run_authorize "$@" || {
		cat "$TMP/authorize.out" >&2
		fail "release refused: $label"
	}
	[ ! -s "$TMP/authorize.output" ] || fail "$label must not skip the deploy"
	need "$(cat "$TMP/authorize.out")" "Latest published release v1.2.3 is $release_sha." "$label"
	need "$(cat "$TMP/authorize.out")" "No newer production deployment is recorded." "$label"
}
expect_refused() {
	local label="$1" needle="$2"
	shift 2
	if run_authorize "$@"; then
		fail "release unexpectedly authorized: $label"
	fi
	need "$(cat "$TMP/authorize.out")" "$needle" "$label"
	need "$(cat "$TMP/authorize.out")" "refusing to deploy" "$label"
	[ ! -s "$TMP/authorize.output" ] || fail "$label wrote step output"
}
expect_authorized "latest release, target_commitish main"
expect_authorized "retry after a failed deploy" MOCK_JOBS="$(job_of 1 failure "$deploy_name")"
expect_authorized "only another job succeeded" MOCK_JOBS="$(job_of 1 success release)"
expect_authorized "current attempt is not a prior one" MOCK_JOBS="$(job_of 2 success "$deploy_name")"
run_authorize MOCK_JOBS="$(job_of 1 success "$deploy_name")" MOCK_LATEST_EXIT=1 || fail "retry of a deployed run failed"
[ "$(cat "$TMP/authorize.output")" = "skip=true" ] || fail "retry of a deployed run must skip"
[ "$(wc -l <"$TMP/gh.record")" -eq 1 ] || fail "retry of a deployed run needs no release lookup"

expect_refused "stale release" "this release is superseded" MOCK_TAG_SHA="$newer_sha"
expect_refused "draft latest" "not a published stable version" MOCK_LATEST="$(release_of v1.2.3 true false "$published")"
expect_refused "prerelease latest" "not a published stable version" MOCK_LATEST="$(release_of v1.2.3 false true "$published")"
expect_refused "unpublished latest" "not a published stable version" MOCK_LATEST="$(release_of v1.2.3 false false null)"
expect_refused "non-stable tag" "not a published stable version" MOCK_LATEST="$(release_of v1.2.3-rc.1 false false "$published")"
expect_refused "latest request failure" "failed to read the latest published release" MOCK_LATEST_EXIT=1
expect_refused "tag request failure" "failed to resolve the commit of v1.2.3" MOCK_TAG_EXIT=1
expect_refused "history request failure" "failed to read earlier attempts" MOCK_JOBS_EXIT=1
expect_refused "empty history" "job history was invalid" MOCK_JOBS='[]'
expect_refused "malformed history" "job history was invalid" MOCK_JOBS='[{}]'
expect_refused "missing released SHA" "released SHA is missing or malformed" EXPECTED_SHA=

# A newer manual deploy from main blocks an old retry, whether or not its job succeeded.
failed_attempt="$(job_of 1 failure "$deploy_name")"
blocked="production has a deployment record for $newer_sha"
expect_refused "newer manual deploy blocks old retry" "$blocked" \
	MOCK_JOBS="$failed_attempt" MOCK_HISTORY="[[$own,$manual]]" MOCK_RELATION=ahead
need "$(cat "$TMP/gh.record")" "compare/$release_sha...$newer_sha?per_page=1" "comparison direction"
expect_refused "newer deploy on a later history page" "$blocked" \
	MOCK_HISTORY="[[$own],[$manual]]" MOCK_RELATION=ahead
expect_refused "diverged deploy" "$blocked" MOCK_HISTORY="[[$own,$manual]]" MOCK_RELATION=diverged
expect_refused "unknown relation" "$blocked" MOCK_HISTORY="[[$own,$manual]]" MOCK_RELATION=
expect_refused "compare failure" "failed to compare deployed commit $newer_sha" \
	MOCK_HISTORY="[[$own,$manual]]" MOCK_COMPARE_EXIT=1

# Ordinary retries and releases still deploy.
expect_authorized "ordinary failed retry" MOCK_JOBS="$failed_attempt" \
	MOCK_HISTORY="[[$own,$(record_of "$release_sha" 2026-01-01T01:00:00Z)]]"
forbid "$(cat "$TMP/gh.record")" "compare/" "own attempts need no comparison"
expect_authorized "previous release finishing late" \
	MOCK_HISTORY="[[$own,$(record_of "$older_sha" 2026-01-01T00:30:00Z)]]" MOCK_RELATION=behind
expect_authorized "deploys from before this run" \
	MOCK_HISTORY="[[$own,$(record_of "$older_sha" 2025-12-31T23:59:59Z)]]" MOCK_COMPARE_EXIT=1
forbid "$(cat "$TMP/gh.record")" "compare/" "earlier deploys need no comparison"

# Unreadable or untrustworthy history fails closed.
expect_refused "run lookup failure" "failed to read when this release run was created" MOCK_RUN_EXIT=1
expect_refused "history request failure" "failed to read production deployment history" MOCK_HISTORY_EXIT=1
for history in "" '[]' '[[]]' '[{}]' '{"message":"Not Found"}' 'not json' \
	"[[$manual]]" \
	"[[$own,{\"sha\":\"$newer_sha\"}]]" \
	"[[$own,$(record_of main 2026-01-01T02:00:00Z)]]" \
	"[[$own,$(record_of "$newer_sha" yesterday)]]"; do
	expect_refused "history $history" "production deployment history was invalid or incomplete" MOCK_HISTORY="$history"
done
for created in "" null; do
	expect_refused "run created_at '$created'" "production deployment history was invalid or incomplete" \
		MOCK_RUN_CREATED="$created"
done

# Sync deployment secret: isolated profile, env-only reader key, scrubbed OP token.
sync_record="$TMP/sync.record"
if ! (cd "$TMP" && PATH="$mock_bin:$PATH" MOCK_RECORD="$sync_record" OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" bash -c "$sync_script") >"$TMP/sync.out" 2>&1; then
	cat "$TMP/sync.out" >&2
	fail "sync step failed"
fi
for secret in synthetic-op-token synthetic-manage-token synthetic-deployment-reader-key; do
	forbid "$(cat "$TMP/sync.out")" "$secret" "sync output"
done
mapfile -t mono_args < <(record_args monosecret 1 "$sync_record")
expect_args "sync monosecret" "--reason|Manual OpenBudget Cloud production deployment reader key sync from op://openbudget/deployment/OPENCODE_API_KEY|run|--profile|deployment|--include|OPENCODE_ZEN_API_KEY|--|lk|cloud|secret|set|OPENCODE_ZEN_API_KEY|--from-env|OPENCODE_ZEN_API_KEY|--url|https://cloud.leptoskit.dev|--project|openbudget|--environment|production" "${mono_args[@]}"
mapfile -t sync_args < <(record_args lk 1 "$sync_record")
expect_args "sync lk" "cloud|secret|set|OPENCODE_ZEN_API_KEY|--from-env|OPENCODE_ZEN_API_KEY|--url|https://cloud.leptoskit.dev|--project|openbudget|--environment|production" "${sync_args[@]}"
[ "$(record_env lk 1 LEPTOSKIT_CLOUD_TOKEN "$sync_record")" = "synthetic-manage-token" ] || fail "sync manage token"
[ "$(record_env lk 1 OPENCODE_ZEN_API_KEY "$sync_record")" = "synthetic-deployment-reader-key" ] || fail "sync reader key"
for key in OP_SERVICE_ACCOUNT_TOKEN OPENBUDGET_SIGNING_KEY DATABASE_URL; do
	[ -z "$(record_env lk 1 "$key" "$sync_record")" ] || fail "sync leaked $key to lk"
done
if printf '%s\n' "${mono_args[@]}" "${sync_args[@]}" | grep -Eq 'synthetic-(op-token|deployment-reader-key)'; then
	fail "sync secret passed in argv"
fi
for missing in OP_SERVICE_ACCOUNT_TOKEN LEPTOSKIT_CLOUD_TOKEN; do
	if (
		cd "$TMP"
		PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/sync-missing.record" OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" \
			env -u "$missing" bash -c "$sync_script"
	) >"$TMP/sync-missing.out" 2>&1; then
		fail "sync succeeded without $missing"
	fi
	need "$(cat "$TMP/sync-missing.out")" "$missing" "sync missing $missing"
	[ "$(blocks monosecret "$TMP/sync-missing.record")" -eq 0 ] || fail "sync invoked monosecret without $missing"
done

# Mail SMTP sync: isolated profile, one resolve batch, strict URL/sender subset, validation before writes, failures.
expect_runtime_mail_monosecret() {
	local record="$1" label="$2"
	mapfile -t mono_args < <(record_args monosecret 1 "$record")
	local expected_prefix=(--reason "Explicitly selected OpenBudget Cloud production SMTP mail secret sync from op://openbudget/runtime/OPENBUDGET_SMTP_URL and op://openbudget/runtime/OPENBUDGET_MAIL_FROM" run --profile runtime_mail --include OPENBUDGET_SMTP_URL --include OPENBUDGET_MAIL_FROM -- bash -euo pipefail -c)
	[ "${#mono_args[@]}" -ge "${#expected_prefix[@]}" ] || fail "mail sync monosecret argv too short: $label"
	for i in "${!expected_prefix[@]}"; do
		[ "${mono_args[$i]}" = "${expected_prefix[$i]}" ] || fail "mail sync monosecret argv[$i] mismatch: $label"
	done
}
mail_smtp_expectation="cloud|secret|set|OPENBUDGET_SMTP_URL|--from-env|OPENBUDGET_SMTP_URL|--url|https://cloud.leptoskit.dev|--project|openbudget|--environment|production"
mail_from_expectation="cloud|secret|set|OPENBUDGET_MAIL_FROM|--from-env|OPENBUDGET_MAIL_FROM|--url|https://cloud.leptoskit.dev|--project|openbudget|--environment|production"
run_mail_sync_success() {
	local label="$1" smtp_value="$2" from_value="$3" expected_smtp="$4" expected_from="$5"
	local record="$TMP/mail-sync-success.record"
	: >"$record"
	if ! (
		cd "$TMP"
		PATH="$mock_bin:$PATH" MOCK_RECORD="$record" \
			OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" \
			LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" \
			MOCK_SMTP_URL="$smtp_value" \
			MOCK_MAIL_FROM="$from_value" \
			MOCK_SIGNING_KEY="synthetic-unused-signing-key" \
			MOCK_DEPLOYMENT_KEY="synthetic-unused-deployment-key" \
			bash -c "$mail_sync_script"
	) >"$TMP/mail-sync-success.out" 2>&1; then
		cat "$TMP/mail-sync-success.out" >&2
		fail "mail sync success case failed: $label"
	fi
	local output
	output="$(cat "$TMP/mail-sync-success.out")"
	for raw in "synthetic-op-token" "synthetic-manage-token" "$smtp_value" "$from_value" "$expected_smtp" "$expected_from"; do
		[ -z "$raw" ] || forbid "$output" "$raw" "mail sync output: $label"
	done
	[ "$(blocks monosecret "$record")" -eq 1 ] || fail "mail sync must resolve one monosecret batch: $label"
	expect_runtime_mail_monosecret "$record" "$label"
	[ "$(blocks lk "$record")" -eq 2 ] || fail "mail sync must write two secrets without deploying: $label"
	mapfile -t smtp_args < <(record_args lk 1 "$record")
	expect_args "mail sync SMTP write: $label" "$mail_smtp_expectation" "${smtp_args[@]}"
	mapfile -t from_args < <(record_args lk 2 "$record")
	expect_args "mail sync sender write: $label" "$mail_from_expectation" "${from_args[@]}"
	[ "$(record_env lk 1 LEPTOSKIT_CLOUD_TOKEN "$record")" = "synthetic-manage-token" ] || fail "mail sync manage token: $label"
	[ "$(record_env lk 2 LEPTOSKIT_CLOUD_TOKEN "$record")" = "synthetic-manage-token" ] || fail "mail sync manage token second write: $label"
	[ "$(record_env lk 1 OPENBUDGET_SMTP_URL "$record")" = "$expected_smtp" ] || fail "mail sync SMTP env: $label"
	[ -z "$(record_env lk 1 OPENBUDGET_MAIL_FROM "$record")" ] || fail "mail sync first write exposed sender: $label"
	[ -z "$(record_env lk 2 OPENBUDGET_SMTP_URL "$record")" ] || fail "mail sync second write exposed SMTP URL: $label"
	[ "$(record_env lk 2 OPENBUDGET_MAIL_FROM "$record")" = "$expected_from" ] || fail "mail sync sender env: $label"
	for block in 1 2; do
		for key in OP_SERVICE_ACCOUNT_TOKEN OPENCODE_ZEN_API_KEY OPENBUDGET_SIGNING_KEY DATABASE_URL \
			OPENBUDGET_MAIL_SECRET OPENBUDGET_MAIL_WEBHOOK_URL OPENBUDGET_MAIL_WEBHOOK_SECRET; do
			[ -z "$(record_env lk "$block" "$key" "$record")" ] || fail "mail sync leaked $key to lk block $block: $label"
		done
	done
	mapfile -t mono_args < <(record_args monosecret 1 "$record")
	if printf '%s\n' "${mono_args[@]}" "${smtp_args[@]}" "${from_args[@]}" | grep -Eq 'synthetic-op-token|synthetic-manage-token|synthetic-unused-signing-key|synthetic-unused-deployment-key'; then
		fail "mail sync passed a secret in argv: $label"
	fi
	for secret in "$smtp_value" "$from_value" "$expected_smtp" "$expected_from"; do
		[ -z "$secret" ] && continue
		if printf '%s\n' "${mono_args[@]}" "${smtp_args[@]}" "${from_args[@]}" | grep -Fq -- "$secret"; then
			fail "mail sync passed a mail value in argv: $label"
		fi
	done
}
mail_smtp_sentinel="smtps://mailer:SYNTHETIC_SMTP_PASSWORD_SENTINEL@smtp.example.com"
mail_from_sentinel="OpenBudget Invoices <invoices@openbudget.fun>"
run_mail_sync_success "smtps display sender" "$mail_smtp_sentinel" "$mail_from_sentinel" "$mail_smtp_sentinel" "$mail_from_sentinel"
run_mail_sync_success "STARTTLS localhost bare sender" \
	"smtp://user:password@localhost:2525?tls=required" \
	"a@b.example" \
	"smtp://user:password@localhost:2525?tls=required" \
	"a@b.example"
run_mail_sync_success "STARTTLS trailing slash before query" \
	"smtp://user:password@relay.example.com:587/?tls=required" \
	"billing+invoices@acme.example" \
	"smtp://user:password@relay.example.com:587/?tls=required" \
	"billing+invoices@acme.example"
run_mail_sync_success "smtps trailing slash port percent escapes simple display" \
	"smtps://mailer:p%40ss%3Aword@smtp.example.com:465/" \
	"Acme_Co-1 <billing@acme.example>" \
	"smtps://mailer:p%40ss%3Aword@smtp.example.com:465/" \
	"Acme_Co-1 <billing@acme.example>"

for missing in OP_SERVICE_ACCOUNT_TOKEN LEPTOSKIT_CLOUD_TOKEN; do
	: >"$TMP/mail-missing.record"
	if (
		cd "$TMP"
		PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/mail-missing.record" \
			OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" \
			LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" \
			MOCK_SMTP_URL="$mail_smtp_sentinel" \
			MOCK_MAIL_FROM="$mail_from_sentinel" \
			env -u "$missing" bash -c "$mail_sync_script"
	) >"$TMP/mail-missing.out" 2>&1; then
		fail "mail sync succeeded without $missing"
	fi
	need "$(cat "$TMP/mail-missing.out")" "$missing" "mail sync missing $missing"
	[ "$(blocks monosecret "$TMP/mail-missing.record")" -eq 0 ] || fail "mail sync invoked monosecret without $missing"
	[ "$(blocks lk "$TMP/mail-missing.record")" -eq 0 ] || fail "mail sync invoked lk without $missing"
done

expect_mail_sync_rejection() {
	local label="$1" needle="$2" smtp_value="$3" from_value="$4"
	local record="$TMP/mail-sync-fail.record"
	: >"$record"
	if (
		cd "$TMP"
		PATH="$mock_bin:$PATH" MOCK_RECORD="$record" \
			OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" \
			LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" \
			MOCK_SMTP_URL="$smtp_value" \
			MOCK_MAIL_FROM="$from_value" \
			bash -c "$mail_sync_script"
	) >"$TMP/mail-sync-fail.out" 2>&1; then
		fail "mail sync unexpectedly accepted $label"
	fi
	local output
	output="$(cat "$TMP/mail-sync-fail.out")"
	need "$output" "$needle" "mail sync rejection: $label"
	for raw in "synthetic-op-token" "synthetic-manage-token" "$smtp_value" "$from_value"; do
		[ -z "$raw" ] || forbid "$output" "$raw" "mail sync rejection output leaks value: $label"
	done
	[ "$(blocks monosecret "$record")" -eq 1 ] || fail "mail sync did not resolve batch before validation: $label"
	[ "$(blocks lk "$record")" -eq 0 ] || fail "mail sync wrote a secret before validation passed: $label"
	expect_runtime_mail_monosecret "$record" "$label"
}
expect_mail_sync_rejection "empty SMTP URL" "OPENBUDGET_SMTP_URL must not be empty" "" "a@b.example"
expect_mail_sync_rejection "empty sender" "OPENBUDGET_MAIL_FROM must not be empty" "smtps://user:password@smtp.example.com" ""
expect_mail_sync_rejection "non-URL SMTP value with whitespace" "OPENBUDGET_SMTP_URL must not contain whitespace or control characters" "not a url" "a@b.example"
expect_mail_sync_rejection "non-URL SMTP value" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "SYNTHETIC_BAD_SMTP_SENTINEL" "a@b.example"
expect_mail_sync_rejection "unsupported SMTP scheme" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "https://SYNTHETIC_HTTPS_SENTINEL.example.com" "a@b.example"
expect_mail_sync_rejection "plaintext smtp without tls=required" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtp://user:pass@downgrade-plaintext.example.com" "a@b.example"
expect_mail_sync_rejection "optional TLS opportunistic" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtp://user:pass@downgrade-opportunistic.example.com:587?tls=opportunistic" "a@b.example"
expect_mail_sync_rejection "optional TLS none" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtp://user:pass@downgrade-none.example.com:587?tls=none" "a@b.example"
expect_mail_sync_rejection "STARTTLS extra query" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtp://user:pass@relay.example.com:587/?tls=required&x=1" "a@b.example"
expect_mail_sync_rejection "smtps with query" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtps://user:pass@relay.example.com?tls=required" "a@b.example"
expect_mail_sync_rejection "smtps with path" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtps://user:pass@relay.example.com/path" "a@b.example"
expect_mail_sync_rejection "smtps with fragment" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtps://user:pass@relay.example.com#frag" "a@b.example"
expect_mail_sync_rejection "missing credentials" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtps://MISSING_CREDENTIALS_SENTINEL.example.com" "a@b.example"
expect_mail_sync_rejection "missing password" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtps://user@MISSING_PASSWORD_SENTINEL.example.com" "a@b.example"
expect_mail_sync_rejection "missing username" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtps://:pass@MISSING_USER_SENTINEL.example.com" "a@b.example"
expect_mail_sync_rejection "empty password" "OPENBUDGET_SMTP_URL must use smtps://user:pass@dns-host[:port]" "smtps://user:@MISSING_EMPTY_PASSWORD_SENTINEL.example.com" "a@b.example"
expect_mail_sync_rejection "malformed percent short escape" "valid percent escapes" "smtps://user:pass%2@smtp.example.com" "a@b.example"
expect_mail_sync_rejection "malformed percent non-hex escape" "valid percent escapes" "smtps://user:pa%ZZss@smtp.example.com" "a@b.example"
expect_mail_sync_rejection "disallowed credential character" "valid percent escapes" "smtps://user:pa:ss@smtp.example.com" "a@b.example"
expect_mail_sync_rejection "invalid DNS host underscore" "valid DNS host" "smtps://user:pass@bad_host.example.com" "a@b.example"
expect_mail_sync_rejection "invalid DNS host leading hyphen" "valid DNS host" "smtps://user:pass@-bad.example.com" "a@b.example"
expect_mail_sync_rejection "invalid DNS host IPv6 literal" "valid DNS host" "smtps://user:pass@[::1]" "a@b.example"
expect_mail_sync_rejection "invalid port zero" "OPENBUDGET_SMTP_URL has an invalid port" "smtps://user:pass@smtp.example.com:0" "a@b.example"
expect_mail_sync_rejection "invalid port above range" "OPENBUDGET_SMTP_URL has an invalid port" "smtps://user:pass@smtp.example.com:65536" "a@b.example"
expect_mail_sync_rejection "invalid port nonnumeric" "OPENBUDGET_SMTP_URL has an invalid port" "smtps://user:pass@smtp.example.com:abc" "a@b.example"
expect_mail_sync_rejection "invalid port empty" "OPENBUDGET_SMTP_URL has an invalid port" "smtps://user:pass@smtp.example.com:" "a@b.example"
expect_mail_sync_rejection "invalid port multiple colons" "OPENBUDGET_SMTP_URL has an invalid port" "smtps://user:pass@smtp.example.com:25:25" "a@b.example"
expect_mail_sync_rejection "leading SMTP space not trimmed" "OPENBUDGET_SMTP_URL must not contain whitespace or control characters" " $mail_smtp_sentinel" "a@b.example"
expect_mail_sync_rejection "trailing SMTP space not trimmed" "OPENBUDGET_SMTP_URL must not contain whitespace or control characters" "$mail_smtp_sentinel " "a@b.example"
expect_mail_sync_rejection "leading SMTP newline control" "OPENBUDGET_SMTP_URL must not contain whitespace or control characters" $'\n'"$mail_smtp_sentinel" "a@b.example"
expect_mail_sync_rejection "trailing SMTP newline control" "OPENBUDGET_SMTP_URL must not contain whitespace or control characters" "$mail_smtp_sentinel"$'\n' "a@b.example"
expect_mail_sync_rejection "leading SMTP control" "OPENBUDGET_SMTP_URL must not contain whitespace or control characters" $'\x1b'"$mail_smtp_sentinel" "a@b.example"
expect_mail_sync_rejection "trailing SMTP control" "OPENBUDGET_SMTP_URL must not contain whitespace or control characters" "$mail_smtp_sentinel"$'\r' "a@b.example"
expect_mail_sync_rejection "invalid sender with valid SMTP" "OPENBUDGET_MAIL_FROM must be a plain address or simple ASCII name <address>" "smtps://user:password@smtp.example.com" "SYNTHETIC_BAD_SENDER_SENTINEL"
expect_mail_sync_rejection "sender without at sign" "OPENBUDGET_MAIL_FROM must be a plain address or simple ASCII name <address>" "smtps://user:password@smtp.example.com" "invoices.openbudget.fun"
expect_mail_sync_rejection "sender missing local part" "OPENBUDGET_MAIL_FROM must be a plain address or simple ASCII name <address>" "smtps://user:password@smtp.example.com" "@openbudget.fun"
expect_mail_sync_rejection "sender single-label domain" "OPENBUDGET_MAIL_FROM must include one valid address" "smtps://user:password@smtp.example.com" "a@localhost"
expect_mail_sync_rejection "sender multiple mailboxes with comma" "OPENBUDGET_MAIL_FROM must be a plain address or simple ASCII name <address>" "smtps://user:password@smtp.example.com" "A <a@b.example>, C <c@d.example>"
expect_mail_sync_rejection "sender multiple bare addresses" "OPENBUDGET_MAIL_FROM must be a plain address or simple ASCII name <address>" "smtps://user:password@smtp.example.com" "a@b.example,c@d.example"
expect_mail_sync_rejection "sender header injection" "OPENBUDGET_MAIL_FROM must not contain control characters" "smtps://user:password@smtp.example.com" $'OpenBudget <invoices@openbudget.fun>\nBcc: attacker@example.com'
expect_mail_sync_rejection "sender leading newline control" "OPENBUDGET_MAIL_FROM must not contain control characters" "smtps://user:password@smtp.example.com" $'\n'"$mail_from_sentinel"
expect_mail_sync_rejection "sender trailing newline control" "OPENBUDGET_MAIL_FROM must not contain control characters" "smtps://user:password@smtp.example.com" "$mail_from_sentinel"$'\n'
expect_mail_sync_rejection "sender leading space not trimmed" "OPENBUDGET_MAIL_FROM must not start or end with whitespace" "smtps://user:password@smtp.example.com" " $mail_from_sentinel"
expect_mail_sync_rejection "sender trailing space not trimmed" "OPENBUDGET_MAIL_FROM must not start or end with whitespace" "smtps://user:password@smtp.example.com" "$mail_from_sentinel "
expect_mail_sync_rejection "sender trailing control" "OPENBUDGET_MAIL_FROM must not contain control characters" "smtps://user:password@smtp.example.com" "$mail_from_sentinel"$'\r'
expect_mail_sync_rejection "sender quoted display rejected" "display name must be a simple ASCII name" "smtps://user:password@smtp.example.com" '"Acme, Inc." <billing@acme.example>'
expect_mail_sync_rejection "sender malformed display quote" "display name must be a simple ASCII name" "smtps://user:password@smtp.example.com" 'Open"Bad <invoices@openbudget.fun>'
expect_mail_sync_rejection "sender display double space" "display name must be a simple ASCII name" "smtps://user:password@smtp.example.com" "OpenBudget  Invoices <invoices@openbudget.fun>"
expect_mail_sync_rejection "sender non-ASCII display" "display name must be a simple ASCII name" "smtps://user:password@smtp.example.com" "OpenBüdget <invoices@openbudget.fun>"
expect_mail_sync_rejection "sender angle only" "OPENBUDGET_MAIL_FROM must be a plain address or simple ASCII name <address>" "smtps://user:password@smtp.example.com" "<invoices@openbudget.fun>"
expect_mail_sync_rejection "sender leading local dot" "OPENBUDGET_MAIL_FROM must include one valid address" "smtps://user:password@smtp.example.com" ".invoices@openbudget.fun"
expect_mail_sync_rejection "sender consecutive local dots" "OPENBUDGET_MAIL_FROM must include one valid address" "smtps://user:password@smtp.example.com" "invoices..team@openbudget.fun"
expect_mail_sync_rejection "sender trailing domain dot" "OPENBUDGET_MAIL_FROM must include one valid address" "smtps://user:password@smtp.example.com" "invoices@openbudget.fun."
expect_mail_sync_rejection "both invalid" "OPENBUDGET_SMTP_URL" "not a url" "not an address"

: >"$TMP/mail-resolve-fail.record"
if (
	cd "$TMP"
	PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/mail-resolve-fail.record" \
		OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" \
		LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" \
		MOCK_SMTP_URL="$mail_smtp_sentinel" \
		MOCK_MAIL_FROM="$mail_from_sentinel" \
		MOCK_MONOSECRET_FAIL=1 \
		bash -c "$mail_sync_script"
) >"$TMP/mail-resolve-fail.out" 2>&1; then
	fail "mail sync succeeded despite monosecret failure"
fi
mail_resolve_out="$(cat "$TMP/mail-resolve-fail.out")"
need "$mail_resolve_out" "mail secret sync failed; raw tool output suppressed" "mail resolve failure safe message"
[ "$(blocks monosecret "$TMP/mail-resolve-fail.record")" -eq 1 ] || fail "mail sync must attempt one resolve batch on monosecret failure"
expect_runtime_mail_monosecret "$TMP/mail-resolve-fail.record" "monosecret failure"
[ "$(blocks lk "$TMP/mail-resolve-fail.record")" -eq 0 ] || fail "mail sync invoked lk after monosecret failure"
for raw in "RAW_MONOSECRET_ERROR_SENTINEL" "RAW_MONOSECRET_STDOUT_SENTINEL" "synthetic-op-token" "synthetic-manage-token" "$mail_smtp_sentinel" "$mail_from_sentinel"; do
	forbid "$mail_resolve_out" "$raw" "mail resolve failure output"
done

: >"$TMP/mail-first-write-fail.record"
if (
	cd "$TMP"
	PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/mail-first-write-fail.record" \
		OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" \
		LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" \
		MOCK_SMTP_URL="$mail_smtp_sentinel" \
		MOCK_MAIL_FROM="$mail_from_sentinel" \
		MOCK_SECRET_SET_FAIL_NAME=OPENBUDGET_SMTP_URL \
		bash -c "$mail_sync_script"
) >"$TMP/mail-first-write-fail.out" 2>&1; then
	fail "mail sync ignored first secret write failure"
fi
mail_first_fail_out="$(cat "$TMP/mail-first-write-fail.out")"
need "$mail_first_fail_out" "failed to write OPENBUDGET_SMTP_URL; OPENBUDGET_MAIL_FROM was not written" "mail first write failure safe message"
forbid "$mail_first_fail_out" "partial" "mail first write failure must not report partial success"
[ "$(blocks monosecret "$TMP/mail-first-write-fail.record")" -eq 1 ] || fail "mail sync first write failure monosecret blocks"
[ "$(blocks lk "$TMP/mail-first-write-fail.record")" -eq 1 ] || fail "mail sync must not attempt second write after first write failure"
mapfile -t first_fail_args < <(record_args lk 1 "$TMP/mail-first-write-fail.record")
expect_args "mail sync first write failure" "$mail_smtp_expectation" "${first_fail_args[@]}"
[ "$(record_env lk 1 OPENBUDGET_SMTP_URL "$TMP/mail-first-write-fail.record")" = "$mail_smtp_sentinel" ] || fail "mail first write failure SMTP env"
[ -z "$(record_env lk 1 OPENBUDGET_MAIL_FROM "$TMP/mail-first-write-fail.record")" ] || fail "mail first write failure exposed sender"
for raw in "RAW_LK_CHILD_ERROR_SENTINEL" "RAW_LK_CHILD_STDOUT_SENTINEL" "synthetic-op-token" "synthetic-manage-token" "$mail_smtp_sentinel" "$mail_from_sentinel"; do
	forbid "$mail_first_fail_out" "$raw" "mail first write failure output"
done

: >"$TMP/mail-second-write-fail.record"
if (
	cd "$TMP"
	PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/mail-second-write-fail.record" \
		OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" \
		LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" \
		MOCK_SMTP_URL="$mail_smtp_sentinel" \
		MOCK_MAIL_FROM="$mail_from_sentinel" \
		MOCK_SECRET_SET_FAIL_NAME=OPENBUDGET_MAIL_FROM \
		bash -c "$mail_sync_script"
) >"$TMP/mail-second-write-fail.out" 2>&1; then
	fail "mail sync ignored second secret write failure"
fi
mail_second_fail_out="$(cat "$TMP/mail-second-write-fail.out")"
need "$mail_second_fail_out" "OPENBUDGET_SMTP_URL was written but OPENBUDGET_MAIL_FROM failed; mail secret sync is partial" "mail second write failure partial message"
forbid "$mail_second_fail_out" "OPENBUDGET_MAIL_FROM was not written" "mail second write failure must not claim no second attempt"
[ "$(blocks monosecret "$TMP/mail-second-write-fail.record")" -eq 1 ] || fail "mail sync second write failure monosecret blocks"
[ "$(blocks lk "$TMP/mail-second-write-fail.record")" -eq 2 ] || fail "mail sync should attempt both writes for second write failure"
mapfile -t second_fail_args1 < <(record_args lk 1 "$TMP/mail-second-write-fail.record")
expect_args "mail sync second write failure first write" "$mail_smtp_expectation" "${second_fail_args1[@]}"
mapfile -t second_fail_args2 < <(record_args lk 2 "$TMP/mail-second-write-fail.record")
expect_args "mail sync second write failure second write" "$mail_from_expectation" "${second_fail_args2[@]}"
[ "$(record_env lk 1 OPENBUDGET_SMTP_URL "$TMP/mail-second-write-fail.record")" = "$mail_smtp_sentinel" ] || fail "mail second write failure first SMTP env"
[ -z "$(record_env lk 1 OPENBUDGET_MAIL_FROM "$TMP/mail-second-write-fail.record")" ] || fail "mail second write failure first exposed sender"
[ -z "$(record_env lk 2 OPENBUDGET_SMTP_URL "$TMP/mail-second-write-fail.record")" ] || fail "mail second write failure second exposed SMTP"
[ "$(record_env lk 2 OPENBUDGET_MAIL_FROM "$TMP/mail-second-write-fail.record")" = "$mail_from_sentinel" ] || fail "mail second write failure second sender env"
for raw in "RAW_LK_CHILD_ERROR_SENTINEL" "RAW_LK_CHILD_STDOUT_SENTINEL" "synthetic-op-token" "synthetic-manage-token" "$mail_smtp_sentinel" "$mail_from_sentinel"; do
	forbid "$mail_second_fail_out" "$raw" "mail second write failure output"
done

# Rotation: explicit env-only validation, trimmed 32-byte boundary and defaults.
key32="$(printf 'a%.0s' {1..32})"
rotate_record="$TMP/rotate.record"
if ! (cd "$TMP" && PATH="$mock_bin:$PATH" MOCK_RECORD="$rotate_record" OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" MOCK_SIGNING_KEY="  ${key32}  " bash -c "$rotate_script") >"$TMP/rotate.out" 2>&1; then
	cat "$TMP/rotate.out" >&2
	fail "rotation step failed"
fi
rotate_out="$(cat "$TMP/rotate.out")"
for secret in "$key32" synthetic-op-token synthetic-manage-token; do
	forbid "$rotate_out" "$secret" "rotation output"
done
mapfile -t rotate_mono_args < <(record_args monosecret 1 "$rotate_record")
expected_prefix=(--reason "Explicitly selected OpenBudget Cloud production signing key rotation from op://openbudget/runtime/OPENBUDGET_SIGNING_KEY" run --profile runtime --include OPENBUDGET_SIGNING_KEY -- bash -euo pipefail -c)
[ "${#rotate_mono_args[@]}" -ge "${#expected_prefix[@]}" ] || fail "rotation monosecret argv too short"
for i in "${!expected_prefix[@]}"; do
	[ "${rotate_mono_args[$i]}" = "${expected_prefix[$i]}" ] || fail "rotation monosecret argv[$i] mismatch"
done
mapfile -t rotate_args < <(record_args lk 1 "$rotate_record")
expect_args "rotation lk" "cloud|secret|set|OPENBUDGET_SIGNING_KEY|--from-env|OPENBUDGET_SIGNING_KEY|--url|https://cloud.leptoskit.dev|--project|openbudget|--environment|production" "${rotate_args[@]}"
[ "$(record_env lk 1 LEPTOSKIT_CLOUD_TOKEN "$rotate_record")" = "synthetic-manage-token" ] || fail "rotation manage token"
[ "$(record_env lk 1 OPENBUDGET_SIGNING_KEY "$rotate_record")" = "$key32" ] || fail "rotation must pass trimmed key via env"
for key in OP_SERVICE_ACCOUNT_TOKEN OPENCODE_ZEN_API_KEY DATABASE_URL; do
	[ -z "$(record_env lk 1 "$key" "$rotate_record")" ] || fail "rotation leaked $key to lk"
done
if printf '%s\n' "${rotate_mono_args[@]}" "${rotate_args[@]}" | grep -Fq "$key32"; then
	fail "signing key passed in argv"
fi
expect_rotation_rejection() {
	local label="$1" needle="$2" signing_key="$3" record="$TMP/rotate-fail.record"
	: >"$record"
	if (cd "$TMP" && PATH="$mock_bin:$PATH" MOCK_RECORD="$record" OP_SERVICE_ACCOUNT_TOKEN="synthetic-op-token" LEPTOSKIT_CLOUD_TOKEN="synthetic-manage-token" MOCK_SIGNING_KEY="$signing_key" bash -c "$rotate_script") >"$TMP/rotate-fail.out" 2>&1; then
		fail "rotation unexpectedly accepted $label"
	fi
	local output
	output="$(cat "$TMP/rotate-fail.out")"
	need "$output" "$needle" "rotation rejection: $label"
	if [ -n "$signing_key" ]; then
		forbid "$output" "$signing_key" "rotation output exposes key"
	fi
	[ "$(blocks lk "$record")" -eq 0 ] || fail "rotation called lk for $label"
	mapfile -t rejected_args < <(record_args monosecret 1 "$record")
	if [ -n "$signing_key" ] && printf '%s\n' "${rejected_args[@]}" | grep -Fq "$signing_key"; then
		fail "rotation passed rejected key in argv: $label"
	fi
}
key31="$(printf 'a%.0s' {1..31})"
expect_rotation_rejection "trimmed short key" "at least 32 bytes" "  ${key31}  "
expect_rotation_rejection "empty key" "at least 32 bytes" ""
expect_rotation_rejection "dev default key" "non-default signing key" "openbudget-dev-signing-key-change-in-production"

echo "Production workflow offline tests passed."
