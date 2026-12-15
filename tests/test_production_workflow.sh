#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORKFLOW="$ROOT/.github/workflows/production.yml"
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
  ' "$WORKFLOW"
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
for bad in "  pull_request:" "  push:" "  schedule:" "DATABASE_URL"; do
	file_lacks "$WORKFLOW" "$bad" "workflow guard"
done
file_has "$WORKFLOW" "default: deploy" "default operation"
file_has "$WORKFLOW" "https://cloud.leptoskit.dev" "pinned cloud URL"
file_has "$WORKFLOW" "cancel-in-progress: false" "serialized production runs"
file_has "$WORKFLOW" "bash .github/scripts/install-production-tools.sh" "shared installer"
[ "$(grep -Fc "bash .github/scripts/install-production-tools.sh" "$WORKFLOW")" -eq 3 ] || fail "all jobs must use shared installer"
for job in preflight deploy sync-secrets; do
	block="$(job_block "$job")"
	need "$block" "github.repository == 'openbudgetfun/openbudget'" "$job repo guard"
	need "$block" "github.ref == 'refs/heads/main'" "$job main guard"
	need "$block" "github.event_name == 'workflow_dispatch'" "$job dispatch guard"
done
[ "$(grep -Fc "needs: preflight" "$WORKFLOW")" -eq 2 ] || fail "environment jobs must need preflight"
deploy_job="$(job_block deploy)"
preflight_job="$(job_block preflight)"
sync_job="$(job_block sync-secrets)"
deploy_timeout="$(printf '%s\n' "$deploy_job" | awk '/timeout-minutes:/ { print $2; exit }')"
[ "$deploy_timeout" -gt 60 ] || fail "deploy timeout must exceed 60 minutes"
for bad in "monosecret" "OPENBUDGET_SIGNING_KEY"; do
	forbid "$deploy_job" "$bad" "deploy scope"
done
forbid "$preflight_job" "monosecret" "preflight installs only lk"
need "$sync_job" "--with-monosecret" "sync installs monosecret"
need "$deploy_job" "name: production" "deploy environment"
need "$deploy_job" "lk cloud deployments --project openbudget --environment production --url https://cloud.leptoskit.dev --json --limit 100" "deploy deployment-state check"
need "$deploy_job" "jq" "deploy deployment-state parser"
need "$sync_job" "name: production-secrets" "secret environment"
for needle in "lk migrate --check" "absolute Dockerfile paths are rejected" "[targets.web.db]" "tests.rs"; do
	need "$preflight_job" "$needle" "preflight check"
done
while IFS= read -r line; do
	case "$line" in
	*": \${{ secrets."*) ;;
	*) fail "secret interpolation outside a step env mapping: $line" ;;
	esac
done < <(grep -E "\$\{\{[[:space:]]*secrets\." "$WORKFLOW")
for pinned in \
	"https://github.com/leptoskit/leptoskit/releases/download/v0.5.1/leptoskit-x86_64-unknown-linux-musl-v0.5.1.tar.gz" \
	"436c4c0e5c511fc51cf9bb742703c5672de77754ed1ab204b417b64f3664d36f" \
	"https://github.com/ifiokjr/monosecret/releases/download/v0.5.4/monosecret-x86_64-unknown-linux-gnu-v0.5.4.tar.gz" \
	"f7e74c520b04e198f7dd93334beefe8f3e061e346831b0e344469bd58bb7f1e7" \
	"leptoskit 0.5.1" "monosecret 0.5.4"; do
	file_has "$INSTALLER" "$pinned" "installer pin"
done
[ "$(grep -Fc 'sha256sum --check --status' "$INSTALLER")" -eq 2 ] || fail "both archives need SHA checks"
runtime_section="$(awk '/^\[profiles\.runtime\.defaults\]$/ { f = 1 } f { print }' "$MONOSECRET")"
deployment_section="$(awk '/^\[profiles\.deployment\.defaults\]$/ { f = 1 } /^\[profiles\.runtime\.defaults\]$/ { f = 0 } f { print }' "$MONOSECRET")"
need "$runtime_section" "inherit = false" "runtime isolation"
need "$runtime_section" 'ref = { item = "runtime", field = "OPENBUDGET_SIGNING_KEY" }' "runtime key ref"
for bad in "OPENCODE_ZEN_API_KEY" "DATABASE_URL"; do
	forbid "$runtime_section" "$bad" "runtime isolation"
done
need "$deployment_section" "inherit = false" "deployment isolation"
need "$deployment_section" 'ref = { item = "deployment", field = "OPENCODE_API_KEY" }' "deployment reader ref"
for bad in "OPENBUDGET_SIGNING_KEY" "DATABASE_URL"; do
	forbid "$deployment_section" "$bad" "deployment isolation"
done
for bad in "until they exist" "separate work" "still needs runtime tests"; do
	file_lacks "$DOCS" "$bad" "docs prerequisites/tooling"
done
for needle in "lk migrate --check" "120-minute" "install-production-tools.sh" \
	"lk cloud deployments" "queued" "building" "migrating" "rolling_out" \
	"live" "superseded" "failed" "cancelled" "jq"; do
	file_has "$DOCS" "$needle" "docs preflight/security"
done
if command -v actionlint >/dev/null 2>&1; then
	actionlint -no-color "$WORKFLOW" || fail "actionlint rejected production workflow"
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
  lk) printf '%s\n' '#!/usr/bin/env bash' "printf 'leptoskit 0.5.1\\n'" > "$dir/lk" ;;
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
need "$install_out" "leptoskit 0.5.1" "installer lk version"
forbid "$install_out" "monosecret" "deploy installer output"
urls="$(cat "$TMP/urls")"
need "$urls" "leptoskit-x86_64-unknown-linux-musl-v0.5.1.tar.gz" "deploy lk download"
forbid "$urls" "monosecret" "deploy monosecret download"
[ "$(wc -l <"$TMP/urls")" -eq 1 ] || fail "deploy must fetch one archive"
deploy_bin="$install_bin"
[ -x "$deploy_bin/lk" ] || fail "lk not installed"
[ ! -e "$deploy_bin/monosecret" ] || fail "monosecret installed for deploy"
run_installer "sync tools" --with-monosecret
need "$(cat "$TMP/install.out")" "monosecret 0.5.4" "sync installer output"
file_has "$TMP/urls" "leptoskit-x86_64-unknown-linux-musl-v0.5.1.tar.gz" "sync lk download"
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
  for name in LEPTOSKIT_CLOUD_TOKEN OPENCODE_ZEN_API_KEY OPENBUDGET_SIGNING_KEY OP_SERVICE_ACCOUNT_TOKEN DATABASE_URL; do
    printf 'ENV %s=%s\n' "$name" "${!name-}"
  done
  printf 'END lk\n'
} >> "${MOCK_RECORD:?}"
if [ "${MOCK_MIGRATE_FAIL:-0}" = 1 ] && [ "${1:-} ${2:-}" = "migrate --check" ]; then exit 7; fi
if [ "${1:-} ${2:-}" = "cloud deployments" ]; then
  if [ "${MOCK_DEPLOYMENTS_OUTPUT+set}" = set ]; then
    printf '%s\n' "$MOCK_DEPLOYMENTS_OUTPUT"
  else
    printf '%s\n' '[{"id":"synthetic-deployment-id","number":1,"state":{"state":"live"}}]'
  fi
  if [ -n "${MOCK_DEPLOYMENTS_STDERR:-}" ]; then
    printf '%s\n' "$MOCK_DEPLOYMENTS_STDERR" >&2
  fi
  exit "${MOCK_DEPLOYMENTS_EXIT:-0}"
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
include=""
reason=""
for ((i = 0; i < ${#args[@]}; i++)); do
  case "${args[$i]}" in
    --) separator=$i; break ;;
    --profile) profile="${args[$((i + 1))]:-}"; i=$((i + 1)) ;;
    --include) include="${args[$((i + 1))]:-}"; i=$((i + 1)) ;;
    --reason) reason="${args[$((i + 1))]:-}"; i=$((i + 1)) ;;
  esac
done
[ "$separator" -gt 0 ] && [ -n "$reason" ] && [ -n "$profile" ] && [ -n "$include" ] || exit 4
command=("${args[@]:$((separator + 1))}")
[ "${#command[@]}" -gt 0 ] || exit 4
case "$profile:$include" in
  deployment:OPENCODE_ZEN_API_KEY) value="${MOCK_DEPLOYMENT_KEY-synthetic-deployment-reader-key}" ;;
  runtime:OPENBUDGET_SIGNING_KEY)
    if [ "${MOCK_SIGNING_KEY+set}" = set ]; then value="$MOCK_SIGNING_KEY"; else value="synthetic-runtime-signing-key-0123456789abcdef"; fi
    ;;
  *) exit 5 ;;
esac
(
  unset OP_SERVICE_ACCOUNT_TOKEN OPENCODE_ZEN_API_KEY OPENBUDGET_SIGNING_KEY
  export "$include=$value"
  exec "${command[@]}"
)
EOF
chmod +x "$mock_bin/lk" "$mock_bin/monosecret"

preflight_script="$(step_run "verify production prerequisites")"
deploy_script="$(step_run "deploy web production")"
sync_script="$(step_run "sync deployment reader key from deployment profile")"
rotate_script="$(step_run "explicitly rotate signing key from isolated runtime profile")"
for script_name in preflight_script deploy_script sync_script rotate_script; do
	[ -n "${!script_name}" ] || fail "could not extract $script_name from workflow"
done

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

# Deploy: deployment-state guard, scoped token, pinned explicit command, no secret in argv/output.
deployment_list_expectation="cloud|deployments|--project|openbudget|--environment|production|--url|https://cloud.leptoskit.dev|--json|--limit|100"
deployment_deploy_expectation="cloud|deploy|--project|openbudget|--app-target|web|--environment|production|--url|https://cloud.leptoskit.dev"
deploy_record="$TMP/deploy.record"
if ! (
	cd "$TMP"
	PATH="$mock_bin:$PATH" MOCK_RECORD="$deploy_record" LEPTOSKIT_CLOUD_TOKEN="synthetic-deploy-token" \
		MOCK_DEPLOYMENTS_STDERR="RAW_STDERR_SENTINEL" bash -c "$deploy_script"
) >"$TMP/deploy.out" 2>&1; then
	cat "$TMP/deploy.out" >&2
	fail "deploy step failed"
fi
for raw in "synthetic-deploy-token" "synthetic-deployment-id" "RAW_STDERR_SENTINEL"; do
	forbid "$(cat "$TMP/deploy.out")" "$raw" "deploy output"
done
[ "$(blocks lk "$deploy_record")" -eq 2 ] || fail "deploy must list deployments then deploy once"
mapfile -t list_args < <(record_args lk 1 "$deploy_record")
expect_args "deploy list" "$deployment_list_expectation" "${list_args[@]}"
mapfile -t deploy_args < <(record_args lk 2 "$deploy_record")
expect_args "deploy" "$deployment_deploy_expectation" "${deploy_args[@]}"
for block in 1 2; do
	[ "$(record_env lk "$block" LEPTOSKIT_CLOUD_TOKEN "$deploy_record")" = "synthetic-deploy-token" ] || fail "deploy token env block $block"
	[ -z "$(record_env lk "$block" OPENBUDGET_SIGNING_KEY "$deploy_record")" ] || fail "deploy signing key leak block $block"
done
if (cd "$TMP" && PATH="$mock_bin:$PATH" MOCK_RECORD="$TMP/deploy-missing.record" env -u LEPTOSKIT_CLOUD_TOKEN bash -c "$deploy_script") >"$TMP/deploy-missing.out" 2>&1; then
	fail "deploy succeeded without token"
fi
need "$(cat "$TMP/deploy-missing.out")" "LEPTOSKIT_CLOUD_TOKEN" "deploy missing token"
[ "$(blocks lk "$TMP/deploy-missing.record")" -eq 0 ] || fail "deploy invoked lk without token"

deploy_guard_record="$TMP/deploy-guard.record"
expect_deploy_blocked() {
	local label="$1" needle="$2" json="$3" exit_code="${4:-0}"
	: >"$deploy_guard_record"
	if (
		cd "$TMP"
		PATH="$mock_bin:$PATH" MOCK_RECORD="$deploy_guard_record" \
			LEPTOSKIT_CLOUD_TOKEN="synthetic-deploy-token" \
			MOCK_DEPLOYMENTS_OUTPUT="$json" \
			MOCK_DEPLOYMENTS_STDERR="RAW_STDERR_SENTINEL" \
			MOCK_DEPLOYMENTS_EXIT="$exit_code" \
			bash -c "$deploy_script"
	) >"$TMP/deploy-guard.out" 2>&1; then
		fail "deploy unexpectedly passed: $label"
	fi
	local output
	output="$(cat "$TMP/deploy-guard.out")"
	need "$output" "$needle" "deploy guard: $label"
	for raw in "RAW_PAYLOAD_SENTINEL" "RAW_STDERR_SENTINEL" "synthetic-deploy-token"; do
		forbid "$output" "$raw" "deploy guard output: $label"
	done
	[ "$(blocks lk "$deploy_guard_record")" -eq 1 ] || fail "deploy guard invoked deploy: $label"
	mapfile -t guard_args < <(record_args lk 1 "$deploy_guard_record")
	expect_args "deploy guard list: $label" "$deployment_list_expectation" "${guard_args[@]}"
	[ "$(record_env lk 1 LEPTOSKIT_CLOUD_TOKEN "$deploy_guard_record")" = "synthetic-deploy-token" ] || fail "deploy guard token env: $label"
}
deployment_state_object() {
	printf '{"id":"RAW_PAYLOAD_SENTINEL","state":{"state":"%s"}}' "$1"
}
expect_deploy_blocked "request failure" "failed to list production deployments" \
	'{"RAW_PAYLOAD_SENTINEL":' 7
expect_deploy_blocked "request failure with valid JSON" "failed to list production deployments" \
	"$(deployment_state_object live)" 7
expect_deploy_blocked "invalid JSON" "not valid JSON" \
	'[{"RAW_PAYLOAD_SENTINEL":' 0
expect_deploy_blocked "unexpected response shape" "unexpected response shape" \
	'{"RAW_PAYLOAD_SENTINEL":{"state":{"state":"live"}}}' 0
expect_deploy_blocked "malformed deployment entry" "unexpected response shape" \
	'[{"id":"RAW_PAYLOAD_SENTINEL","state":"live"}]' 0
expect_deploy_blocked "unknown deployment state" "unknown state" \
	'[{"id":"RAW_PAYLOAD_SENTINEL","state":{"state":"paused"}}]' 0
for state in queued building migrating rolling_out; do
	expect_deploy_blocked "in-flight $state" "in-flight deployment" \
		"[{\"id\":\"RAW_PAYLOAD_SENTINEL\",\"state\":{\"state\":\"live\"}},$(deployment_state_object "$state")]" 0
done
terminal_record="$TMP/deploy-terminal.record"
if ! (
	cd "$TMP"
	PATH="$mock_bin:$PATH" MOCK_RECORD="$terminal_record" \
		LEPTOSKIT_CLOUD_TOKEN="synthetic-deploy-token" \
		MOCK_DEPLOYMENTS_OUTPUT='[{"id":"RAW_PAYLOAD_SENTINEL","state":{"state":"live"}},{"state":{"state":"superseded"}},{"state":{"state":"failed","stage":"rolling_out","blocker":"not_ready"}},{"state":{"state":"cancelled"}}]' \
		MOCK_DEPLOYMENTS_STDERR="RAW_STDERR_SENTINEL" \
		bash -c "$deploy_script"
) >"$TMP/deploy-terminal.out" 2>&1; then
	cat "$TMP/deploy-terminal.out" >&2
	fail "deploy rejected terminal deployment states"
fi
for raw in "RAW_PAYLOAD_SENTINEL" "RAW_STDERR_SENTINEL" "synthetic-deploy-token"; do
	forbid "$(cat "$TMP/deploy-terminal.out")" "$raw" "terminal deploy output"
done
[ "$(blocks lk "$terminal_record")" -eq 2 ] || fail "terminal deploy must list deployments then deploy once"
mapfile -t terminal_list_args < <(record_args lk 1 "$terminal_record")
expect_args "terminal deploy list" "$deployment_list_expectation" "${terminal_list_args[@]}"
mapfile -t terminal_deploy_args < <(record_args lk 2 "$terminal_record")
expect_args "terminal deploy" "$deployment_deploy_expectation" "${terminal_deploy_args[@]}"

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
