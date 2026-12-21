#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORKFLOW="$ROOT/.github/workflows/android-store.yml"
TOOLS="$ROOT/tools/store/android"
RELEASE="$TOOLS/release.sh"
REVIEW="$TOOLS/review.sh"
INSTALLER="$TOOLS/install-tools.sh"
MONOSECRET="$TOOLS/monosecret.toml"
DOCS="$ROOT/docs/store/android-ci.md"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/openbudget-android-store-test.XXXXXXXX")"
TMP="$(cd "$TMP" && pwd -P)"
BASE_PATH="$PATH"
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
	*) ;;
	esac
}
file_has() {
	grep -Fq -- "$2" "$1" || fail "$3: missing [$2] in $1"
}
file_lacks() {
	! grep -Fq -- "$2" "$1" || fail "$3: unexpected [$2] in $1"
}
forbid_duplicate_parsers() {
	local text="$1" label="$2"
	for needle in "read_build_number()" "read_lock_version()" "read_toml()" \
		"gsub(/[[:space:]]+"; do
		forbid "$text" "$needle" "$label duplicate parser"
	done
}
job_block() {
	awk -v job="$1" '
		$0 == "  " job ":" { on = 1 }
		on && /^  [A-Za-z0-9_-]+:/ && $0 != "  " job ":" { exit }
		on { print }
	' "$WORKFLOW"
}
line_of() {
	awk -v needle="$1" 'index($0, needle) { print NR; exit }' "$2"
}
replace_in_file() {
	local expression="$1" path="$2" tmp
	tmp="$path.tmp.$$"
	sed "$expression" "$path" >"$tmp"
	mv "$tmp" "$path"
}
replace_lock_root_version() {
	local path="$1" version="$2" tmp
	tmp="$path.tmp.$$"
	awk -v version="$version" '
		/^\[\[package\]\]$/ { in_pkg = 1; is_root = 0; print; next }
		in_pkg && /^name = "openbudget_kit"$/ { is_root = 1; print; next }
		in_pkg && is_root && /^version = "/ {
			print "version = \"" version "\""
			is_root = 0
			next
		}
		{ print }
	' "$path" >"$tmp"
	mv "$tmp" "$path"
}
list_regular_files() {
	local dir="$1" entry
	(
		cd "$dir" || exit 1
		for entry in * .[!.]* ..?*; do
			if [ -f "$entry" ] && [ ! -L "$entry" ]; then
				printf '%s\n' "$entry"
			fi
		done
	)
}
extract_run_block() {
	local marker="$1" output="$2"
	awk -v marker="$marker" '
		BEGIN { found = 0; in_run = 0; content_indent = -1 }
		!found && index($0, "- name: " marker) { found = 1; next }
		found && !in_run && /^[[:space:]]*run: \|/ { in_run = 1; next }
		found && in_run {
			if ($0 ~ /^[[:space:]]*$/) { print ""; next }
			match($0, /^[[:space:]]*/)
			indent = RLENGTH
			if (content_indent == -1) content_indent = indent
			if (indent < content_indent) exit
			print substr($0, content_indent + 1)
		}
	' "$WORKFLOW" >"$output"
}

# ---------------------------------------------------------------------------
# Static workflow, docs, MonoSecret and manifest checks.
# ---------------------------------------------------------------------------

for path in "$WORKFLOW" "$RELEASE" "$INSTALLER" "$MONOSECRET" "$DOCS" "$ROOT/tests/test_android_store.sh"; do
	[ -f "$path" ] || fail "missing required file: $path"
done
tool_files="$(list_regular_files "$TOOLS" | LC_ALL=C sort | paste -sd, -)"
[ "$tool_files" = "install-tools.sh,monosecret.toml,release.sh,review.sh" ] ||
	fail "unexpected files in tools/store/android: $tool_files"
for script in "$RELEASE" "$INSTALLER" "$REVIEW"; do
	[ "$(head -n 1 "$script")" = "#!/usr/bin/env bash" ] ||
		fail "tool script must be Bash: $script"
done

file_has "$WORKFLOW" "  workflow_run:" "automatic trigger"
file_has "$WORKFLOW" "    workflows: [release]" "release workflow trigger"
file_has "$WORKFLOW" "    types: [completed]" "release completion trigger"
file_has "$WORKFLOW" "    branches: [main]" "release main branch trigger"
file_has "$WORKFLOW" "  workflow_dispatch:" "manual trigger"
file_has "$WORKFLOW" "        default: true" "manual dry-run default"
for bad in "  release:" "  push:" "  pull_request:" "  pull_request_target:" \
	"  schedule:" "  workflow_call:" "  repository_dispatch:"; do
	file_lacks "$WORKFLOW" "$bad" "trigger guard"
done
file_has "$WORKFLOW" "permissions: {}" "top-level permissions"
for bad in "contents: write" "actions: write" "packages: write" "id-token:" \
	"secrets.GITHUB_TOKEN" "set -x" "lk publish" "lk cloud" "--submit" \
	"androidpublisher" "googleapis" "dapp-store" "fastlane" "gh release" \
	"github.run_number" "RUN_NUMBER"; do
	file_lacks "$WORKFLOW" "$bad" "no write/store/trace scope"
done
[ "$(grep -Fc "      contents: read" "$WORKFLOW")" -eq 6 ] || fail "each job must request only contents: read"
[ "$(grep -Fc "persist-credentials: false" "$WORKFLOW")" -eq 6 ] || fail "all checkouts must disable credential persistence"
[ "$(grep -Fc "fetch-depth: 0" "$WORKFLOW")" -eq 6 ] || fail "all checkouts must fetch full history"
[ "$(grep -Fc "actions/checkout@11d5960a326750d5838078e36cf38b85af677262" "$WORKFLOW")" -eq 6 ] ||
	fail "all checkouts must use the pinned checkout action"
[ "$(grep -Fc "actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02" "$WORKFLOW")" -eq 2 ] ||
	fail "both signed artifact uploads must use the pinned upload action"
[ "$(grep -Fc "dtolnay/rust-toolchain@df2a88e9fe4098bad09cb42c3dec7187f15861fc" "$WORKFLOW")" -eq 2 ] ||
	fail "both signing jobs must use the pinned Rust action"
while IFS= read -r line; do
	case "$line" in
	*"@ "[0-9a-f]*) fail "unpinned action: $line" ;;
	esac
	printf '%s\n' "$line" | grep -Eq '@[0-9a-f]{40}([[:space:]]|$)' || fail "unpinned action: $line"
done < <(grep -E '^[[:space:]]+uses:' "$WORKFLOW" || true)
[ "$(grep -Fc "secrets.OP_SERVICE_ACCOUNT_TOKEN" "$WORKFLOW")" -eq 4 ] ||
	fail "one protected environment token per signing or review job"
[ "$(grep -Fc "run: bash tools/store/android/install-tools.sh" "$WORKFLOW")" -eq 2 ] ||
	fail "only the two signed jobs may install pinned tools and 1Password CLI"
file_has "$WORKFLOW" "github.event.workflow_run.conclusion == 'success'" "successful release guard"
file_has "$WORKFLOW" "github.event.workflow_run.event == 'push'" "release push guard"
file_has "$WORKFLOW" "github.event.workflow_run.head_branch == 'main'" "release head branch guard"
file_has "$WORKFLOW" "github.event.workflow_run.head_repository.full_name == 'openbudgetfun/openbudget'" "release origin guard"
file_has "$WORKFLOW" 'ref: ${{ github.event_name == '\''workflow_run'\'' && github.event.workflow_run.head_sha || github.sha }}' "exact event checkout ref"
file_has "$WORKFLOW" "origin/main" "origin ancestry guard"
file_has "$WORKFLOW" "git merge-base --is-ancestor" "origin ancestry check"
file_has "$WORKFLOW" 'refs/tags/$tag^{commit}' "immutable release tag check"
file_has "$WORKFLOW" "INPUT_DRY_RUN" "manual dry-run guard"
file_has "$WORKFLOW" "dry_run must be true" "manual signing rejection"

preflight="$(job_block preflight)"
for bad in "secrets." "OP_SERVICE_ACCOUNT_TOKEN" "monosecret" "environment:" \
	"tools/store/android/" "lk build" "1Password CLI" "op_linux_amd64"; do
	forbid "$preflight" "$bad" "credential-free preflight"
done
for needle in "github.repository == 'openbudgetfun/openbudget'" \
	"github.ref == 'refs/heads/main'" \
	"github.event_name == 'workflow_dispatch'" \
	"github.event_name == 'workflow_run'" \
	"github.event.workflow_run.conclusion == 'success'" \
	"github.event.workflow_run.event == 'push'" \
	"github.event.workflow_run.head_branch == 'main'" \
	"github.event.workflow_run.head_repository.full_name == 'openbudgetfun/openbudget'"; do
	need "$preflight" "$needle" "preflight job gate"
done
need "$preflight" "origin/main" "preflight origin check"
need "$preflight" "refs/tags/" "preflight tag guard"
need "$preflight" "git rev-parse HEAD" "preflight HEAD guard"
need "$preflight" "signing=true" "preflight signing decision"
need "$preflight" "signing=false" "preflight dry-run decision"
need "$preflight" "scripts/check-release-version.sh --root \"\$PWD\" --format values" "preflight centralized metadata parse"
need "$preflight" "release version metadata check failed" "preflight metadata checker failure guard"
need "$preflight" "package_id" "preflight package parse"
need "$preflight" "leptoskit.toml targets.android.platform" "preflight Android platform parse"
forbid "$preflight" "read_build_number" "preflight must reuse checked-in build parser"
forbid "$preflight" "read_lock_version" "preflight must reuse checked-in lock parser"
forbid "$preflight" "read_toml Cargo.toml" "preflight must reuse checked-in Cargo parser"
need "$preflight" "GH_TOKEN: \${{ github.token }}" "preflight read-only API token"
for duplicate in "read_build_number()" "read_lock_version()" "gsub(/[[:space:]]+"; do
	file_lacks "$WORKFLOW" "$duplicate" "workflow must reuse centralized release metadata parser"
done
file_has "$WORKFLOW" "scripts/check-release-version.sh" "workflow centralized release metadata parser"
need "$preflight" "gh api" "preflight GitHub release API check"
need "$preflight" "repos/openbudgetfun/openbudget/releases/tags/" "preflight release tag endpoint"
need "$preflight" "published_at" "preflight published release check"
need "$preflight" "must be published, non-draft and non-prerelease" "preflight release state guard"
need "$preflight" "refusing to sign" "preflight fail-closed API error"
need "$preflight" "skipping signed Android build" "preflight clean normal-push skip"
for bad in "gh release" "gh pr" "gh workflow"; do
	forbid "$preflight" "$bad" "preflight no store/release mutation CLI"
done

dry_run="$(job_block dry-run)"
for bad in "environment:" "secrets." "OP_SERVICE_ACCOUNT_TOKEN" "monosecret" \
	"tools/store/android/install-tools.sh" "release.sh build" "lk build" "upload-artifact" \
	"1Password CLI" "op_linux_amd64"; do
	forbid "$dry_run" "$bad" "public dry-run credential/build scope"
done
need "$dry_run" "github.event_name == 'workflow_dispatch'" "dry-run event guard"
need "$dry_run" "inputs.dry_run == true" "dry-run input guard"
need "$dry_run" "needs.preflight.outputs.signing == 'false'" "dry-run signing boundary"
need "$dry_run" "release.sh dry-run" "dry-run script invocation"
need "$dry_run" "needs.preflight.outputs.sha" "dry-run exact checkout sha"

play="$(job_block build-play-aab)"
solana="$(job_block build-solana-apk)"
need "$play" "bash scripts/store-plan.sh android" "Play bootstrap planner"
need "$play" "needs.preflight.outputs.aab_pending == 'true'" "Play retry guard"
need "$solana" "needs.preflight.outputs.apk_pending == 'true'" "independent Solana retry guard"
forbid "$solana" "store-plan.sh" "Solana must not use a Play plan"
for store in play solana; do
	if [[ $store == play ]]; then
		ext=aab
		flag=ANDROID_PLAY_REVIEW_ENABLED
	else
		ext=apk
		flag=ANDROID_SOLANA_REVIEW_ENABLED
	fi
	build="$(job_block build-$store-$ext)"
	review="$(job_block review-$store)"
	need "$preflight" "vars.$flag == 'true'" "separate review switch"
	need "$preflight" "vars.STORE_PLAN_SHA256 != ''" "reject inherited request digest"
	need "$build" "STORE_PLAN_SHA256: \${{ vars.STORE_PLAN_SHA256 }}" "signing request pin"
	need "$review" "STORE_PLAN_SHA256: \${{ vars.STORE_PLAN_SHA256 }}" "review request pin"
	need "$preflight" "vars.ANDROID_REVIEW_DECLARATIONS != ''" "reject inherited declarations"
	for needle in "openbudget-android-$store-custody" "review.sh $store check" "review.sh $store capture" \
		"if: needs.preflight.outputs.${store}_review != 'true'" "steps.custody.outputs.sign == 'true'"; do
		need "$build" "$needle" "private signing"
	done
	for needle in "needs: [preflight, build-$store-$ext]" "needs.preflight.outputs.${ext}_pending != 'true'" \
		"github.event_name == 'workflow_run'" "github.event.workflow_run.path == '.github/workflows/release.yml'" \
		"needs.preflight.outputs.signing == 'true'" "vars.$flag == 'true'" "needs.preflight.outputs.${store}_review == 'true'" \
		"environment: android-$store-review" "group: openbudget-android-$store-review" \
		'ref: ${{ needs.preflight.outputs.sha }}' "scripts/release-gate.sh android" "review.sh $store preflight" \
		"if: steps.approval.outputs.receipt != ''" "review.sh $store submit"; do
		need "$review" "$needle" "protected $store delivery"
	done
	forbid "$review" "download-artifact" "private custody only"
	forbid "$review" "KEYSTORE" "no signing secrets in review"
done
file_lacks "$ROOT/leptoskit.toml" "[publish.play]" "ordinary publish must stay unchanged"
for pair in "build-play-aab:$play" "build-solana-apk:$solana"; do
	job="${pair%%:*}"
	block="${pair#*:}"
	for needle in "github.event_name == 'workflow_run'" \
		"github.event.workflow_run.conclusion == 'success'" \
		"github.event.workflow_run.event == 'push'" \
		"github.event.workflow_run.head_branch == 'main'" \
		"github.event.workflow_run.head_repository.full_name == 'openbudgetfun/openbudget'" \
		"needs.preflight.result == 'success'" "needs.preflight.outputs.signing == 'true'" \
		"ref: \${{ needs.preflight.outputs.sha }}"; do
		need "$block" "$needle" "$job signing guard"
	done
	guard_line="$(printf '%s\n' "$block" | awk 'index($0, "Re-verify immutable origin commit and release tag before repository scripts") { print NR; exit }')"
	script_line="$(printf '%s\n' "$block" | awk 'index($0, "tools/store/android/") { print NR; exit }')"
	install_line="$(printf '%s\n' "$block" | awk 'index($0, "tools/store/android/install-tools.sh") { print NR; exit }')"
	secret_line="$(printf '%s\n' "$block" | awk 'index($0, "OP_SERVICE_ACCOUNT_TOKEN: ${{ secrets.") { print NR; exit }')"
	[ -n "$guard_line" ] && [ -n "$script_line" ] && [ "$guard_line" -lt "$script_line" ] ||
		fail "$job must verify immutable origin/tag/SHA before repository scripts"
	[ -n "$install_line" ] && [ -n "$secret_line" ] && [ "$install_line" -lt "$secret_line" ] ||
		fail "$job must install pinned tools and op before secrets"
	need "$block" "Install pinned Android release tools, 1Password CLI, SDK packages and bundletool" "$job 1Password CLI install step"
	need "$block" "refs/remotes/origin/main^{commit}" "$job origin recheck"
	need "$block" "refs/tags/v\${EXPECTED_VERSION}^{commit}" "$job tag recheck"
	need "$block" "EXPECTED_BUILD_NUMBER: \${{ needs.preflight.outputs.build_number }}" "$job build recheck env"
	need "$block" "bash scripts/check-release-version.sh --root \"\$PWD\"" "$job centralized metadata recheck"
	need "$block" "--expect-version \"\$EXPECTED_VERSION\"" "$job expected version recheck"
	need "$block" "--expect-build \"\$EXPECTED_BUILD_NUMBER\"" "$job expected build recheck"
	forbid_duplicate_parsers "$block" "$job signed guard"
	need "$block" "OP_SERVICE_ACCOUNT_TOKEN" "$job protected environment token"
	need "$block" "retention-days: 7" "$job short-lived artifact"
	need "$block" "overwrite: false" "$job immutable artifact"
	need "$block" "if-no-files-found: error" "$job fail-closed artifact upload"
done
need "$play" "name: android-play-aab" "separate Play environment"
need "$solana" "name: android-solana-apk" "separate Solana environment"
need "$play" "run --profile play_aab" "Play profile"
need "$solana" "run --profile solana_apk" "Solana profile"
for field in PLAY_KEYSTORE_BASE64 PLAY_KEYSTORE_PASSWORD PLAY_KEY_ALIAS PLAY_KEY_PASSWORD; do
	need "$play" "--include $field" "Play explicit include $field"
	forbid "$solana" "$field" "Solana profile boundary"
done
for field in SOLANA_KEYSTORE_BASE64 SOLANA_KEYSTORE_PASSWORD SOLANA_KEY_ALIAS SOLANA_KEY_PASSWORD; do
	need "$solana" "--include $field" "Solana explicit include $field"
	forbid "$play" "$field" "Play profile boundary"
done
for bad in "run --profile android_store" "solana_apk" "SOLANA_"; do
	forbid "$play" "$bad" "Play job isolation"
done
for bad in "play_aab" "PLAY_"; do
	forbid "$solana" "$bad" "Solana job isolation"
done
need "$play" "release.sh build-play-aab" "Play build command"
need "$solana" "release.sh build-solana-apk" "Solana build command"
need "$play" "openbudget-\${{ needs.preflight.outputs.version }}-build-\${{ needs.preflight.outputs.build_number }}-release.aab" "Play AAB upload path"
need "$solana" "openbudget-\${{ needs.preflight.outputs.version }}-build-\${{ needs.preflight.outputs.build_number }}-release.apk" "Solana APK upload path"
forbid "$play" "-release.apk" "Play job must not stage APK"
forbid "$solana" "-release.aab" "Solana job must not stage AAB"
forbid "$play" "aapt2 dump" "Play job AAB verification scope"
forbid "$solana" "bundletool validate" "Solana job APK verification scope"
forbid "$solana" "bundletool dump" "Solana job APK verification scope"
for doc_line in "update_contract" "androidpublisher"; do
	forbid "$play$solana" "$doc_line" "store submission guard"
done

for needle in "workflow_run" "conclusion == 'success'" "head_sha" "refs/heads/main" \
	"origin/main" "dry_run" "public" "credential-free" "workflow_dispatch" \
	"android-play-aab" "android-solana-apk" "play_aab" "solana_apk" \
	"PLAY_KEYSTORE_BASE64" "SOLANA_KEYSTORE_BASE64" "inherit = false" \
	"op://openbudget/android-play-aab/" "op://openbudget/android-solana-apk/" \
	"bundletool" "1.18.3" "a099cfa1543f55593bc2ed16a70a7c67fe54b1747bb7301f37fdfd6d91028e29" \
	"bundletool validate --bundle=" "bundletool dump manifest" "aapt2 dump badging" \
	"apksigner verify" "jarsigner -verify" "keytool -printcert" "SHA256SUMS" \
	"lk build --app-target android --release --platform android --build-number" \
	"ANDROID_PLAY_REVIEW_ENABLED" "ANDROID_SOLANA_REVIEW_ENABLED" "public-on-approval" "managed-publishing-on" \
	'runs on every push to `main`' "skip cleanly" "skip signing" \
	'peeled tag' 'exact `HEAD`' 'root `Cargo.toml` `[package].version`' \
	"published, non-draft and non-prerelease" "fail closed" \
	'mocked `gh` release API proof' \
	"1Password CLI" "2.43.0" "op_linux_amd64_v2.43.0.zip" \
	"bf8618bc435d44f024459f31c7e6c55f7497dcc4f05caf0168c59edd1facc751" \
	'exact `op` and `op.sig`' 'op --version' \
	"actionlint -no-color .github/workflows/android-store.yml" \
	"bash tests/test_android_store.sh" "git diff --check" \
	"build.json" "Cargo.lock" "Play history check" "Manual resubmission increment" \
	"Apple 1.0 exception" "Mac stamping" "reset = \"never\"" "GITHUB_TOKEN" \
	"duplicate signing" "checked-in counter"; do
	file_has "$DOCS" "$needle" "docs contract"
done
file_lacks "$DOCS" "without requiring a release tag, root \`Cargo.toml\` match check" \
	"docs must require version agreement in manual dry-run"
file_lacks "$DOCS" "github.run_number\", a monotonically" "docs must use checked-in counter"
for bad in "lk cloud" "standard upload to Google Play"; do
	file_lacks "$DOCS" "$bad" "docs no store publishing"
done

file_has "$MONOSECRET" "[providers.openbudget_1password]" "1Password provider"
file_has "$MONOSECRET" 'uri = "onepassword+token://openbudget"' "1Password vault target"
[ "$(awk -F'[][]' '/^\[profiles\./ { split($2, a, "."); if (a[1] == "profiles") print a[2] }' "$MONOSECRET" | sort -u | paste -sd, -)" = "play_aab,play_review,solana_apk,solana_review" ] ||
	fail "unexpected Android profiles"
[ "$(grep -Ec '^inherit = false$' "$MONOSECRET")" -eq 4 ] || fail "all profiles must be standalone"
[ "$(grep -Fc "ephemeral = true" "$MONOSECRET")" -eq 4 ] || fail "service token must be ephemeral"
for item in android-play-aab android-solana-apk; do
	for field in KEYSTORE_BASE64 KEYSTORE_PASSWORD KEY_ALIAS KEY_PASSWORD; do
		file_has "$MONOSECRET" "ref = { item = \"$item\", field = \"$field\" }" "1Password ref $item/$field"
	done
done
play_profile="$(awk '/^\[profiles\.play_aab\./{ f = 1 } /^\[profiles\.solana_apk\./{ f = 0 } f { print }' "$MONOSECRET")"
solana_profile="$(awk '/^\[profiles\.solana_apk\./{ f = 1 } /^\[profiles\.play_review\./{ f = 0 } f { print }' "$MONOSECRET")"
[ "$(printf '%s\n' "$play_profile" | grep -Fc 'ref = {')" -eq 4 ] || fail "Play profile must resolve exactly four refs"
[ "$(printf '%s\n' "$solana_profile" | grep -Fc 'ref = {')" -eq 4 ] || fail "Solana profile must resolve exactly four refs"
need "$play_profile" 'item = "android-play-aab"' "Play item isolation"
forbid "$play_profile" "android-solana-apk" "Play profile item isolation"
forbid "$play_profile" "SOLANA" "Play profile key isolation"
need "$solana_profile" 'item = "android-solana-apk"' "Solana item isolation"
forbid "$solana_profile" "android-play-aab" "Solana profile item isolation"
forbid "$solana_profile" "PLAY_" "Solana profile key isolation"
for profile in play_aab solana_apk play_review solana_review; do
	for needle in "[profiles.$profile.defaults]" "inherit = false" \
		"[profiles.$profile.OP_SERVICE_ACCOUNT_TOKEN]" "providers = [\"env\"]"; do
		file_has "$MONOSECRET" "$needle" "isolated profile $profile"
	done
done
if command -v monosecret >/dev/null 2>&1; then
	monosecret --file "$MONOSECRET" manifest >"$TMP/manifest.json" ||
		fail "monosecret rejected the isolated Android config"
	if command -v jq >/dev/null 2>&1; then
		[ "$(jq -r '.profiles | keys | sort | join(",")' "$TMP/manifest.json")" = "play_aab,play_review,solana_apk,solana_review" ] ||
			fail "MonoSecret manifest profiles mismatch"
		jq -e '(.profiles.play_review.secrets | keys) == ["LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT","OP_SERVICE_ACCOUNT_TOKEN"]
			and (.profiles.solana_review.secrets | keys) == ["LEPTOSKIT_PUBLISH_SOLANA_API_KEY","LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR","OP_SERVICE_ACCOUNT_TOKEN"]' \
			"$TMP/manifest.json" >/dev/null || fail "unexpected submission credentials"
		[ "$(jq -r '.profiles.play_aab.secrets | keys | sort | join(",")' "$TMP/manifest.json")" = \
			"OP_SERVICE_ACCOUNT_TOKEN,PLAY_KEYSTORE_BASE64,PLAY_KEYSTORE_PASSWORD,PLAY_KEY_ALIAS,PLAY_KEY_PASSWORD" ] ||
			fail "MonoSecret Play manifest fields mismatch"
		[ "$(jq -r '.profiles.solana_apk.secrets | keys | sort | join(",")' "$TMP/manifest.json")" = \
			"OP_SERVICE_ACCOUNT_TOKEN,SOLANA_KEYSTORE_BASE64,SOLANA_KEYSTORE_PASSWORD,SOLANA_KEY_ALIAS,SOLANA_KEY_PASSWORD" ] ||
			fail "MonoSecret Solana manifest fields mismatch"
	fi
fi

# ---------------------------------------------------------------------------
# Pinned installer tests with mocked downloads and SDK/JDK tools.
# ---------------------------------------------------------------------------

install_bin="$TMP/install-bin"
mkdir -p "$install_bin"
cat >"$install_bin/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
out="" url=""
while [ "$#" -gt 0 ]; do
	case "$1" in
	--output) out="${2:-}"; shift 2 ;;
	--proto | --retry) shift 2 ;;
	--fail | --silent | --show-error | --location | --tlsv1.2) shift ;;
	*) url="$1"; shift ;;
	esac
done
[ -n "$out" ] && [ -n "$url" ] || exit 3
printf '%s\n' "$url" >>"${MOCK_CURL_LOG:?}"
if [ "${MOCK_CURL_FAIL:-0}" = 1 ]; then
	printf 'RAW_CURL_FAILURE\n' >&2
	exit 6
fi
printf 'synthetic archive for %s\n' "$url" >"$out"
EOF
cat >"$install_bin/sha256sum" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
input="$(cat)"
printf '%s\n' "$input" >>"${MOCK_SHA_LOG:?}"
if [ -n "${MOCK_SHA_FAIL_ON:-}" ] && printf '%s' "$input" | grep -Fq -- "$MOCK_SHA_FAIL_ON"; then
	exit 1
fi
exit 0
EOF
cat >"$install_bin/unzip" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
dir="" archive=""
members=()
while [ "$#" -gt 0 ]; do
	case "$1" in
	-q | -o) shift ;;
	-d)
		dir="${2:-}"
		shift 2
		;;
	*.zip)
		archive="$1"
		shift
		;;
	*)
		members+=("$1")
		shift
		;;
	esac
done
[ -n "$dir" ] && [ -n "$archive" ] && [ "${#members[@]}" -gt 0 ] || exit 3
printf '%s\n' "$archive" >>"${MOCK_UNZIP_LOG:?}"
for member in "${members[@]}"; do
	printf '%s\n' "$member" >>"${MOCK_UNZIP_LOG:?}"
done
mkdir -p "$dir"
for member in "${members[@]}"; do
	case "$member" in
	op)
		cat >"$dir/op" <<'SCRIPT'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = "--version" ]; then
	printf '%s\n' "${MOCK_OP_VERSION:-2.43.0}"
	exit 0
fi
exit 9
SCRIPT
		chmod +x "$dir/op"
		;;
	op.sig)
		printf 'synthetic op signature\n' >"$dir/op.sig"
		;;
	*) exit 8 ;;
	esac
done
EOF
cat >"$install_bin/tar" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
dir="" archive="" member=""
while [ "$#" -gt 0 ]; do
	case "$1" in
	-xzf) archive="${2:-}"; shift 2 ;;
	-C) dir="${2:-}"; shift 2 ;;
	*) member="$1"; shift ;;
	esac
done
[ -n "$dir" ] || exit 3
mkdir -p "$dir"
if [ -z "$member" ]; then
	case "$archive" in
	*binaryen*)
		mkdir -p "$dir/binaryen-version_132/bin"
		cat >"$dir/binaryen-version_132/bin/wasm-opt" <<'SCRIPT'
#!/usr/bin/env bash
printf '%s\n' "${MOCK_WASM_OPT_VERSION:-wasm-opt version 132 (version_132)}"
SCRIPT
		chmod +x "$dir/binaryen-version_132/bin/wasm-opt"
		exit 0
		;;
	*) exit 8 ;;
	esac
fi
case "$member" in
lk)
	cat >"$dir/lk" <<'SCRIPT'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = "--version" ]; then
	printf '%s\n' "${MOCK_LK_VERSION:-leptoskit 0.5.1}"
	exit 0
fi
if [ "${1:-}" = "new" ]; then
	dest="${2:-}"
	[ -n "$dest" ] || exit 4
	mkdir -p "$dest/android/gradle/wrapper"
	printf 'synthetic wrapper jar\n' >"$dest/android/gradle/wrapper/gradle-wrapper.jar"
	printf '%s\n' "$dest" >>"${MOCK_LK_NEW_LOG:?}"
	exit 0
fi
exit 9
SCRIPT
	chmod +x "$dir/lk"
	;;
monosecret)
	cat >"$dir/monosecret" <<'SCRIPT'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = "--version" ]; then
	printf '%s\n' "${MOCK_MONOSECRET_VERSION:-monosecret 0.5.4}"
	exit 0
fi
exit 9
SCRIPT
	chmod +x "$dir/monosecret"
	;;
*) exit 8 ;;
esac
EOF
cat >"$install_bin/java" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = "-version" ]; then
	printf 'openjdk version "%s" 2026-01-01\n' "${MOCK_JAVA_VERSION:-17.0.12}" >&2
	exit 0
fi
if [ "${1:-}" = "-jar" ]; then
	printf '%s\n' "${MOCK_BUNDLETOOL_VERSION:-1.18.3}"
	exit 0
fi
exit 9
EOF
cat >"$install_bin/rustup" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = "target" ] && [ "${2:-}" = "list" ] && [ "${3:-}" = "--installed" ]; then
	[ "${MOCK_RUST_MISSING_TARGET:-}" = "wasm32-unknown-unknown" ] || printf 'wasm32-unknown-unknown\n'
	[ "${MOCK_RUST_MISSING_TARGET:-}" = "aarch64-linux-android" ] || printf 'aarch64-linux-android\n'
	exit 0
fi
exit 9
EOF
for tool in keytool jarsigner; do
	printf '#!/usr/bin/env bash\nexit 0\n' >"$install_bin/$tool"
done
chmod +x "$install_bin/curl" "$install_bin/sha256sum" "$install_bin/unzip" "$install_bin/tar" \
	"$install_bin/java" "$install_bin/rustup" "$install_bin/keytool" "$install_bin/jarsigner"
cat >"$TMP/sdk-installed.txt" <<'EOF'
Installed packages:
  Path                  | Version       | Description                      | Location
  -------               | -------       | -------                          | -------
  platforms;android-36  | 2             | Android SDK Platform 36          | platforms/android-36
  build-tools;36.0.0    | 36.0.0        | Android SDK Build-Tools 36       | build-tools/36.0.0
  ndk;27.1.12297006     | 27.1.12297006 | NDK (Side by side) 27.1.12297006 | ndk/27.1.12297006
  cmake;3.31.11         | 3.31.11       | CMake 3.31.11                    | cmake/3.31.11
EOF
cat >"$TMP/sdk-missing.txt" <<'EOF'
Installed packages:
  Path                  | Version       | Description                      | Location
  -------               | -------       | -------                          | -------
EOF

make_install_scenario() {
	local name="$1" fixture="$TMP/install-fixture-$1" sdk="$TMP/install-sdk-$1" tool
	rm -rf "$fixture" "$sdk" "$TMP/runner-$name" "$TMP/sdk-state-$name"
	mkdir -p "$fixture/android" "$fixture/tools/store/android" "$TMP/runner-$name" "$TMP/sdk-state-$name" \
		"$sdk/cmdline-tools/latest/bin" "$sdk/build-tools/36.0.0" \
		"$sdk/platforms/android-36" "$sdk/ndk/27.1.12297006" "$sdk/cmake/3.31.11"
	cp "$INSTALLER" "$fixture/tools/store/android/install-tools.sh"
	chmod +x "$fixture/tools/store/android/install-tools.sh"
	printf '#!/usr/bin/env bash\nexit 0\n' >"$fixture/android/gradlew"
	chmod +x "$fixture/android/gradlew"
	: >"$sdk/ndk/27.1.12297006/source.properties"
	for tool in apksigner aapt2; do
		printf '#!/usr/bin/env bash\nexit 0\n' >"$sdk/build-tools/36.0.0/$tool"
		chmod +x "$sdk/build-tools/36.0.0/$tool"
	done
	cat >"$sdk/cmdline-tools/latest/bin/sdkmanager" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
{
	printf 'BEGIN sdkmanager\n'
	for arg in "$@"; do printf 'ARG %s\n' "$arg"; done
	printf 'END sdkmanager\n'
} >>"${MOCK_SDK_LOG:?}"
case "${1:-}" in
--licenses) exit 0 ;;
--list_installed)
	if [ "${MOCK_SDK_MISSING:-0}" = 1 ] && [ ! -f "${MOCK_SDK_STATE:?}/installed" ]; then
		cat "${MOCK_SDK_MISSING_LIST:?}"
	else
		cat "${MOCK_SDK_INSTALLED_LIST:?}"
	fi
	exit 0
	;;
--install)
	if [ "${MOCK_SDK_INSTALL_FAIL:-0}" = 1 ]; then
		printf 'RAW_SDK_FAILURE\n' >&2
		exit 7
	fi
	touch "${MOCK_SDK_STATE:?}/installed"
	exit 0
	;;
*) exit 9 ;;
esac
EOF
	chmod +x "$sdk/cmdline-tools/latest/bin/sdkmanager"
}

run_installer() {
	local fixture="$1" sdk="$2" label="$3"
	shift 3
	(
		cd "$fixture"
		env PATH="$install_bin:$BASE_PATH" \
			RUNNER_TEMP="$TMP/runner-$label" \
			ANDROID_HOME="$sdk" \
			GITHUB_PATH="$TMP/github-path-$label" \
			GITHUB_ENV="$TMP/github-env-$label" \
			ANDROID_SDK_INSTALL_ATTEMPTS=1 \
			ANDROID_SDK_RETRY_DELAY=0 \
			MOCK_SDK_LOG="$TMP/sdk-log-$label" \
			MOCK_SDK_STATE="$TMP/sdk-state-$label" \
			MOCK_SDK_INSTALLED_LIST="$TMP/sdk-installed.txt" \
			MOCK_SDK_MISSING_LIST="$TMP/sdk-missing.txt" \
			MOCK_CURL_LOG="$TMP/curl-log-$label" \
			MOCK_SHA_LOG="$TMP/sha-log-$label" \
			MOCK_UNZIP_LOG="$TMP/unzip-log-$label" \
			MOCK_LK_NEW_LOG="$TMP/lk-new-$label" \
			"$@" \
			bash tools/store/android/install-tools.sh
	)
}

# Protected jobs must not run the legacy download code or change PATH.
make_install_scenario private
mkdir -p "$TMP/install-fixture-private/android/gradle/wrapper"
printf '#!/bin/sh\nexit 7\n' >"$install_bin/lk"
chmod +x "$install_bin/lk"
echo fixture >"$install_bin/gradle-wrapper.jar"
private_lock="$(jq -cn --arg lk "$install_bin/lk" --arg lk_sha256 "$(sha256sum "$install_bin/lk" | cut -d' ' -f1)" '$ARGS.named')"
run_installer "$TMP/install-fixture-private" "$TMP/install-sdk-private" private \
	REVIEW_ENABLED=true ANDROID_REVIEW_LOCK="$private_lock"
cmp "$install_bin/gradle-wrapper.jar" "$TMP/install-fixture-private/android/gradle/wrapper/gradle-wrapper.jar"
[[ ! -e $TMP/curl-log-private && ! -e $TMP/github-path-private ]] || fail "protected job downloaded a CLI"
rm "$install_bin/lk" "$install_bin/gradle-wrapper.jar"

make_install_scenario ok
run_installer "$TMP/install-fixture-ok" "$TMP/install-sdk-ok" ok >"$TMP/install-ok.out" 2>&1 ||
	{
		cat "$TMP/install-ok.out" >&2
		fail "installer failed with mocked pinned tools"
	}
need "$(cat "$TMP/install-ok.out")" "leptoskit 0.5.1" "installer lk pin"
need "$(cat "$TMP/install-ok.out")" "monosecret 0.5.4" "installer monosecret pin"
need "$(cat "$TMP/install-ok.out")" "op 2.43.0" "installer op pin"
need "$(cat "$TMP/install-ok.out")" "wasm-opt version 132" "installer binaryen pin"
need "$(cat "$TMP/install-ok.out")" "bundletool 1.18.3" "installer bundletool pin"
for url in "leptoskit-x86_64-unknown-linux-musl-v0.5.1.tar.gz" \
	"monosecret-x86_64-unknown-linux-gnu-v0.5.4.tar.gz" \
	"cache.agilebits.com/dist/1P/op2/pkg/v2.43.0/op_linux_amd64_v2.43.0.zip" \
	"binaryen-version_132-" \
	"bundletool/releases/download/1.18.3/bundletool-all-1.18.3.jar"; do
	file_has "$TMP/curl-log-ok" "$url" "installer pinned URL"
done
[ "$(wc -l <"$TMP/curl-log-ok")" -eq 5 ] || fail "installer must download exactly five pinned artifacts"
for digest in \
	"436c4c0e5c511fc51cf9bb742703c5672de77754ed1ab204b417b64f3664d36f" \
	"f7e74c520b04e198f7dd93334beefe8f3e061e346831b0e344469bd58bb7f1e7" \
	"bf8618bc435d44f024459f31c7e6c55f7497dcc4f05caf0168c59edd1facc751" \
	"a099cfa1543f55593bc2ed16a70a7c67fe54b1747bb7301f37fdfd6d91028e29" \
	"3b8a25775a69158b5ad2b1d17a80a88dc7b40a352a73eb27d06c612a7ce68e98"; do
	file_has "$TMP/sha-log-ok" "$digest" "installer checksum"
done
[ "$(wc -l <"$TMP/unzip-log-ok")" -eq 3 ] &&
	[ "$(tail -n +2 "$TMP/unzip-log-ok" | LC_ALL=C sort | paste -sd, -)" = "op,op.sig" ] ||
	fail "installer must extract exactly op and op.sig from the op archive"
case "$(uname -m)" in
x86_64) binaryen_checksum="195ddc94f9bc89f45abdabb0b9eea86023d727ba90eac8b35b80f2544fc30572" ;;
aarch64 | arm64) binaryen_checksum="c58562417836c5d0493d89bdefc434933bdc097db641b483df86bcfa557a107f" ;;
*) binaryen_checksum="" ;;
esac
[ -z "$binaryen_checksum" ] || file_has "$TMP/sha-log-ok" "$binaryen_checksum" "installer binaryen checksum"
[ -s "$TMP/lk-new-ok" ] || fail "installer did not scaffold the missing Gradle wrapper"
[ -f "$TMP/install-fixture-ok/android/gradle/wrapper/gradle-wrapper.jar" ] ||
	fail "installer did not install the Gradle wrapper JAR"
installed_bin="$(tail -n 1 "$TMP/github-path-ok")"
for tool in lk monosecret op wasm-opt bundletool; do
	[ -x "$installed_bin/$tool" ] || fail "installer did not publish $tool"
done
[ -f "$installed_bin/op.sig" ] || fail "installer did not publish op.sig"
[ "$(PATH="$install_bin:$BASE_PATH" "$installed_bin/op" --version)" = "2.43.0" ] ||
	fail "installed op version mismatch"
[ -f "$installed_bin/bundletool-all-1.18.3.jar" ] || fail "installer did not publish the pinned bundletool jar"
need "$(PATH="$install_bin:$BASE_PATH" "$installed_bin/bundletool" version)" "1.18.3" "bundletool wrapper"
file_has "$TMP/github-env-ok" "ANDROID_NDK_HOME=$TMP/install-sdk-ok/ndk/27.1.12297006" "installer NDK env"
if grep -Fq -- "ARG --install" "$TMP/sdk-log-ok"; then
	fail "installer installed SDK packages that were present"
fi

make_install_scenario existing
mkdir -p "$TMP/install-fixture-existing/android/gradle/wrapper"
printf 'existing wrapper jar\n' >"$TMP/install-fixture-existing/android/gradle/wrapper/gradle-wrapper.jar"
run_installer "$TMP/install-fixture-existing" "$TMP/install-sdk-existing" existing >"$TMP/install-existing.out" 2>&1 ||
	{
		cat "$TMP/install-existing.out" >&2
		fail "installer rejected an existing wrapper"
	}
[ ! -e "$TMP/lk-new-existing" ] || fail "installer scaffolded a wrapper when one existed"

make_install_scenario missing-sdk
run_installer "$TMP/install-fixture-missing-sdk" "$TMP/install-sdk-missing-sdk" missing-sdk \
	MOCK_SDK_MISSING=1 >"$TMP/install-missing-sdk.out" 2>&1 ||
	{
		cat "$TMP/install-missing-sdk.out" >&2
		fail "installer failed to install missing SDK packages"
	}
file_has "$TMP/sdk-log-missing-sdk" "ARG --install" "sdkmanager install call"
for package in "platforms;android-36" "build-tools;36.0.0" "ndk;27.1.12297006" "cmake;3.31.11"; do
	file_has "$TMP/sdk-log-missing-sdk" "ARG $package" "sdkmanager package $package"
done

make_install_scenario curl-fail
if run_installer "$TMP/install-fixture-curl-fail" "$TMP/install-sdk-curl-fail" curl-fail \
	MOCK_CURL_FAIL=1 >"$TMP/install-curl-fail.out" 2>&1; then
	fail "installer accepted a download failure"
fi
need "$(cat "$TMP/install-curl-fail.out")" "could not download pinned lk 0.5.1" "installer download failure"
[ ! -e "$TMP/install-fixture-curl-fail/android/gradle/wrapper/gradle-wrapper.jar" ] ||
	fail "installer wrote the wrapper after a download failure"
[ -z "$(cat "$TMP/github-path-curl-fail" 2>/dev/null || true)" ] ||
	fail "installer published PATH after a download failure"

make_install_scenario bt-sha
if run_installer "$TMP/install-fixture-bt-sha" "$TMP/install-sdk-bt-sha" bt-sha \
	MOCK_SHA_FAIL_ON=bundletool >"$TMP/install-bundletool-sha.out" 2>&1; then
	fail "installer accepted a failed bundletool checksum"
fi
need "$(cat "$TMP/install-bundletool-sha.out")" "SHA-256 verification failed for bundletool 1.18.3 jar" "bundletool checksum failure"
[ -z "$(cat "$TMP/github-path-bt-sha" 2>/dev/null || true)" ] ||
	fail "installer published PATH after bundletool checksum failure"

make_install_scenario bt-version
if run_installer "$TMP/install-fixture-bt-version" "$TMP/install-sdk-bt-version" bt-version \
	MOCK_BUNDLETOOL_VERSION=1.18.2 >"$TMP/install-bundletool-version.out" 2>&1; then
	fail "installer accepted the wrong bundletool version"
fi
need "$(cat "$TMP/install-bundletool-version.out")" "unexpected bundletool version" "bundletool version gate"

make_install_scenario op-sha
if run_installer "$TMP/install-fixture-op-sha" "$TMP/install-sdk-op-sha" op-sha \
	MOCK_SHA_FAIL_ON=/op.zip >"$TMP/install-op-sha.out" 2>&1; then
	fail "installer accepted a failed op checksum"
fi
need "$(cat "$TMP/install-op-sha.out")" "SHA-256 verification failed for op 2.43.0 archive" "op checksum failure"
[ -z "$(cat "$TMP/github-path-op-sha" 2>/dev/null || true)" ] ||
	fail "installer published PATH after op checksum failure"

make_install_scenario op-version
if run_installer "$TMP/install-fixture-op-version" "$TMP/install-sdk-op-version" op-version \
	MOCK_OP_VERSION=2.42.0 >"$TMP/install-op-version.out" 2>&1; then
	fail "installer accepted the wrong op version"
fi
need "$(cat "$TMP/install-op-version.out")" "unexpected op version: 2.42.0 (expected 2.43.0)" "op version gate"
[ -z "$(cat "$TMP/github-path-op-version" 2>/dev/null || true)" ] ||
	fail "installer published PATH after op version failure"

make_install_scenario rust-target
if run_installer "$TMP/install-fixture-rust-target" "$TMP/install-sdk-rust-target" rust-target \
	MOCK_RUST_MISSING_TARGET=aarch64-linux-android >"$TMP/install-rust-target.out" 2>&1; then
	fail "installer succeeded without the Android Rust target"
fi
need "$(cat "$TMP/install-rust-target.out")" "aarch64-linux-android" "Rust Android target gate"

# ---------------------------------------------------------------------------
# Source-check and public dry-run fixtures.
# ---------------------------------------------------------------------------

APP_VERSION="$(awk '/^\[app\]$/ { f = 1; next } /^\[/ { f = 0 } f && /^version = "/ { sub(/^[^"]*"/, ""); sub(/".*/, ""); print; exit }' "$ROOT/leptoskit.toml")"
[ -n "$APP_VERSION" ] || fail "could not read [app].version from leptoskit.toml"
CARGO_VERSION="$(awk '/^\[package\]$/ { f = 1; next } /^\[/ { f = 0 } f && /^version = "/ { sub(/^[^"]*"/, ""); sub(/".*/, ""); print; exit }' "$ROOT/Cargo.toml")"
[ "$CARGO_VERSION" = "$APP_VERSION" ] ||
	fail "root Cargo.toml [package].version $CARGO_VERSION must match leptoskit.toml [app].version $APP_VERSION"

# Create synthetic history without invoking a developer's signing agent or hooks.
fixture_snapshot() {
	local repo="$1" parent object
	parent="$(git -C "$repo" rev-parse --verify -q HEAD || true)"
	object="$({
		printf 'tree %s\n' "$(git -C "$repo" write-tree)"
		if [[ -n $parent ]]; then printf 'parent %s\n' "$parent"; fi
		printf '%s Test <test@openbudget.invalid> 1700000000 +0000\n' author committer
		printf '\nfixture\n'
	} | git -C "$repo" hash-object -w -t commit --stdin)"
	git -C "$repo" update-ref HEAD "$object"
}

fixture_release_tag() {
	local repo="$1" sha="$2" object
	object="$(printf 'object %s\ntype commit\ntag v%s\ntagger Test <test@openbudget.invalid> 1700000000 +0000\n\nRelease\n' \
		"$sha" "$APP_VERSION" | git -C "$repo" hash-object -w -t tag --stdin)"
	git -C "$repo" update-ref "refs/tags/v$APP_VERSION" "$object"
}

make_repo() {
	local dir="$1"
	rm -rf "$dir"
	mkdir -p "$dir/scripts"
	git init -q "$dir"
	git -C "$dir" symbolic-ref HEAD refs/heads/main
	cp "$ROOT/leptoskit.toml" "$dir/leptoskit.toml"
	cp "$ROOT/Cargo.toml" "$dir/Cargo.toml"
	cp "$ROOT/scripts/check-release-version.sh" "$dir/scripts/check-release-version.sh"
	cat >"$dir/Cargo.lock" <<EOF
# This file is automatically @generated by Cargo.
version = 4

[[package]]
name = "openbudget_kit"
version = "$APP_VERSION"

[[package]]
name = "openbudget_kit_app"
version = "0.1.0"
EOF
	printf '{\n  "build": 42\n}\n' >"$dir/build.json"
	git -C "$dir" add leptoskit.toml Cargo.toml Cargo.lock build.json scripts/check-release-version.sh
	fixture_snapshot "$dir"
	git -C "$dir" update-ref refs/remotes/origin/main HEAD
}

source_repo="$TMP/source-repo"
make_repo "$source_repo"
source_sha="$(git -C "$source_repo" rev-parse HEAD)"
git -C "$source_repo" update-ref "refs/tags/v$APP_VERSION" "$source_sha"
(cd "$source_repo" && bash "$RELEASE" source-check --sha "$source_sha" --mode workflow_run \
	--build-number 42 --output-file "$TMP/source.out") >"$TMP/source.log" 2>&1 ||
	{
		cat "$TMP/source.log" >&2
		fail "source-check rejected a tagged stable main release"
	}
for line in "sha=$source_sha" "version=$APP_VERSION" "build_number=42" "signing=true"; do
	file_has "$TMP/source.out" "$line" "source-check output"
done
need "$(cat "$TMP/source.log")" "Verified workflow_run source" "source-check summary"
(cd "$source_repo" && bash "$RELEASE" source-check --sha "$source_sha" --mode workflow_dispatch \
	--build-number 42 --output-file "$TMP/source-dispatch.out") >"$TMP/source-dispatch.log" 2>&1 ||
	{
		cat "$TMP/source-dispatch.log" >&2
		fail "source-check rejected main dry-run source"
	}
file_has "$TMP/source-dispatch.out" "signing=false" "dispatch signing decision"

expect_source_fail() {
	local label="$1" needle="$2" dir="$3"
	shift 3
	if (cd "$dir" && "$@") >"$TMP/source-fail.log" 2>&1; then
		fail "source check unexpectedly passed: $label"
	fi
	need "$(cat "$TMP/source-fail.log")" "$needle" "source rejection: $label"
}
expect_source_fail "wrong SHA" "does not match expected" "$source_repo" \
	bash "$RELEASE" source-check --sha 0000000000000000000000000000000000000000 --mode workflow_run --build-number 1
expect_source_fail "uppercase SHA" "lowercase 40-character" "$source_repo" \
	bash "$RELEASE" source-check --sha ABCDEFABCDEFABCDEFABCDEFABCDEFABCDEFABCDEF --mode workflow_run --build-number 1
for bad in 0 01 -1 abc 2100000001; do
	expect_source_fail "build number $bad" "build number" "$source_repo" \
		bash "$RELEASE" source-check --sha "$source_sha" --mode workflow_run --build-number "$bad"
done

dirty="$TMP/source-dirty"
cp -a "$source_repo" "$dirty"
printf '\n# dirty\n' >>"$dirty/leptoskit.toml"
expect_source_fail "dirty tracked file" "tracked modifications" "$dirty" \
	bash "$RELEASE" source-check --sha "$source_sha" --mode workflow_run --build-number 1
git -C "$dirty" checkout -- leptoskit.toml

feature="$TMP/source-feature"
cp -a "$source_repo" "$feature"
git -C "$feature" checkout -q -b feature
printf 'feature\n' >"$feature/feature.txt"
git -C "$feature" add feature.txt
fixture_snapshot "$feature"
feature_sha="$(git -C "$feature" rev-parse HEAD)"
expect_source_fail "non-main commit" "not on origin/main" "$feature" \
	bash "$RELEASE" source-check --sha "$feature_sha" --mode workflow_run --build-number 1

untagged="$TMP/source-untagged"
cp -a "$source_repo" "$untagged"
printf 'next\n' >"$untagged/next.txt"
git -C "$untagged" add next.txt
fixture_snapshot "$untagged"
git -C "$untagged" update-ref refs/remotes/origin/main HEAD
untagged_sha="$(git -C "$untagged" rev-parse HEAD)"
expect_source_fail "untagged main commit" "not the tagged stable release v$APP_VERSION" "$untagged" \
	bash "$RELEASE" source-check --sha "$untagged_sha" --mode workflow_run --build-number 1

prerelease="$TMP/source-prerelease"
cp -a "$source_repo" "$prerelease"
replace_in_file "s/version = \"$APP_VERSION\"/version = \"$APP_VERSION-beta.1\"/" "$prerelease/leptoskit.toml"
git -C "$prerelease" add leptoskit.toml
fixture_snapshot "$prerelease"
git -C "$prerelease" update-ref refs/remotes/origin/main HEAD
prerelease_sha="$(git -C "$prerelease" rev-parse HEAD)"
git -C "$prerelease" update-ref "refs/tags/v$APP_VERSION-beta.1" "$prerelease_sha"
expect_source_fail "prerelease version" "stable X.Y.Z" "$prerelease" \
	bash "$RELEASE" source-check --sha "$prerelease_sha" --mode workflow_run --build-number 1

package_repo="$TMP/source-package"
cp -a "$source_repo" "$package_repo"
replace_in_file 's/com\.openbudget\.app/com.openbudget.wrong/' "$package_repo/leptoskit.toml"
git -C "$package_repo" add leptoskit.toml
fixture_snapshot "$package_repo"
git -C "$package_repo" update-ref refs/remotes/origin/main HEAD
package_sha="$(git -C "$package_repo" rev-parse HEAD)"
git -C "$package_repo" update-ref "refs/tags/v$APP_VERSION" "$package_sha"
expect_source_fail "wrong package" "package_id must be com.openbudget.app" "$package_repo" \
	bash "$RELEASE" source-check --sha "$package_sha" --mode workflow_run --build-number 1

no_origin="$TMP/source-no-origin"
cp -a "$source_repo" "$no_origin"
git -C "$no_origin" update-ref -d refs/remotes/origin/main
expect_source_fail "missing origin/main" "origin/main is not available" "$no_origin" \
	bash "$RELEASE" source-check --sha "$source_sha" --mode workflow_run --build-number 1

expect_source_fail "build counter mismatch" "does not match build.json build 42" "$source_repo" \
	bash "$RELEASE" source-check --sha "$source_sha" --mode workflow_run --build-number 41

bad_lock_repo="$TMP/source-lock-mismatch"
cp -a "$source_repo" "$bad_lock_repo"
replace_lock_root_version "$bad_lock_repo/Cargo.lock" 9.9.9
git -C "$bad_lock_repo" add Cargo.lock
fixture_snapshot "$bad_lock_repo"
git -C "$bad_lock_repo" update-ref refs/remotes/origin/main HEAD
bad_lock_sha="$(git -C "$bad_lock_repo" rev-parse HEAD)"
git -C "$bad_lock_repo" update-ref "refs/tags/v$APP_VERSION" "$bad_lock_sha"
expect_source_fail "lockfile mismatch" "Cargo.lock openbudget_kit version 9.9.9" "$bad_lock_repo" \
	bash "$RELEASE" source-check --sha "$bad_lock_sha" --mode workflow_run --build-number 42

cargo_mismatch_repo="$TMP/source-cargo-mismatch"
cp -a "$source_repo" "$cargo_mismatch_repo"
replace_in_file "s/^version = \"$CARGO_VERSION\"/version = \"9.9.9\"/" "$cargo_mismatch_repo/Cargo.toml"
git -C "$cargo_mismatch_repo" add Cargo.toml
fixture_snapshot "$cargo_mismatch_repo"
git -C "$cargo_mismatch_repo" update-ref refs/remotes/origin/main HEAD
cargo_mismatch_sha="$(git -C "$cargo_mismatch_repo" rev-parse HEAD)"
git -C "$cargo_mismatch_repo" update-ref "refs/tags/v$APP_VERSION" "$cargo_mismatch_sha"
expect_source_fail "Cargo version mismatch" "leptoskit.toml [app].version $APP_VERSION does not match root Cargo.toml [package].version 9.9.9" \
	"$cargo_mismatch_repo" \
	bash "$RELEASE" source-check --sha "$cargo_mismatch_sha" --mode workflow_run --build-number 42

missing_build_repo="$TMP/source-missing-build"
cp -a "$source_repo" "$missing_build_repo"
git -C "$missing_build_repo" rm -q build.json
fixture_snapshot "$missing_build_repo"
git -C "$missing_build_repo" update-ref refs/remotes/origin/main HEAD
missing_build_sha="$(git -C "$missing_build_repo" rev-parse HEAD)"
git -C "$missing_build_repo" update-ref "refs/tags/v$APP_VERSION" "$missing_build_sha"
expect_source_fail "missing build.json" "build.json is missing" "$missing_build_repo" \
	bash "$RELEASE" source-check --sha "$missing_build_sha" --mode workflow_run --build-number 42

bad_build_repo="$TMP/source-bad-build"
cp -a "$source_repo" "$bad_build_repo"
printf '{"build":0}\n' >"$bad_build_repo/build.json"
git -C "$bad_build_repo" add build.json
fixture_snapshot "$bad_build_repo"
git -C "$bad_build_repo" update-ref refs/remotes/origin/main HEAD
bad_build_sha="$(git -C "$bad_build_repo" rev-parse HEAD)"
git -C "$bad_build_repo" update-ref "refs/tags/v$APP_VERSION" "$bad_build_sha"
expect_source_fail "invalid build.json" "build.json must contain a single positive integer build field" \
	"$bad_build_repo" \
	bash "$RELEASE" source-check --sha "$bad_build_sha" --mode workflow_run --build-number 42

dry_repo="$TMP/dry-repo"
make_repo "$dry_repo"
dry_sha="$(git -C "$dry_repo" rev-parse HEAD)"
no_tools_bin="$TMP/no-tools-bin"
mkdir -p "$no_tools_bin"
for tool in lk monosecret; do
	cat >"$no_tools_bin/$tool" <<EOF
#!/usr/bin/env bash
printf '%s\n' "$tool" >>"$TMP/no-tools-used"
exit 99
EOF
	chmod +x "$no_tools_bin/$tool"
done
if ! (cd "$dry_repo" && env PATH="$no_tools_bin:$BASE_PATH" bash "$RELEASE" dry-run \
	--sha "$dry_sha" --version "$APP_VERSION" --build-number 42) >"$TMP/dry-run.out" 2>&1; then
	cat "$TMP/dry-run.out" >&2
	fail "public dry-run rejected a clean main commit"
fi
need "$(cat "$TMP/dry-run.out")" "Public dry-run passed" "public dry-run summary"
[ ! -e "$TMP/no-tools-used" ] || fail "public dry-run invoked a signing or build tool"
if (cd "$dry_repo" && env PLAY_KEYSTORE_BASE64=secret bash "$RELEASE" dry-run \
	--sha "$dry_sha" --version "$APP_VERSION" --build-number 42) >"$TMP/dry-fail.log" 2>&1; then
	fail "dry-run accepted signing credentials"
fi
need "$(cat "$TMP/dry-fail.log")" "credential-free" "dry-run credential rejection"
if (cd "$dry_repo" && bash "$RELEASE" dry-run --sha "$dry_sha" --version 9.9.9 --build-number 42) \
	>"$TMP/dry-version.log" 2>&1; then
	fail "dry-run accepted a mismatched version"
fi
need "$(cat "$TMP/dry-version.log")" "does not match leptoskit.toml app.version" "dry-run version guard"
if (cd "$dry_repo" && bash "$RELEASE" dry-run --sha "$dry_sha" --version "$APP_VERSION" --build-number 41) \
	>"$TMP/dry-build.log" 2>&1; then
	fail "dry-run accepted a mismatched build counter"
fi
need "$(cat "$TMP/dry-build.log")" "does not match build.json build 42" "dry-run build counter guard"

# ---------------------------------------------------------------------------
# Workflow preflight gate mock proof: normal pushes skip cleanly, unsuccessful
# or unrelated workflow_run skips safely, tagged releases require exact HEAD,
# published non-draft non-prerelease release API metadata, and root Cargo.toml
# version match, while API errors fail closed.
# ---------------------------------------------------------------------------

preflight_step="$TMP/preflight-step.sh"
extract_run_block "Verify origin, immutable tag and SHA before repository scripts" "$preflight_step"
[ -s "$preflight_step" ] || fail "could not extract preflight verification script"
bash -n "$preflight_step" || fail "preflight verification script has syntax errors"

preflight_gh_bin="$TMP/preflight-gh-bin"
mkdir -p "$preflight_gh_bin"
cat >"$preflight_gh_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"${MOCK_GH_LOG:?}"
if [ "${MOCK_GH_FAIL:-0}" = 1 ]; then
	printf 'RAW_GH_API_FAILURE\n' >&2
	exit "${MOCK_GH_EXIT:-1}"
fi
printf '%s\n' "${MOCK_RELEASE_JSON:-}"
EOF
chmod +x "$preflight_gh_bin/gh"
preflight_jq_bin="$TMP/preflight-jq-bin"
mkdir -p "$preflight_jq_bin"
if ! command -v jq >/dev/null 2>&1; then
	# Minimal jq fallback for the isolated mock release responses when macOS or
	# another offline host has no jq installed. GitHub runners provide real jq.
	cat >"$preflight_jq_bin/jq" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
tag=""
while [ "$#" -gt 0 ]; do
	case "$1" in
	-e) shift ;;
	--arg) tag="${3:-}"; shift 3 ;;
	*) shift ;;
	esac
done
input="$(tr -d '\r\n')"
[ -n "$tag" ] || exit 2
case "$input" in
*'{'*'}'*) ;;
*) exit 1 ;;
esac
printf '%s' "$input" | grep -Fq "\"tag_name\":\"$tag\"" || exit 1
printf '%s' "$input" | grep -Fq '"draft":false' || exit 1
printf '%s' "$input" | grep -Fq '"prerelease":false' || exit 1
printf '%s' "$input" | grep -Fq '"published_at":"' || exit 1
printf 'true\n'
EOF
	chmod +x "$preflight_jq_bin/jq"
fi

preflight_repo="$TMP/preflight-repo"
make_repo "$preflight_repo"
preflight_sha="$(git -C "$preflight_repo" rev-parse HEAD)"
valid_release_json="$(printf '{"tag_name":"v%s","draft":false,"prerelease":false,"published_at":"2026-01-01T00:00:00Z"}' "$APP_VERSION")"

run_preflight() {
	local label="$1" repo="$2"
	shift 2
	: >"$TMP/preflight-gh-log-$label"
	: >"$TMP/preflight-output-$label"
	(
		cd "$repo"
		env PATH="$preflight_gh_bin:$preflight_jq_bin:$BASE_PATH" \
			EVENT_NAME=workflow_run \
			EVENT_SHA="$preflight_sha" \
			REF=refs/heads/main \
			REF_TYPE=branch \
			WORKFLOW_CONCLUSION=success \
			WORKFLOW_EVENT=push \
			HEAD_BRANCH=main \
			HEAD_REPOSITORY=openbudgetfun/openbudget \
			HEAD_SHA="$preflight_sha" \
			INPUT_DRY_RUN= \
			GH_TOKEN=synthetic-read-token \
			GITHUB_OUTPUT="$TMP/preflight-output-$label" \
			MOCK_GH_LOG="$TMP/preflight-gh-log-$label" \
			MOCK_RELEASE_JSON="${MOCK_RELEASE_JSON:-}" \
			"$@" \
			bash "$preflight_step"
	) >"$TMP/preflight-$label.log" 2>&1
}
preflight_ok() {
	local label="$1" repo="$2"
	shift 2
	if ! run_preflight "$label" "$repo" "$@"; then
		cat "$TMP/preflight-$label.log" >&2
		fail "preflight unexpectedly failed: $label"
	fi
}
preflight_fail() {
	local label="$1" repo="$2" needle="$3"
	shift 3
	if run_preflight "$label" "$repo" "$@"; then
		cat "$TMP/preflight-$label.log" >&2
		fail "preflight unexpectedly passed: $label"
	fi
	need "$(cat "$TMP/preflight-$label.log")" "$needle" "preflight rejection: $label"
	! grep -Fq "signing=true" "$TMP/preflight-output-$label" ||
		fail "preflight emitted signing=true after rejection: $label"
}

preflight_ok no-tag "$preflight_repo"
file_has "$TMP/preflight-output-no-tag" "sha=$preflight_sha" "preflight no-tag sha"
file_has "$TMP/preflight-output-no-tag" "version=$APP_VERSION" "preflight no-tag version"
file_has "$TMP/preflight-output-no-tag" "build_number=42" "preflight no-tag build"
file_has "$TMP/preflight-output-no-tag" "signing=false" "preflight no-tag skip output"
[ ! -s "$TMP/preflight-gh-log-no-tag" ] || fail "preflight queried the release API without a matching tag"
need "$(cat "$TMP/preflight-no-tag.log")" "skipping signed Android build" "preflight no-tag skip message"

stale_tag_repo="$TMP/preflight-stale-tag-repo"
make_repo "$stale_tag_repo"
stale_tag_sha="$(git -C "$stale_tag_repo" rev-parse HEAD)"
git -C "$stale_tag_repo" update-ref "refs/tags/v$APP_VERSION" "$stale_tag_sha"
printf 'next\n' >"$stale_tag_repo/next.txt"
git -C "$stale_tag_repo" add next.txt
fixture_snapshot "$stale_tag_repo"
git -C "$stale_tag_repo" update-ref refs/remotes/origin/main HEAD
stale_head_sha="$(git -C "$stale_tag_repo" rev-parse HEAD)"
preflight_ok stale-tag "$stale_tag_repo" HEAD_SHA="$stale_head_sha"
file_has "$TMP/preflight-output-stale-tag" "signing=false" "preflight stale tag skip output"
[ ! -s "$TMP/preflight-gh-log-stale-tag" ] || fail "preflight queried the release API for a stale tag"
need "$(cat "$TMP/preflight-stale-tag.log")" "skipping signed Android build" "preflight stale tag skip message"

valid_release_repo="$TMP/preflight-valid-release-repo"
make_repo "$valid_release_repo"
valid_sha="$(git -C "$valid_release_repo" rev-parse HEAD)"
fixture_release_tag "$valid_release_repo" "$valid_sha"
[ "$(git -C "$valid_release_repo" cat-file -t "v$APP_VERSION")" = tag ] ||
	fail "preflight fixture did not create an annotated tag to peel"
preflight_ok valid-release "$valid_release_repo" HEAD_SHA="$valid_sha" MOCK_RELEASE_JSON="$valid_release_json"
file_has "$TMP/preflight-output-valid-release" "sha=$valid_sha" "preflight valid release sha"
file_has "$TMP/preflight-output-valid-release" "version=$APP_VERSION" "preflight valid release version"
file_has "$TMP/preflight-output-valid-release" "build_number=42" "preflight valid release build"
file_has "$TMP/preflight-output-valid-release" "signing=true" "preflight valid release signing"
file_has "$TMP/preflight-gh-log-valid-release" "api repos/openbudgetfun/openbudget/releases/tags/v$APP_VERSION" "preflight release API endpoint"
need "$(cat "$TMP/preflight-valid-release.log")" "Verified workflow_run source" "preflight valid release summary"

preflight_fail draft-release "$valid_release_repo" "must be published, non-draft and non-prerelease" \
	HEAD_SHA="$valid_sha" \
	MOCK_RELEASE_JSON="$(printf '{"tag_name":"v%s","draft":true,"prerelease":false,"published_at":"2026-01-01T00:00:00Z"}' "$APP_VERSION")"
preflight_fail prerelease-release "$valid_release_repo" "must be published, non-draft and non-prerelease" \
	HEAD_SHA="$valid_sha" \
	MOCK_RELEASE_JSON="$(printf '{"tag_name":"v%s","draft":false,"prerelease":true,"published_at":"2026-01-01T00:00:00Z"}' "$APP_VERSION")"
preflight_fail unpublished-release "$valid_release_repo" "must be published, non-draft and non-prerelease" \
	HEAD_SHA="$valid_sha" \
	MOCK_RELEASE_JSON="$(printf '{"tag_name":"v%s","draft":false,"prerelease":false,"published_at":null}' "$APP_VERSION")"
preflight_fail wrong-release-tag "$valid_release_repo" "must be published, non-draft and non-prerelease" \
	HEAD_SHA="$valid_sha" \
	MOCK_RELEASE_JSON="$(printf '{"tag_name":"v%s-other","draft":false,"prerelease":false,"published_at":"2026-01-01T00:00:00Z"}' "$APP_VERSION")"
preflight_fail malformed-release-json "$valid_release_repo" "must be published, non-draft and non-prerelease" \
	HEAD_SHA="$valid_sha" MOCK_RELEASE_JSON='{"tag_name":'
preflight_fail release-api-error "$valid_release_repo" "could not query the published GitHub release" \
	HEAD_SHA="$valid_sha" MOCK_RELEASE_JSON="$valid_release_json" MOCK_GH_FAIL=1 MOCK_GH_EXIT=1
! grep -Fq "RAW_GH_API_FAILURE" "$TMP/preflight-release-api-error.log" ||
	fail "preflight leaked raw GitHub API failure output"

cargo_repo="$TMP/preflight-cargo-mismatch-repo"
make_repo "$cargo_repo"
replace_in_file "s/^version = \"$CARGO_VERSION\"/version = \"9.9.9\"/" "$cargo_repo/Cargo.toml"
git -C "$cargo_repo" add Cargo.toml
fixture_snapshot "$cargo_repo"
git -C "$cargo_repo" update-ref refs/remotes/origin/main HEAD
cargo_sha="$(git -C "$cargo_repo" rev-parse HEAD)"
fixture_release_tag "$cargo_repo" "$cargo_sha"
preflight_fail cargo-mismatch "$cargo_repo" "leptoskit.toml [app].version $APP_VERSION does not match root Cargo.toml [package].version 9.9.9" \
	HEAD_SHA="$cargo_sha" MOCK_RELEASE_JSON="$valid_release_json"
[ ! -s "$TMP/preflight-gh-log-cargo-mismatch" ] || fail "preflight queried release API before Cargo.toml mismatch rejection"

preflight_lock_repo="$TMP/preflight-lock-mismatch-repo"
make_repo "$preflight_lock_repo"
replace_lock_root_version "$preflight_lock_repo/Cargo.lock" 9.9.9
git -C "$preflight_lock_repo" add Cargo.lock
fixture_snapshot "$preflight_lock_repo"
git -C "$preflight_lock_repo" update-ref refs/remotes/origin/main HEAD
preflight_lock_sha="$(git -C "$preflight_lock_repo" rev-parse HEAD)"
fixture_release_tag "$preflight_lock_repo" "$preflight_lock_sha"
preflight_fail lock-mismatch "$preflight_lock_repo" "Cargo.lock openbudget_kit version 9.9.9 does not match root Cargo.toml [package].version $APP_VERSION" \
	HEAD_SHA="$preflight_lock_sha" MOCK_RELEASE_JSON="$valid_release_json"
[ ! -s "$TMP/preflight-gh-log-lock-mismatch" ] || fail "preflight queried release API before Cargo.lock mismatch rejection"

preflight_missing_build="$TMP/preflight-missing-build-repo"
make_repo "$preflight_missing_build"
git -C "$preflight_missing_build" rm -q build.json
fixture_snapshot "$preflight_missing_build"
git -C "$preflight_missing_build" update-ref refs/remotes/origin/main HEAD
preflight_missing_build_sha="$(git -C "$preflight_missing_build" rev-parse HEAD)"
fixture_release_tag "$preflight_missing_build" "$preflight_missing_build_sha"
preflight_fail missing-build "$preflight_missing_build" "build.json is missing" \
	HEAD_SHA="$preflight_missing_build_sha" MOCK_RELEASE_JSON="$valid_release_json"
[ ! -s "$TMP/preflight-gh-log-missing-build" ] || fail "preflight queried release API before missing build.json rejection"

for bad_build in '{"build":0}' '{"build":-1}' '{"build":"42"}' '{"build":42.5}' \
	'{"build":42,"other":1}' '{}' '{"build":1 2}' '{"build":2100000001}' \
	'{"build":1.0}' '{"build":01}' '{"build":42}{"build":42}'; do
	preflight_bad_build="$TMP/preflight-bad-build-repo"
	make_repo "$preflight_bad_build"
	printf '%s\n' "$bad_build" >"$preflight_bad_build/build.json"
	git -C "$preflight_bad_build" add build.json
	fixture_snapshot "$preflight_bad_build"
	git -C "$preflight_bad_build" update-ref refs/remotes/origin/main HEAD
	preflight_bad_build_sha="$(git -C "$preflight_bad_build" rev-parse HEAD)"
	fixture_release_tag "$preflight_bad_build" "$preflight_bad_build_sha"
	preflight_fail "bad-build-$bad_build" "$preflight_bad_build" "build.json must contain a single positive integer build field" \
		HEAD_SHA="$preflight_bad_build_sha" MOCK_RELEASE_JSON="$valid_release_json"
	[ ! -s "$TMP/preflight-gh-log-bad-build-$bad_build" ] || fail "preflight queried release API before invalid build.json rejection $bad_build"
done

preflight_ok dry-run "$preflight_repo" \
	EVENT_NAME=workflow_dispatch EVENT_SHA="$preflight_sha" \
	WORKFLOW_CONCLUSION= WORKFLOW_EVENT= HEAD_BRANCH= HEAD_REPOSITORY= HEAD_SHA= \
	INPUT_DRY_RUN=true
file_has "$TMP/preflight-output-dry-run" "signing=false" "preflight manual dry-run output"
file_has "$TMP/preflight-output-dry-run" "version=$APP_VERSION" "preflight manual dry-run version"
file_has "$TMP/preflight-output-dry-run" "build_number=42" "preflight manual dry-run checked-in build"
[ ! -s "$TMP/preflight-gh-log-dry-run" ] || fail "preflight manual dry-run called release API"
preflight_fail dry-run-disabled "$preflight_repo" "dry_run must be true" \
	EVENT_NAME=workflow_dispatch EVENT_SHA="$preflight_sha" \
	WORKFLOW_CONCLUSION= WORKFLOW_EVENT= HEAD_BRANCH= HEAD_REPOSITORY= HEAD_SHA= \
	INPUT_DRY_RUN=false

preflight_ok failed-workflow-run "$preflight_repo" WORKFLOW_CONCLUSION=failure
file_has "$TMP/preflight-output-failed-workflow-run" "signing=false" "preflight failed workflow_run skip output"
[ ! -s "$TMP/preflight-gh-log-failed-workflow-run" ] || fail "preflight failed workflow_run called release API"
need "$(cat "$TMP/preflight-failed-workflow-run.log")" "unsuccessful or unrelated" "preflight failed workflow_run skip message"
preflight_ok unrelated-workflow-run "$preflight_repo" HEAD_REPOSITORY=other/repo
file_has "$TMP/preflight-output-unrelated-workflow-run" "signing=false" "preflight unrelated workflow_run skip output"
[ ! -s "$TMP/preflight-gh-log-unrelated-workflow-run" ] || fail "preflight unrelated workflow_run called release API"

# ---------------------------------------------------------------------------
# Signed Play AAB and Solana APK build/verification with mocked tools.
# ---------------------------------------------------------------------------

cat >"$TMP/mock-lib.sh" <<'EOF'
record_block() {
	local tool="$1" arg name
	shift
	{
		printf 'BEGIN %s\n' "$tool"
		for arg in "$@"; do printf 'ARG %s\n' "$arg"; done
		for name in LEPTOSKIT_ANDROID_KEYSTORE LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD \
			LEPTOSKIT_ANDROID_KEY_ALIAS LEPTOSKIT_ANDROID_KEY_PASSWORD \
			LEPTOSKIT_ANDROID_KEYSTORE_BASE64 PLAY_KEYSTORE_BASE64 \
			PLAY_KEYSTORE_PASSWORD PLAY_KEY_ALIAS PLAY_KEY_PASSWORD \
			SOLANA_KEYSTORE_BASE64 SOLANA_KEYSTORE_PASSWORD SOLANA_KEY_ALIAS \
			SOLANA_KEY_PASSWORD OP_SERVICE_ACCOUNT_TOKEN; do
			if [ -n "${!name:-}" ]; then printf 'ENV %s=%s\n' "$name" "${!name}"; fi
		done
		printf 'END %s\n' "$tool"
	} >>"${MOCK_RECORD:?}"
}
fp_display() {
	local s out="" i
	s="$(printf '%s' "$1" | tr 'A-F' 'a-f')"
	for ((i = 0; i < 64; i += 2)); do out+="${s:i:2}:"; done
	printf '%s' "${out%:}" | tr 'a-f' 'A-F'
}
EOF
mkdir -p "$TMP/mock-bin" "$TMP/mock-sdk/build-tools/36.0.0" "$TMP/proof"
cat >"$TMP/mock-bin/lk" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
source "${MOCK_LIB:?}"
record_block lk "$@"
if [ "${MOCK_LK_FAIL:-0}" = 1 ]; then
	printf 'RAW_LK_FAILURE %s %s\n' "${LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD-}" "${OP_SERVICE_ACCOUNT_TOKEN-}" >&2
	printf 'RAW_LK_STDOUT\n'
	exit 9
fi
[ "${1:-}" = build ] || exit 3
if [ -n "${LEPTOSKIT_ANDROID_KEYSTORE:-}" ] && [ -n "${MOCK_PROOF_DIR:-}" ]; then
	if stat --version >/dev/null 2>&1; then
		stat -c '%a' "$LEPTOSKIT_ANDROID_KEYSTORE" >"$MOCK_PROOF_DIR/keystore.mode"
	else
		stat -f '%Lp' "$LEPTOSKIT_ANDROID_KEYSTORE" >"$MOCK_PROOF_DIR/keystore.mode"
	fi
	cp "$LEPTOSKIT_ANDROID_KEYSTORE" "$MOCK_PROOF_DIR/keystore.copy"
	case "$LEPTOSKIT_ANDROID_KEYSTORE" in
	"$MOCK_REPO_ROOT"/*) printf 'inside\n' >"$MOCK_PROOF_DIR/keystore.location" ;;
	*) printf 'outside\n' >"$MOCK_PROOF_DIR/keystore.location" ;;
	esac
fi
build_number="" previous=""
for arg in "$@"; do
	if [ "$previous" = "--build-number" ]; then build_number="$arg"; fi
	previous="$arg"
done
[ -n "$build_number" ] || exit 4
if [ "${MOCK_LK_SKIP_ARTIFACTS:-0}" = 1 ]; then exit 0; fi
dir="$PWD/.leptoskit/release/android"
mkdir -p "$dir"
version="${MOCK_APP_VERSION:?}"
name="${MOCK_APP_NAME:-openbudget_kit}"
printf 'synthetic signed AAB %s %s %s\n' "$version" "$build_number" "${MOCK_LK_MARKER:-play}" >"$dir/$name-$version.aab"
printf 'synthetic signed APK %s %s %s\n' "$version" "$build_number" "${MOCK_LK_MARKER:-solana}" >"$dir/$name-$version.apk"
exit 0
EOF
cat >"$TMP/mock-bin/keytool" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
source "${MOCK_LIB:?}"
record_block keytool "$@"
is_list=false
for arg in "$@"; do [ "$arg" = "-list" ] && is_list=true; done
if [ "$is_list" = true ]; then
	if [ "${MOCK_KEYTOOL_LIST_FAIL:-0}" = 1 ]; then
		printf 'RAW_KEYTOOL_LIST_FAILURE %s\n' "${LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD-}" >&2
		exit 6
	fi
	printf 'Your keystore contains 1 entry\n\n'
	printf 'Alias name: %s\n' "${MOCK_KEYSTORE_ALIAS:-openbudget-upload}"
	printf 'Entry type: %s\n' "${MOCK_KEYSTORE_ENTRY_TYPE:-PrivateKeyEntry}"
	printf 'Certificate chain length: 1\nCertificate[1]:\nCertificate fingerprints:\n'
	printf '\t SHA1: 00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00\n'
	printf '\t SHA256: %s\n' "$(fp_display "${MOCK_KEYSTORE_FP:?}")"
	if [ "${MOCK_KEYSTORE_MULTIPLE_FP:-0}" = 1 ]; then
		printf '\t SHA256: %s\n' "$(fp_display "${MOCK_KEYSTORE_FP:?}")"
	fi
	exit 0
fi
if [ "${MOCK_KEYTOOL_PRINTCERT_FAIL:-0}" = 1 ]; then
	printf 'RAW_KEYTOOL_PRINTCERT_FAILURE\n' >&2
	exit 7
fi
if [ "${MOCK_KEYTOOL_PRINTCERT_EMPTY:-0}" = 1 ]; then exit 0; fi
printf 'Signer #1:\nCertificate #1:\nCertificate fingerprints:\n'
printf '\t SHA1: 00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00:00\n'
printf '\t SHA256: %s\n' "$(fp_display "${MOCK_KEYTOOL_PRINTCERT_FP:-${MOCK_KEYSTORE_FP:?}}")"
if [ "${MOCK_KEYTOOL_MULTIPLE_FP:-0}" = 1 ]; then
	printf '\t SHA256: %s\n' "$(fp_display "${MOCK_KEYTOOL_PRINTCERT_FP:-${MOCK_KEYSTORE_FP:?}}")"
fi
if [ "${MOCK_KEYTOOL_MULTIPLE_SIGNERS:-0}" = 1 ]; then
	printf 'Signer #2:\nCertificate #1:\nCertificate fingerprints:\n\t SHA256: %s\n' \
		"$(fp_display "${MOCK_KEYTOOL_PRINTCERT_FP:-${MOCK_KEYSTORE_FP:?}}")"
fi
exit 0
EOF
cat >"$TMP/mock-bin/jarsigner" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
source "${MOCK_LIB:?}"
record_block jarsigner "$@"
if [ "${MOCK_JARSIGNER_FAIL:-0}" = 1 ]; then
	printf 'RAW_JARSIGNER_FAILURE\n' >&2
	exit 7
fi
if [ "${MOCK_JARSIGNER_UNSIGNED:-0}" = 1 ]; then
	printf '\njar is unsigned.\n'
	exit 0
fi
if [ "${MOCK_JARSIGNER_EMPTY:-0}" = 1 ]; then exit 0; fi
printf '\njar verified.\n'
exit 0
EOF
cat >"$TMP/mock-bin/bundletool" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
source "${MOCK_LIB:?}"
record_block bundletool "$@"
case "${1:-}" in
validate)
	if [ "${MOCK_BUNDLETOOL_VALIDATE_FAIL:-0}" = 1 ]; then
		printf 'RAW_BUNDLETOOL_VALIDATE_FAILURE\n' >&2
		exit 8
	fi
	exit 0
	;;
dump)
	if [ "${MOCK_BUNDLETOOL_DUMP_FAIL:-0}" = 1 ]; then
		printf 'RAW_BUNDLETOOL_DUMP_FAILURE\n' >&2
		exit 8
	fi
	if [ "${MOCK_BUNDLETOOL_EMPTY:-0}" = 1 ]; then exit 0; fi
	printf '<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="%s" android:versionCode="%s" android:versionName="%s" />\n' \
		"${MOCK_AAB_PACKAGE:-com.openbudget.app}" "${MOCK_AAB_CODE:?}" "${MOCK_AAB_VERSION:?}"
	exit 0
	;;
*) exit 9 ;;
esac
EOF
cat >"$TMP/mock-sdk/build-tools/36.0.0/aapt2" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
source "${MOCK_LIB:?}"
record_block aapt2 "$@"
if [ "${MOCK_AAPT2_FAIL:-0}" = 1 ]; then
	printf 'RAW_AAPT2_FAILURE\n' >&2
	exit 7
fi
if [ "${MOCK_AAPT2_EMPTY:-0}" = 1 ]; then exit 0; fi
printf "package: name='%s' versionCode='%s' versionName='%s' compileSdkVersion='36'\n" \
	"${MOCK_APK_PACKAGE:-com.openbudget.app}" "${MOCK_APK_CODE:?}" "${MOCK_APK_VERSION:?}"
if [ "${MOCK_AAPT2_DUPLICATE:-0}" = 1 ]; then
	printf "package: name='%s' versionCode='%s' versionName='%s'\n" \
		"${MOCK_APK_PACKAGE:-com.openbudget.app}" "${MOCK_APK_CODE:?}" "${MOCK_APK_VERSION:?}"
fi
exit 0
EOF
cat >"$TMP/mock-sdk/build-tools/36.0.0/apksigner" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
source "${MOCK_LIB:?}"
record_block apksigner "$@"
if [ "${MOCK_APKSIGNER_FAIL:-0}" = 1 ]; then
	printf 'RAW_APKSIGNER_FAILURE\n' >&2
	exit 8
fi
if [ "${MOCK_APKSIGNER_EMPTY:-0}" = 1 ]; then exit 0; fi
printf 'Verifies\n'
printf 'Number of signers: %s\n' "${MOCK_APKSIGNER_SIGNERS:-1}"
printf 'Signer #1 certificate SHA-256 digest: %s\n' "$(fp_display "${MOCK_APK_CERT_FP:?}")"
if [ "${MOCK_APKSIGNER_SIGNERS:-1}" = 2 ]; then
	printf 'Signer #2 certificate SHA-256 digest: %s\n' "$(fp_display "${MOCK_APK_CERT_FP:?}")"
fi
exit 0
EOF
chmod +x "$TMP/mock-bin/lk" "$TMP/mock-bin/keytool" "$TMP/mock-bin/jarsigner" \
	"$TMP/mock-bin/bundletool" "$TMP/mock-sdk/build-tools/36.0.0/aapt2" \
	"$TMP/mock-sdk/build-tools/36.0.0/apksigner"

build_repo="$TMP/build-repo"
make_repo "$build_repo"
build_sha="$(git -C "$build_repo" rev-parse HEAD)"
git -C "$build_repo" update-ref "refs/tags/v$APP_VERSION" "$build_sha"
BUILD_NUM=42
KEYSTORE_BYTES="synthetic archive signing bytes"
printf '%s' "$KEYSTORE_BYTES" >"$TMP/expected-keystore"
KEYSTORE_B64="$(printf '%s' "$KEYSTORE_BYTES" | base64 | tr -d '\r\n')"
KS_PASS="synthetic-keystore-pass-sentinel"
KEY_PASS="synthetic-key-pass-sentinel"
ALIAS="openbudget-upload"
OP_TOKEN="synthetic-op-token-sentinel"
CERT_FP="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
ALT_FP="ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"

record_count() {
	awk -v tool="$1" '$0 == "BEGIN " tool { n++ } END { print n + 0 }' "$TMP/record"
}
record_args() {
	awk -v tool="$1" -v want="$2" '
		$0 == "BEGIN " tool { n++; on = (n == want); next }
		$0 == "END " tool { on = 0; next }
		on && substr($0, 1, 4) == "ARG " { print substr($0, 5) }
	' "$TMP/record"
}
record_env() {
	awk -v tool="$1" -v want="$2" -v line="ENV $3=$4" '
		$0 == "BEGIN " tool { n++; on = (n == want); next }
		$0 == "END " tool { on = 0; next }
		on && $0 == line { found = 1 }
		END { exit found ? 0 : 1 }
	' "$TMP/record"
}
record_lacks_env() {
	! record_env "$@"
}
load_args() {
	local line
	args=()
	while IFS= read -r line; do
		args+=("$line")
	done < <(record_args "$1" "$2")
}
verify_sha256sums() {
	local dir="$1"
	(
		cd "$dir" || exit 1
		if command -v sha256sum >/dev/null 2>&1; then
			sha256sum --check --strict --status SHA256SUMS
		else
			shasum -a 256 -c SHA256SUMS >/dev/null 2>&1
		fi
	)
}

run_build() {
	local kind="$1" label="$2"
	shift 2
	rm -rf "$TMP/runner-$label" "$TMP/proof-$label" "$build_repo/.leptoskit"
	mkdir -p "$TMP/runner-$label" "$TMP/proof-$label"
	: >"$TMP/record"
	local -a profile_env
	case "$kind" in
	play-aab)
		profile_env=(
			PLAY_KEYSTORE_BASE64="$KEYSTORE_B64"
			PLAY_KEYSTORE_PASSWORD="$KS_PASS"
			PLAY_KEY_ALIAS="$ALIAS"
			PLAY_KEY_PASSWORD="$KEY_PASS"
		)
		;;
	solana-apk)
		profile_env=(
			SOLANA_KEYSTORE_BASE64="$KEYSTORE_B64"
			SOLANA_KEYSTORE_PASSWORD="$KS_PASS"
			SOLANA_KEY_ALIAS="$ALIAS"
			SOLANA_KEY_PASSWORD="$KEY_PASS"
		)
		;;
	*) fail "unknown build kind: $kind" ;;
	esac
	(
		cd "$build_repo"
		env PATH="$TMP/mock-sdk/build-tools/36.0.0:$TMP/mock-bin:$BASE_PATH" \
			ANDROID_HOME="$TMP/mock-sdk" \
			RUNNER_TEMP="$TMP/runner-$label" \
			MOCK_RECORD="$TMP/record" \
			MOCK_LIB="$TMP/mock-lib.sh" \
			MOCK_PROOF_DIR="$TMP/proof-$label" \
			MOCK_REPO_ROOT="$build_repo" \
			MOCK_APP_VERSION="$APP_VERSION" \
			MOCK_APP_NAME="openbudget_kit" \
			MOCK_KEYSTORE_FP="$CERT_FP" \
			MOCK_KEYTOOL_PRINTCERT_FP="$CERT_FP" \
			MOCK_APK_CERT_FP="$CERT_FP" \
			MOCK_KEYSTORE_ALIAS="$ALIAS" \
			MOCK_KEYSTORE_ENTRY_TYPE="PrivateKeyEntry" \
			MOCK_AAB_PACKAGE="com.openbudget.app" \
			MOCK_AAB_VERSION="$APP_VERSION" \
			MOCK_AAB_CODE="$BUILD_NUM" \
			MOCK_APK_PACKAGE="com.openbudget.app" \
			MOCK_APK_VERSION="$APP_VERSION" \
			MOCK_APK_CODE="$BUILD_NUM" \
			OP_SERVICE_ACCOUNT_TOKEN="$OP_TOKEN" \
			"${profile_env[@]}" "$@" \
			bash "$RELEASE" "build-$kind" --sha "$build_sha" \
			--version "$APP_VERSION" --build-number "$BUILD_NUM"
	) >"$TMP/build.out" 2>&1
}

assert_no_secrets() {
	local output bad
	output="$(cat "$TMP/build.out")"
	for bad in "$KS_PASS" "$KEY_PASS" "$OP_TOKEN" "$KEYSTORE_B64" "$CERT_FP" \
		"RAW_LK_FAILURE" "RAW_LK_STDOUT" "RAW_KEYTOOL_LIST_FAILURE" \
		"RAW_KEYTOOL_PRINTCERT_FAILURE" "RAW_JARSIGNER_FAILURE" \
		"RAW_BUNDLETOOL_VALIDATE_FAILURE" "RAW_BUNDLETOOL_DUMP_FAILURE" \
		"RAW_AAPT2_FAILURE" "RAW_APKSIGNER_FAILURE"; do
		forbid "$output" "$bad" "build output secret/raw leak"
	done
}

assert_signing_cleanup() {
	local leftover
	for leftover in "$TMP/runner-$1"/openbudget-android-store.*; do
		[ ! -e "$leftover" ] || fail "private signing workspace was not removed ($1)"
	done
}

assert_play_success() {
	local stage="$build_repo/.leptoskit/android-store-artifacts"
	local aab="openbudget-$APP_VERSION-build-$BUILD_NUM-release.aab"
	local files expected
	files="$(list_regular_files "$stage" | LC_ALL=C sort)"
	expected="$(printf '%s\n' SHA256SUMS "$aab" | LC_ALL=C sort)"
	[ "$files" = "$expected" ] || fail "Play staging contract mismatch: $files"
	verify_sha256sums "$stage" || fail "Play SHA256SUMS failed"
	need "$(cat "$TMP/build.out")" "Built and verified signed play-aab" "Play success summary"
	assert_signing_cleanup play-ok
	[ "$(cat "$TMP/proof-play-ok/keystore.mode")" = 600 ] || fail "decoded keystore mode is not 600"
	[ "$(cat "$TMP/proof-play-ok/keystore.location")" = outside ] || fail "decoded keystore was inside repo"
	cmp -s "$TMP/proof-play-ok/keystore.copy" "$TMP/expected-keystore" || fail "decoded keystore mismatch"
	[ "$(record_count lk)" -eq 1 ] || fail "Play build must invoke lk once"
	local -a args
	load_args lk 1
	[ "$(
		IFS='|'
		printf '%s' "${args[*]}"
	)" = "build|--app-target|android|--release|--platform|android|--build-number|$BUILD_NUM" ] ||
		fail "lk args mismatch: ${args[*]}"
	record_env lk 1 LEPTOSKIT_ANDROID_KEYSTORE "$(awk 'index($0, "openbudget-android-store.") && index($0, "/upload.jks") { print substr($0, 5); exit }' "$TMP/record")" ||
		fail "lk did not receive a private keystore path"
	record_env lk 1 LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD "$KS_PASS" || fail "lk did not receive Play password"
	record_env lk 1 LEPTOSKIT_ANDROID_KEY_ALIAS "$ALIAS" || fail "lk did not receive Play alias"
	record_env lk 1 LEPTOSKIT_ANDROID_KEY_PASSWORD "$KEY_PASS" || fail "lk did not receive Play key password"
	for name in PLAY_KEYSTORE_BASE64 PLAY_KEYSTORE_PASSWORD PLAY_KEY_ALIAS PLAY_KEY_PASSWORD \
		SOLANA_KEYSTORE_BASE64 SOLANA_KEYSTORE_PASSWORD SOLANA_KEY_ALIAS SOLANA_KEY_PASSWORD \
		LEPTOSKIT_ANDROID_KEYSTORE_BASE64 OP_SERVICE_ACCOUNT_TOKEN; do
		record_lacks_env lk 1 "$name" "" || fail "lk inherited secret env $name"
	done
	[ "$(record_count keytool)" -eq 2 ] || fail "Play build must invoke keytool for list and printcert"
	load_args keytool 1
	[ "${args[0]:-}" = "-list" ] || fail "keytool first call is not -list"
	for arg in "${args[@]}"; do
		case "$arg" in *"$KS_PASS"* | *"$ALIAS"*) fail "keytool list leaked secret in argv" ;; esac
	done
	[[ " ${args[*]} " == *" -storepass:env LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD "* ]] ||
		fail "keytool list must use -storepass:env"
	record_env keytool 1 LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD "$KS_PASS" ||
		fail "keytool list did not receive password via env"
	record_lacks_env keytool 1 LEPTOSKIT_ANDROID_KEY_ALIAS "$ALIAS" || fail "keytool list received alias env"
	load_args keytool 2
	[ "${args[0]:-}" = "-printcert" ] && [ "${args[1]:-}" = "-jarfile" ] || fail "keytool printcert args mismatch"
	[ "$(record_count bundletool)" -eq 2 ] || fail "Play build must invoke bundletool validate and dump manifest"
	load_args bundletool 1
	[ "${args[0]:-}" = "validate" ] && [[ " ${args[*]} " == *" --bundle="* ]] ||
		fail "bundletool validate args mismatch: ${args[*]}"
	load_args bundletool 2
	[ "${args[0]:-}" = "dump" ] && [ "${args[1]:-}" = "manifest" ] &&
		[[ " ${args[*]} " == *" --module=base "* ]] ||
		fail "bundletool dump manifest args mismatch: ${args[*]}"
	[ "$(record_count jarsigner)" -eq 1 ] || fail "Play build must invoke jarsigner once"
	load_args jarsigner 1
	[ "${args[0]:-}" = "-verify" ] && [[ "${args[1]:-}" == *"$aab" ]] || fail "jarsigner args mismatch"
	[ "$(record_count aapt2)" -eq 0 ] || fail "Play build must not invoke aapt2"
	[ "$(record_count apksigner)" -eq 0 ] || fail "Play build must not invoke apksigner"
	for tool in keytool jarsigner bundletool; do
		tool_calls="$(record_count "$tool")"
		for ((call = 1; call <= tool_calls; call++)); do
			for name in PLAY_KEYSTORE_BASE64 PLAY_KEYSTORE_PASSWORD PLAY_KEY_ALIAS PLAY_KEY_PASSWORD \
				SOLANA_KEYSTORE_BASE64 SOLANA_KEYSTORE_PASSWORD SOLANA_KEY_ALIAS SOLANA_KEY_PASSWORD \
				LEPTOSKIT_ANDROID_KEYSTORE LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD \
				LEPTOSKIT_ANDROID_KEY_ALIAS LEPTOSKIT_ANDROID_KEY_PASSWORD OP_SERVICE_ACCOUNT_TOKEN; do
				if [ "$tool" = keytool ] && [ "$call" = 1 ] && [ "$name" = LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD ]; then
					continue
				fi
				[ -z "$(awk -v tool="$tool" -v want="$call" -v name="$name" '
					$0 == "BEGIN " tool { n++; on = (n == want); next }
					$0 == "END " tool { on = 0; next }
					on && index($0, "ENV " name "=") == 1 { print; exit }
				' "$TMP/record")" ] || fail "$tool call $call inherited $name"
			done
		done
	done
}

assert_solana_success() {
	local stage="$build_repo/.leptoskit/android-store-artifacts"
	local apk="openbudget-$APP_VERSION-build-$BUILD_NUM-release.apk"
	local files expected
	files="$(list_regular_files "$stage" | LC_ALL=C sort)"
	expected="$(printf '%s\n' SHA256SUMS "$apk" | LC_ALL=C sort)"
	[ "$files" = "$expected" ] || fail "Solana staging contract mismatch: $files"
	verify_sha256sums "$stage" || fail "Solana SHA256SUMS failed"
	need "$(cat "$TMP/build.out")" "Built and verified signed solana-apk" "Solana success summary"
	assert_signing_cleanup solana-ok
	[ "$(cat "$TMP/proof-solana-ok/keystore.mode")" = 600 ] || fail "Solana keystore mode is not 600"
	[ "$(cat "$TMP/proof-solana-ok/keystore.location")" = outside ] || fail "Solana keystore was inside repo"
	cmp -s "$TMP/proof-solana-ok/keystore.copy" "$TMP/expected-keystore" || fail "Solana keystore mismatch"
	[ "$(record_count lk)" -eq 1 ] || fail "Solana build must invoke lk once"
	record_env lk 1 LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD "$KS_PASS" || fail "lk did not receive Solana password"
	record_env lk 1 LEPTOSKIT_ANDROID_KEY_ALIAS "$ALIAS" || fail "lk did not receive Solana alias"
	record_env lk 1 LEPTOSKIT_ANDROID_KEY_PASSWORD "$KEY_PASS" || fail "lk did not receive Solana key password"
	for name in SOLANA_KEYSTORE_BASE64 SOLANA_KEYSTORE_PASSWORD SOLANA_KEY_ALIAS SOLANA_KEY_PASSWORD \
		PLAY_KEYSTORE_BASE64 PLAY_KEYSTORE_PASSWORD PLAY_KEY_ALIAS PLAY_KEY_PASSWORD OP_SERVICE_ACCOUNT_TOKEN; do
		record_lacks_env lk 1 "$name" "" || fail "lk inherited Solana-side secret env $name"
	done
	[ "$(record_count keytool)" -eq 1 ] || fail "Solana APK must invoke keytool listing only"
	[ "$(record_count aapt2)" -eq 1 ] || fail "Solana APK must invoke aapt2 once"
	local -a args
	load_args aapt2 1
	[ "${args[0]:-}" = "dump" ] && [ "${args[1]:-}" = "badging" ] || fail "aapt2 args mismatch"
	[ "$(record_count apksigner)" -eq 1 ] || fail "Solana APK must invoke apksigner once"
	load_args apksigner 1
	[ "${args[0]:-}" = "verify" ] || fail "apksigner args mismatch"
	for arg in "${args[@]}"; do
		case "$arg" in *"$KS_PASS"* | *"$KEY_PASS"* | *"$OP_TOKEN"*) fail "apksigner leaked secret in argv" ;; esac
	done
	[ "$(record_count bundletool)" -eq 0 ] || fail "Solana APK build must not invoke bundletool"
	[ "$(record_count jarsigner)" -eq 0 ] || fail "Solana APK build must not invoke jarsigner"
}

expect_build_fail() {
	local kind="$1" label="$2" needle="${!#}"
	local count=$#
	local -a extras=("${@:3:$((count - 3))}")
	if run_build "$kind" "$label" "${extras[@]}"; then
		fail "build unexpectedly passed: $label"
	fi
	need "$(cat "$TMP/build.out")" "$needle" "build failure: $label"
	assert_no_secrets
	assert_signing_cleanup "$label"
	[ ! -e "$build_repo/.leptoskit/android-store-artifacts" ] || fail "failed build left staged artifacts ($label)"
}

if ! run_build play-aab play-ok; then
	cat "$TMP/build.out" >&2
	fail "Play AAB build failed with mocked tools"
fi
assert_no_secrets
assert_play_success

if ! run_build solana-apk solana-ok; then
	cat "$TMP/build.out" >&2
	fail "Solana APK build failed with mocked tools"
fi
assert_no_secrets
assert_solana_success

expect_build_fail play-aab play-cross SOLANA_KEYSTORE_BASE64="$KEYSTORE_B64" \
	"must not receive SOLANA_KEYSTORE_BASE64"
BUILD_NUM=43 expect_build_fail play-aab play-build-counter-mismatch \
	"expected build number 43 does not match build.json build 42"
BUILD_NUM=43 expect_build_fail solana-apk solana-build-counter-mismatch \
	"expected build number 43 does not match build.json build 42"
expect_build_fail solana-apk solana-cross PLAY_KEYSTORE_BASE64="$KEYSTORE_B64" \
	"must not receive PLAY_KEYSTORE_BASE64"
expect_build_fail play-aab play-missing-alias PLAY_KEY_ALIAS= \
	"missing MonoSecret field PLAY_KEY_ALIAS"
expect_build_fail solana-apk solana-missing-pass SOLANA_KEY_PASSWORD= \
	"missing MonoSecret field SOLANA_KEY_PASSWORD"
expect_build_fail play-aab play-debug-alias PLAY_KEY_ALIAS=AndroidDebugKey "debug key"
expect_build_fail play-aab play-bad-base64 PLAY_KEYSTORE_BASE64="not base64!!!" \
	"could not decode PLAY_KEYSTORE_BASE64"
expect_build_fail play-aab play-keytool-list-fail MOCK_KEYTOOL_LIST_FAIL=1 \
	"could not read the signing keystore with the supplied password"
expect_build_fail play-aab play-wrong-alias MOCK_KEYSTORE_ALIAS=other \
	"could not verify the signing key alias and certificate fingerprint"
expect_build_fail play-aab play-entry-type MOCK_KEYSTORE_ENTRY_TYPE=SecretKeyEntry \
	"could not verify the signing key alias and certificate fingerprint"
expect_build_fail play-aab play-multi-keystore-cert MOCK_KEYSTORE_MULTIPLE_FP=1 \
	"could not verify the signing key alias and certificate fingerprint"
expect_build_fail play-aab play-aab-package MOCK_AAB_PACKAGE=com.openbudget.wrong \
	"AAB package is not com.openbudget.app"
expect_build_fail play-aab play-aab-version MOCK_AAB_VERSION=9.9.9 \
	"AAB versionName is not $APP_VERSION"
expect_build_fail play-aab play-aab-code MOCK_AAB_CODE=43 "AAB versionCode is not $BUILD_NUM"
expect_build_fail play-aab play-bundletool-validate MOCK_BUNDLETOOL_VALIDATE_FAIL=1 \
	"bundletool validation failed for the signed AAB"
expect_build_fail play-aab play-bundletool-dump MOCK_BUNDLETOOL_DUMP_FAIL=1 \
	"bundletool could not inspect the signed AAB manifest"
expect_build_fail play-aab play-bundletool-empty MOCK_BUNDLETOOL_EMPTY=1 \
	"bundletool produced an empty AAB manifest"
expect_build_fail play-aab play-jarsigner-unsigned MOCK_JARSIGNER_UNSIGNED=1 \
	"jarsigner did not verify the AAB signature"
expect_build_fail play-aab play-jarsigner-fail MOCK_JARSIGNER_FAIL=1 \
	"jarsigner failed to verify the signed AAB"
expect_build_fail play-aab play-jarsigner-empty MOCK_JARSIGNER_EMPTY=1 \
	"jarsigner did not confirm the AAB signature"
expect_build_fail play-aab play-keytool-printcert-fail MOCK_KEYTOOL_PRINTCERT_FAIL=1 \
	"keytool failed to inspect the signed AAB certificate"
expect_build_fail play-aab play-aab-cert MOCK_KEYTOOL_PRINTCERT_FP="$ALT_FP" \
	"AAB signing certificate fingerprint does not match"
expect_build_fail play-aab play-aab-multiple-signers MOCK_KEYTOOL_MULTIPLE_SIGNERS=1 \
	"AAB must have exactly one signer"
expect_build_fail play-aab play-aab-multiple-fp MOCK_KEYTOOL_MULTIPLE_FP=1 \
	"AAB must have exactly one signer certificate fingerprint"
expect_build_fail play-aab play-lk-fail MOCK_LK_FAIL=1 \
	"signed Android release build failed; raw build output suppressed"
expect_build_fail play-aab play-lk-missing MOCK_LK_SKIP_ARTIFACTS=1 \
	"lk did not produce the signed AAB"
expect_build_fail solana-apk solana-apk-package MOCK_APK_PACKAGE=com.openbudget.wrong \
	"APK package is not com.openbudget.app"
expect_build_fail solana-apk solana-apk-version MOCK_APK_VERSION=9.9.9 \
	"APK versionName is not $APP_VERSION"
expect_build_fail solana-apk solana-apk-code MOCK_APK_CODE=43 "APK versionCode is not $BUILD_NUM"
expect_build_fail solana-apk solana-aapt2-fail MOCK_AAPT2_FAIL=1 "aapt2 failed to inspect the signed APK"
expect_build_fail solana-apk solana-aapt2-duplicate MOCK_AAPT2_DUPLICATE=1 \
	"aapt2 badging must report exactly one package"
expect_build_fail solana-apk solana-aapt2-empty MOCK_AAPT2_EMPTY=1 \
	"aapt2 badging must report exactly one package"
expect_build_fail solana-apk solana-apksigner-fail MOCK_APKSIGNER_FAIL=1 \
	"apksigner failed to verify the signed APK"
expect_build_fail solana-apk solana-apksigner-empty MOCK_APKSIGNER_EMPTY=1 \
	"apksigner did not confirm the APK signature"
expect_build_fail solana-apk solana-apksigner-signers MOCK_APKSIGNER_SIGNERS=2 \
	"apksigner must report exactly one APK signer"
expect_build_fail solana-apk solana-apk-cert MOCK_APK_CERT_FP="$ALT_FP" \
	"APK signing certificate fingerprint does not match"
expect_build_fail solana-apk solana-lk-missing MOCK_LK_SKIP_ARTIFACTS=1 \
	"lk did not produce the signed APK"

printf '\n# dirty\n' >>"$build_repo/leptoskit.toml"
expect_build_fail play-aab dirty-build "working tree has tracked modifications"
git -C "$build_repo" checkout -- leptoskit.toml

# Run the same gate and custody/review commands as the workflow. All release
# history, service responses, credentials, signed bytes and tools are synthetic.
review_bin="$TMP/review-bin"
mkdir "$review_bin" "$TMP/review-temp" "$TMP/volume"
volume="$TMP/volume"
volume_id=1234567890abcdef1234567890abcdef
printf '%s\n' "$volume_id" >"$volume/.openbudget-android-volume"
printf '{"build":41}\n' >"$build_repo/build.json"
cp "$ROOT/scripts/store-plan.sh" "$build_repo/scripts/"
git -C "$build_repo" add build.json scripts/store-plan.sh
fixture_snapshot "$build_repo"
printf '{"build":42}\n' >"$build_repo/build.json"
record=.monochange/releases/deadbeef/release.json
mkdir -p "$build_repo/${record%/*}"
cat >"$build_repo/$record" <<EOF
{"kind":"monochange.releaseRecord","command":"release-pr",
 "provider":{"kind":"github","owner":"openbudgetfun","repo":"openbudget","host":null},
 "version":"$APP_VERSION","versions":{"openbudget":"$APP_VERSION"},"values":{"openbudget_kit.build":"42"},
 "release_targets":[{"id":"openbudget","version":"$APP_VERSION","tag":true,"release":true,"tag_name":"v$APP_VERSION"}]}
EOF
git -C "$build_repo" add build.json "$record"
# A competing release has the same parent, package, version and versionCode.
conflict_repo="$TMP/conflicting-release"
cp -a "$build_repo" "$conflict_repo"
printf 'different tree\n' >"$conflict_repo/other.txt"
git -C "$conflict_repo" add other.txt
fixture_snapshot "$conflict_repo"
git -C "$conflict_repo" update-ref refs/remotes/origin/main HEAD
git -C "$conflict_repo" update-ref "refs/tags/v$APP_VERSION" HEAD
fixture_snapshot "$build_repo"
git -C "$build_repo" update-ref refs/remotes/origin/main HEAD
git -C "$build_repo" update-ref "refs/tags/v$APP_VERSION" HEAD
build_sha="$(git -C "$build_repo" rev-parse HEAD)"
tree="$(git -C "$build_repo" rev-parse 'HEAD^{tree}')"
cat >"$TMP/event" <<EOF
{"action":"completed","repository":{"full_name":"openbudgetfun/openbudget"},
 "workflow_run":{"path":".github/workflows/release.yml","event":"push","conclusion":"success",
 "head_branch":"main","head_sha":"$build_sha","head_repository":{"full_name":"openbudgetfun/openbudget"},
 "repository":{"full_name":"openbudgetfun/openbudget"}}}
EOF
jq '.workflow_run.head_repository.full_name = "fork/repo"' "$TMP/event" >"$TMP/fork"
cat >"$review_bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
case "${!#}" in
*/pulls)
	echo "[[{\"merge_commit_sha\":\"$EXPECTED_SHA\",\"merged_at\":\"date\",\"state\":\"closed\",
	\"user\":{\"login\":\"github-actions[bot]\",\"id\":41898282},
	\"base\":{\"ref\":\"main\",\"repo\":{\"full_name\":\"$GITHUB_REPOSITORY\"}},
	\"head\":{\"ref\":\"chore/release/release-pr\",\"sha\":\"$EXPECTED_SHA\",\"repo\":{\"full_name\":\"$GITHUB_REPOSITORY\"}}}]]"
	;;
*/git/commits/*)
	echo "{\"tree\":{\"sha\":\"${MOCK_TREE:-$(git rev-parse 'HEAD^{tree}')}\"},\"parents\":[{\"sha\":\"$(git rev-parse HEAD^1)\"}]}"
	;;
*/releases\?*)
	echo "[[{\"tag_name\":\"v$EXPECTED_VERSION\",\"target_commitish\":\"$EXPECTED_SHA\",\"draft\":false,\"prerelease\":false,
	\"published_at\":\"date\",\"author\":{\"id\":41898282}}]]"
	;;
*/runs\?*) echo "[{\"workflow_runs\":[{\"event\":\"workflow_run\",\"id\":4,\"display_title\":\"android-store $EXPECTED_SHA\"}]}]" ;;
*/jobs\?*) echo '[{"jobs":[{"conclusion":"success","name":"Build and verify signed Play AAB"}]}]' ;;
*) exit 1 ;;
esac
EOF
cat >"$review_bin/stat" <<'EOF'
#!/usr/bin/env bash
set -eu
if [[ $2 == %d ]]; then
	if [[ $3 == */.. || ${MOCK_UNMOUNTED:-} == yes ]]; then echo 1; else echo 2; fi
elif [[ $2 == %a ]]; then
	/usr/bin/stat -c %a "$3" 2>/dev/null || /usr/bin/stat -f %Lp "$3"
elif [[ $2 == %a:%h ]]; then
	/usr/bin/stat -c %a:%h "$3" 2>/dev/null || /usr/bin/stat -f %Lp:%l "$3"
else
	exit 1
fi
EOF
cat >"$review_bin/date" <<'EOF'
#!/usr/bin/env bash
set -eu
if [[ $1 == +%s && -n ${MOCK_RESOLVED_AT:-} ]]; then
	[[ -z ${OP_SERVICE_ACCOUNT_TOKEN:-} && -z ${!LEPTOSKIT_PUBLISH_@} ]] || exit 1
	echo checked >"$PROOF/clock"
	echo "$MOCK_RESOLVED_AT"
	exit
fi
if [[ $1 == +%s && -n ${MOCK_EXPIRE:-} ]]; then
	if [[ -f $PROOF/tick ]]; then echo "$MOCK_EXPIRE"; exit; fi
	touch "$PROOF/tick"
fi
exec /bin/date "$@"
EOF
cat >"$review_bin/monosecret" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ $OP_SERVICE_ACCOUNT_TOKEN == synthetic-op-token-sentinel ]]
printf '%s\n' "$*" >>"$PROOF/mono"
echo resolved >>"$PROOF/resolutions"
[[ $1 == --file && $2 == */android/monosecret.toml && $3 == --reason && $5 == run && $6 == --profile ]]
shift 6
case "$1" in
play_review)
	[[ $2 == --include && $3 == LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT && $4 == -- ]]
	export LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT='{"type":"service_account","client_email":"fixture","private_key":"synthetic-json-secret"}'
	if [[ -n ${MOCK_SLOW_RESOLUTION:-} ]]; then
		export MOCK_RESOLVED_AT="$MOCK_SLOW_RESOLUTION"
		unset ANDROID_REVIEW_DECLARATIONS
	fi
	if [[ ${MOCK_INVALID:-} == yes ]]; then export LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT=/path; fi
	shift 4
	;;
solana_review)
	[[ $2 == --include && $3 == LEPTOSKIT_PUBLISH_SOLANA_API_KEY &&
		$4 == --include && $5 == LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR && $6 == -- ]]
	export LEPTOSKIT_PUBLISH_SOLANA_API_KEY=synthetic-api-secret
	export LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR="$(jq -cn '[range(64)]')"
	if [[ ${MOCK_INVALID:-} == yes ]]; then export LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR='[256]'; fi
	shift 6
	;;
*) exit 1 ;;
esac
echo RAW_MONO_SECRET >&2
[[ ${MOCK_MONO_FAIL:-} != yes ]]
# The isolated profile need not forward ambient target selection.
unset LEPTOSKIT_APP_TARGET
exec "$@"
EOF
cat >"$review_bin/lk" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ -z ${OP_SERVICE_ACCOUNT_TOKEN:-} && -z ${!PLAY_KEY@} && -z ${!SOLANA_KEY@} ]]
if [[ $1 == release ]]; then
	[[ -z ${!LEPTOSKIT_PUBLISH_@} && $2 == plan && $3 == --input ]]
	[[ $# == 8 && $5 == --request-sha256 && $6 == "$STORE_PLAN_SHA256" && $7 == --merged-commit && $8 == "$EXPECTED_SHA" ]]
	cp "$4" "$PROOF/request"
	jq --arg sha "$8" --arg route "${MOCK_ROUTE:-store}" '.candidate.commit=$sha | . + {route:$route,release_id:"fixture",reasons:[]}' "$4" |
		jq "${MOCK_REPLY:-.}"
	exit
fi
[[ $1 == publish && $PWD != "$GITHUB_WORKSPACE" && ${LEPTOSKIT_APP_TARGET:-} == android ]]
if [[ $2 == play-artifact ]]; then
	cmp -s build.json "$GITHUB_WORKSPACE/build.json"
	[[ -x $(command -v bundletool) ]]
	{ cat "$GITHUB_WORKSPACE/leptoskit.toml"; printf '\n[publish.play]\ntrack = "production"\n'; } |
		cmp -s - leptoskit.toml
else
	! grep -Fq '[publish.play]' leptoskit.toml || exit 1
fi
printf '%s\n' "$@" >"$PROOF/args"
if [[ " $* " == *' --preflight '* ]]; then
	[[ -z ${!LEPTOSKIT_PUBLISH_@} && ${MOCK_PREFLIGHT_FAIL:-} != yes ]]
	exit
fi
if [[ $2 == play-artifact ]]; then
	[[ ${LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT:-} == *synthetic-json-secret* && -z ${!LEPTOSKIT_PUBLISH_SOLANA_@} ]]
	play_sha="$6"
else
	[[ ${LEPTOSKIT_PUBLISH_SOLANA_API_KEY:-} == synthetic-api-secret && -n ${LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR:-} &&
		-z ${LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT:-} ]]
fi
while [[ $1 != --state-dir ]]; do shift; done
[[ $2 == /* && $(stat -c %a "$2") == 700 ]]
if [[ -e $2/started ]]; then
	grep -Fxq -- --resume "$PROOF/args"
else
	! grep -Fxq -- --resume "$PROOF/args" || exit 1
	touch "$2/started"
	echo upload >>"$PROOF/uploads"
fi
echo submitted >>"$PROOF/calls"
echo "RAW_LK_SECRET ${LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT:-} ${LEPTOSKIT_PUBLISH_SOLANA_API_KEY:-}" >&2
if [[ -n ${play_sha:-} ]]; then
	file="$2/com.openbudget.app-production-42.json"
	umask 077
	jq -cn --arg version "$EXPECTED_VERSION" --arg sha "$play_sha" --arg result "${MOCK_RESULT:-IN_REVIEW}" '
		{package:"com.openbudget.app",track:"production",version:$version,build:42,
		 sha256:$sha,edit:"PRIVATE_EDIT_SENTINEL",confirming:true,observed:$result}' |
		jq "${MOCK_RECEIPT:-.}" >"$file"
	case "${MOCK_FILE:-}" in
	missing) mv "$file" "$PROOF/missing" ;;
	malformed) echo '{PRIVATE_EDIT_SENTINEL' >"$file" ;;
	duplicate) sed '1s/^{/{"observed":"PUBLISHED",/' "$file" >"$file.tmp"; mv "$file.tmp" "$file" ;;
	mode) chmod 644 "$file" ;;
	directory) chmod 755 "$2" ;;
	link) mv "$file" "$PROOF/link"; ln -s "$PROOF/link" "$file" ;;
	hardlink) ln "$file" "$2/alias" ;;
	esac
	[[ ${MOCK_ERROR:-} != yes ]] || exit 7
fi
[[ ${MOCK_RESULT:-IN_REVIEW} =~ ^(IN_REVIEW|APPROVED_NOT_PUBLISHED|PUBLISHED)$ ]]
EOF
printf '#!/bin/sh\nexit 9\n' >"$review_bin/publisher"
cp "$review_bin/publisher" "$review_bin/aapt"
chmod +x "$review_bin"/*
review_digest() { sha256sum "$@" | cut -d' ' -f1; }
publisher_sha="$(review_digest "$review_bin/publisher")"
publisher_revision=1111111111111111111111111111111111111111
app_signing=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
mint=11111111111111111111111111111111
publisher=22222222222222222222222222222222
notes="Fixture release with spaces"
lock="$(jq -cn --arg root "$volume" --arg volume_id "$volume_id" \
	--arg lk "$review_bin/lk" --arg lk_sha256 "$(review_digest "$review_bin/lk")" \
	--arg lk_revision "$build_sha" --arg play_upload_sha256 "$CERT_FP" --arg certificate_sha256 "$ALT_FP" \
	--arg play_app_signing_sha256 "$app_signing" --arg app_mint "$mint" --arg publisher "$publisher" \
	--arg whats_new "$notes" --arg publisher_bin "$review_bin/publisher" --arg publisher_sha256 "$publisher_sha" \
	--arg publisher_version "1.2.3" --arg publisher_revision "$publisher_revision" '$ARGS.named')"

run_review() {
	local phase="$1"
	shift
	local -a command=(bash "$REVIEW" "$store" "$phase")
	if [[ $phase == gate ]]; then command=(bash "$ROOT/scripts/release-gate.sh" android); fi
	: >"$proof/output"
	(
		cd "$build_repo"
		unset GH_TOKEN OP_SERVICE_ACCOUNT_TOKEN
		if [[ $phase == submit ]]; then export OP_SERVICE_ACCOUNT_TOKEN="$OP_TOKEN"; fi
		env PATH="$review_bin:$TMP/mock-sdk/build-tools/36.0.0:$TMP/mock-bin:$BASE_PATH" \
			RUNNER_TEMP="$TMP/review-temp" ANDROID_HOME="$TMP/mock-sdk" \
			MOCK_LIB="$TMP/mock-lib.sh" MOCK_RECORD="$TMP/record" PROOF="$proof" \
			MOCK_KEYSTORE_FP="$CERT_FP" MOCK_AAB_CODE=42 MOCK_APK_CODE=42 MOCK_APK_CERT_FP="$ALT_FP" \
			MOCK_APK_VERSION="$APP_VERSION" MOCK_AAB_VERSION="$APP_VERSION" \
			GITHUB_WORKSPACE="$build_repo" GITHUB_OUTPUT="$proof/output" GITHUB_EVENT_PATH="$TMP/event" \
			GITHUB_REPOSITORY=openbudgetfun/openbudget GITHUB_REF=refs/heads/main GITHUB_EVENT_NAME=workflow_run \
			GITHUB_RUN_ID=23 GITHUB_RUN_ATTEMPT=1 EXPECTED_SHA="$build_sha" EXPECTED_VERSION="$APP_VERSION" \
			BUILD_NUMBER=42 REVIEW_ENABLED=true LK_RELEASE_PLAN=true STORE_PLAN_SHA256="$plan_digest" ANDROID_REVIEW_LOCK="$lock" LEPTOSKIT_APP_TARGET=web \
			ANDROID_REVIEW_CAPTURE="$approval" ANDROID_REVIEW_DECLARATIONS="$declarations" \
			REVIEW_RECEIPT="$receipt" "$@" "${command[@]}"
	) >"$proof/log" 2>&1
}
review_case() {
	local expected="$1" status=ok
	shift
	run_review "$@" || status=failed
	for secret in "$OP_TOKEN" synthetic-json-secret synthetic-api-secret RAW_MONO_SECRET RAW_LK_SECRET PRIVATE_EDIT_SENTINEL; do
		forbid "$(cat "$proof/log" "$proof/mono" "$proof/output")" "$secret" "review logs or argv"
	done
	[[ $status == "$expected" ]] || {
		cat "$proof/log" >&2
		fail "$store $1 expected $expected, got $status"
	}
}
check_args() {
	printf '%s\n' "$@" >"$proof/expected"
	diff -u "$proof/expected" "$proof/args" || fail "$store publish argv"
}
review_preflight() {
	review_case ok preflight
	receipt="$(sed -n 's/^receipt=//p' "$proof/output")"
	[[ $receipt =~ ^[a-f0-9]{64}$ ]] || fail "missing preflight receipt"
	if [[ $store == play ]]; then
		check_args "${common[@]}" --preflight --track production
	else
		check_args publish solana-artifact --preflight "${common[@]}"
	fi
}
play_expired_during_resolution() {
	local proof="$proof/expired-$1"
	mkdir "$proof"
	review_case failed submit MOCK_SLOW_RESOLUTION="${declarations##*:}"
	file_has "$proof/resolutions" resolved "Play resolution started before expiry"
	file_has "$proof/clock" checked "credential-free clock check after resolution"
	[[ ! -e $proof/args && ! -e $slot/submitted ]] || fail "expired Play $1 reached SDK"
	if [[ $1 == submit ]]; then
		[[ ! -e $slot/attempted ]] || fail "expired Play approval claimed an upload"
	fi
}

# Give each independent SDK outcome a fresh copy of the same preflighted
# synthetic custody. Keep every attempt, including ambiguous ones, intact.
play_observation_case() {
	local proof="$proof/$1" expected="$2" warning="$3"
	local file="$state/com.openbudget.app-production-42.json" receipt="$receipt" resolutions=1
	shift 3
	mkdir "$proof"
	touch "$proof/mono"
	mv "$slot" "$proof/pristine"
	cp -R "$proof/pristine" "$slot"
	review_case "$expected" submit "$@"
	check_args "${common[@]}" --submit "${extra[@]}"
	file_has "$proof/calls" submitted "SDK was invoked"
	if [[ $warning == yes ]]; then
		file_has "$proof/log" "::warning::Play reported PUBLISHED. This build is already live." "live Play warning"
		file_lacks "$proof/log" IN_REVIEW "published build described as pending"
	else
		file_lacks "$proof/log" "::warning::Play reported PUBLISHED" "unverified live Play warning"
	fi
	if [[ $expected == ok ]]; then
		[[ -f $slot/submitted ]] || fail "verified Play state missing completion"
		if [[ $warning == no ]]; then file_has "$proof/log" "last observed IN_REVIEW" "pending review"; fi
		review_case ok preflight GITHUB_RUN_ID=99
		[[ ! -s $proof/output ]] || fail "duplicate Play attempt authorized"
		if [[ $warning == yes ]]; then file_has "$proof/log" "already live" "duplicate live observation"; fi
		echo damaged >"$file"
		review_case failed preflight
	else
		[[ ! -e $slot/submitted ]] || fail "unverified Play outcome marked complete"
		file_lacks "$proof/log" "last observed" "failed child reported a hold"
		if [[ ! -e $file ]]; then
			review_preflight
			review_case ok submit MOCK_RESULT=IN_REVIEW
			check_args "${common[@]}" --submit "${extra[@]}" --resume
			resolutions=2
		fi
	fi
	[[ $(wc -l <"$proof/resolutions") -eq $resolutions && $(wc -l <"$proof/uploads") -eq 1 ]] ||
		fail "duplicate Play resolution or upload"
	mv "$slot" "$proof/result"
	mv "$proof/pristine" "$slot"
}

approve_request() {
	jq -n --arg tree "tree:$1" --arg store "$distribution" --arg version "$APP_VERSION" \
		--arg shipped "$(git -C "$build_repo" rev-parse HEAD^)" '
		{app_id:"com.openbudget.app",target:"android",platform:"android",distribution:$store,
		intent:"minor",shipped:{commit:$shipped,version:"0.0.9",build:41},
		candidate:{commit:$tree,version:$version,build:42}}' >"$proof/approved"
	plan_digest="$(review_digest "$proof/approved")"
	mkdir -p "$volume/plans/$distribution/$plan_digest"
	mv "$proof/approved" "$volume/plans/$distribution/$plan_digest/request.json"
	approval="$store:$1:com.openbudget.app:$APP_VERSION:42:$(printf '%s' "$lock" | review_digest):$plan_digest"
	declarations="$approval:$consent:$(($(date +%s) + 3600))"
}
for store in play solana; do
	proof="$TMP/review-$store"
	mkdir "$proof"
	touch "$proof/mono"
	receipt=""
	slot="$volume/$store-com.openbudget.app-42"
	state="$slot/attempted/state"
	if [[ $store == play ]]; then
		ext=aab
		distribution=google-play
		consent=production-existing:managed-publishing-on:declarations-confirmed
	else
		ext=apk
		distribution="solana-dapp-store"
		consent=first-listing:kyb:wallet-funded:spend-approved:app-nft:release-approved:public-on-approval
	fi
	approve_request "$tree"
	review_case failed gate MOCK_TREE=unrelated
	review_case ok gate
	[[ $(cat "$proof/output") == apk_pending=true ]] || fail "independent prior build handling"
	review_case failed check GITHUB_EVENT_NAME=workflow_dispatch
	review_case failed check GITHUB_EVENT_PATH="$TMP/fork"
	review_case failed check REVIEW_ENABLED=false
	review_case failed check LK_RELEASE_PLAN=false
	review_case failed check STORE_PLAN_SHA256=
	review_case failed check MOCK_REPLY='.shipped=null'
	review_case failed check MOCK_REPLY='.intent="bootstrap"'
	review_case failed check ANDROID_REVIEW_LOCK=
	review_case failed check MOCK_UNMOUNTED=yes
	review_case failed check BUILD_NUMBER=43
	review_case failed check ANDROID_REVIEW_CAPTURE="$approval:stale"
	review_case failed check MOCK_ROUTE=ota
	review_case failed check MOCK_REPLY='.distribution="unrelated"'
	review_case failed check MOCK_REPLY='.candidate.commit="wrong"'
	review_case failed check MOCK_REPLY='.candidate.build=43'
	review_case failed check MOCK_REPLY='.app_id="other"'
	review_case failed check MOCK_REPLY='.,.'
	review_case failed check ANDROID_REVIEW_LOCK="$(jq -c '.lk_sha256=.certificate_sha256' <<<"$lock")"
	file_has "$proof/log" "untrusted runner binary" "lk digest"
	if [[ $store == solana ]]; then
		review_case failed check MOCK_REPLY='.distribution="google-play"'
		for field in play_upload_sha256 play_app_signing_sha256; do
			review_case failed check ANDROID_REVIEW_LOCK="$(jq -c ".certificate_sha256=.$field" <<<"$lock")"
			file_has "$proof/log" "separate certificate" "cross-store certificate collision"
		done
		review_case failed check ANDROID_REVIEW_LOCK="$(jq -c '.publisher_revision="main"' <<<"$lock")"
		file_has "$proof/log" "untrusted runner binary" "publisher revision"
	fi
	[[ ! -e $slot ]] || fail "ineligible run reserved custody"
	review_case ok check
	[[ $(cat "$proof/output") == sign=true ]] || fail "approved build not reachable"
	[[ $(jq -r .distribution "$proof/request") == "$distribution" ]] || fail "wrong store planner"
	if [[ $store == play ]]; then
		run_build play-aab custody-play || fail "Play fixture build"
	else
		run_build solana-apk custody-solana MOCK_KEYSTORE_FP="$ALT_FP" MOCK_APK_CERT_FP="$ALT_FP" || fail "Solana fixture build"
	fi
	stage="$build_repo/.leptoskit/android-store-artifacts"
	cp "$stage/SHA256SUMS" "$proof/sums"
	echo tamper >"$stage/SHA256SUMS"
	review_case failed capture
	cp "$proof/sums" "$stage/SHA256SUMS"
	review_case ok capture
	review_case failed capture
	review_case ok check
	[[ $(cat "$proof/output") == sign=false ]] || fail "must reuse signed bytes"
	artifact="$slot/custody/signed.$ext"
	sha="$(review_digest "$artifact")"
	if [[ $store == play ]]; then
		common=(publish play-artifact --artifact "$artifact" --sha256 "$sha" --bundle-id com.openbudget.app
			--marketing-version "$APP_VERSION" --build-number 42)
		extra=(--track production --declarations-confirmed --managed-publishing-confirmed --state-dir "$state")
	else
		common=(--artifact "$artifact" --package com.openbudget.app --version-name "$APP_VERSION" --version-code 42
			--sha256 "$sha" --certificate-sha256 "$ALT_FP" --play-upload-sha256 "$CERT_FP"
			--play-app-signing-sha256 "$app_signing" --app-mint "$mint" --publisher "$publisher" --whats-new "$notes")
		extra=(--state-dir "$state" --publisher-bin "$review_bin/publisher" --publisher-sha256 "$publisher_sha"
			--publisher-version 1.2.3 --publisher-revision "$publisher_revision" --first-listing-confirmed
			--kyb-confirmed --wallet-funded --spend-approved --app-nft-confirmed --release-approved --public-on-approval-confirmed)
	fi
	review_case failed preflight STORE_PLAN_SHA256=
	review_case failed preflight MOCK_REPLY='.shipped.build=40'
	review_case failed preflight ANDROID_REVIEW_DECLARATIONS=
	review_case failed preflight ANDROID_REVIEW_DECLARATIONS="$approval:$consent:1000000000"
	review_case failed preflight ANDROID_REVIEW_DECLARATIONS="${declarations/$tree/obsolete}"
	review_case failed preflight ANDROID_REVIEW_DECLARATIONS="${declarations/${consent##*:}/missing}"
	if [[ $store == solana ]]; then
		review_case failed preflight ANDROID_REVIEW_DECLARATIONS="${declarations/spend-approved/no-spend}"
	else
		review_case failed preflight ANDROID_REVIEW_DECLARATIONS="${declarations/managed-publishing-on/off}"
		review_case failed preflight ANDROID_REVIEW_DECLARATIONS="$approval:$consent:$(($(date +%s) + 604900))"
	fi
	review_case failed preflight LEPTOSKIT_PUBLISH_SOLANA_API_KEY=ambient
	review_case failed preflight MOCK_KEYSTORE_FP="$ALT_FP" MOCK_APK_CERT_FP="$CERT_FP"
	review_case failed preflight MOCK_PREFLIGHT_FAIL=yes
	review_case failed submit
	review_preflight
	review_case failed submit GITHUB_RUN_ATTEMPT=2
	review_case failed submit ANDROID_REVIEW_DECLARATIONS="$approval:$consent:1000000000"
	if [[ $store == play ]]; then
		review_case failed submit MOCK_EXPIRE="${declarations##*:}"
		file_has "$proof/log" "expired or mismatched owner declarations" "expiry before provider access"
	fi
	mv "$artifact" "$artifact.original"
	echo replacement >"$artifact"
	review_case failed submit
	mv -f "$artifact.original" "$artifact"
	[[ ! -s $proof/mono ]] || fail "premature secret resolution"
	if [[ $store == play ]]; then
		play_expired_during_resolution submit
		play_observation_case pending ok no MOCK_RESULT=IN_REVIEW
		play_observation_case live ok yes MOCK_RESULT=PUBLISHED
		play_observation_case live-error failed yes MOCK_RESULT=PUBLISHED MOCK_ERROR=yes
		play_observation_case wrong-live failed no MOCK_RESULT=PUBLISHED MOCK_ERROR=yes MOCK_RECEIPT='.build=43'
		play_observation_case hold-error failed no MOCK_RESULT=APPROVED_NOT_PUBLISHED MOCK_ERROR=yes
		for fault in missing malformed duplicate mode directory link hardlink; do
			play_observation_case "$fault" failed no MOCK_FILE="$fault"
		done
		index=0
		for mutation in '.,.' '.unexpected=true' 'del(.edit)' '.edit="  "' '.edit=7' '.confirming=false' \
			'.package="other"' '.track="beta"' '.version="0.0.0"' '.build="42"' '.build=43' \
			'.sha256=("a"*64)' '.sha256|=ascii_upcase' 'del(.observed)' '.observed="DRAFT"'; do
			index=$((index + 1))
			play_observation_case "invalid-$index" failed no MOCK_RECEIPT="$mutation"
		done
		echo "Play receipt safety, exact binding, approval expiry, live warnings and duplicate checks passed."
	fi
	review_case failed submit MOCK_MONO_FAIL=yes
	review_case failed submit MOCK_INVALID=yes
	[[ ! -e $slot/attempted ]] || fail "credential failure consumed upload"
	review_case failed submit MOCK_RESULT=DRAFT
	[[ -f $state/started && ! -e $slot/submitted ]] || fail "unconfirmed submission marked complete"
	# A newly approved tree must not open a second attempt while the first is uncertain.
	(
		build_repo="$conflict_repo"
		build_sha="$(git -C "$build_repo" rev-parse HEAD)"
		other_tree="$(git -C "$build_repo" rev-parse 'HEAD^{tree}')"
		approve_request "$other_tree"
		jq --arg sha "$build_sha" '.workflow_run.head_sha = $sha' "$TMP/event" >"$proof/conflict"
		review_case ok gate GITHUB_EVENT_PATH="$proof/conflict"
		for phase in check preflight submit; do
			review_case failed "$phase" GITHUB_EVENT_PATH="$proof/conflict"
			file_has "$proof/log" "conflicting private release binding" "immutable versionCode reservation"
		done
	)
	if [[ $store == play ]]; then
		check_args "${common[@]}" --submit "${extra[@]}"
	else
		check_args publish solana-artifact --submit "${common[@]}" "${extra[@]}"
	fi
	review_case failed submit
	mv "$slot/attempted/identity" "$proof/identity"
	review_case failed preflight
	mv "$proof/identity" "$slot/attempted/identity"
	review_preflight
	if [[ $store == play ]]; then
		play_expired_during_resolution resume
		echo "Play approval expiry during credential resolution blocked both the initial claim and SDK resume."
		review_case ok submit MOCK_RESULT=APPROVED_NOT_PUBLISHED
		file_has "$proof/log" "APPROVED_NOT_PUBLISHED. Publication is on manual hold." "approved Play hold"
		[[ $(wc -l <"$proof/uploads") -eq 1 ]] || fail "Play resume uploaded twice"
		echo "Play uncertain submission resumed read-only and verified APPROVED_NOT_PUBLISHED."
	else
		review_case ok submit MOCK_RESULT=IN_REVIEW
	fi
	if [[ $store == play ]]; then
		check_args "${common[@]}" --submit "${extra[@]}" --resume
	else
		check_args publish solana-artifact --submit --resume "${common[@]}" "${extra[@]}"
	fi
	review_case ok preflight GITHUB_RUN_ID=99
	[[ ! -s $proof/output && $(wc -l <"$proof/resolutions") -eq 4 && $(wc -l <"$proof/calls") -eq 2 ]] ||
		fail "duplicate credential resolution or delivery"
done

echo "Android store offline tests passed."
