#!/usr/bin/env bash
# Run the real signing readiness steps against offline API fixtures.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
READINESS="$ROOT/.github/workflows/signing-readiness.yml"
CI="$ROOT/.github/workflows/ci.yml"
DOCS="$ROOT/docs/store/signing-readiness.md"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/openbudget-signing-readiness.XXXXXXXX")"
trap 'rm -rf "$TMP"' EXIT

fail() {
	echo "FAIL: $*" >&2
	exit 1
}
need() {
	case "$1" in
	*"$2"*) ;;
	*) fail "$3: missing [$2]" ;;
	esac
}
forbid() {
	case "$1" in
	*"$2"*) fail "$3: unexpected [$2]" ;;
	esac
}
job_block() {
	awk -v job="$2" '
		$0 == "  " job ":" { on = 1; print; next }
		on && /^  [A-Za-z0-9_-]+:/ { exit }
		on && /^  #/ { exit }
		on { print }
	' "$1"
}
# The first `run: |` block after the named step.
run_block() {
	awk -v marker="- name: $2" '
		!found && index($0, marker) { found = 1; next }
		found && !in_run && /^ *run: \|/ { in_run = 1; next }
		in_run {
			if ($0 ~ /^ *$/) { print ""; next }
			match($0, /^ */)
			if (!indent) indent = RLENGTH
			if (RLENGTH < indent) exit
			print substr($0, indent + 1)
		}
	' "$1"
}

for path in "$READINESS" "$CI" "$DOCS"; do
	[[ -f $path ]] || fail "missing $path"
done

# ---------------------------------------------------------------------------
# Readiness workflow: main only, no permissions, booleans only.
# ---------------------------------------------------------------------------
workflow="$(grep -v '^ *#' "$READINESS")"
triggers="$(awk '/^on:/ { on = 1; next } on && /^[a-z]/ { exit } on && NF' <<<"$workflow")"
[[ $triggers == $'  push:\n    branches: [main]\n  workflow_dispatch:' ]] ||
	fail "readiness must run only on main pushes and manual dispatch"
need "$workflow" $'\npermissions: {}\n' "no token permissions"
[[ $(grep -c 'permissions:' <<<"$workflow") == 1 ]] || fail "jobs must not add permissions"
for bad in "uses:" "outputs:" "GITHUB_OUTPUT" "GITHUB_ENV" "github.token" "continue-on-error" \
	"set -x" "toJSON" "secrets: inherit" "monosecret"; do
	forbid "$workflow" "$bad" "readiness workflow"
done

boolean="\${{ secrets.OP_SERVICE_ACCOUNT_TOKEN != '' }}"
[[ $(grep -c 'secrets\.' <<<"$workflow") == 6 ]] || fail "one presence check per job"
while IFS= read -r line; do
	[[ $line =~ ^\ +(TOKEN|FALLBACK)_PRESENT:\ (.*)$ && ${BASH_REMATCH[2]} == "$boolean" ]] ||
		fail "secrets may only be read as a presence boolean: $line"
done < <(grep 'secrets\.' <<<"$workflow")

jobs="$(awk '/^jobs:/ { on = 1; next } on && /^  [a-z-]+:$/ { sub(/:$/, ""); print $1 }' <<<"$workflow" | paste -sd, -)"
[[ $jobs == no-fallback,android-play,android-solana,ios,mac-app-store,desktop-release ]] || fail "unexpected jobs: $jobs"
for job in ${jobs//,/ }; do
	block="$(job_block "$READINESS" "$job")"
	need "$block" "github.repository == 'openbudgetfun/openbudget' && github.ref == 'refs/heads/main'" "$job main guard"
	need "$block" "(github.event_name == 'push' || github.event_name == 'workflow_dispatch')" "$job event guard"
	forbid "$block" "always()" "$job"
	forbid "$block" "cancelled()" "$job"
	forbid "$block" "failure()" "$job"
done

fallback="$(job_block "$READINESS" no-fallback)"
forbid "$fallback" "environment:" "fallback check must be environment-free"
# Each environment job names exactly the environment its signing job uses.
for spec in android-play:android-play-aab:android-store android-solana:android-solana-apk:android-store \
	ios:ios-store:ios-store mac-app-store:mac-app-store:mac-app-store \
	desktop-release:desktop-release:downloads; do
	IFS=: read -r job environment signer <<<"$spec"
	block="$(job_block "$READINESS" "$job")"
	need "$block" $'\n    needs: no-fallback\n' "$job fallback dependency"
	need "$block" $'\n    environment: '"$environment"$'\n' "$job environment"
	grep -Eq "(name|environment): $environment\$" "$ROOT/.github/workflows/$signer.yml" ||
		fail "$environment is not a signing environment in $signer.yml"
done
need "$(job_block "$READINESS" mac-app-store)" "vars.MAC_APP_STORE_ENABLED == 'true'" "Mac enable flag"
need "$(job_block "$READINESS" desktop-release)" "vars.MAC_DOWNLOAD_SIGNING_ENABLED == 'true'" "Mac download enable flag"

check_presence() {
	local name="$1" variable="$2" value="$3" expected="$4" script status=0
	script="$(run_block "$READINESS" "$name")"
	[[ -n $script ]] || fail "could not extract step $name"
	env "$variable=$value" bash -c "$script" >"$TMP/log" 2>&1 || status=$?
	if [[ $expected == pass ]]; then
		[[ $status == 0 ]] || fail "$name with '$value' should pass"
	else
		[[ $status != 0 ]] || fail "$name with '$value' should fail"
		grep -q '^::error::' "$TMP/log" || fail "$name needs a clear error"
	fi
}
check_presence "Require no repository or organization fallback" FALLBACK_PRESENT false pass
check_presence "Require no repository or organization fallback" FALLBACK_PRESENT true fail
check_presence "Require no repository or organization fallback" FALLBACK_PRESENT '' fail
for environment in android-play-aab android-solana-apk ios-store mac-app-store desktop-release; do
	check_presence "Require the $environment token" TOKEN_PRESENT true pass
	check_presence "Require the $environment token" TOKEN_PRESENT false fail
	check_presence "Require the $environment token" TOKEN_PRESENT '' fail
done

# ---------------------------------------------------------------------------
# CI check: unconditional, read-only, no checkout, secrets or environment.
# ---------------------------------------------------------------------------
check="$(job_block "$CI" signing-readiness)"
need "$check" $'\n    name: Store signing readiness\n' "stable check name"
need "$check" $'\n    permissions:\n      actions: read\n      contents: read\n    steps:\n' "minimal permissions"
for bad in "uses:" "secrets." "environment:" "continue-on-error" "write" $'\n    if:' $'\n    needs:' $'\n        if:'; do
	forbid "$check" "$bad" "CI check"
done
need "$check" "PR_HEAD_SHA: \${{ github.event.pull_request.head.sha }}" "PR head, not the merge commit"
need "$check" "PR_HEAD_REF: \${{ github.event.pull_request.head.ref }}" "PR head branch"
need "$check" "PR_BASE_REF: \${{ github.event.pull_request.base.ref }}" "PR base branch"
need "$(cat "$CI")" $'\n  pull_request:\n  workflow_dispatch:\n' "both release PR event paths"

run_block "$CI" "require signing readiness for the release base commit" >"$TMP/check.sh"
[[ -s $TMP/check.sh ]] || fail "could not extract the CI check"
forbid "$(cat "$TMP/check.sh")" "\${{" "no expression interpolation in the script"
# Waiting cases use a two-wait copy. The unmodified bound is exercised once per path.
sed -e 's/{1\.\.61}/{1..3}/' -e 's/attempt <= 60/attempt <= 2/' "$TMP/check.sh" >"$TMP/short.sh"
[[ $(diff "$TMP/check.sh" "$TMP/short.sh" | grep -c '^>') == 2 ]] || fail "could not shorten the wait bound"
# Every readiness job the check requires must exist under that exact name.
for job in ${jobs//,/ }; do
	name="$(job_block "$READINESS" "$job" | sed -n 's/^    name: //p')"
	grep -Fq "'$name'" "$TMP/check.sh" || fail "CI does not require job '$name'"
done

export FIXTURE="$TMP/fixture"
mkdir -p "$TMP/bin" "$FIXTURE"
cat >"$TMP/bin/gh" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"$FIXTURE/calls"
[[ ! -f $FIXTURE/api-error || $* != *"$(cat "$FIXTURE/api-error")"* ]] || exit 1
repo=repos/openbudgetfun/openbudget
case "$*" in
"api $repo/git/commits/$HEAD_COMMIT") cat "$FIXTURE/head" ;;
"api $repo/git/ref/heads/main") cat "$FIXTURE/main" ;;
"api $repo/actions/workflows/signing-readiness.yml/runs?head_sha=$BASE_COMMIT&per_page=100") cat "$FIXTURE/runs" ;;
"api $repo/actions/runs/12/jobs?filter=latest&per_page=100") cat "$FIXTURE/jobs" ;;
*)
	echo "unexpected API call: $*" >&2
	exit 2
	;;
esac
MOCK
# Count waits, and let a case change the API state while the check is waiting.
cat >"$TMP/bin/sleep" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
echo "$1" >>"$FIXTURE/sleeps"
for file in runs main; do
	[[ ! -f $FIXTURE/later-$file ]] || mv "$FIXTURE/later-$file" "$FIXTURE/$file"
done
MOCK
chmod +x "$TMP/bin/gh" "$TMP/bin/sleep"

export HEAD_COMMIT=1111111111111111111111111111111111111111
export BASE_COMMIT=2222222222222222222222222222222222222222
OTHER=3333333333333333333333333333333333333333

# run <number> <status> <conclusion|null> [jq edit]
run() {
	jq -cn --arg sha "$BASE_COMMIT" --argjson number "$1" --arg status "$2" --arg conclusion "$3" '
		{id: 12, head_sha: $sha, head_branch: "main", event: "push",
		 path: ".github/workflows/signing-readiness.yml",
		 repository: {full_name: "openbudgetfun/openbudget"},
		 head_repository: {full_name: "openbudgetfun/openbudget"},
		 status: $status, conclusion: (if $conclusion == "null" then null else $conclusion end),
		 run_number: $number, run_attempt: 1,
		 run_started_at: "2026-01-01T00:0\($number):00Z"}' | jq -c "${4:-.}"
}
runs() {
	jq -s '{workflow_runs: .}' >"$FIXTURE/${1:-runs}"
}
job_names=(
	'Reject inherited signing token'
	'Android Play signing token present'
	'Android Solana signing token present'
	'iOS signing token present'
)
jobs_fixture() {
	printf '%s\n' "${job_names[@]}" | jq -R --arg sha "$BASE_COMMIT" \
		'{name: ., head_sha: $sha, status: "completed", conclusion: "success"}' |
		jq -s '{jobs: (. + [("Mac App Store", "Mac download" | {name: "\(.) signing token present", status: "completed", conclusion: "skipped"})])}' >"$FIXTURE/jobs"
}
edit() {
	jq "$2" "$FIXTURE/$1" >"$FIXTURE/edited"
	mv "$FIXTURE/edited" "$FIXTURE/$1"
}
reset() {
	rm -rf "$FIXTURE"
	mkdir -p "$FIXTURE"
	touch "$FIXTURE/calls" "$FIXTURE/sleeps"
	jq -n --arg base "$BASE_COMMIT" '{parents: [{sha: $base}]}' >"$FIXTURE/head"
	jq -n --arg base "$BASE_COMMIT" '{object: {sha: $base}}' >"$FIXTURE/main"
	run 1 completed success | runs
	jobs_fixture
}
event() {
	export GITHUB_EVENT_NAME="$1" GITHUB_REF="$2" GITHUB_SHA="$OTHER"
	export PR_HEAD_REF='' PR_HEAD_SHA='' PR_BASE_REF='' MAC_APP_STORE_ENABLED='' MAC_DOWNLOAD_SIGNING_ENABLED=''
	case "$1" in
	pull_request)
		export PR_HEAD_REF="$3" PR_HEAD_SHA="$HEAD_COMMIT" PR_BASE_REF=main
		;;
	workflow_dispatch) GITHUB_SHA="$HEAD_COMMIT" ;;
	esac
}
release_pr() { event pull_request refs/pull/9/merge chore/release/release-pr; }
release_dispatch() { event workflow_dispatch refs/heads/chore/release/release-pr; }
check_run() {
	env PATH="$TMP/bin:$PATH" GH_TOKEN=synthetic bash "$TMP/${1:-short}.sh" >"$TMP/log" 2>&1
}
passes() {
	check_run || {
		cat "$TMP/log" >&2
		fail "$1 should pass"
	}
}
rejects() {
	if check_run "${3:-short}"; then
		fail "$1 should fail"
	fi
	grep -Fq -- "$2" "$TMP/log" || {
		cat "$TMP/log" >&2
		fail "$1: expected [$2]"
	}
}
skips() {
	passes "$1"
	grep -q 'Not the release pull request' "$TMP/log" || fail "$1 should not evaluate readiness"
	[[ ! -s $FIXTURE/calls ]] || fail "$1 must not call the API"
}

reset
event pull_request refs/pull/1/merge feat/anything
skips "ordinary pull request"
event workflow_dispatch refs/heads/main
skips "dispatch on main"
event workflow_dispatch refs/heads/feat/anything
skips "dispatch on a feature branch"
event push refs/heads/main
skips "push to main"
event push refs/heads/other
rejects "push elsewhere" "unexpected push"
event pull_request_target refs/heads/main
rejects "unknown event" "unsupported event"
release_pr
PR_BASE_REF=release
rejects "release PR against another base" "must target main"

for path in release_pr release_dispatch; do
	reset
	$path
	passes "$path with ready evidence"
	grep -q 'Validity is not checked' "$TMP/log" || fail "success must not claim validity"

	reset
	echo '{"workflow_runs":[]}' >"$FIXTURE/runs"
	rejects "$path without a run" "no completed signing-readiness run" check
	[[ $(wc -l <"$FIXTURE/sleeps") == 60 && $(sort -u "$FIXTURE/sleeps") == 10 ]] ||
		fail "$path must wait at most sixty times ten seconds"

	reset
	run 1 completed success ".head_sha = \"$OTHER\"" | runs
	rejects "$path with a run for another commit" "no completed signing-readiness run"

	reset
	jq -n --arg sha "$OTHER" '{object: {sha: $sha}}' >"$FIXTURE/main"
	rejects "$path with a stale release base" "is not current main"

	reset
	run 1 in_progress null | runs
	run 1 completed success | runs later-runs
	passes "$path after an in-progress run finishes"
	[[ $(wc -l <"$FIXTURE/sleeps") == 1 ]] || fail "$path should wait once"

	reset
	echo '{"workflow_runs":[]}' >"$FIXTURE/runs"
	run 1 completed success | runs later-runs
	passes "$path after a run appears"

	reset
	run 1 queued null | runs
	rejects "$path with a run that never finishes" "no completed signing-readiness run"
	[[ $(wc -l <"$FIXTURE/sleeps") == 2 ]] || fail "$path wait must stay bounded"

	reset
	run 1 waiting null | runs
	run 1 waiting null | runs later-runs
	rejects "$path with a run awaiting approval" "no completed signing-readiness run"

	reset
	{
		run 1 completed success
		run 2 in_progress null
	} | runs
	rejects "$path must not fall back to an older success" "no completed signing-readiness run"

	reset
	{
		run 2 completed failure
		run 1 completed success
	} | runs
	rejects "$path with a newer failure" "did not succeed"

	reset
	{
		run 1 completed failure '.run_attempt = 2 | .run_started_at = "2026-01-01T00:09:00Z"'
		run 2 completed success
	} | runs
	rejects "$path with a newer re-run of an older run" "did not succeed"

	for conclusion in failure cancelled skipped timed_out neutral null; do
		reset
		run 1 completed "$conclusion" | runs
		rejects "$path with a $conclusion run" "did not succeed"
	done

	reset
	run 1 completed success '.run_attempt = 2' | runs
	rejects "$path with a partial re-run" "was re-run"

	for change in '.head_branch = "feat/x"' '.event = "pull_request"' \
		'.path = ".github/workflows/other.yml"' '.repository.full_name = "fork/openbudget"' \
		'.head_repository.full_name = "fork/openbudget"'; do
		reset
		run 1 completed success "$change" | runs
		rejects "$path with untrusted run $change" "no completed signing-readiness run"
	done

	for name in "${job_names[@]}"; do
		# $n is a jq variable.
		# shellcheck disable=SC2016
		for change in 'map(select(.name != $n))' \
			'map(if .name == $n then .conclusion = "skipped" else . end)' \
			'map(if .name == $n then .conclusion = "failure" else . end)' \
			'map(if .name == $n then .status = "in_progress" else . end)' \
			'map(if .name == $n then .head_sha = "other" else . end)' \
			'. + map(select(.name == $n))'; do
			reset
			jq --arg n "$name" ".jobs |= ($change)" "$FIXTURE/jobs" >"$FIXTURE/edited"
			mv "$FIXTURE/edited" "$FIXTURE/jobs"
			rejects "$path: $name, $change" "job '$name' did not succeed"
		done
	done

	reset
	MAC_APP_STORE_ENABLED=true
	rejects "$path with an enabled but skipped Mac job" "Mac App Store signing token present"
	MAC_APP_STORE_ENABLED='' MAC_DOWNLOAD_SIGNING_ENABLED=true
	rejects "$path with an enabled but skipped download job" "Mac download signing token present"
	MAC_APP_STORE_ENABLED=true
	edit jobs "(.jobs[] | select(.name | startswith(\"Mac\"))) |= (.conclusion = \"success\" | .head_sha = \"$BASE_COMMIT\")"
	passes "$path with a ready Mac destination"

	reset
	run 1 in_progress null | runs
	jq -n --arg sha "$OTHER" '{object: {sha: $sha}}' >"$FIXTURE/later-main"
	rejects "$path when main moves during the wait" "is not current main"

	for parents in '[]' '[{"sha":"a"},{"sha":"b"}]' '[{"sha":"not-a-commit"}]'; do
		reset
		echo "{\"parents\":$parents}" >"$FIXTURE/head"
		rejects "$path with parents $parents" "release"
	done

	for endpoint in git/commits git/ref /runs? /jobs?; do
		reset
		echo "$endpoint" >"$FIXTURE/api-error"
		rejects "$path when $endpoint fails" "Store signing readiness"
	done

	for file in runs jobs; do
		for body in '' '{}' 'not json'; do
			reset
			printf '%s' "$body" >"$FIXTURE/$file"
			if check_run; then
				fail "$path must reject a '$body' $file response"
			fi
		done
	done
done

for needle in "Presence is not validity" "Restrict deployment branches" "required status checks" \
	"gh workflow run signing-readiness.yml --ref main" "Store signing readiness"; do
	need "$(cat "$DOCS")" "$needle" "rollout docs"
done
if command -v actionlint >/dev/null 2>&1; then
	actionlint -no-color "$READINESS" "$CI" || fail "actionlint rejected a signing readiness workflow"
fi

echo "Signing readiness offline tests passed."
