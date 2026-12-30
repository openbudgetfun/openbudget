#!/usr/bin/env bash
# Checks who may sign the Windows downloads and what happens when they are not
# signed. The signing itself needs Windows: a pull request rehearses it there.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
downloads="$root/.github/workflows/downloads.yml"

fail() {
	echo "FAIL: $*" >&2
	exit 1
}
job() { # <workflow> <job>
	awk -v job="$2" '
		$0 == "  " job ":" { on = 1; next }
		on && /^  [^ ]/ { exit }
		on
	' "$1"
}
need() { [[ $1 == *"$2"* ]] || fail "$3: missing [$2]"; }

# Only these two jobs may ask GitHub for a token that Azure trusts, and only on
# main, in the environment that the trust is limited to.
for spec in "$downloads:sign-windows" "$root/.github/workflows/windows-signing-check.yml:sign"; do
	block="$(job "${spec%:*}" "${spec##*:}")"
	need "$block" "github.repository == 'openbudgetfun/openbudget' && github.ref == 'refs/heads/main'" "$spec"
	need "$block" $'environment:\n      name: windows-release\n' "$spec"
	need "$block" "id-token: write" "$spec"
done
need "$(job "$downloads" sign-windows)" "vars.WINDOWS_DOWNLOAD_SIGNING_ENABLED == 'true'" "the switch"
need "$(job "$downloads" sign-windows)" "needs.preflight.outputs.release == 'true'" "releases only"
rehearsal="$(job "$downloads" rehearse-windows)"
need "$rehearsal" "github.event_name == 'pull_request'" "the rehearsal"
for bad in "secrets." "id-token" "environment:" "azure/login"; do
	[[ $rehearsal != *"$bad"* ]] || fail "the rehearsal must not have $bad"
done
users="$(grep -lE 'azure/login@|AZURE_CLIENT_ID|name: windows-release' "$root"/.github/workflows/*.yml | xargs -n1 basename | paste -sd' ')"
[[ $users == "downloads.yml windows-signing-check.yml" ]] || fail "others can sign: $users"
grep -REho 'uses: azure/[a-z-]+@.*' "$root/.github" | grep -vE '@[0-9a-f]{40} # v[0-9.]+$' &&
	fail "an Azure action is not pinned to a commit"

# The real condition of the job that lets files through, for each outcome.
condition="$(job "$downloads" files | awk '/^    if: >-$/ { on = 1; next } on && /^    [^ ]/ { exit } on' |
	tr '\n' ' ' | sed -e 's/^ *\${{//' -e 's/}} *$//')"
files_run() { # <event> <switch> <sign-windows> <check-signed-windows>
	# shellcheck disable=SC2016 # These are JavaScript's own.
	node -e '
		const [condition, event, on, sign, check] = process.argv.slice(1);
		const js = condition.replace(/needs\.([a-z-]+)\.result/g, (_, name) => `result["${name}"]`);
		const result = {
			command: "success", app: "success", "sign-mac": "skipped", "check-signed-mac": "skipped",
			"sign-windows": sign, "check-signed-windows": check,
		};
		const run = new Function("result", "github", "vars", "cancelled", `return Boolean(${js})`);
		console.log(run(result, { event_name: event }, { WINDOWS_DOWNLOAD_SIGNING_ENABLED: on }, () => false));
	' "$condition" "$@"
}
expect() { # <true|false> <event> <switch> <sign-windows> <check-signed-windows>
	local expected="$1"
	shift
	[[ $(files_run "$@") == "$expected" ]] || fail "with [$*] the files should be let through: $expected"
}
expect true workflow_run "" skipped skipped
expect true workflow_run false skipped skipped
expect true workflow_run true success success
expect true pull_request true skipped skipped
for outcome in failure cancelled skipped; do
	expect false workflow_run true "$outcome" skipped
	expect false workflow_run true success "$outcome"
	expect false workflow_dispatch true "$outcome" skipped
done
expect false workflow_run "" failure skipped

# Each value a release needs is asked for by name before anything starts.
values=(
	AZURE_CLIENT_ID=11111111-2222-3333-4444-555555555555
	AZURE_TENANT_ID=11111111-2222-3333-4444-555555555555
	AZURE_SUBSCRIPTION_ID=11111111-2222-3333-4444-555555555555
	WINDOWS_SIGNING_ENDPOINT=https://weu.codesigning.azure.net
	WINDOWS_SIGNING_ACCOUNT=openbudget
	WINDOWS_SIGNING_PROFILE=openbudget-downloads
	"WINDOWS_SIGNER_NAME=Example Limited"
)
check_values() { env GITHUB_OUTPUT=/dev/null "${values[@]}" "$@" bash "$root/tools/desktop/sign-windows.sh" values 2>&1; }
[[ $(check_values) == "signer=Example Limited" ]] || fail "good values were refused"
for value in "${values[@]}"; do
	name="${value%%=*}"
	if said="$(check_values "$name=")"; then fail "an empty $name was accepted"; fi
	need "$said" "::error::sign-windows: $name" "an empty $name"
	grep -q "$name" "$root/docs/store/desktop-signing.md" || fail "the guide does not name $name"
done
if check_values WINDOWS_SIGNING_ENDPOINT=https://codesigning.azure.net.example.com >/dev/null; then
	fail "an address that is not Azure's was accepted"
fi

echo "Windows signing offline tests passed."
