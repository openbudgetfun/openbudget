#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORKFLOW="$ROOT/.github/workflows/ios-store.yml"
TOOLS="$ROOT/tools/store/ios"
MONOSECRET="$TOOLS/monosecret.toml"
RELEASE="$TOOLS/release.sh"
INSTALLER="$TOOLS/install-tools.sh"
XCODE_SCRIPT="$TOOLS/validate-xcode.sh"
DOCS="$ROOT/docs/store/ios-ci.md"
XCODE_VALIDATION_STEP="validate Xcode 26 and iPhoneOS SDK 26"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/openbudget-ios-store-test.XXXXXXXX")"
trap 'rm -rf "$TMP"' EXIT

REAL_BASE64="$(command -v base64)"
REAL_SHA256SUM="$(command -v sha256sum || true)"
REAL_SHASUM="$(command -v shasum || true)"
export REAL_BASE64 REAL_SHA256SUM REAL_SHASUM
mkdir -p "$TMP/gate-bin" "$TMP/install-bin" "$TMP/release-bin" "$TMP/install-runner" "$TMP/home" "$TMP/runner-temp" "$TMP/tmp"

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
forbid_duplicate_parsers() {
	local text="$1" label="$2"
	for needle in "read_build_number()" "read_lock_version()" \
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
block_count() {
	awk -v p="$1" '$0 == "BEGIN " p { n++ } END { print n + 0 }' "$2" 2>/dev/null || echo 0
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
flag_value() {
	awk -v flag="ARG $2" '$0 == flag { getline; print; exit }' "$1"
}

# ---------------------------------------------------------------------------
# Static workflow, docs, MonoSecret, installer, and release boundaries.
# ---------------------------------------------------------------------------
for required in \
	"  workflow_run:" "    workflows: [release]" "    types: [completed]" "    branches: [main]" \
	"  workflow_dispatch:" "      dry_run:" "        default: true" "permissions: {}" \
	"  group: ios-store-release" "  cancel-in-progress: false"; do
	file_has "$WORKFLOW" "$required" "workflow trigger/concurrency"
done
for bad in "  push:" "  release:" "  pull_request:" "  schedule:" \
	"contents: write" "id-token" "upload-artifact" "set -x" "altool" \
	"--upload-app" "--submit" "APP_STORE_CONNECT" "releaseType"; do
	file_lacks "$WORKFLOW" "$bad" "workflow scope guard"
done
[ "$(grep -Fc "permissions:" "$WORKFLOW")" -eq 5 ] || fail "expected top-level plus four job permission blocks"
[ "$(grep -Fc "      contents: read" "$WORKFLOW")" -eq 4 ] || fail "each job must request read-only contents"
[ "$(grep -Fc "persist-credentials: false" "$WORKFLOW")" -eq 4 ] || fail "all checkouts must disable credential persistence"
[ "$(grep -Fc "fetch-depth: 0" "$WORKFLOW")" -eq 4 ] || fail "all checkouts must fetch full history and tags"
[ "$(grep -Fc "secrets." "$WORKFLOW")" -eq 2 ] || fail "only signing and review can use protected tokens"
while IFS= read -r line; do
	case "$line" in
	*": \${{ secrets."*) ;;
	*) fail "secret interpolation outside a step env mapping: $line" ;;
	esac
done < <(grep -E "\$\{\{[[:space:]]*secrets\." "$WORKFLOW")
while IFS= read -r line; do
	case "$line" in
	*"@ "*) fail "unpinned action: $line" ;;
	esac
done < <(grep -E '^[[:space:]]*- uses:' "$WORKFLOW" | grep -vE '@[0-9a-f]{40}( |$)')
file_has "$WORKFLOW" "actions/checkout@11d5960a326750d5838078e36cf38b85af677262" "pinned checkout action"
file_has "$WORKFLOW" "dtolnay/rust-toolchain@6bed0761d98439e5a578e2877258200ad565ba87" "pinned rust action"
file_has "$WORKFLOW" "toolchain: 1.98.0" "pinned Rust toolchain"
file_has "$WORKFLOW" "targets: wasm32-unknown-unknown,aarch64-apple-ios" "iOS and Wasm targets"
file_has "$WORKFLOW" "runs-on: macos-15" "macOS runner"
[ "$(grep -Fc "bash tools/store/ios/install-tools.sh" "$WORKFLOW")" -eq 2 ] || fail "only legacy jobs install the signing-only CLI"

preflight_job="$(job_block preflight)"
dry_run_job="$(job_block dry-run)"
signed_job="$(job_block signed-build)"
review_job="$(job_block review)"
need "$preflight_job" "github.event_name == 'workflow_run' && vars.IOS_REVIEW_ENABLED == 'true'" "automatic opt-in only"
need "$preflight_job" "vars.STORE_PLAN_SHA256 != ''" "reject inherited request pin"
for job in "$signed_job" "$review_job"; do
	need "$job" "STORE_PLAN_SHA256: \${{ vars.STORE_PLAN_SHA256 }}" "protected request digest"
	need "$job" "IOS_REVIEW_LK_SHA256: \${{ vars.IOS_REVIEW_LK_SHA256 }}" "protected CLI pin"
done
forbid "$review_job" 'install-tools.sh' "no review CLI download"
for setting in CAPTURE DECLARATIONS ROOT VOLUME_ID TEAM_ID APP_ID MODE LK_SHA256; do
	need "$preflight_job" "vars.IOS_REVIEW_$setting != ''" "reject repo-level approval or storage fallback"
done
forbid "$preflight_job" "environment:" "environment-free variable scope check"
need "$signed_job" "openbudget-ios-custody" "private custody runner"
need "$signed_job" "steps.custody.outputs.sign == 'true'" "no replacement signing"
for needle in "needs: [preflight, signed-build]" "needs.preflight.outputs.review == 'true'" \
	"needs.preflight.outputs.is_release == 'true'" "github.event_name == 'workflow_run'" \
	"needs.signed-build.result == 'success'" "needs.preflight.outputs.ipa_pending != 'true'" \
	"name: ios-review" "group: openbudget-ios-review" "bash scripts/release-gate.sh ios" \
	"steps.approval.outputs.receipt != ''" "secrets.OP_SERVICE_ACCOUNT_TOKEN" \
	"bash tools/store/ios/release.sh review-preflight" "bash tools/store/ios/release.sh review-submit"; do
	need "$review_job" "$needle" "review job gate"
done
for bad in workflow_dispatch "run --profile ios_store" IOS_DISTRIBUTION_CERTIFICATE_P12 "lk build"; do
	forbid "$review_job" "$bad" "review must not dispatch or sign"
done
for block in "$dry_run_job" "$signed_job" "$preflight_job"; do
	forbid "$block" "review-submit" "no submission outside review"
done
need "$preflight_job" "github.repository == 'openbudgetfun/openbudget'" "repository guard"
need "$preflight_job" "github.ref == 'refs/heads/main'" "main ref guard"
need "$preflight_job" "github.event.workflow_run.conclusion == 'success'" "successful release run guard"
need "$preflight_job" "github.event.workflow_run.event == 'push'" "main push release event guard"
need "$preflight_job" "github.event.workflow_run.head_branch == 'main'" "main head branch guard"
need "$preflight_job" "github.event.workflow_run.head_repository.full_name == 'openbudgetfun/openbudget'" "repository trigger guard"
need "$preflight_job" "github.event.workflow_run.head_sha" "immutable event SHA checkout"
need "$preflight_job" "github.event_name == 'workflow_run' && github.event.workflow_run.head_sha || github.sha" "manual main HEAD fallback"
need "$preflight_job" "build_number: \${{ steps.source.outputs.build_number }}" "preflight build number output"
for forbid_preflight in "bash tools/store/ios/" "install-tools.sh" "release.sh" "monosecret"; do
	forbid "$preflight_job" "$forbid_preflight" "preflight inline trust boundary"
done
for needle in "git merge-base --is-ancestor" "refs/remotes/origin/main" "refs/tags/" \
	"gh api" "scripts/check-release-version.sh --root \"\$PWD\" --format values" "leptoskit.toml" \
	".draft == false" ".prerelease == false" ".published_at != null" "is_release=false" \
	"skipping automatic iOS build" "GITHUB_OUTPUT"; do
	need "$preflight_job" "$needle" "inline source gate"
done
forbid_duplicate_parsers "$WORKFLOW" "workflow"
need "$dry_run_job" "needs: preflight" "dry run preflight dependency"
need "$dry_run_job" "needs.preflight.outputs.sha" "dry run pinned SHA"
need "$dry_run_job" "inputs.dry_run == true" "dry run dispatch guard"
need "$dry_run_job" "bash tools/store/ios/release.sh dry-run" "dry run script"
need "$dry_run_job" "BUILD_NUMBER: \${{ needs.preflight.outputs.build_number }}" "dry run checked-in build number"
need "$dry_run_job" "--build-number \"\$BUILD_NUMBER\"" "dry run build number argument"
forbid "$WORKFLOW" "github.run_number" "workflow must use checked-in build counter"
forbid "$WORKFLOW" "RUN_NUMBER" "workflow must not consume run number"
for bad in "secrets." "OP_SERVICE_ACCOUNT_TOKEN" "environment:" "monosecret --file" \
	"security" "codesign" "IOS_TEAM_ID" "IOS_DISTRIBUTION_CERTIFICATE_P12" \
	"--with-monosecret" "1Password CLI" "cache.agilebits.com"; do
	forbid "$dry_run_job" "$bad" "dry run credential boundary"
done
need "$signed_job" "needs: preflight" "signed job preflight dependency"
need "$signed_job" "needs.preflight.outputs.is_release == 'true'" "signed release guard"
need "$signed_job" "github.event_name == 'workflow_run'" "signed automatic trigger"
need "$signed_job" "inputs.dry_run == false" "signed manual guard"
need "$signed_job" "name: ios-store" "protected environment name"
need "$signed_job" "secrets.OP_SERVICE_ACCOUNT_TOKEN" "protected environment secret"
need "$signed_job" "Re-verify immutable origin commit, tag and checked-in versions" "signed job source/version recheck"
need "$signed_job" "bash scripts/check-release-version.sh --root \"\$PWD\"" "signed job centralized metadata recheck"
need "$signed_job" "--expect-version \"\$EXPECTED_VERSION\"" "signed job expected version recheck"
need "$signed_job" "--expect-build \"\$EXPECTED_BUILD_NUMBER\"" "signed job expected build recheck"
need "$signed_job" "bash tools/store/ios/install-tools.sh --with-monosecret" "signed installer"
need "$signed_job" "--file tools/store/ios/monosecret.toml" "isolated MonoSecret file"
need "$signed_job" "run --profile ios_store" "isolated MonoSecret profile"
for field in IOS_TEAM_ID IOS_DISTRIBUTION_CERTIFICATE_P12 \
	IOS_DISTRIBUTION_CERTIFICATE_PASSWORD IOS_PROVISIONING_PROFILE; do
	need "$signed_job" "--include $field" "isolated include $field"
done
need "$signed_job" "bash tools/store/ios/release.sh signed-build" "signed build script"
need "$signed_job" "--build-number \"\$BUILD_NUMBER\"" "signed build number"
need "$signed_job" "BUILD_NUMBER: \${{ needs.preflight.outputs.build_number }}" "checked-in build counter"
for forbid_signed in "APP_STORE_CONNECT" "altool" "--upload-app" "--submit" "IOS_PUBLISH"; do
	forbid "$signed_job" "$forbid_signed" "signed job store upload scope"
done

[ "$(grep -Fc "      - name: $XCODE_VALIDATION_STEP" "$WORKFLOW")" -eq 3 ] ||
	fail "all macOS jobs must validate Xcode 26 and iPhoneOS SDK 26"
[ -x "$XCODE_SCRIPT" ] || fail "shared Xcode validation script must exist and be executable"
for job_label in dry_run_job signed_job review_job; do
	job_text="${!job_label}"
	need "$job_text" "$XCODE_VALIDATION_STEP" "$job_label Xcode validation step"
	need "$job_text" "bash tools/store/ios/validate-xcode.sh" "$job_label shared Xcode validation script"
done
for needle in "set -euo pipefail" "xcode-select -p" "xcodebuild -version" \
	"xcrun --sdk iphoneos --show-sdk-version" "beta Xcode is not allowed" "DEVELOPER_DIR=" \
	"refusing unavailable or beta Xcode"; do
	file_has "$XCODE_SCRIPT" "$needle" "shared Xcode validation guard"
done
for duplicate in "xcodebuild -version" "xcode-select -p" "DEVELOPER_DIR="; do
	file_lacks "$WORKFLOW" "$duplicate" "workflow must not duplicate inline Xcode validation"
done
xcode_validation_line="$(printf '%s\n' "$signed_job" | grep -nF "$XCODE_VALIDATION_STEP" | head -n 1 | cut -d: -f1)"
install_tools_line="$(printf '%s\n' "$signed_job" | grep -nF "bash tools/store/ios/install-tools.sh --with-monosecret" | head -n 1 | cut -d: -f1)"
signing_secret_line="$(printf '%s\n' "$signed_job" | grep -nF "secrets.OP_SERVICE_ACCOUNT_TOKEN" | head -n 1 | cut -d: -f1)"
reverify_line="$(printf '%s\n' "$signed_job" | grep -nF "Re-verify immutable origin commit, tag and checked-in versions" | head -n 1 | cut -d: -f1)"
[ -n "$reverify_line" ] && [ -n "$xcode_validation_line" ] && [ -n "$install_tools_line" ] && [ -n "$signing_secret_line" ] &&
	[ "$reverify_line" -lt "$xcode_validation_line" ] &&
	[ "$xcode_validation_line" -lt "$install_tools_line" ] &&
	[ "$install_tools_line" -lt "$signing_secret_line" ] ||
	fail "signed job must re-verify source/versions and validate Xcode/install pinned tools/op before resolving signing secrets"

tool_files="$(cd "$TOOLS" && find . -maxdepth 1 -type f -print | LC_ALL=C sort)"
expected_tool_files="$(printf './build-diagnostics.awk\n./install-tools.sh\n./monosecret.toml\n./release.sh\n./validate-xcode.sh')"
[ "$tool_files" = "$expected_tool_files" ] ||
	fail "tools/store/ios must contain only build-diagnostics.awk, install-tools.sh, monosecret.toml, release.sh and validate-xcode.sh"
for bad in "Runner.xcodeproj" "Runner.xcworkspace" "lk publish app_store" \
	"altool" "--upload-app" "--submit" "APP_STORE_CONNECT" "releaseType" "set -x"; do
	file_lacks "$DOCS" "$bad" "docs scope guard"
done
for needle in "Host.xcodeproj" "App.xcscheme" "-scheme App" "PRODUCT_BUNDLE_IDENTIFIER" \
	"com.openbudget.app" ".leptoskit/ios/Info.plist" "MARKETING_VERSION" "1.0.0" "App.xcarchive" \
	"openbudget_kit-<version>.ipa" "Payload/App.app/Info.plist" "workflow_run" "head_sha" \
	"Cargo.toml" "leptoskit.toml" "Monochange" "dry_run: true" "ios-store" \
	"OP_SERVICE_ACCOUNT_TOKEN" "inherit = false" "onepassword+token://openbudget" \
	"op://openbudget/ios-store/" "IOS_TEAM_ID" "IOS_DISTRIBUTION_CERTIFICATE_P12" \
	"IOS_DISTRIBUTION_CERTIFICATE_PASSWORD" "IOS_PROVISIONING_PROFILE" "plutil" \
	"codesign" "ephemeral keychain" "delete-keychain" "sha256" "0.5.2" "0.5.4" "2.43.0" \
	"leptoskit 0.5.2" "monosecret 0.5.4" "1Password CLI" "binaryen" "permissions: {}" "contents: read" \
	"no upload" "separate layer" "limitations" "bash tests/test_ios_store.sh" \
	"actionlint .github/workflows/ios-store.yml" "shellcheck tools/store/ios/*.sh" \
	"dprint check" "git diff --check" \
	"Xcode 26" "iPhoneOS SDK 26" "--app-target ios" "DEVELOPER_DIR" "validate-xcode.sh" \
	"xcodebuild -version" "xcrun --sdk iphoneos --show-sdk-version" "beta" \
	"op_darwin_arm64_v2.43.0.zip" "op_darwin_amd64_v2.43.0.zip" "darwin_arm64" "darwin_amd64" \
	"build.json" "Cargo.lock" "1.0.0" "1.0" "build 1" \
	"Apple 1.0 exception" "Mac stamping" "Manual resubmission increment" "Play history check" \
	"GITHUB_TOKEN" "exact \`head_sha\`" "duplicate signing" "reset = \"never\""; do
	file_has "$DOCS" "$needle" "docs generated build and security checklist"
done
file_lacks "$DOCS" "The build number is \`github.run_number\`" "docs must not use run_number build counter"

profile_section="$(awk '/^\[profiles\.ios_store\.defaults\]$/ { f = 1 } /^\[profiles\.ios_review\./ { exit } f { print }' "$MONOSECRET")"
review_profile="$(sed -n '/^\[profiles\.ios_review\.defaults\]/,$p' "$MONOSECRET")"
need "$review_profile" "inherit = false" "isolated review profile"
forbid "$review_profile" "ios-store" "review cannot inherit signing credentials"
forbid "$profile_section" "LEPTOSKIT_PUBLISH_APPLE" "no Apple API credentials during signing"
[[ $(grep -Fc 'ref = {' <<<"$review_profile") == 3 ]] || fail "review requires exactly three fields"
for field in LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID LEPTOSKIT_PUBLISH_APPLE_KEY_ID LEPTOSKIT_PUBLISH_APPLE_KEY; do
	need "$review_profile" "ref = { item = \"ios-review\", field = \"$field\" }" "isolated review field"
	file_has "$RELEASE" "--include $field" "review include"
done
need "$profile_section" "inherit = false" "ios_store isolation"
need "$profile_section" "required = true" "iOS profile required fields"
need "$profile_section" "providers = [\"openbudget_1password\"]" "1Password provider"
need "$profile_section" "op://openbudget/ios-store/" "vault item refs"
need "$profile_section" 'ref = { item = "ios-store", field = "IOS_TEAM_ID" }' "team field ref"
need "$profile_section" 'ref = { item = "ios-store", field = "IOS_DISTRIBUTION_CERTIFICATE_P12" }' "p12 field ref"
need "$profile_section" 'ref = { item = "ios-store", field = "IOS_DISTRIBUTION_CERTIFICATE_PASSWORD" }' "p12 password field ref"
need "$profile_section" 'ref = { item = "ios-store", field = "IOS_PROVISIONING_PROFILE" }' "profile field ref"
need "$profile_section" "ephemeral = true" "ephemeral service account token"
need "$profile_section" "providers = [\"env\"]" "env-only service account token"
[ "$(printf '%s\n' "$profile_section" | grep -Fc "ref = {")" -eq 4 ] || fail "ios_store profile must resolve exactly four 1Password refs"
for bad in "APP_STORE_CONNECT" "DATABASE_URL" "OPENCODE_ZEN_API_KEY" "OPENBUDGET_SIGNING_KEY" \
	"OPENBUDGET_SMTP_URL" "OPENBUDGET_MAIL_FROM" "OPENBUDGET_MAIL_SECRET"; do
	forbid "$profile_section" "$bad" "ios_store profile isolation"
done

for needle in "LEPTOSKIT_VERSION=0.5.2" "MONOSECRET_VERSION=0.5.4" \
	"ONEPASSWORD_VERSION=2.43.0" "BINARYEN_MIN_VERSION=110" \
	"leptoskit-\${target}-v\${LEPTOSKIT_VERSION}" \
	"monosecret-\${target}-v\${MONOSECRET_VERSION}" ".sha256" \
	"SHA-256 verification failed" "leptoskit \$LEPTOSKIT_VERSION" \
	"monosecret \$MONOSECRET_VERSION" "wasm-opt version" "brew install binaryen" \
	"cache.agilebits.com/dist/1P/op2/pkg/v\${ONEPASSWORD_VERSION}" \
	"darwin_arm64" "darwin_amd64" \
	"daa3d58fd20852a40607c1f0f7b4e1cc982c266e0894568d7ac3fdc8e70b9a3e" \
	"6ca833956fc1a7f87e957f94285557205f97e0cd741bc0bd8e3cc9e60f24ea7e" \
	"op.sig" "1Password CLI" "unexpected 1Password CLI version"; do
	file_has "$INSTALLER" "$needle" "pinned tool installer"
done
file_lacks "$INSTALLER" "cargo install" "installer must use pinned release binaries"
file_lacks "$RELEASE" "set -x" "release script must not trace secrets"
for needle in "trap 'cleanup_all' EXIT" "trap 'exit 130' INT" "trap 'exit 143' TERM" \
	"security create-keychain" "security import" "security set-key-partition-list" \
	"security delete-keychain" "security list-keychains -d user -s" \
	"security default-keychain -d user -s" "security cms -D -i" \
	"LEPTOSKIT_IOS_SIGNING_STYLE=manual" "LEPTOSKIT_IOS_CODE_SIGN_IDENTITY" \
	"LEPTOSKIT_IOS_PROVISIONING_PROFILE" \
	"lk build --release --platform ios --app-target ios --unsigned --build-number" \
	"lk build --release --platform ios --app-target ios --export-method app-store-connect" \
	"codesign --verify --deep --strict" "embedded.mobileprovision" \
	"readonly SYSTEM_PLUTIL=/usr/bin/plutil" \
	"-extract TeamIdentifier raw -expect array" \
	"-extract TeamIdentifier.0 raw -expect string" \
	"-extract Entitlements.get-task-allow raw -expect bool" \
	"-extract ExpirationDate raw -expect date" \
	"unset IOS_TEAM_ID" "unset p12_b64" "unset profile_b64" \
	"raw build output suppressed" "raw security output suppressed" \
	"build.json" "scripts/check-release-version.sh" "does not match expected"; do
	file_has "$RELEASE" "$needle" "release script safety"
done
if grep -nE '(^|[^[:alnum:]_/])plutil([^[:alnum:]_]|$)' "$RELEASE"; then
	fail "release script must call the absolute macOS system plutil path"
fi
for bad in "TeamIdentifier json" "ExpirationDate xml1" "ProvisionedDevices json"; do
	file_lacks "$RELEASE" "$bad" "release script typed profile reads"
done
[ "$(grep -Fc -- "--app-target ios" "$RELEASE")" -eq 2 ] ||
	fail "release script must pass --app-target ios to both dry and signed lk builds"
for bad in "altool" "xcrun" "--upload-app" "APP_STORE_CONNECT" "releaseType"; do
	file_lacks "$RELEASE" "$bad" "release script store upload scope"
done
[[ $(grep -Fc -- "--submit" "$RELEASE") == 1 ]] || fail "expected one submission path"
file_has "$RELEASE" 'args+=(--submit --declarations-confirmed)' "explicit declarations"

# ---------------------------------------------------------------------------
# Shared Xcode 26 / iPhoneOS SDK 26 validation script tests with mocked tools.
# ---------------------------------------------------------------------------
cp "$XCODE_SCRIPT" "$TMP/xcode-gate.sh" || fail "could not copy shared Xcode validation script"
[ -s "$TMP/xcode-gate.sh" ] || fail "shared Xcode validation script is empty"
for secret_name in OP_SERVICE_ACCOUNT_TOKEN IOS_TEAM_ID IOS_DISTRIBUTION_CERTIFICATE_P12 \
	IOS_DISTRIBUTION_CERTIFICATE_PASSWORD IOS_PROVISIONING_PROFILE; do
	file_lacks "$TMP/xcode-gate.sh" "$secret_name" "Xcode validation credential boundary"
done
file_lacks "$TMP/xcode-gate.sh" "secrets." "Xcode validation secret boundary"

mkdir -p "$TMP/xcode-bin" "$TMP/xcode-apps"
cat >"$TMP/xcode-bin/xcode-select" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" != "-p" ]; then
	printf 'unsupported mock xcode-select call\n' >&2
	exit 2
fi
printf '%s\n' "${MOCK_DEFAULT_DEVELOPER_DIR:?}"
EOF
cat >"$TMP/xcode-bin/xcodebuild" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
dir="${DEVELOPER_DIR:-${MOCK_DEFAULT_DEVELOPER_DIR:-}}"
printf 'xcodebuild %s DEVELOPER_DIR=%s\n' "$*" "$dir" >>"${MOCK_XCODE_LOG:?}"
if [ "${1:-}" != "-version" ]; then
	printf 'unsupported mock xcodebuild call\n' >&2
	exit 2
fi
if [ -z "$dir" ] || [ ! -f "$dir/.mock-xcode-version" ]; then
	printf 'xcodebuild: error: unavailable\n' >&2
	exit 1
fi
cat "$dir/.mock-xcode-version"
EOF
cat >"$TMP/xcode-bin/xcrun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
dir="${DEVELOPER_DIR:-${MOCK_DEFAULT_DEVELOPER_DIR:-}}"
printf 'xcrun %s DEVELOPER_DIR=%s\n' "$*" "$dir" >>"${MOCK_XCODE_LOG:?}"
if [ "${1:-}" != "--sdk" ] || [ "${2:-}" != "iphoneos" ] || [ "${3:-}" != "--show-sdk-version" ]; then
	printf 'unsupported mock xcrun call\n' >&2
	exit 2
fi
if [ -z "$dir" ] || [ ! -f "$dir/.mock-sdk-version" ]; then
	printf 'xcrun: error: unavailable\n' >&2
	exit 1
fi
cat "$dir/.mock-sdk-version"
EOF
chmod +x "$TMP/xcode-bin/"{xcode-select,xcodebuild,xcrun}

make_mock_xcode() {
	local apps="$1" name="$2" version="$3" sdk="$4"
	local dev="$apps/$name.app/Contents/Developer"
	mkdir -p "$dev"
	printf 'Xcode %s\nBuild version 17A000\n' "$version" >"$dev/.mock-xcode-version"
	printf '%s\n' "$sdk" >"$dev/.mock-sdk-version"
}
reset_mock_xcodes() {
	rm -rf "$TMP/xcode-apps"
	mkdir -p "$TMP/xcode-apps"
}
run_xcode_gate() {
	local apps="$1" default_dir="$2" output="$3"
	: >"$TMP/xcode.log"
	: >"$TMP/xcode-github-env"
	(
		cd "$TMP" && env -u OP_SERVICE_ACCOUNT_TOKEN -u IOS_TEAM_ID \
			-u IOS_DISTRIBUTION_CERTIFICATE_P12 \
			-u IOS_DISTRIBUTION_CERTIFICATE_PASSWORD \
			-u IOS_PROVISIONING_PROFILE \
			PATH="$TMP/xcode-bin:$PATH" \
			XCODE_APPLICATIONS_DIR="$apps" \
			DEVELOPER_DIR= \
			MOCK_DEFAULT_DEVELOPER_DIR="$default_dir" \
			MOCK_XCODE_LOG="$TMP/xcode.log" \
			GITHUB_ENV="$TMP/xcode-github-env" \
			bash "$TMP/xcode-gate.sh"
	) >"$output" 2>&1
}

# Successful credential-free selection: old default, stable installed Xcode 26 chosen.
reset_mock_xcodes
make_mock_xcode "$TMP/xcode-apps" "Xcode_16.4" "16.4" "18.4"
make_mock_xcode "$TMP/xcode-apps" "Xcode_26.0" "26.0" "26.0"
make_mock_xcode "$TMP/xcode-apps" "Xcode_26.1_beta" "26.1 beta 2" "26.1"
default_xcode="$TMP/xcode-apps/Xcode_16.4.app/Contents/Developer"
selected_xcode="$TMP/xcode-apps/Xcode_26.0.app/Contents/Developer"
if ! run_xcode_gate "$TMP/xcode-apps" "$default_xcode" "$TMP/xcode-select.out"; then
	cat "$TMP/xcode-select.out" >&2
	fail "Xcode validation failed to select a qualifying stable installed Xcode"
fi
xcode_out="$(cat "$TMP/xcode-select.out")"
need "$xcode_out" "Selected stable Xcode 26.0" "Xcode selection notice"
need "$xcode_out" "iPhoneOS SDK 26.0" "Xcode selection SDK notice"
need "$xcode_out" "DEVELOPER_DIR=$selected_xcode" "Xcode selection DEVELOPER_DIR notice"
file_has "$TMP/xcode-github-env" "DEVELOPER_DIR=$selected_xcode" "selected Xcode GITHUB_ENV"
forbid "$(cat "$TMP/xcode-github-env")" "26.1_beta" "selected Xcode beta guard"
file_has "$TMP/xcode.log" "DEVELOPER_DIR=$selected_xcode" "selected Xcode probe"
forbid "$xcode_out" "Selected stable Xcode 16.4" "old default Xcode selection guard"

# A qualifying default Xcode requires no DEVELOPER_DIR override.
reset_mock_xcodes
make_mock_xcode "$TMP/xcode-apps" "Xcode_26.0" "26.0" "26.0"
default_xcode="$TMP/xcode-apps/Xcode_26.0.app/Contents/Developer"
if ! run_xcode_gate "$TMP/xcode-apps" "$default_xcode" "$TMP/xcode-default.out"; then
	cat "$TMP/xcode-default.out" >&2
	fail "Xcode validation rejected a qualifying default Xcode"
fi
need "$(cat "$TMP/xcode-default.out")" "Using default stable Xcode 26.0" "default Xcode notice"
[ ! -s "$TMP/xcode-github-env" ] || fail "qualifying default Xcode must not write DEVELOPER_DIR"

# Old Xcode with no qualifying alternative fails closed without selection.
reset_mock_xcodes
make_mock_xcode "$TMP/xcode-apps" "Xcode_16.4" "16.4" "18.4"
default_xcode="$TMP/xcode-apps/Xcode_16.4.app/Contents/Developer"
if run_xcode_gate "$TMP/xcode-apps" "$default_xcode" "$TMP/xcode-old.out"; then
	fail "Xcode validation accepted Xcode older than 26"
fi
need "$(cat "$TMP/xcode-old.out")" "Xcode 16.4 is older than 26" "old Xcode rejection"
need "$(cat "$TMP/xcode-old.out")" "no qualifying stable Xcode >= 26" "old Xcode no fallback"
[ ! -s "$TMP/xcode-github-env" ] || fail "old Xcode failure must not write DEVELOPER_DIR"

# Old iPhoneOS SDK fails closed without selection.
reset_mock_xcodes
make_mock_xcode "$TMP/xcode-apps" "Xcode_26.0" "26.0" "25.4"
default_xcode="$TMP/xcode-apps/Xcode_26.0.app/Contents/Developer"
if run_xcode_gate "$TMP/xcode-apps" "$default_xcode" "$TMP/xcode-old-sdk.out"; then
	fail "Xcode validation accepted an iPhoneOS SDK older than 26"
fi
need "$(cat "$TMP/xcode-old-sdk.out")" "iPhoneOS SDK 25.4 is older than 26" "old SDK rejection"
need "$(cat "$TMP/xcode-old-sdk.out")" "no qualifying stable Xcode >= 26" "old SDK no fallback"
[ ! -s "$TMP/xcode-github-env" ] || fail "old SDK failure must not write DEVELOPER_DIR"

# Beta and unavailable default Xcodes are refused.
reset_mock_xcodes
make_mock_xcode "$TMP/xcode-apps" "Xcode_26.0_beta" "26.0 beta 1" "26.0"
default_xcode="$TMP/xcode-apps/Xcode_26.0_beta.app/Contents/Developer"
if run_xcode_gate "$TMP/xcode-apps" "$default_xcode" "$TMP/xcode-beta.out"; then
	fail "Xcode validation accepted a beta Xcode"
fi
need "$(cat "$TMP/xcode-beta.out")" "beta Xcode is not allowed" "beta Xcode rejection"
[ ! -s "$TMP/xcode-github-env" ] || fail "beta Xcode failure must not write DEVELOPER_DIR"

reset_mock_xcodes
if run_xcode_gate "$TMP/xcode-apps" "$TMP/xcode-apps/Xcode_missing.app/Contents/Developer" "$TMP/xcode-missing.out"; then
	fail "Xcode validation accepted an unavailable Xcode"
fi
need "$(cat "$TMP/xcode-missing.out")" "developer directory is unavailable" "unavailable Xcode rejection"
[ ! -s "$TMP/xcode-github-env" ] || fail "unavailable Xcode failure must not write DEVELOPER_DIR"

# Beta alternatives are refused when the default is old.
reset_mock_xcodes
make_mock_xcode "$TMP/xcode-apps" "Xcode_16.4" "16.4" "18.4"
make_mock_xcode "$TMP/xcode-apps" "Xcode_27.0_beta" "27.0 beta 1" "27.0"
default_xcode="$TMP/xcode-apps/Xcode_16.4.app/Contents/Developer"
if run_xcode_gate "$TMP/xcode-apps" "$default_xcode" "$TMP/xcode-beta-alt.out"; then
	fail "Xcode validation selected a beta alternative"
fi
need "$(cat "$TMP/xcode-beta-alt.out")" "refusing unavailable or beta Xcode" "beta alternative rejection"
[ ! -s "$TMP/xcode-github-env" ] || fail "beta alternative failure must not write DEVELOPER_DIR"

# ---------------------------------------------------------------------------
# Extract and run the inline workflow source gate against fixture repos.
# ---------------------------------------------------------------------------
SOURCE_GATE_NAME="verify immutable stable main release source inline"
step_run "$SOURCE_GATE_NAME" >"$TMP/source-gate.sh" || fail "could not extract inline source gate"
[ -s "$TMP/source-gate.sh" ] || fail "inline source gate is empty"
if command -v actionlint >/dev/null 2>&1; then
	actionlint -no-color "$WORKFLOW" || fail "actionlint rejected ios-store workflow"
fi
command -v jq >/dev/null 2>&1 || fail "jq is required for the source gate tests"

cat >"$TMP/gate-bin/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'gh %s\n' "$*" >> "${MOCK_GH_LOG:?}"
if [ "${MOCK_GH_FAIL:-0}" = 1 ]; then
	printf 'RAW_GH_FAILURE_SENTINEL\n' >&2
	exit 7
fi
printf '%s\n' "${MOCK_RELEASE_JSON:?}"
EOF
chmod +x "$TMP/gate-bin/gh"

make_gate_repo() {
	local dir="$1" cargo_version="${2:-0.1.0}" app_version="${3:-0.1.0}" bundle_id="${4:-com.openbudget.app}" build_number="${5:-7}"
	rm -rf "$dir"
	mkdir -p "$dir/ios"
	git init -q "$dir"
	git -C "$dir" symbolic-ref HEAD refs/heads/main
	git -C "$dir" config user.name "OpenBudget Test"
	git -C "$dir" config user.email "test@openbudget.invalid"
	cat >"$dir/Cargo.toml" <<EOF
[package]
name = "openbudget_kit"
version = "$cargo_version"
edition = "2024"

[workspace.dependencies]
serde = { version = "9.9.9" }
EOF
	cat >"$dir/leptoskit.toml" <<EOF
[app]
name = "openbudget_kit"
version = "$app_version"

[native]
package_id = "$bundle_id"
EOF
	cat >"$dir/Cargo.lock" <<EOF
# This file is automatically @generated by Cargo.
version = 4

[[package]]
name = "openbudget_kit"
version = "$cargo_version"

[[package]]
name = "openbudget_kit_app"
version = "0.1.0"
EOF
	printf '{\n  "build": %s\n}\n' "$build_number" >"$dir/build.json"
	cp "$ROOT/ios/Info.plist" "$dir/ios/Info.plist"
	mkdir -p "$dir/scripts"
	cp "$ROOT/scripts/check-release-version.sh" "$dir/scripts/check-release-version.sh"
	git -C "$dir" add .
	git -C "$dir" commit -q -m "fixture"
	git -C "$dir" update-ref refs/remotes/origin/main HEAD
	git -C "$dir" rev-parse HEAD
}

run_gate() {
	local repo="$1" event="$2" sha="$3" dry_run="$4" release_json="${5:-}"
	: >"$TMP/gh.log"
	: >"$TMP/github.out"
	if [ -n "$release_json" ]; then
		(cd "$repo" && PATH="$TMP/gate-bin:$PATH" \
			EVENT_NAME="$event" EXPECTED_SHA="$sha" DRY_RUN="$dry_run" \
			GH_TOKEN=fixture-token GITHUB_REPOSITORY=openbudgetfun/openbudget \
			GITHUB_OUTPUT="$TMP/github.out" MOCK_GH_LOG="$TMP/gh.log" \
			MOCK_RELEASE_JSON="$release_json" \
			bash "$TMP/source-gate.sh") >"$TMP/gate.out" 2>&1
	else
		(cd "$repo" && PATH="$TMP/gate-bin:$PATH" \
			EVENT_NAME="$event" EXPECTED_SHA="$sha" DRY_RUN="$dry_run" \
			GH_TOKEN=fixture-token GITHUB_REPOSITORY=openbudgetfun/openbudget \
			GITHUB_OUTPUT="$TMP/github.out" MOCK_GH_LOG="$TMP/gh.log" \
			bash "$TMP/source-gate.sh") >"$TMP/gate.out" 2>&1
	fi
}

VALID_RELEASE_JSON='{"tag_name":"v0.1.0","draft":false,"prerelease":false,"published_at":"2026-01-01T00:00:00Z"}'

repo="$TMP/gate-release"
sha="$(make_gate_repo "$repo")"
git -C "$repo" tag -a v0.1.0 -m "release fixture" "$sha"
if ! run_gate "$repo" workflow_run "$sha" false "$VALID_RELEASE_JSON"; then
	cat "$TMP/gate.out" >&2
	fail "inline gate rejected automatic published stable release"
fi
file_has "$TMP/github.out" "sha=$sha" "gate SHA output"
file_has "$TMP/github.out" "version=0.1.0" "gate version output"
file_has "$TMP/github.out" "build_number=7" "gate checked-in build output"
file_has "$TMP/github.out" "app_name=openbudget_kit" "gate app name output"
file_has "$TMP/github.out" "bundle_id=com.openbudget.app" "gate bundle output"
file_has "$TMP/github.out" "is_release=true" "gate release output"
file_has "$TMP/gh.log" "repos/openbudgetfun/openbudget/releases/tags/v0.1.0" "published release lookup"

# Automatic non-release push skips cleanly without querying a release API.
printf 'notes\n' >"$repo/notes.txt"
git -C "$repo" add notes.txt
git -C "$repo" commit -q -m "docs after release"
git -C "$repo" update-ref refs/remotes/origin/main HEAD
nontag_sha="$(git -C "$repo" rev-parse HEAD)"
if ! run_gate "$repo" workflow_run "$nontag_sha" false "$VALID_RELEASE_JSON"; then
	cat "$TMP/gate.out" >&2
	fail "inline gate failed on non-release automatic push"
fi
file_has "$TMP/github.out" "is_release=false" "non-release automatic output"
need "$(cat "$TMP/gate.out")" "skipping automatic iOS build" "non-release skip notice"
[ ! -s "$TMP/gh.log" ] || fail "non-release automatic push must not query GitHub releases"

# Manual dry run on current main works without a tag/release.
if ! run_gate "$repo" workflow_dispatch "$nontag_sha" true; then
	cat "$TMP/gate.out" >&2
	fail "inline gate rejected manual dry run on main HEAD"
fi
file_has "$TMP/github.out" "is_release=false" "manual dry-run non-release output"
file_has "$TMP/github.out" "version=0.1.0" "manual dry-run version output"
[ ! -s "$TMP/gh.log" ] || fail "manual dry run on non-release must not query releases"

# Manual signed on non-release main HEAD fails.
if run_gate "$repo" workflow_dispatch "$nontag_sha" false; then
	fail "inline gate accepted manual signed build on non-release main HEAD"
fi
need "$(cat "$TMP/gate.out")" "requires main HEAD to be the published stable release" "manual signed rejection"

# Manual dry run on a tagged commit does not query the release API.
release_repo="$TMP/gate-release-manual"
tagged_sha="$(make_gate_repo "$release_repo")"
git -C "$release_repo" tag -a v0.1.0 -m "release fixture" "$tagged_sha"
if ! run_gate "$release_repo" workflow_dispatch "$tagged_sha" true; then
	cat "$TMP/gate.out" >&2
	fail "inline gate rejected manual dry run on tagged commit"
fi
file_has "$TMP/github.out" "is_release=false" "manual dry-run tagged output"
[ ! -s "$TMP/gh.log" ] || fail "manual dry run must not query GitHub releases"

# Manual signed on published release succeeds.
if ! run_gate "$release_repo" workflow_dispatch "$tagged_sha" false "$VALID_RELEASE_JSON"; then
	cat "$TMP/gate.out" >&2
	fail "inline gate rejected manual signed build on release commit"
fi
file_has "$TMP/github.out" "is_release=true" "manual signed release output"
file_has "$TMP/gh.log" "releases/tags/v0.1.0" "manual release lookup"

# Wrong SHA, dirty tree, missing origin/main, and non-main ancestry fail.
if run_gate "$release_repo" workflow_run "0000000000000000000000000000000000000000" false "$VALID_RELEASE_JSON"; then
	fail "inline gate accepted wrong SHA"
fi
need "$(cat "$TMP/gate.out")" "does not match expected" "wrong SHA rejection"
printf '\n# dirty\n' >>"$release_repo/leptoskit.toml"
if run_gate "$release_repo" workflow_run "$tagged_sha" false "$VALID_RELEASE_JSON"; then
	fail "inline gate accepted tracked modification"
fi
need "$(cat "$TMP/gate.out")" "tracked modifications" "dirty tree rejection"
git -C "$release_repo" checkout -- leptoskit.toml
git -C "$release_repo" update-ref -d refs/remotes/origin/main
if run_gate "$release_repo" workflow_run "$tagged_sha" false "$VALID_RELEASE_JSON"; then
	fail "inline gate accepted missing origin/main"
fi
need "$(cat "$TMP/gate.out")" "origin/main is missing" "missing origin/main rejection"
git -C "$release_repo" update-ref refs/remotes/origin/main "$tagged_sha"

nonmain="$TMP/gate-nonmain"
make_gate_repo "$nonmain" >/dev/null
git -C "$nonmain" checkout -q -b feature
printf 'feature\n' >"$nonmain/feature.txt"
git -C "$nonmain" add feature.txt
git -C "$nonmain" commit -q -m "feature"
nonmain_sha="$(git -C "$nonmain" rev-parse HEAD)"
if run_gate "$nonmain" workflow_dispatch "$nonmain_sha" true; then
	fail "inline gate accepted commit outside origin/main"
fi
need "$(cat "$TMP/gate.out")" "not on origin/main" "non-main ancestry rejection"

# Version mismatch, prerelease, and wrong bundle ID fail.
mismatch="$TMP/gate-mismatch"
mismatch_sha="$(make_gate_repo "$mismatch" 0.1.0 0.2.0)"
git -C "$mismatch" tag v0.1.0 "$mismatch_sha"
if run_gate "$mismatch" workflow_run "$mismatch_sha" false "$VALID_RELEASE_JSON"; then
	fail "inline gate accepted mismatched Cargo.toml and leptoskit.toml versions"
fi
need "$(cat "$TMP/gate.out")" "does not match root Cargo.toml [package].version" "version match rejection"

prerelease="$TMP/gate-prerelease"
beta_sha="$(make_gate_repo "$prerelease" 0.1.0 0.1.0-beta.1)"
if run_gate "$prerelease" workflow_dispatch "$beta_sha" true; then
	fail "inline gate accepted prerelease app.version"
fi
need "$(cat "$TMP/gate.out")" "stable X.Y.Z" "prerelease rejection"

wrongbundle="$TMP/gate-wrongbundle"
wrongbundle_sha="$(make_gate_repo "$wrongbundle" 0.1.0 0.1.0 com.example.wrong)"
if run_gate "$wrongbundle" workflow_dispatch "$wrongbundle_sha" true; then
	fail "inline gate accepted wrong bundle ID"
fi
need "$(cat "$TMP/gate.out")" "must be com.openbudget.app" "bundle ID rejection"

# Published stable release API checks.
for spec in \
	"draft|{\"tag_name\":\"v0.1.0\",\"draft\":true,\"prerelease\":false,\"published_at\":\"2026-01-01T00:00:00Z\"}" \
	"prerelease|{\"tag_name\":\"v0.1.0\",\"draft\":false,\"prerelease\":true,\"published_at\":\"2026-01-01T00:00:00Z\"}" \
	"wrong-tag|{\"tag_name\":\"v9.9.9\",\"draft\":false,\"prerelease\":false,\"published_at\":\"2026-01-01T00:00:00Z\"}" \
	"unpublished|{\"tag_name\":\"v0.1.0\",\"draft\":false,\"prerelease\":false,\"published_at\":null}"; do
	label="${spec%%|*}"
	json="${spec#*|}"
	if run_gate "$release_repo" workflow_run "$tagged_sha" false "$json"; then
		fail "inline gate accepted $label GitHub release"
	fi
	need "$(cat "$TMP/gate.out")" "published, stable and match the release tag" "$label release rejection"
done

# Cargo.lock and build.json agreement fail before any release API call.
lock_repo="$TMP/gate-lock-mismatch"
make_gate_repo "$lock_repo" >/dev/null
replace_lock_root_version "$lock_repo/Cargo.lock" 9.9.9
git -C "$lock_repo" add Cargo.lock
git -C "$lock_repo" commit -q -m "lock mismatch"
git -C "$lock_repo" update-ref refs/remotes/origin/main HEAD
lock_sha="$(git -C "$lock_repo" rev-parse HEAD)"
git -C "$lock_repo" tag -a v0.1.0 -m "release fixture" "$lock_sha"
if run_gate "$lock_repo" workflow_run "$lock_sha" false "$VALID_RELEASE_JSON"; then
	fail "inline gate accepted mismatched Cargo.lock root version"
fi
need "$(cat "$TMP/gate.out")" "Cargo.lock openbudget_kit version 9.9.9" "lockfile version rejection"
[ ! -s "$TMP/gh.log" ] || fail "gate queried release API before Cargo.lock mismatch rejection"

missing_build="$TMP/gate-missing-build"
make_gate_repo "$missing_build" >/dev/null
git -C "$missing_build" rm -q build.json
git -C "$missing_build" commit -q -m "missing build"
git -C "$missing_build" update-ref refs/remotes/origin/main HEAD
missing_build_sha="$(git -C "$missing_build" rev-parse HEAD)"
git -C "$missing_build" tag -a v0.1.0 -m "release fixture" "$missing_build_sha"
if run_gate "$missing_build" workflow_run "$missing_build_sha" false "$VALID_RELEASE_JSON"; then
	fail "inline gate accepted missing build.json"
fi
need "$(cat "$TMP/gate.out")" "build.json is missing" "missing build.json rejection"
[ ! -s "$TMP/gh.log" ] || fail "gate queried release API before missing build.json rejection"

for bad_build in '{"build":0}' '{"build":-1}' '{"build":"7"}' '{"build":7.5}' \
	'{"build":7,"other":1}' '{}' '{"build":7 2}' '{"build":2100000001}' \
	'{"build":7.0}' '{"build":07}' '{"build":7}{"build":7}'; do
	bad_build_repo="$TMP/gate-bad-build"
	make_gate_repo "$bad_build_repo" >/dev/null
	printf '%s\n' "$bad_build" >"$bad_build_repo/build.json"
	git -C "$bad_build_repo" add build.json
	git -C "$bad_build_repo" commit -q -m "bad build"
	git -C "$bad_build_repo" update-ref refs/remotes/origin/main HEAD
	bad_build_sha="$(git -C "$bad_build_repo" rev-parse HEAD)"
	git -C "$bad_build_repo" tag -a v0.1.0 -m "release fixture" "$bad_build_sha"
	if run_gate "$bad_build_repo" workflow_run "$bad_build_sha" false "$VALID_RELEASE_JSON"; then
		fail "inline gate accepted invalid build.json $bad_build"
	fi
	need "$(cat "$TMP/gate.out")" "build.json must contain a single positive integer build field" "invalid build.json rejection $bad_build"
	[ ! -s "$TMP/gh.log" ] || fail "gate queried release API before invalid build.json rejection $bad_build"
done

# ---------------------------------------------------------------------------
# Installer tests with local mocks: pinned archives, checksum verification.
# ---------------------------------------------------------------------------
op_arm64_sha256="daa3d58fd20852a40607c1f0f7b4e1cc982c266e0894568d7ac3fdc8e70b9a3e"
op_amd64_sha256="6ca833956fc1a7f87e957f94285557205f97e0cd741bc0bd8e3cc9e60f24ea7e"
cat >"$TMP/install-bin/uname" <<'EOF'
#!/usr/bin/env bash
if [ "${1:-}" = "-m" ]; then printf '%s\n' "${MOCK_UNAME_M:-arm64}"; else /usr/bin/uname "$@"; fi
EOF
cat >"$TMP/install-bin/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
out=""
url=""
while [ "$#" -gt 0 ]; do
	case "$1" in
	--fail | --silent | --show-error | --location | --tlsv1.2) shift ;;
	--retry | --proto) shift 2 ;;
	--output) out="$2"; shift 2 ;;
	*) url="$1"; shift ;;
	esac
done
printf '%s\n' "$url" >>"${MOCK_INSTALL_LOG:?}"
case "$url" in
*.sha256)
	archive_url="${url%.sha256}.tar.gz"
	if [[ "$archive_url" == *leptoskit* ]]; then
		content="${MOCK_LK_ARCHIVE_CONTENT:-lk-archive-fixture}"
	else
		content="${MOCK_MONOSECRET_ARCHIVE_CONTENT:-monosecret-archive-fixture}"
	fi
	if [ "${MOCK_BAD_CHECKSUM:-0}" = 1 ]; then content="${content}-tampered"; fi
	if [ -n "${REAL_SHA256SUM:-}" ] && [ -x "$REAL_SHA256SUM" ]; then
		hash="$(printf '%s' "$content" | "$REAL_SHA256SUM" | awk '{ print $1 }')"
	elif [ -n "${REAL_SHASUM:-}" ] && [ -x "$REAL_SHASUM" ]; then
		hash="$(printf '%s' "$content" | "$REAL_SHASUM" -a 256 | awk '{ print $1 }')"
	else
		exit 90
	fi
	printf '%s  %s\n' "$hash" "$(basename "$archive_url")" >"$out"
	;;
*op_darwin_*.zip)
	printf '%s' "${MOCK_OP_ARCHIVE_CONTENT:-op-cli-archive-fixture}" >"$out"
	;;
*)
	if [[ "$url" == *leptoskit* ]]; then
		printf '%s' "${MOCK_LK_ARCHIVE_CONTENT:-lk-archive-fixture}" >"$out"
	else
		printf '%s' "${MOCK_MONOSECRET_ARCHIVE_CONTENT:-monosecret-archive-fixture}" >"$out"
	fi
	;;
esac
EOF
cat >"$TMP/install-bin/tar" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
mode=""
archive=""
dir=""
member=""
while [ "$#" -gt 0 ]; do
	case "$1" in
	-tzf) mode=list; shift; archive="${1:-}"; shift ;;
	-xzf) mode=extract; shift; archive="${1:-}"; shift ;;
	-C) dir="$2"; shift 2 ;;
	*) member="$1"; shift ;;
	esac
done
if [ "$mode" = list ]; then
	if [[ "$archive" == *lk.tar.gz ]]; then printf '%s\n' lk; else printf '%s\n' monosecret; fi
	exit 0
fi
if [ "$mode" != extract ]; then exit 2; fi
case "$member" in
lk)
	printf '#!/usr/bin/env bash\nprintf "leptoskit %s\\n"\n' "${MOCK_LK_BINARY_VERSION:-0.5.2}" >"$dir/$member"
	;;
monosecret)
	printf '#!/usr/bin/env bash\nprintf "monosecret %s\\n"\n' "${MOCK_MONOSECRET_BINARY_VERSION:-0.5.4}" >"$dir/$member"
	;;
*) exit 3 ;;
esac
EOF
cat >"$TMP/install-bin/sha256sum" <<EOF
#!/usr/bin/env bash
set -euo pipefail
if [ "\$#" -eq 1 ] && [ -f "\$1" ] && [ "\$(cat "\$1")" = "op-cli-archive-fixture" ]; then
	if [ "\${MOCK_BAD_OP_CHECKSUM:-0}" = 1 ]; then
		printf '%064d  %s\n' 0 "\$1"
	else
		case "\${MOCK_UNAME_M:-arm64}" in
		x86_64 | amd64) printf '%s  %s\n' "$op_amd64_sha256" "\$1" ;;
		*) printf '%s  %s\n' "$op_arm64_sha256" "\$1" ;;
		esac
	fi
	exit 0
fi
if [ -n "\${REAL_SHA256SUM:-}" ]; then exec "\$REAL_SHA256SUM" "\$@"; fi
if [ -n "\${REAL_SHASUM:-}" ]; then exec "\$REAL_SHASUM" -a 256 "\$@"; fi
exit 90
EOF
cat >"$TMP/install-bin/unzip" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
mode="${1:-}"
shift || true
case "$mode" in
-Z1)
	archive="${1:?}"
	[ -f "$archive" ] || exit 1
	if [ "${MOCK_OP_BAD_MEMBERS:-0}" = 1 ]; then
		printf 'op\n'
	else
		printf 'op\nop.sig\n'
	fi
	;;
-q)
	dir=""
	member=""
	archive=""
	while [ "$#" -gt 0 ]; do
		case "$1" in
		-o) shift ;;
		-d) dir="$2"; shift 2 ;;
		op | op.sig) member="$1"; shift ;;
		*) archive="$1"; shift ;;
		esac
	done
	[ -n "$archive" ] && [ -n "$dir" ] || exit 2
	[ "$member" = "op" ] || exit 3
	mkdir -p "$dir"
	version="${MOCK_OP_BINARY_VERSION:-2.43.0}"
	{
		printf '#!/usr/bin/env bash\n'
		printf 'printf "%%s\\n" "%s"\n' "$version"
	} >"$dir/$member"
	;;
*) exit 2 ;;
esac
EOF
cat >"$TMP/install-bin/wasm-opt" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "${MOCK_WASM_OPT_VERSION:-wasm-opt version 132 (version_132)}"
EOF
chmod +x "$TMP/install-bin/uname" "$TMP/install-bin/curl" "$TMP/install-bin/tar" \
	"$TMP/install-bin/sha256sum" "$TMP/install-bin/unzip" "$TMP/install-bin/wasm-opt"

run_installer() {
	local label="$1" output="$2"
	shift 2
	: >"$TMP/install.log"
	: >"$TMP/github-path"
	if ! (cd "$TMP" && PATH="$TMP/install-bin:$PATH" \
		GITHUB_PATH="$TMP/github-path" RUNNER_TEMP="$TMP/install-runner" \
		MOCK_INSTALL_LOG="$TMP/install.log" \
		MOCK_UNAME_M="${MOCK_UNAME_M:-arm64}" \
		MOCK_BAD_OP_CHECKSUM="${MOCK_BAD_OP_CHECKSUM:-0}" \
		MOCK_OP_BINARY_VERSION="${MOCK_OP_BINARY_VERSION:-2.43.0}" \
		MOCK_OP_BAD_MEMBERS="${MOCK_OP_BAD_MEMBERS:-0}" \
		REAL_SHA256SUM="$REAL_SHA256SUM" REAL_SHASUM="$REAL_SHASUM" \
		bash "$INSTALLER" "$@") >"$output" 2>&1; then
		cat "$output" >&2
		fail "installer failed for $label"
	fi
}

run_installer "dry-run tools" "$TMP/install-dry.out"
need "$(cat "$TMP/install-dry.out")" "leptoskit 0.5.2" "installer lk version"
forbid "$(cat "$TMP/install-dry.out")" "monosecret" "dry-run installer output"
forbid "$(cat "$TMP/install-dry.out")" "1Password CLI" "dry-run installer op output"
file_has "$TMP/install.log" "leptoskit-aarch64-apple-darwin-v0.5.2.tar.gz" "pinned lk download"
file_has "$TMP/install.log" "leptoskit-aarch64-apple-darwin-v0.5.2.sha256" "pinned lk checksum download"
file_lacks "$TMP/install.log" "cache.agilebits.com" "dry-run tools must not fetch 1Password CLI"
[ "$(wc -l <"$TMP/install.log")" -eq 2 ] || fail "dry-run tools must fetch one archive and its checksum"
dry_bin="$(tail -n 1 "$TMP/github-path")"
[ -x "$dry_bin/lk" ] || fail "installer did not publish lk"
[ ! -e "$dry_bin/monosecret" ] || fail "dry-run installer must not install monosecret"
[ ! -e "$dry_bin/op" ] || fail "dry-run installer must not install 1Password CLI"

run_installer "signing tools" "$TMP/install-sign.out" --with-monosecret
out="$(cat "$TMP/install-sign.out")"
need "$out" "leptoskit 0.5.2" "signed installer lk version"
need "$out" "monosecret 0.5.4" "signed installer monosecret version"
need "$out" "1Password CLI 2.43.0" "signed installer 1Password CLI version"
need "$out" "wasm-opt version 132" "installer binaryen version"
file_has "$TMP/install.log" "leptoskit-aarch64-apple-darwin-v0.5.2.sha256" "signed lk checksum download"
file_has "$TMP/install.log" "monosecret-aarch64-apple-darwin-v0.5.4.tar.gz" "pinned monosecret download"
file_has "$TMP/install.log" "monosecret-aarch64-apple-darwin-v0.5.4.sha256" "pinned monosecret checksum download"
file_has "$TMP/install.log" "https://cache.agilebits.com/dist/1P/op2/pkg/v2.43.0/op_darwin_arm64_v2.43.0.zip" "pinned 1Password CLI download"
[ "$(wc -l <"$TMP/install.log")" -eq 5 ] || fail "signing tools must fetch two archives, their checksums and 1Password CLI"
sign_bin="$(tail -n 1 "$TMP/github-path")"
[ -x "$sign_bin/lk" ] || fail "signing installer did not publish lk"
[ -x "$sign_bin/monosecret" ] || fail "signing installer did not publish monosecret"
[ -x "$sign_bin/op" ] || fail "signing installer did not publish 1Password CLI"
[ "$("$sign_bin/op" --version)" = "2.43.0" ] || fail "signing installer published wrong 1Password CLI version"

MOCK_UNAME_M=x86_64 run_installer "x86_64 signing tools" "$TMP/install-sign-x64.out" --with-monosecret
out="$(cat "$TMP/install-sign-x64.out")"
need "$out" "1Password CLI 2.43.0" "x86_64 installer 1Password CLI version"
file_has "$TMP/install.log" "https://cache.agilebits.com/dist/1P/op2/pkg/v2.43.0/op_darwin_amd64_v2.43.0.zip" "pinned x86_64 1Password CLI download"

if (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/github-path-bad" RUNNER_TEMP="$TMP/install-runner" \
	MOCK_INSTALL_LOG="$TMP/install-bad.log" MOCK_BAD_CHECKSUM=1 \
	REAL_SHA256SUM="$REAL_SHA256SUM" REAL_SHASUM="$REAL_SHASUM" \
	bash "$INSTALLER") >"$TMP/install-bad.out" 2>&1; then
	fail "installer accepted a mismatched checksum"
fi
need "$(cat "$TMP/install-bad.out")" "SHA-256 verification failed" "installer checksum failure"
[ ! -s "$TMP/github-path-bad" ] || fail "installer published path after checksum failure"

if (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/github-path-version" RUNNER_TEMP="$TMP/install-runner" \
	MOCK_INSTALL_LOG="$TMP/install-version.log" MOCK_LK_BINARY_VERSION=0.5.0 \
	REAL_SHA256SUM="$REAL_SHA256SUM" REAL_SHASUM="$REAL_SHASUM" \
	bash "$INSTALLER") >"$TMP/install-version.out" 2>&1; then
	fail "installer accepted wrong lk version"
fi
need "$(cat "$TMP/install-version.out")" "unexpected lk version" "installer version check"
[ ! -s "$TMP/github-path-version" ] || fail "installer published path after version mismatch"

if (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/github-path-old" RUNNER_TEMP="$TMP/install-runner" \
	MOCK_INSTALL_LOG="$TMP/install-old.log" MOCK_WASM_OPT_VERSION="wasm-opt version 109" \
	REAL_SHA256SUM="$REAL_SHA256SUM" REAL_SHASUM="$REAL_SHASUM" \
	bash "$INSTALLER") >"$TMP/install-old.out" 2>&1; then
	fail "installer accepted old binaryen"
fi
need "$(cat "$TMP/install-old.out")" "older than required binaryen 110" "binaryen minimum check"

if (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/github-path-op-bad" RUNNER_TEMP="$TMP/install-runner" \
	MOCK_INSTALL_LOG="$TMP/install-op-bad.log" MOCK_BAD_OP_CHECKSUM=1 MOCK_UNAME_M=arm64 \
	REAL_SHA256SUM="$REAL_SHA256SUM" REAL_SHASUM="$REAL_SHASUM" \
	bash "$INSTALLER" --with-monosecret) >"$TMP/install-op-bad.out" 2>&1; then
	fail "installer accepted a mismatched 1Password CLI checksum"
fi
need "$(cat "$TMP/install-op-bad.out")" "SHA-256 verification failed for pinned 1Password CLI release" "1Password CLI checksum failure"
[ ! -s "$TMP/github-path-op-bad" ] || fail "installer published path after 1Password CLI checksum failure"

if (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/github-path-op-version" RUNNER_TEMP="$TMP/install-runner" \
	MOCK_INSTALL_LOG="$TMP/install-op-version.log" MOCK_OP_BINARY_VERSION=2.43.1 MOCK_UNAME_M=arm64 \
	REAL_SHA256SUM="$REAL_SHA256SUM" REAL_SHASUM="$REAL_SHASUM" \
	bash "$INSTALLER" --with-monosecret) >"$TMP/install-op-version.out" 2>&1; then
	fail "installer accepted wrong 1Password CLI version"
fi
need "$(cat "$TMP/install-op-version.out")" "unexpected 1Password CLI version" "1Password CLI version check"
[ ! -s "$TMP/github-path-op-version" ] || fail "installer published path after 1Password CLI version mismatch"

if (cd "$TMP" && PATH="$TMP/install-bin:$PATH" GITHUB_PATH="$TMP/github-path-op-members" RUNNER_TEMP="$TMP/install-runner" \
	MOCK_INSTALL_LOG="$TMP/install-op-members.log" MOCK_OP_BAD_MEMBERS=1 MOCK_UNAME_M=arm64 \
	REAL_SHA256SUM="$REAL_SHA256SUM" REAL_SHASUM="$REAL_SHASUM" \
	bash "$INSTALLER" --with-monosecret) >"$TMP/install-op-members.out" 2>&1; then
	fail "installer accepted unexpected 1Password CLI archive members"
fi
need "$(cat "$TMP/install-op-members.out")" "1Password CLI release archive has unexpected members" "1Password CLI archive member check"
[ ! -s "$TMP/github-path-op-members" ] || fail "installer published path after 1Password CLI member mismatch"

# ---------------------------------------------------------------------------
# The public explanation of a failed signed build. Every value is made up.
# ---------------------------------------------------------------------------
DIAGNOSTICS="$TOOLS/build-diagnostics.awk"
leak_team=ZQ7XK29PLM
leak_hash=9f8e7d6c5b4a39281706f5e4d3c2b1a098765432
leak_uuid=0a1b2c3d-4e5f-6071-8293-a4b5c6d7e8f9
leak_person="Marguerite Oyelaran-Blythe"
leak_identity="Apple Distribution: $leak_person ($leak_team)"
leak_profile="Wrenfield Release Profile"
leak_email=marguerite.oyelaran@wrenfield.example
leak_home=/Users/moyelaran
leak_temp=/private/var/folders/q7/zk93hd/T/openbudget-ios.Ab12Cd34
leak_keychain="$(printf '5dc7%.0s' {1..12})"
leak_unknown=hunter2-correct-horse
# Whole values and the parts that would still identify someone.
leaks=("$leak_team" "$leak_hash" "$leak_uuid" "$leak_person" "$leak_profile" "$leak_email" "$leak_home"
	"$leak_temp" "$leak_keychain" "$leak_unknown" Marguerite Oyelaran Blythe Wrenfield moyelaran
	9f8e7d6c 98765432 0a1b2c3d 4e5f 6071 8293 a4b5c6d7e8f9 zk93hd Ab12Cd34 5dc75dc7 hunter2 horse)
printf '%s\n' App.swift openbudget_kit_app serde >"$TMP/public-names.txt"

# Known values are passed only when asked, so the allow-list is tested alone too.
explain_log() {
	local known=""
	if [ "$1" = known ]; then
		known="$(printf '%s\n' "$leak_team" "$leak_hash" "$leak_identity" "$leak_uuid" "$leak_profile" "$leak_keychain" "$leak_temp" "$leak_home")"
	fi
	LC_ALL=C DIAGNOSTIC_SECRETS="$known" DIAGNOSTIC_SIGNER="${known:+$leak_identity}" \
		"${@:3}" -f "$DIAGNOSTICS" "$TMP/public-names.txt" "$2"
}
forbid_leaks() {
	local value
	for value in "${leaks[@]}"; do
		if grep -Fiq -- "$value" "$1"; then
			fail "$2 printed the made-up value [$value]"
		fi
	done
}

awks=(awk)
for candidate in /usr/bin/awk mawk original-awk; do
	if command -v "$candidate" >/dev/null 2>&1; then awks+=("$candidate"); fi
done

# A log in the order a failed archive prints it, with values in awkward places.
# The curly quotes are Xcode's own.
esc=$'\033'
# shellcheck disable=SC1111
cat >"$TMP/leaky.log" <<LOG
   Compiling openbudget_kit_app v1.4.0 ($leak_home/work/openbudget)
CodeSign $leak_temp/App.app (in target 'App' from project 'Host')
    Signing Identity:     "$leak_identity"
    /usr/bin/codesign --force --sign $leak_hash --keychain $leak_keychain
$leak_home/openbudget/.leptoskit/ios/Host.xcodeproj: error: RevenueCat_RevenueCat does not support provisioning profiles, but provisioning profile $leak_profile has been manually specified. Set the provisioning profile value to "Automatic" in the build settings editor. (in target 'RevenueCat_RevenueCat' from project 'RevenueCat')
error: No profile for team '$leak_team' matching '$leak_profile' found: Xcode couldn’t find any provisioning profiles matching '$leak_team/$leak_profile'.
error: Provisioning profile “${leak_profile}” doesn’t include signing certificate “${leak_identity}”.
error: Signing certificate $leak_identity is not valid for code signing.
${esc}[1m${esc}[91merror${esc}[0m${esc}[1m: could not compile \`openbudget_kit_app\` (lib) due to 2 previous errors${esc}[0m
error[E0432]: unresolved import \`$leak_unknown\`
$leak_home/openbudget/ios/App.swift:12:34: error: cannot find '$leak_unknown' in scope
$leak_home/$leak_person/$leak_unknown.swift:7:1: error: invalid redeclaration of '$leak_unknown'
App.app: errSecInternalComponent $leak_hash
2026-12-30 19:44:46.123 xcodebuild[4242:99] Error Domain=IDEFoundationErrorDomain Code=1 "exportArchive No Accounts for $leak_email" UserInfo={path=$leak_temp, team=$leak_team}
warning: $leak_unknown
** ARCHIVE FAILED **
error: xcodebuild archive failed: exit status: 65
LOG
cat >"$TMP/leaky.expected" <<'LOG'
  Host.xcodeproj: error: RevenueCat_RevenueCat does not support provisioning profiles, but provisioning profile [masked] has been manually specified. Set the provisioning profile value to "Automatic" in the build settings editor. (in target 'RevenueCat_RevenueCat' from project 'RevenueCat')
  error: No profile for team '[masked]' matching '[masked]' found: Xcode couldn't find any provisioning profiles matching '[masked]'.
  error: Provisioning profile "[masked]" doesn't include signing certificate [masked]
  error: Signing certificate [masked]
  error: could not compile `openbudget_kit_app` (lib) due to [masked] previous errors
  error[E0432]: unresolved import `[masked]`
  App.swift:12:34: error: cannot find '[masked]' in scope
  [masked]:7:1: error: invalid redeclaration of '[masked]'
  errSecInternalComponent
  Error Domain=IDEFoundationErrorDomain Code=1 "[masked]"
  ** ARCHIVE FAILED **
  The archive step failed: xcodebuild archive failed: exit status: 65
LOG
for candidate in "${awks[@]}"; do
	explain_log known "$TMP/leaky.log" "$candidate" >"$TMP/leaky.out" || fail "$candidate could not read the build log"
	diff -u "$TMP/leaky.expected" "$TMP/leaky.out" >&2 || fail "$candidate explained the build differently"
	forbid_leaks "$TMP/leaky.out" "$candidate"
done

# Every value in every position of every recognised form, without telling the
# script what the values are. Only the fixed words may come out.
for value in "$leak_team" "$leak_hash" "$leak_uuid" "$leak_identity" "$leak_email" "$leak_home/x y" \
	"$leak_temp" "$leak_keychain" "$leak_unknown" "Marguerite" "$leak_team.com.openbudget.app" "O'Blythe" "98765432"; do
	for form in "$value" "'$value'" "\"$value\"" "\`$value\`" "($value)" "'$value" "$value'" "\"$value" "[$value]" \
		"=$value" ":$value" "$value," "team=$value;" "Code=$value" "status: $value" "code $value" "'App' $value 'App'" \
		"\"App \"$value\" App\"" "App$value" "${value}App" "${esc}[31m$value${esc}[0m" "${value:0:4}${esc}[0m${value:4}" \
		"::warning::$value" "##[error]$value" $'\t'"$value" $'\r'"$value" $'\001'"$value" "UserInfo={a=$value}"; do
		printf '%s\n' "error: $form" "error: profile $form not found" "$form: error: profile not found" \
			"$form:12:3: error: not found" "/a/$form: error: not found" "error[E0001]: $form" "error[$form]: import" \
			"Error Domain=IDEFoundationErrorDomain Code=1 $form" "Error Domain=$form Code=1" "$form" "note: $form" \
			"xcodebuild archive failed: exit status: $form" "** ARCHIVE FAILED ** $form" "errSecInternalComponent $form" \
			"ld: error: $form" "  caused by: $form" "Command CodeSign failed with a nonzero exit code $form"
	done
done >"$TMP/fuzz.log"
# Lift the cap for this one check, so a leak cannot hide past it.
sed 's/LIMIT = 40/LIMIT = 100000/' "$DIAGNOSTICS" >"$TMP/uncapped.awk"
grep -Fq 'LIMIT = 100000' "$TMP/uncapped.awk" || fail "the uncapped copy still has its cap"
for candidate in "${awks[@]}"; do
	DIAGNOSTICS="$TMP/uncapped.awk" explain_log unknown "$TMP/fuzz.log" "$candidate" >"$TMP/fuzz.out" ||
		fail "$candidate could not read the awkward log"
	[ "$(wc -l <"$TMP/fuzz.out")" -gt 50 ] || fail "$candidate recognised too little of the awkward log"
	forbid_leaks "$TMP/fuzz.out" "$candidate on the awkward log"
	if LC_ALL=C grep -n '[^ -~]' "$TMP/fuzz.out" || grep -En '^ *::|##\[' "$TMP/fuzz.out"; then
		fail "$candidate printed a control character or a workflow command"
	fi
done

# A signer or profile made only of listed words is still masked when it is known.
printf '%s\n' "error: Team Found Valid does not support provisioning profiles" \
	"error: profile Store Profile has expired" >"$TMP/common-words.log"
LC_ALL=C DIAGNOSTIC_SIGNER="Apple Distribution: Team Found Valid (ABCDE12345)" DIAGNOSTIC_SECRETS="Store Profile" \
	awk -f "$DIAGNOSTICS" "$TMP/public-names.txt" "$TMP/common-words.log" >"$TMP/common-words.out"
printf '%s\n' "  error: [masked] does not support provisioning profiles" "  error: profile [masked] has expired" |
	diff -u - "$TMP/common-words.out" >&2 || fail "known values made of listed words must be masked"

# The report is short, does not repeat itself and says when it knows nothing.
for number in $(seq 1 60); do printf 'error[E%04d]: %s\n' "$number" "$leak_unknown"; done >"$TMP/long.log"
explain_log unknown "$TMP/long.log" awk >"$TMP/long.out"
[ "$(grep -c '^  error' "$TMP/long.out")" = 40 ] || fail "the report must stop at 40 lines"
file_has "$TMP/long.out" "and 20 more" "report cap"
printf '%s\n' "$leak_identity" >"$TMP/unknown.log"
explain_log unknown "$TMP/unknown.log" awk >"$TMP/unknown.out"
[ "$(cat "$TMP/unknown.out")" = "  No line was in a form this script recognises." ] ||
	fail "an unrecognised log must print nothing from it"

# ---------------------------------------------------------------------------
# release.sh mocks and tests.
# ---------------------------------------------------------------------------
cat >"$TMP/release-bin/base64" <<EOF
#!/usr/bin/env bash
set -euo pipefail
if "$REAL_BASE64" -D </dev/null >/dev/null 2>&1; then
	exec "$REAL_BASE64" "\$@"
fi
args=()
for arg in "\$@"; do
	if [ "\$arg" = "-D" ]; then args+=("-d"); else args+=("\$arg"); fi
done
exec "$REAL_BASE64" "\${args[@]}"
EOF
cat >"$TMP/release-bin/openssl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = rand ] && [ "${2:-}" = -hex ] && [ "${3:-}" = 24 ]; then
	printf '0123456789abcdef0123456789abcdef0123456789abcdef\n'
	exit 0
fi
printf 'unsupported mock openssl call\n' >&2
exit 2
EOF
cat >"$TMP/release-bin/lk" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ $1 == release || $1 == publish ]]; then
	[[ -z ${OP_SERVICE_ACCOUNT_TOKEN:-}${IOS_DISTRIBUTION_CERTIFICATE_P12:-}${IOS_PROVISIONING_PROFILE:-} ]] || exit 90
	printf '%s\n' "$*" >>"$REVIEW_LOG"
	if [[ $1 == release ]]; then
		[[ -z ${LEPTOSKIT_PUBLISH_APPLE_KEY:-} && $2 == plan && $3 == --input ]] || exit 91
		[[ $# == 8 && $5 == --request-sha256 && $6 == "$STORE_PLAN_SHA256" && $7 == --merged-commit && $8 == "$EXPECTED_SHA" ]]
		jq --arg sha "$8" --arg route "${MOCK_ROUTE:-store}" '.candidate.commit=$sha | . + {route:$route,release_id:"fixture",reasons:[]}' "$4"
		exit
	fi
	if [[ ${!#} == --preflight ]]; then
		[[ -z ${LEPTOSKIT_PUBLISH_APPLE_KEY:-} && ${MOCK_PREFLIGHT_FAIL:-0} == 0 ]]
		exit
	fi
	[[ $LEPTOSKIT_PUBLISH_APPLE_KEY == PRIVATE_FIXTURE && $LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID == issuer &&
		$LEPTOSKIT_PUBLISH_APPLE_KEY_ID == key && -d $SLOT/attempted ]] || exit 92
	echo "RAW_APPLE_SENTINEL $LEPTOSKIT_PUBLISH_APPLE_KEY" >&2
	[[ ${MOCK_UPLOAD_FAIL:-0} == 0 ]]
	exit
fi
{
	printf 'BEGIN lk\n'
	for arg in "$@"; do printf 'ARG %s\n' "$arg"; done
	for name in LEPTOSKIT_IOS_SIGNING_STYLE LEPTOSKIT_IOS_TEAM_ID LEPTOSKIT_IOS_CODE_SIGN_IDENTITY LEPTOSKIT_IOS_PROVISIONING_PROFILE; do
		printf 'ENV %s=%s\n' "$name" "${!name-}"
	done
	for name in IOS_TEAM_ID IOS_DISTRIBUTION_CERTIFICATE_P12 IOS_DISTRIBUTION_CERTIFICATE_PASSWORD IOS_PROVISIONING_PROFILE OP_SERVICE_ACCOUNT_TOKEN; do
		printf 'CHILD %s=%s\n' "$name" "${!name-}"
	done
	printf 'END lk\n'
} >>"${MOCK_LK_LOG:?}"
unsigned=false
build_number=""
while [ "$#" -gt 0 ]; do
	case "$1" in
	--unsigned) unsigned=true; shift ;;
	--build-number) build_number="$2"; shift 2 ;;
	*) shift ;;
	esac
done
if [ "${MOCK_LK_FAIL:-0}" = 1 ]; then
	printf 'RAW_LK_BUILD_SENTINEL\n' >&2
	if [ -n "${MOCK_LK_OUTPUT:-}" ]; then cat "$MOCK_LK_OUTPUT"; fi
	exit 7
fi
version="${MOCK_VERSION:?}"
bundle="${MOCK_BUNDLE:-com.openbudget.app}"
app_name="${MOCK_APP_NAME:-openbudget_kit}"
project_bundle="$bundle"
if [ "${MOCK_WRONG_PROJECT_BUNDLE:-0}" = 1 ]; then project_bundle="com.example.wrong"; fi
project_version="$version"
if [ "${MOCK_WRONG_PROJECT_VERSION:-0}" = 1 ]; then project_version="9.9.9"; fi
mkdir -p .leptoskit/ios/Host.xcodeproj/xcshareddata/xcschemes
cat >.leptoskit/ios/Host.xcodeproj/project.pbxproj <<PROJECT
PRODUCT_NAME = App;
PRODUCT_BUNDLE_IDENTIFIER = $project_bundle;
MARKETING_VERSION = $project_version;
INFOPLIST_FILE = "/tmp/.leptoskit/ios/Info.plist";
PROJECT
cat >.leptoskit/ios/Host.xcodeproj/xcshareddata/xcschemes/App.xcscheme <<'SCHEME'
<BuildableReference BuildableIdentifier="primary" BuildableName="App.app" BlueprintName="App" ReferencedContainer="container:Host.xcodeproj"/>
SCHEME
cat >.leptoskit/ios/Info.plist <<PLIST
CFBundleIdentifier=$bundle
CFBundleShortVersionString=\$(MARKETING_VERSION)
CFBundleVersion=\$(CURRENT_PROJECT_VERSION)
CFBundleExecutable=App
PLIST
cat >ios/Info.plist <<PLIST
CFBundleIdentifier=$bundle
PLIST
if [ "$unsigned" = true ]; then
	app_dir=".leptoskit/ios/build/Build/Products/Release-iphoneos/App.app"
	rm -rf .leptoskit/ios/build
	mkdir -p "$app_dir"
	app_build="$build_number"
	app_version="$version"
	app_bundle="$bundle"
	if [ "${MOCK_WRONG_BUILT_BUILD:-0}" = 1 ]; then app_build="999"; fi
	if [ "${MOCK_WRONG_BUILT_VERSION:-0}" = 1 ]; then app_version="9.9.9"; fi
	if [ "${MOCK_WRONG_BUILT_BUNDLE:-0}" = 1 ]; then app_bundle="com.example.wrong"; fi
	cat >"$app_dir/Info.plist" <<PLIST
CFBundleIdentifier=$app_bundle
CFBundleShortVersionString=$app_version
CFBundleVersion=$app_build
CFBundleExecutable=App
PLIST
	printf '#!/bin/sh\n' >"$app_dir/App"
	chmod +x "$app_dir/App"
else
	archive_app=".leptoskit/release/ios/App.xcarchive/Products/Applications/App.app"
	rm -rf .leptoskit/release
	mkdir -p "$archive_app"
	archive_build="$build_number"
	if [ "${MOCK_WRONG_ARCHIVE_BUILD:-0}" = 1 ]; then archive_build="999"; fi
	cat >"$archive_app/Info.plist" <<PLIST
CFBundleIdentifier=$bundle
CFBundleShortVersionString=$version
CFBundleVersion=$archive_build
CFBundleExecutable=App
PLIST
	printf '#!/bin/sh\n' >"$archive_app/App"
	chmod +x "$archive_app/App"
	printf 'fixture embedded profile\n' >"$archive_app/embedded.mobileprovision"
	ipa_dir=".leptoskit/release/ios"
	sidecar="$ipa_dir/.ipa-fixture/Payload/App.app"
	mkdir -p "$sidecar"
	ipa_build="$build_number"
	ipa_version="$version"
	ipa_bundle="$bundle"
	if [ "${MOCK_WRONG_IPA_BUILD:-0}" = 1 ]; then ipa_build="999"; fi
	if [ "${MOCK_WRONG_IPA_VERSION:-0}" = 1 ]; then ipa_version="9.9.9"; fi
	if [ "${MOCK_WRONG_IPA_BUNDLE:-0}" = 1 ]; then ipa_bundle="com.example.wrong"; fi
	cat >"$sidecar/Info.plist" <<PLIST
CFBundleIdentifier=$ipa_bundle
CFBundleShortVersionString=$ipa_version
CFBundleVersion=$ipa_build
CFBundleExecutable=App
PLIST
	printf '#!/bin/sh\n' >"$sidecar/App"
	if [ "${MOCK_IPA_MISSING_APP:-0}" = 1 ]; then rm -f "$sidecar/App"; fi
	printf 'fixture ipa marker\n' >"$ipa_dir/${app_name}-${version}.ipa"
fi
EOF
cat >"$TMP/mock-plutil.awk" <<'EOF'
function trim(s) {
	sub(/^[[:space:]]+/, "", s)
	sub(/[[:space:]]+$/, "", s)
	return s
}
function unescape(s) {
	gsub(/&lt;/, "<", s)
	gsub(/&gt;/, ">", s)
	gsub(/&quot;/, "\"", s)
	gsub(/&apos;/, "\047", s)
	gsub(/&amp;/, "\\&", s)
	return s
}
function child_path(parent, key) {
	return parent == "" ? key : parent "." key
}
BEGIN {
	RS = "<"
	depth = 0
	parsed = 0
	has_non_json = 0
}
{
	gt = index($0, ">")
	if (gt == 0) next
	tag = substr($0, 1, gt - 1)
	text = substr($0, gt + 1)
	if (tag ~ /^[?!]/) next
	name = tag
	selfclose = 0
	if (substr(name, length(name), 1) == "/") {
		selfclose = 1
		name = substr(name, 1, length(name) - 1)
	}
	sub(/[[:space:]].*$/, "", name)
	if (name == "") next
	if (substr(name, 1, 1) == "/") {
		name = substr(name, 2)
		if (name == "dict" || name == "array") depth--
		next
	}
	if (name == "plist") {
		parsed = 1
		next
	}
	if (name == "key") {
		if (depth > 0) pending[depth] = trim(unescape(text))
		next
	}
	if (name == "dict" || name == "array") {
		if (depth == 0) {
			child = ""
		} else if (kind[depth] == "array") {
			child = child_path(base[depth], idx[depth])
			idx[depth]++
			count[base[depth]]++
		} else {
			child = child_path(base[depth], pending[depth])
			pending[depth] = ""
		}
		if (child != "") {
			typ[child] = name
			if (name == "array") count[child] = 0
		}
		if (!selfclose) {
			depth++
			kind[depth] = name
			base[depth] = child
			idx[depth] = 0
			pending[depth] = ""
		}
		next
	}
	if (name == "true" || name == "false") {
		scalar_type = "bool"
		value = name
	} else if (name == "string" || name == "date" || name == "data" || name == "integer" || name == "real") {
		scalar_type = name
		value = text
		if (name == "data") {
			gsub(/[[:space:]]+/, "", value)
		} else if (name != "string") {
			value = trim(value)
		}
		value = unescape(value)
	} else {
		next
	}
	if (depth == 0) next
	if (kind[depth] == "array") {
		child = child_path(base[depth], idx[depth])
		idx[depth]++
		count[base[depth]]++
	} else {
		child = child_path(base[depth], pending[depth])
		pending[depth] = ""
	}
	typ[child] = scalar_type
	val[child] = value
	if (scalar_type == "date" || scalar_type == "data") has_non_json = 1
}
END {
	if (mode == "lint") {
		if (!parsed) exit 1
		exit 0
	}
	if (!(key in typ)) exit 1
	if (expect != "" && typ[key] != expect) exit 1
	if (mode == "type") {
		print typ[key]
		exit 0
	}
	if (mode == "extract" && fmt == "raw") {
		if (typ[key] == "array") print count[key]
		else print val[key]
		exit 0
	}
	if (mode == "extract" && fmt == "json") {
		# Modern macOS plutil refuses JSON output when the plist contains
		# date or data values. Match that behavior so the regression is real.
		if (has_non_json) exit 1
		if (typ[key] == "array") {
			out = "["
			for (i = 0; i < count[key]; i++) {
				if (i > 0) out = out ","
				subkey = child_path(key, i)
				if (typ[subkey] == "string") out = out "\"" val[subkey] "\""
				else out = out val[subkey]
			}
			print out "]"
			exit 0
		}
		if (typ[key] == "string") {
			print "\"" val[key] "\""
			exit 0
		}
		print val[key]
		exit 0
	}
	exit 1
}
EOF
cat >"$TMP/mock-plutil" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
awk_file="$(cd "$(dirname "$0")" && pwd)/mock-plutil.awk"
mode=""
key=""
fmt=""
expect=""
out="-"
file=""
if [ "${1:-}" = "-lint" ]; then
	shift
	file="${1:?}"
	[ -f "$file" ] || exit 1
	[ -s "$file" ] || exit 1
	if grep -q '<plist' "$file"; then
		awk -v mode=lint -f "$awk_file" "$file" >/dev/null || exit 1
	fi
	exit 0
fi
if [ "${1:-}" = "-type" ]; then
	mode=type
	key="${2:?}"
	shift 2
	while [ "$#" -gt 0 ]; do
		case "$1" in
		-expect) expect="$2"; shift 2 ;;
		--) shift; file="${1:?}"; shift ;;
		-*) exit 2 ;;
		*) file="$1"; shift ;;
		esac
	done
elif [ "${1:-}" = "-extract" ]; then
	mode=extract
	key="${2:?}"
	fmt="${3:?}"
	shift 3
	while [ "$#" -gt 0 ]; do
		case "$1" in
		-expect) expect="$2"; shift 2 ;;
		-o) out="$2"; shift 2 ;;
		-n) shift ;;
		--) shift; file="${1:?}"; shift ;;
		-*) exit 2 ;;
		*) file="$1"; shift ;;
		esac
	done
else
	exit 2
fi
[ -f "$file" ] || exit 1
if grep -q '<plist' "$file"; then
	result="$(awk -v mode="$mode" -v key="$key" -v fmt="$fmt" -v expect="$expect" -f "$awk_file" "$file")" || exit 1
else
	if [ "$mode" = "type" ]; then
		value="$(awk -F= -v k="$key" '$1 == k { found=1 } END { exit(found ? 0 : 1) }' "$file")" || exit 1
		result=string
	else
		[ "$fmt" = raw ] || exit 2
		[ -z "$expect" ] || [ "$expect" = string ] || exit 1
		result="$(awk -F= -v k="$key" '$1 == k { sub(/^[^=]*=/, ""); print; found=1; exit } END { if (!found) exit 1 }' "$file")" || exit 1
	fi
fi
if [ "$mode" = "type" ]; then
	if [ -n "$expect" ] && [ "$result" != "$expect" ]; then exit 1; fi
fi
if [ "$out" = "-" ]; then
	printf '%s\n' "$result"
else
	printf '%s\n' "$result" >"$out"
fi
EOF
chmod +x "$TMP/mock-plutil"
cat >"$TMP/release-bin/plutil" <<'EOF'
#!/usr/bin/env bash
printf 'unexpected PATH plutil invocation\n' >&2
exit 97
EOF
chmod +x "$TMP/release-bin/plutil"
sed "s|/usr/bin/plutil|$TMP/mock-plutil|g" "$RELEASE" >"$TMP/release-under-test.sh"
chmod +x "$TMP/release-under-test.sh"
cp "$DIAGNOSTICS" "$TMP/build-diagnostics.awk"
cat >"$TMP/release-bin/security" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
log="${MOCK_SECURITY_LOG:?}"
printf '%s\n' "${1:-}" >>"$log"
case "${1:-}" in
cms)
	file=""
	while [ "$#" -gt 0 ]; do
		case "$1" in
		-D) shift ;;
		-i) file="$2"; shift 2 ;;
		*) shift ;;
		esac
	done
	if [ "${MOCK_CMS_FAIL:-0}" = 1 ]; then
		printf 'RAW_SECURITY_CMS_SENTINEL\n' >&2
		exit 7
	fi
	if [[ "$file" == *embedded.mobileprovision ]]; then
		cat "${MOCK_EMBEDDED_PROFILE_PLIST_FILE:?}"
	else
		cat "${MOCK_PROFILE_PLIST_FILE:?}"
	fi
	;;
create-keychain)
	if [ "${MOCK_CREATE_KEYCHAIN_FAIL:-0}" = 1 ]; then
		printf 'RAW_SECURITY_CREATE_SENTINEL\n' >&2
		exit 7
	fi
	;;
import)
	password=""
	while [ "$#" -gt 0 ]; do
		case "$1" in
		-P) password="$2"; shift 2 ;;
		*) shift ;;
		esac
	done
	if [ "${MOCK_IMPORT_FAIL:-0}" = 1 ]; then
		printf 'RAW_SECURITY_IMPORT_SENTINEL %s\n' "$password" >&2
		exit 7
	fi
	;;
find-identity)
	case "${MOCK_IDENTITY_MODE:-distribution}" in
	distribution)
		printf '  1) 1111111111111111111111111111111111111111 "Apple Distribution: OpenBudget (ABCDE12345)"\n'
		;;
	zero) printf '     0 valid identities found\n' ;;
	development) printf '  1) 1111111111111111111111111111111111111111 "Apple Development: OpenBudget (ABCDE12345)"\n' ;;
	two)
		printf '  1) 1111111111111111111111111111111111111111 "Apple Distribution: One (ABCDE12345)"\n'
		printf '  2) 2222222222222222222222222222222222222222 "Apple Distribution: Two (ABCDE12345)"\n'
		;;
	esac
	;;
list-keychains)
	set_mode=false
	for arg in "$@"; do [ "$arg" = "-s" ] && set_mode=true; done
	if [ "$set_mode" = true ]; then
		printf 'list-set\n' >>"$log"
	else
		printf '    "/Users/openbudget/Library/Keychains/login.keychain-db"\n'
	fi
	;;
default-keychain)
	set_mode=false
	for arg in "$@"; do [ "$arg" = "-s" ] && set_mode=true; done
	if [ "$set_mode" = true ]; then
		printf 'default-set\n' >>"$log"
	else
		printf '    "/Users/openbudget/Library/Keychains/login.keychain-db"\n'
	fi
	;;
delete-keychain)
	if [ "${MOCK_DELETE_KEYCHAIN_FAIL:-0}" = 1 ]; then
		printf 'RAW_SECURITY_DELETE_SENTINEL\n' >&2
		exit 7
	fi
	;;
esac
EOF
cat >"$TMP/release-bin/codesign" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"${MOCK_CODESIGN_LOG:?}"
if [[ $1 == --display ]]; then
	echo "TeamIdentifier=${MOCK_TEAM:-ABCDE12345}" >&2
	echo "Authority=${MOCK_AUTHORITY:-Apple Distribution}: Fixture" >&2
fi
if [ "${MOCK_CODESIGN_FAIL:-0}" = 1 ]; then
	printf 'RAW_CODESIGN_SENTINEL\n' >&2
	exit 7
fi
EOF
cat >"$TMP/release-bin/unzip" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
mode="${1:-}"
shift || true
case "$mode" in
-Z1)
	ipa="${1:?}"
	sidecar="${MOCK_IPA_FIXTURE:-$(dirname "$ipa")/.ipa-fixture}"
	printf '%s\n' 'Payload/App.app/Info.plist'
	if [ -f "$sidecar/Payload/App.app/App" ]; then printf '%s\n' 'Payload/App.app/App'; fi
	if [ "${MOCK_IPA_UNSAFE_PATH:-0}" = 1 ]; then printf '%s\n' '/etc/passwd'; fi
	;;
-p)
	ipa="${1:?}"
	member="${2:?}"
	sidecar="${MOCK_IPA_FIXTURE:-$(dirname "$ipa")/.ipa-fixture}"
	cat "$sidecar/$member"
	;;
*)
	exit 2
	;;
esac
EOF
chmod +x "$TMP/release-bin/"{base64,openssl,lk,plutil,security,codesign,unzip}

PROFILE_UUID="11111111-2222-3333-4444-555555555555"
OTHER_PROFILE_UUID="22222222-3333-4444-5555-666666666666"
TEAM_ID="ABCDE12345"
P12_B64="cDEyLWZpeHR1cmU="
PROFILE_B64="cHJvZmlsZS1maXh0dXJl"
P12_PASSWORD="P12_PASSWORD_FIXTURE_SENTINEL"

make_profile_plist() {
	local path="$1" uuid="$2" team="$3" bundle="$4" task="${5:-false}" expiration="${6:-2035-01-01T00:00:00Z}"
	local devices="${7:-}" team_identifiers="${8-$team}" team_type="${9:-array}" task_type="${10:-bool}"
	local expiration_type="${11:-date}" include_application="${12:-true}" enterprise="${13:-false}"
	local entry
	{
		cat <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AppIDName</key>
	<string>OpenBudget</string>
	<key>ApplicationIdentifierPrefix</key>
	<array>
		<string>TEAM-PREFIX</string>
	</array>
	<key>CreationDate</key>
	<date>2025-01-01T00:00:00Z</date>
	<key>DeveloperCertificates</key>
	<array>
		<data>
AQIDBAUGBwgJ
CgsMDQ4PEA==
		</data>
	</array>
	<key>DER-Encoded-Profile</key>
	<data>MDEyMzQ1Njc4OWFiY2RlZg==</data>
PLIST
		if [ -n "$uuid" ]; then
			printf '\t<key>UUID</key>\n\t<string>%s</string>\n' "$uuid"
		fi
		if [ "$team_identifiers" != "__missing__" ]; then
			printf '\t<key>TeamIdentifier</key>\n'
			case "$team_type" in
			string) printf '\t<string>%s</string>\n' "$team_identifiers" ;;
			array-integers)
				printf '\t<array>\n'
				for entry in $team_identifiers; do printf '\t\t<integer>%s</integer>\n' "$entry"; done
				printf '\t</array>\n'
				;;
			array)
				if [ -z "$team_identifiers" ]; then
					printf '\t<array/>\n'
				else
					printf '\t<array>\n'
					for entry in $team_identifiers; do printf '\t\t<string>%s</string>\n' "$entry"; done
					printf '\t</array>\n'
				fi
				;;
			*) fail "unsupported team_type $team_type" ;;
			esac
		fi
		printf '\t<key>TeamName</key>\n\t<string>OpenBudget Team</string>\n'
		printf '\t<key>Platform</key>\n\t<array>\n\t\t<string>iOS</string>\n\t</array>\n'
		printf '\t<key>Entitlements</key>\n\t<dict>\n'
		if [ "$include_application" = true ]; then
			printf '\t\t<key>application-identifier</key>\n\t\t<string>%s.%s</string>\n' "$team" "$bundle"
		fi
		printf '\t\t<key>com.apple.developer.team-identifier</key>\n\t\t<string>%s</string>\n' "$team"
		if [ "$task_type" != missing ]; then
			case "$task_type" in
			bool)
				if [ "$task" = true ]; then
					printf '\t\t<key>get-task-allow</key>\n\t\t<true/>\n'
				else printf '\t\t<key>get-task-allow</key>\n\t\t<false/>\n'; fi
				;;
			string) printf '\t\t<key>get-task-allow</key>\n\t\t<string>%s</string>\n' "$task" ;;
			*) fail "unsupported task_type $task_type" ;;
			esac
		fi
		printf '\t\t<key>aps-environment</key>\n\t\t<string>production</string>\n'
		printf '\t</dict>\n'
		if [ -n "$devices" ]; then
			printf '\t<key>ProvisionedDevices</key>\n\t<array>\n'
			for entry in $devices; do printf '\t\t<string>%s</string>\n' "$entry"; done
			printf '\t</array>\n'
		fi
		if [ "$enterprise" = true ]; then
			printf '\t<key>ProvisionsAllDevices</key>\n\t<true/>\n'
		fi
		if [ "$expiration_type" != missing ]; then
			printf '\t<key>ExpirationDate</key>\n'
			if [ "$expiration_type" = date ]; then
				printf '\t<date>%s</date>\n' "$expiration"
			elif [ "$expiration_type" = string ]; then
				printf '\t<string>%s</string>\n' "$expiration"
			else
				fail "unsupported expiration_type $expiration_type"
			fi
		fi
		printf '\t<key>TimeToLive</key>\n\t<integer>365</integer>\n'
		printf '\t<key>Version</key>\n\t<integer>1</integer>\n'
		printf '</dict>\n</plist>\n'
	} >"$path"
}
make_profile_plist "$TMP/profile.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app"
make_profile_plist "$TMP/embedded.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app"
make_profile_plist "$TMP/embedded-other.plist" "$OTHER_PROFILE_UUID" "$TEAM_ID" "com.openbudget.app"
make_profile_plist "$TMP/profile-adhoc.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "00008030"
make_profile_plist "$TMP/profile-expired.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2020-01-01T00:00:00Z"
make_profile_plist "$TMP/profile-dev.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" true
make_profile_plist "$TMP/profile-wrong-team.plist" "$PROFILE_UUID" "ZYXWV98765" "com.openbudget.app"
make_profile_plist "$TMP/profile-wrong-bundle.plist" "$PROFILE_UUID" "$TEAM_ID" "com.example.wrong"
make_profile_plist "$TMP/profile-missing-uuid.plist" "" "$TEAM_ID" "com.openbudget.app"
make_profile_plist "$TMP/profile-malformed-uuid.plist" "not-a-uuid" "$TEAM_ID" "com.openbudget.app"
make_profile_plist "$TMP/profile-missing-team.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "__missing__"
make_profile_plist "$TMP/profile-team-string.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "$TEAM_ID" string
make_profile_plist "$TMP/profile-team-empty.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "" array
make_profile_plist "$TMP/profile-team-extra.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "$TEAM_ID ZYXWV98765" array
make_profile_plist "$TMP/profile-team-integer.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "123" array-integers
make_profile_plist "$TMP/profile-missing-expiration.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "__missing__" "" "$TEAM_ID" array bool missing
make_profile_plist "$TMP/profile-expiration-string.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "$TEAM_ID" array bool string
make_profile_plist "$TMP/profile-expiration-malformed.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01" "" "$TEAM_ID" array bool date
make_profile_plist "$TMP/profile-task-string.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "$TEAM_ID" array string
make_profile_plist "$TMP/profile-missing-application.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "$TEAM_ID" array bool date false
make_profile_plist "$TMP/profile-no-task.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "$TEAM_ID" array missing
make_profile_plist "$TMP/profile-enterprise.plist" "$PROFILE_UUID" "$TEAM_ID" "com.openbudget.app" false "2035-01-01T00:00:00Z" "" "$TEAM_ID" array bool date true true
grep -Fq '<data>' "$TMP/profile.plist" || fail "profile fixture must contain binary data"
grep -Fq '<date>' "$TMP/profile.plist" || fail "profile fixture must contain dates"
if "$TMP/mock-plutil" -extract TeamIdentifier json -o - "$TMP/profile.plist" >/dev/null 2>&1; then
	fail "Apple profile JSON extraction fixture must reject date and data values"
fi

make_release_repo() {
	local dir="$1" build_number="${2:-1}"
	rm -rf "$dir"
	mkdir -p "$dir/ios"
	git init -q "$dir"
	git -C "$dir" symbolic-ref HEAD refs/heads/main
	git -C "$dir" config user.name "OpenBudget Test"
	git -C "$dir" config user.email "test@openbudget.invalid"
	cat >"$dir/Cargo.toml" <<'EOF'
[package]
name = "openbudget_kit"
version = "0.1.0"
edition = "2024"
EOF
	cat >"$dir/leptoskit.toml" <<'EOF'
[app]
name = "openbudget_kit"
version = "0.1.0"

[native]
package_id = "com.openbudget.app"
EOF
	cat >"$dir/Cargo.lock" <<'EOF'
# This file is automatically @generated by Cargo.
version = 4

[[package]]
name = "openbudget_kit"
version = "0.1.0"

[[package]]
name = "openbudget_kit_app"
version = "0.1.0"
EOF
	printf '{\n  "build": %s\n}\n' "$build_number" >"$dir/build.json"
	cp "$ROOT/ios/Info.plist" "$dir/ios/Info.plist"
	mkdir -p "$dir/scripts"
	cp "$ROOT/scripts/check-release-version.sh" "$dir/scripts/check-release-version.sh"
	git -C "$dir" add .
	git -C "$dir" commit -q -m "fixture"
	git -C "$dir" update-ref refs/remotes/origin/main HEAD
	git -C "$dir" rev-parse HEAD
}

run_release() {
	local repo="$1" log="$2"
	shift 2
	: >"$TMP/lk.log"
	: >"$TMP/security.log"
	: >"$TMP/codesign.log"
	mkdir -p "$TMP/home" "$TMP/runner-temp" "$TMP/tmp"
	local profile_plist="${MOCK_PROFILE_PLIST_FILE:-$TMP/profile.plist}"
	local embedded_plist="${MOCK_EMBEDDED_PROFILE_PLIST_FILE:-$TMP/embedded.plist}"
	(cd "$repo" && PATH="$TMP/release-bin:$PATH" \
		HOME="$TMP/home" RUNNER_TEMP="$TMP/runner-temp" TMPDIR="$TMP/tmp" \
		MOCK_LK_LOG="$TMP/lk.log" MOCK_SECURITY_LOG="$TMP/security.log" \
		MOCK_CODESIGN_LOG="$TMP/codesign.log" \
		MOCK_PROFILE_PLIST_FILE="$profile_plist" \
		MOCK_EMBEDDED_PROFILE_PLIST_FILE="$embedded_plist" \
		MOCK_VERSION="${MOCK_VERSION:-0.1.0}" MOCK_APP_NAME="${MOCK_APP_NAME:-openbudget_kit}" MOCK_BUNDLE="${MOCK_BUNDLE:-com.openbudget.app}" \
		bash "$TMP/release-under-test.sh" "$@") >"$log" 2>&1
}

assert_clean_run_dir() {
	local label="$1"
	if find "$TMP/runner-temp" -mindepth 1 -maxdepth 1 -print -quit | grep -q .; then
		fail "$label left temporary files behind"
	fi
	if [ -e "$TMP/home/Library/MobileDevice/Provisioning Profiles/$PROFILE_UUID.mobileprovision" ]; then
		fail "$label left the installed provisioning profile behind"
	fi
}

# Dry run: unsigned, no credentials, correct generated project and built app.
repo="$TMP/release-dry"
sha="$(make_release_repo "$repo" 7)"
if ! run_release "$repo" "$TMP/dry.out" dry-run --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 7; then
	cat "$TMP/dry.out" >&2
	fail "release.sh dry-run failed"
fi
dry_out="$(cat "$TMP/dry.out")"
need "$dry_out" "Dry run passed" "dry run summary"
need "$dry_out" "no credentials were used" "dry run credential-free message"
need "$dry_out" "nothing was uploaded" "dry run no upload message"
file_has "$TMP/lk.log" "ARG build" "dry run lk build"
file_has "$TMP/lk.log" "ARG --release" "dry run lk release"
file_has "$TMP/lk.log" "ARG --platform" "dry run lk platform"
file_has "$TMP/lk.log" "ARG ios" "dry run lk ios"
file_has "$TMP/lk.log" "ARG --app-target" "dry run lk app target flag"
[ "$(flag_value "$TMP/lk.log" "--app-target")" = "ARG ios" ] || fail "dry run lk --app-target must be ios"
file_has "$TMP/lk.log" "ARG --unsigned" "dry run lk unsigned"
file_has "$TMP/lk.log" "ARG --build-number" "dry run lk build number flag"
file_has "$TMP/lk.log" "ARG 7" "dry run lk build number value"
[ ! -s "$TMP/security.log" ] || fail "dry run must not call security"
[ ! -s "$TMP/codesign.log" ] || fail "dry run must not call codesign"
assert_clean_run_dir "dry run"

# Dry run rejects wrong source/build metadata.
git -C "$repo" checkout -q -- .
rm -rf "$repo/.leptoskit"
if run_release "$repo" "$TMP/dry-wrong-sha.out" dry-run --sha "0000000000000000000000000000000000000000" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "dry run accepted wrong SHA"
fi
need "$(cat "$TMP/dry-wrong-sha.out")" "does not match expected" "dry run wrong SHA rejection"
if run_release "$repo" "$TMP/dry-wrong-version.out" dry-run --sha "$sha" --version 0.2.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "dry run accepted wrong version"
fi
need "$(cat "$TMP/dry-wrong-version.out")" "does not match expected 0.2.0" "dry run wrong version rejection"
repo="$TMP/release-dry-wrong-bundle"
sha="$(make_release_repo "$repo")"
if MOCK_WRONG_PROJECT_BUNDLE=1 run_release "$repo" "$TMP/dry-wrong-bundle.out" dry-run --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "dry run accepted wrong generated bundle ID"
fi
need "$(cat "$TMP/dry-wrong-bundle.out")" "PRODUCT_BUNDLE_IDENTIFIER" "dry run wrong bundle rejection"
git -C "$repo" checkout -q -- .
rm -rf "$repo/.leptoskit"
if MOCK_WRONG_BUILT_BUILD=1 run_release "$repo" "$TMP/dry-wrong-build.out" dry-run --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "dry run accepted wrong built build number"
fi
need "$(cat "$TMP/dry-wrong-build.out")" "CFBundleVersion" "dry run wrong built build rejection"
assert_clean_run_dir "dry run failures"

# Dry run rejects a build counter that disagrees with checked-in build.json.
counter_repo="$TMP/release-dry-counter"
counter_sha="$(make_release_repo "$counter_repo" 7)"
if run_release "$counter_repo" "$TMP/dry-wrong-counter.out" dry-run --sha "$counter_sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 8; then
	fail "dry run accepted mismatched checked-in build counter"
fi
need "$(cat "$TMP/dry-wrong-counter.out")" "build.json build 7 does not match expected 8" "dry run build counter mismatch"
[ ! -s "$TMP/lk.log" ] || fail "dry run build counter mismatch invoked lk"
[ ! -s "$TMP/security.log" ] || fail "dry run build counter mismatch invoked security"
assert_clean_run_dir "dry run build counter mismatch"

missing_build_repo="$TMP/release-missing-build"
make_release_repo "$missing_build_repo" >/dev/null
git -C "$missing_build_repo" rm -q build.json
git -C "$missing_build_repo" commit -q -m "missing build"
missing_build_sha="$(git -C "$missing_build_repo" rev-parse HEAD)"
if run_release "$missing_build_repo" "$TMP/dry-missing-build.out" dry-run --sha "$missing_build_sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "dry run accepted missing build.json"
fi
need "$(cat "$TMP/dry-missing-build.out")" "build.json is missing" "dry run missing build.json"
[ ! -s "$TMP/lk.log" ] || fail "dry run missing build.json invoked lk"

bad_build_repo="$TMP/release-bad-build"
make_release_repo "$bad_build_repo" >/dev/null
printf '{"build":0}\n' >"$bad_build_repo/build.json"
git -C "$bad_build_repo" add build.json
git -C "$bad_build_repo" commit -q -m "bad build"
bad_build_sha="$(git -C "$bad_build_repo" rev-parse HEAD)"
if run_release "$bad_build_repo" "$TMP/dry-bad-build.out" dry-run --sha "$bad_build_sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "dry run accepted invalid build.json"
fi
need "$(cat "$TMP/dry-bad-build.out")" "build.json must contain a single positive integer build field" "dry run invalid build.json"

lock_mismatch_repo="$TMP/release-lock-mismatch"
make_release_repo "$lock_mismatch_repo" >/dev/null
replace_lock_root_version "$lock_mismatch_repo/Cargo.lock" 9.9.9
git -C "$lock_mismatch_repo" add Cargo.lock
git -C "$lock_mismatch_repo" commit -q -m "lock mismatch"
lock_mismatch_sha="$(git -C "$lock_mismatch_repo" rev-parse HEAD)"
if run_release "$lock_mismatch_repo" "$TMP/dry-lock-mismatch.out" dry-run --sha "$lock_mismatch_sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "dry run accepted mismatched Cargo.lock version"
fi
need "$(cat "$TMP/dry-lock-mismatch.out")" "Cargo.lock openbudget_kit version 9.9.9" "dry run Cargo.lock mismatch"

# Signed build success: signing env scoped, cleanup complete, no upload.
repo="$TMP/release-signed"
sha="$(make_release_repo "$repo" 42)"
if ! IOS_TEAM_ID="$TEAM_ID" \
	IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
	IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" \
	IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
	OP_SERVICE_ACCOUNT_TOKEN="OP_TOKEN_FIXTURE_SENTINEL" \
	run_release "$repo" "$TMP/signed.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 42; then
	cat "$TMP/signed.out" >&2
	fail "release.sh signed-build failed"
fi
signed_out="$(cat "$TMP/signed.out")"
need "$signed_out" "Signed IPA verified" "signed build summary"
need "$signed_out" "no upload performed" "signed build no upload message"
for sentinel in "$P12_PASSWORD" "OP_TOKEN_FIXTURE_SENTINEL" "RAW_LK_BUILD_SENTINEL" "RAW_SECURITY_IMPORT_SENTINEL"; do
	forbid "$signed_out" "$sentinel" "signed output secret/raw guard"
	forbid "$(cat "$TMP/lk.log")" "$sentinel" "lk record secret guard"
	forbid "$(cat "$TMP/security.log")" "$sentinel" "security record secret guard"
done
file_has "$TMP/lk.log" "ARG build" "signed lk build"
file_has "$TMP/lk.log" "ARG --release" "signed lk release"
file_has "$TMP/lk.log" "ARG --platform" "signed lk platform"
file_has "$TMP/lk.log" "ARG ios" "signed lk ios"
file_has "$TMP/lk.log" "ARG --app-target" "signed lk app target flag"
[ "$(flag_value "$TMP/lk.log" "--app-target")" = "ARG ios" ] || fail "signed lk --app-target must be ios"
file_has "$TMP/lk.log" "ARG --export-method" "signed lk export method flag"
file_has "$TMP/lk.log" "ARG app-store-connect" "signed lk app-store-connect"
file_has "$TMP/lk.log" "ARG --build-number" "signed lk build number flag"
file_has "$TMP/lk.log" "ARG 42" "signed lk build number value"
file_has "$TMP/lk.log" "ENV LEPTOSKIT_IOS_SIGNING_STYLE=manual" "manual signing style"
file_has "$TMP/lk.log" "ENV LEPTOSKIT_IOS_TEAM_ID=$TEAM_ID" "team env"
file_has "$TMP/lk.log" "ENV LEPTOSKIT_IOS_CODE_SIGN_IDENTITY=1111111111111111111111111111111111111111" "identity hash env"
file_has "$TMP/lk.log" "ENV LEPTOSKIT_IOS_PROVISIONING_PROFILE=$PROFILE_UUID" "profile UUID env"
for child_secret in IOS_TEAM_ID IOS_DISTRIBUTION_CERTIFICATE_P12 IOS_DISTRIBUTION_CERTIFICATE_PASSWORD IOS_PROVISIONING_PROFILE OP_SERVICE_ACCOUNT_TOKEN; do
	file_has "$TMP/lk.log" "CHILD $child_secret=" "child env scrubbed $child_secret"
done
for expected_security in cms create-keychain set-keychain-settings unlock-keychain import \
	set-key-partition-list find-identity list-keychains list-set default-keychain default-set delete-keychain; do
	file_has "$TMP/security.log" "$expected_security" "security operation $expected_security"
done
file_has "$TMP/codesign.log" "--verify --deep --strict" "codesign verification"
file_has "$TMP/codesign.log" "App.xcarchive/Products/Applications/App.app" "archive codesign target"
assert_clean_run_dir "signed build success"
if [ -n "$(find "$TMP/home/Library/MobileDevice/Provisioning Profiles" -type f -print -quit 2>/dev/null)" ]; then
	fail "signed build success left profile files behind"
fi

# Signed build failures: invalid profiles fail before keychain creation.
for profile_case in \
	"profile-adhoc.plist|development or ad hoc profile" \
	"profile-expired.plist|is expired" \
	"profile-dev.plist|get-task-allow is true" \
	"profile-wrong-team.plist|not for the expected Apple team" \
	"profile-wrong-bundle.plist|application-identifier" \
	"profile-missing-uuid.plist|missing UUID" \
	"profile-malformed-uuid.plist|UUID is malformed" \
	"profile-missing-team.plist|missing TeamIdentifier" \
	"profile-team-string.plist|TeamIdentifier must be an array" \
	"profile-team-empty.plist|must identify exactly one Apple team" \
	"profile-team-extra.plist|must identify exactly one Apple team" \
	"profile-team-integer.plist|must contain a team ID string" \
	"profile-missing-expiration.plist|missing ExpirationDate" \
	"profile-expiration-string.plist|missing ExpirationDate" \
	"profile-expiration-malformed.plist|ExpirationDate is malformed" \
	"profile-task-string.plist|get-task-allow entitlement is not a boolean" \
	"profile-missing-application.plist|missing application-identifier entitlement"; do
	file="${profile_case%%|*}"
	message="${profile_case#*|}"
	repo="$TMP/release-profile-$file"
	sha="$(make_release_repo "$repo")"
	if IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
		IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
		MOCK_PROFILE_PLIST_FILE="$TMP/$file" \
		run_release "$repo" "$TMP/profile-fail.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
		fail "signed build accepted invalid profile $file"
	fi
	need "$(cat "$TMP/profile-fail.out")" "$message" "profile rejection $file"
	if grep -Fq "create-keychain" "$TMP/security.log"; then
		fail "invalid profile $file must fail before keychain creation"
	fi
	[ ! -s "$TMP/lk.log" ] || fail "invalid profile $file must fail before lk build"
	assert_clean_run_dir "invalid profile $file"
done

# Real App Store profiles may omit get-task-allow or carry false.
repo="$TMP/release-profile-no-task"
sha="$(make_release_repo "$repo")"
if ! IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
	IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
	MOCK_PROFILE_PLIST_FILE="$TMP/profile-no-task.plist" \
	run_release "$repo" "$TMP/profile-no-task.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	cat "$TMP/profile-no-task.out" >&2
	fail "signed build rejected a profile without get-task-allow"
fi
need "$(cat "$TMP/profile-no-task.out")" "Signed IPA verified" "profile without get-task-allow success"
assert_clean_run_dir "profile without get-task-allow"

# Missing signing input fails before work or keychain creation.
repo="$TMP/release-missing-env"
sha="$(make_release_repo "$repo")"
if IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
	IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
	run_release "$repo" "$TMP/missing-env.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "signed build accepted missing distribution password"
fi
need "$(cat "$TMP/missing-env.out")" "IOS_DISTRIBUTION_CERTIFICATE_PASSWORD" "missing signing field message"
[ ! -s "$TMP/security.log" ] || fail "missing signing field must fail before security"
[ ! -s "$TMP/lk.log" ] || fail "missing signing field must fail before lk"

# Security import failure and lk failure both clean up and suppress raw output.
cat >"$TMP/signed-failure.log" <<LOG
error: OpenBudget does not support provisioning profiles, but provisioning profile $PROFILE_UUID has been manually specified.
error: Provisioning profile "$PROFILE_UUID" doesn't include signing certificate "Apple Distribution: OpenBudget ($TEAM_ID)".
$TMP/home/a.keychain-db: error: 1111111111111111111111111111111111111111 0123456789abcdef0123456789abcdef0123456789abcdef
error: xcodebuild archive failed: exit status: 65
LOG
for failure in import lk; do
	repo="$TMP/release-fail-$failure"
	sha="$(make_release_repo "$repo")"
	if [ "$failure" = import ]; then
		if IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
			IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
			MOCK_IMPORT_FAIL=1 \
			run_release "$repo" "$TMP/fail-$failure.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
			fail "signed build succeeded despite import failure"
		fi
		need "$(cat "$TMP/fail-$failure.out")" "raw security output suppressed" "import failure message"
		forbid "$(cat "$TMP/fail-$failure.out")" "RAW_SECURITY_IMPORT_SENTINEL" "import raw output"
		forbid "$(cat "$TMP/fail-$failure.out")" "$P12_PASSWORD" "import password leak"
	else
		if IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
			IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
			MOCK_LK_FAIL=1 MOCK_LK_OUTPUT="$TMP/signed-failure.log" \
			run_release "$repo" "$TMP/fail-$failure.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
			fail "signed build succeeded despite lk failure"
		fi
		need "$(cat "$TMP/fail-$failure.out")" "raw build output suppressed" "lk failure message"
		forbid "$(cat "$TMP/fail-$failure.out")" "RAW_LK_BUILD_SENTINEL" "lk raw output"
		file_has "$TMP/fail-$failure.out" "error: [masked] does not support provisioning profiles, but provisioning profile [masked] has been manually specified." "lk failure reason"
		file_has "$TMP/fail-$failure.out" "The archive step failed: xcodebuild archive failed: exit status: 65" "lk failure step"
		for value in "$TEAM_ID" "$PROFILE_UUID" 1111111111 "Apple Distribution" 0123456789abcdef "$TMP"; do
			forbid "$(cat "$TMP/fail-$failure.out")" "$value" "lk failure report"
		done
	fi
	file_has "$TMP/security.log" "delete-keychain" "cleanup delete-keychain on $failure failure"
	if [ "$failure" = lk ]; then
		file_has "$TMP/security.log" "list-set" "cleanup search list on $failure failure"
		file_has "$TMP/security.log" "default-set" "cleanup default keychain on $failure failure"
	fi
	assert_clean_run_dir "$failure failure"
done

# Signature, embedded profile, and IPA validation failures clean up.
repo="$TMP/release-fail-codesign"
sha="$(make_release_repo "$repo")"
if IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
	IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
	MOCK_CODESIGN_FAIL=1 \
	run_release "$repo" "$TMP/fail-codesign.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "signed build succeeded despite codesign failure"
fi
need "$(cat "$TMP/fail-codesign.out")" "code signature verification failed" "codesign failure message"
forbid "$(cat "$TMP/fail-codesign.out")" "RAW_CODESIGN_SENTINEL" "codesign raw output"
file_has "$TMP/security.log" "delete-keychain" "cleanup after codesign failure"
assert_clean_run_dir "codesign failure"

repo="$TMP/release-fail-embedded"
sha="$(make_release_repo "$repo")"
if IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
	IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
	MOCK_EMBEDDED_PROFILE_PLIST_FILE="$TMP/embedded-other.plist" \
	run_release "$repo" "$TMP/fail-embedded.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
	fail "signed build accepted different embedded profile"
fi
need "$(cat "$TMP/fail-embedded.out")" "different provisioning profile" "embedded profile mismatch"
file_has "$TMP/security.log" "delete-keychain" "cleanup after embedded profile failure"
assert_clean_run_dir "embedded profile failure"

for ipa_case in "MOCK_WRONG_IPA_BUILD|CFBundleVersion" "MOCK_IPA_MISSING_APP|does not contain Payload/App.app/App"; do
	var="${ipa_case%%|*}"
	message="${ipa_case#*|}"
	repo="$TMP/release-ipa-$var"
	sha="$(make_release_repo "$repo")"
	if [ "$var" = MOCK_WRONG_IPA_BUILD ]; then
		MOCK_WRONG_IPA_BUILD=1 \
			IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
			IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
			run_release "$repo" "$TMP/ipa-fail.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1 &&
			fail "signed build accepted invalid IPA case $var"
	else
		MOCK_IPA_MISSING_APP=1 \
			IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
			IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
			run_release "$repo" "$TMP/ipa-fail.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1 &&
			fail "signed build accepted invalid IPA case $var"
	fi
	need "$(cat "$TMP/ipa-fail.out")" "$message" "IPA rejection $var"
	file_has "$TMP/security.log" "delete-keychain" "cleanup after IPA failure $var"
	assert_clean_run_dir "IPA failure $var"
done

# Extra identity edge cases fail closed after keychain creation and clean up.
for mode in zero development two; do
	repo="$TMP/release-identity-$mode"
	sha="$(make_release_repo "$repo")"
	if IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
		IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
		MOCK_IDENTITY_MODE="$mode" \
		run_release "$repo" "$TMP/identity-$mode.out" signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 1; then
		fail "signed build accepted identity mode $mode"
	fi
	if [ "$mode" = development ]; then
		need "$(cat "$TMP/identity-$mode.out")" "not an Apple Distribution certificate" "development identity rejection"
	elif [ "$mode" = two ]; then
		need "$(cat "$TMP/identity-$mode.out")" "exactly one code signing identity" "two identity rejection"
	else
		need "$(cat "$TMP/identity-$mode.out")" "exactly one code signing identity" "zero identity rejection"
	fi
	file_has "$TMP/security.log" "delete-keychain" "cleanup after identity failure $mode"
	assert_clean_run_dir "identity failure $mode"
done

# Private review custody, using only disposable files and fake CLI commands.
cat >"$TMP/release-bin/stat" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == -f && $2 == %d && -d $3 ]]
if [[ $3 == "$IOS_REVIEW_ROOT" && ${MOCK_UNMOUNTED:-0} == 0 ]]; then echo 2; else echo 1; fi
EOF
cat >"$TMP/release-bin/ditto" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == -x && $2 == -k && -f $3 ]]
mkdir -p "$4/Payload/App.app"
EOF
cat >"$TMP/release-bin/monosecret" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ $OP_SERVICE_ACCOUNT_TOKEN == TOKEN_FIXTURE && $* == *"run --profile ios_review "* ]]
echo "resolve review" >>"$REVIEW_LOG"
[[ ${MOCK_RESOLVE_FAIL:-0} == 0 ]] || exit 7
while [[ $1 != -- ]]; do shift; done
shift
export LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID=issuer LEPTOSKIT_PUBLISH_APPLE_KEY_ID=key LEPTOSKIT_PUBLISH_APPLE_KEY=PRIVATE_FIXTURE
if [[ ${MOCK_EMPTY_KEY:-0} == 1 ]]; then unset LEPTOSKIT_PUBLISH_APPLE_KEY; fi
if [[ -n ${TEST_MONOSECRET:-} ]]; then
	# A disposable env-only profile, no inherited settings, network providers or real credentials.
	exec env -i PATH="$PATH" HOME="$HOME" REVIEW_LOG="$REVIEW_LOG" SLOT="$SLOT" \
		OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID=issuer \
		LEPTOSKIT_PUBLISH_APPLE_KEY_ID=key LEPTOSKIT_PUBLISH_APPLE_KEY=PRIVATE_FIXTURE \
		"$TEST_MONOSECRET" --file "$HOME/fixture.toml" --reason "offline environment isolation test" \
		run --profile ios_review --include LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID \
		--include LEPTOSKIT_PUBLISH_APPLE_KEY_ID --include LEPTOSKIT_PUBLISH_APPLE_KEY -- "$@"
fi
exec "$@"
EOF
chmod +x "$TMP/release-bin/"{ditto,monosecret,stat}
repo="$TMP/review"
make_release_repo "$repo" 42 >/dev/null
cp "$ROOT/scripts/store-plan.sh" "$repo/scripts/"
printf 'CFBundleIdentifier=com.openbudget.app\n' >"$repo/ios/Info.plist"
git -C "$repo" add .
# Approve the reviewed tree before creating the final merge commit or run ID.
tree="$(git -C "$repo" write-tree)"
export IOS_REVIEW_MODE=submit IOS_REVIEW_TEAM_ID="$TEAM_ID" IOS_REVIEW_APP_ID=123456789
export REVIEW_LOG="$TMP/review.log"
mkdir "$TMP/private"
IOS_REVIEW_ROOT="$(cd "$TMP/private" && pwd -P)"
export IOS_REVIEW_ROOT SLOT="$IOS_REVIEW_ROOT/ios-$tree"
export IOS_REVIEW_VOLUME_ID=0123456789abcdef0123456789abcdef
approve_plan() {
	jq -n --arg tree "tree:$tree" '{app_id:"com.openbudget.app",platform:"ios",target:"ios",distribution:"app-store",
		intent:"bootstrap",shipped:null,candidate:{commit:$tree,version:"0.1.0",build:42}}' >"$TMP/request"
	STORE_PLAN_SHA256="$(shasum -a 256 <"$TMP/request" | awk '{print $1}')"
	IOS_REVIEW_LK_SHA256="$(shasum -a 256 <"$TMP/release-bin/lk" | awk '{print $1}')"
	export STORE_PLAN_SHA256 IOS_REVIEW_LK_SHA256
	mkdir -p "$IOS_REVIEW_ROOT/plans/app-store/$STORE_PLAN_SHA256"
	mv "$TMP/request" "$IOS_REVIEW_ROOT/plans/app-store/$STORE_PLAN_SHA256/request.json"
	export IOS_REVIEW_CAPTURE="ios:$tree:com.openbudget.app:0.1.0:42:$TEAM_ID:$IOS_REVIEW_APP_ID:$IOS_REVIEW_LK_SHA256:$STORE_PLAN_SHA256"
	export IOS_REVIEW_DECLARATIONS="$IOS_REVIEW_CAPTURE"
}
approve_plan
git -C "$repo" commit -qm "synthetic review fixture"
git -C "$repo" update-ref refs/remotes/origin/main HEAD
git -C "$repo" update-ref refs/tags/v0.1.0 HEAD
sha="$(git -C "$repo" rev-parse HEAD)"
export EXPECTED_SHA="$sha" EXPECTED_VERSION=0.1.0 BUILD_NUMBER=42 REVIEW_ENABLED=true LK_RELEASE_PLAN=true
export GITHUB_REF=refs/heads/main GITHUB_EVENT_NAME=workflow_run GITHUB_REPOSITORY=openbudgetfun/openbudget
export GITHUB_RUN_ID=1 GITHUB_RUN_ATTEMPT=1 GITHUB_OUTPUT="$TMP/outputs" GITHUB_EVENT_PATH="$TMP/automatic"
jq -n --arg sha "$sha" --arg repo "$GITHUB_REPOSITORY" '
	{action:"completed",repository:{full_name:$repo},workflow_run:{path:".github/workflows/release.yml",event:"push",
	head_sha:$sha,head_branch:"main",conclusion:"success",head_repository:{full_name:$repo},repository:{full_name:$repo}}}' >"$GITHUB_EVENT_PATH"
review() {
	: >"$GITHUB_OUTPUT"
	run_release "$repo" "$TMP/review.out" "$@"
}
reject_review() {
	if review "$@"; then fail "unexpected review success for $1"; fi
	for bad in RAW_APPLE_SENTINEL TOKEN_FIXTURE PRIVATE_FIXTURE; do file_lacks "$TMP/review.out" "$bad" "review redaction"; done
	assert_clean_run_dir "failed $1"
}
review_sign() {
	IOS_TEAM_ID="$TEAM_ID" IOS_DISTRIBUTION_CERTIFICATE_P12="$P12_B64" \
		IOS_DISTRIBUTION_CERTIFICATE_PASSWORD="$P12_PASSWORD" IOS_PROVISIONING_PROFILE="$PROFILE_B64" \
		review signed-build --sha "$sha" --version 0.1.0 --app-name openbudget_kit --bundle-id com.openbudget.app --build-number 42
}
IOS_REVIEW_ROOT="$TMP/absent" reject_review check-custody
[[ ! -e $TMP/absent ]] || fail "missing root was recreated"
reject_review check-custody
printf '%s\n' "$IOS_REVIEW_VOLUME_ID" >"$IOS_REVIEW_ROOT/.openbudget-ios-volume"
MOCK_UNMOUNTED=1 reject_review check-custody
IOS_REVIEW_VOLUME_ID=ffffffffffffffffffffffffffffffff reject_review check-custody
ln -s "$IOS_REVIEW_ROOT" "$TMP/linked-volume"
IOS_REVIEW_ROOT="$TMP/linked-volume" reject_review check-custody
IOS_REVIEW_CAPTURE="${IOS_REVIEW_CAPTURE/$tree/$sha}" reject_review check-custody
IOS_REVIEW_CAPTURE="${IOS_REVIEW_CAPTURE/ios:/android:}" reject_review check-custody
IOS_REVIEW_CAPTURE="${IOS_REVIEW_CAPTURE/:42:/:43:}" reject_review check-custody
IOS_REVIEW_APP_ID=222 reject_review check-custody
IOS_REVIEW_TEAM_ID=XXXXXXXXXX reject_review check-custody
GITHUB_EVENT_NAME=workflow_dispatch reject_review check-custody
LK_RELEASE_PLAN=false reject_review check-custody
STORE_PLAN_SHA256='' reject_review check-custody
IOS_REVIEW_LK_SHA256="$STORE_PLAN_SHA256" reject_review check-custody
MOCK_ROUTE=ota reject_review check-custody
[[ ! -e $SLOT ]] || fail "unapproved capture created release state"
review check-custody
[[ $(cat "$SLOT/source") == "$IOS_REVIEW_CAPTURE:$sha" ]] || fail "wrong final commit binding"
file_has "$GITHUB_OUTPUT" "sign=true" "initial capture"
review_sign || {
	cat "$TMP/review.out" >&2
	fail "private signing failed"
}
assert_clean_run_dir "private signing"
ipa="$SLOT/custody/signed.ipa"
cmp "$ipa" "$repo/.leptoskit/release/ios/openbudget_kit-0.1.0.ipa"
[[ -d $SLOT/custody/ready ]] || fail "missing private ready marker"
if review_sign; then fail "signed replacement bytes"; fi
[[ ! -s $TMP/lk.log ]] || fail "duplicate signing invoked lk"
review check-custody
file_has "$GITHUB_OUTPUT" "sign=false" "duplicate capture"
export MOCK_IPA_FIXTURE="$repo/.leptoskit/release/ios/.ipa-fixture"
digest="$(shasum -a 256 "$ipa" | awk '{print $1}')"
exact="$IOS_REVIEW_CAPTURE:$sha:$digest"
[[ $(cat "$SLOT/custody/identity") == "$exact" ]] || fail "missing final SHA or original digest"
: >"$REVIEW_LOG"
IOS_REVIEW_MODE=off reject_review review-preflight
IOS_REVIEW_MODE=resume reject_review review-preflight
IOS_REVIEW_DECLARATIONS=wrong reject_review review-preflight
IOS_REVIEW_DECLARATIONS="${IOS_REVIEW_CAPTURE/$tree/$sha}" reject_review review-preflight
IOS_REVIEW_DECLARATIONS="${IOS_REVIEW_CAPTURE/com.openbudget.app/wrong}" reject_review review-preflight
IOS_REVIEW_DECLARATIONS="${IOS_REVIEW_CAPTURE/0.1.0/0.1.1}" reject_review review-preflight
IOS_REVIEW_DECLARATIONS="${exact%:*}:wrong" reject_review review-preflight
IOS_REVIEW_APP_ID=invalid reject_review review-preflight
BUILD_NUMBER=41 reject_review review-preflight
LK_RELEASE_PLAN=false reject_review review-preflight
STORE_PLAN_SHA256='' reject_review review-preflight
GITHUB_EVENT_NAME=workflow_dispatch reject_review review-preflight
OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE reject_review review-preflight
LEPTOSKIT_PUBLISH_APPLE_KEY=PRIVATE_FIXTURE reject_review review-preflight
[[ ! -s $REVIEW_LOG ]] || fail "disabled or unapproved review reached CLI"
MOCK_ROUTE=ota reject_review review-preflight
MOCK_ROUTE=reject reject_review review-preflight
MOCK_CODESIGN_FAIL=1 reject_review review-preflight
MOCK_TEAM=wrong reject_review review-preflight
MOCK_AUTHORITY=Development reject_review review-preflight
MOCK_EMBEDDED_PROFILE_PLIST_FILE="$TMP/profile-enterprise.plist" reject_review review-preflight
need "$(cat "$TMP/review.out")" "enterprise profile" "enterprise profile review rejection"
MOCK_PREFLIGHT_FAIL=1 reject_review review-preflight
file_lacks "$REVIEW_LOG" "resolve review" "failed preflight cannot read credentials"
preflight_review() {
	review review-preflight || {
		cat "$TMP/review.out" >&2
		fail "review preflight failed"
	}
	REVIEW_RECEIPT="$(sed -n 's/^receipt=//p' "$GITHUB_OUTPUT")"
	[[ $REVIEW_RECEIPT =~ ^[0-9a-f]{64}$ ]] || fail "missing review receipt"
	export REVIEW_RECEIPT
	assert_clean_run_dir "review preflight"
}
preflight_review
expected="publish apple --platform ios --artifact $ipa --sha256 $digest --team-id $TEAM_ID --app-id $IOS_REVIEW_APP_ID --bundle-id com.openbudget.app --marketing-version 0.1.0 --build-number 42"
file_has "$REVIEW_LOG" "$expected --preflight" "exact credential-free Apple arguments"
reject_review review-submit
GITHUB_RUN_ATTEMPT=2 OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE reject_review review-submit
chmod 600 "$ipa"
printf 'replaced bytes\n' >"$ipa"
OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE reject_review review-submit
cp "$repo/.leptoskit/release/ios/openbudget_kit-0.1.0.ipa" "$ipa"
chmod 400 "$ipa"
[[ ! -e $SLOT/attempted ]] || fail "claim before digest and receipt verification"
file_lacks "$REVIEW_LOG" "resolve review" "secret read before complete approval"
MOCK_RESOLVE_FAIL=1 OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE reject_review review-submit
MOCK_EMPTY_KEY=1 OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE reject_review review-submit
[[ ! -e $SLOT/attempted ]] || fail "missing credentials stranded the initial upload"
file_lacks "$REVIEW_LOG" "--submit" "failed resolution cannot reach Apple"
OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE MOCK_UPLOAD_FAIL=1 reject_review review-submit
file_has "$REVIEW_LOG" "$expected --submit --declarations-confirmed" "first delivery"
[[ -d $SLOT/attempted && ! -e $SLOT/submitted ]] || fail "lost ambiguous upload claim"
[[ $(cat "$SLOT/attempted/identity") == "$exact" ]] || fail "missing original attempt digest"
OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE reject_review review-submit # stale initial receipt cannot upload twice
export GITHUB_RUN_ID=2
chmod 600 "$ipa"
printf 'different bytes\n' >"$ipa"
reject_review review-preflight
cp "$repo/.leptoskit/release/ios/openbudget_kit-0.1.0.ipa" "$ipa"
chmod 400 "$ipa"
review check-custody
file_has "$GITHUB_OUTPUT" "sign=false" "no signing after ambiguous upload"
IOS_REVIEW_APP_ID=222 IOS_REVIEW_DECLARATIONS="${IOS_REVIEW_DECLARATIONS%:*}:222" reject_review review-preflight
IOS_REVIEW_MODE=resume reject_review review-preflight
IOS_REVIEW_MODE=resume IOS_REVIEW_DECLARATIONS="$exact" preflight_review
MOCK_RESOLVE_FAIL=1 OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE reject_review review-submit
file_lacks "$REVIEW_LOG" "--resume" "credential failure must stop before calling Apple"
export GITHUB_RUN_ATTEMPT=2
preflight_review
OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE review review-submit
file_has "$REVIEW_LOG" "$expected --submit --declarations-confirmed --resume" "resume without upload"
[[ -d $SLOT/submitted ]] || fail "missing submission marker"
export GITHUB_RUN_ID=3
review review-preflight
[[ ! -s $GITHUB_OUTPUT ]] || fail "duplicate review received authorization"
[[ $(grep -Fc 'resolve review' "$REVIEW_LOG") == 5 ]] || fail "duplicate credential read"
[[ $(grep -c -- '--declarations-confirmed$' "$REVIEW_LOG") == 1 ]] || fail "duplicate upload"
printf 'Private IPA custody, declaration, preflight, credential and cross-run resume tests passed.\n'

# A separate reviewed tree goes straight from merge to delivery. The owner
# inputs are final before commit and the volume contains no per-release state.
printf 'another approved release\n' >"$repo/notes"
git -C "$repo" add notes
tree="$(git -C "$repo" write-tree)"
approve_plan
export SLOT="$IOS_REVIEW_ROOT/ios-$tree"
[[ ! -e $SLOT ]] || fail "expected a fresh tree"
git -C "$repo" commit -qm "preapproved synthetic merge"
sha="$(git -C "$repo" rev-parse HEAD)"
git -C "$repo" update-ref refs/remotes/origin/main HEAD
git -C "$repo" update-ref refs/tags/v0.1.0 HEAD
export EXPECTED_SHA="$sha" GITHUB_RUN_ID=4 GITHUB_RUN_ATTEMPT=1
jq --arg sha "$sha" '.workflow_run.head_sha=$sha' "$GITHUB_EVENT_PATH" >"$TMP/event.new"
mv "$TMP/event.new" "$GITHUB_EVENT_PATH"
: >"$REVIEW_LOG"
review check-custody
review_sign
preflight_review
if command -v monosecret >/dev/null 2>&1; then
	# Replace all remote providers with a disposable environment-only profile.
	{
		printf '[project]\nname = "offline_review"\nrevision = "1.0"\n'
		sed -e '/^ref =/d' -e 's/providers = \["openbudget_1password"\]/providers = ["env"]/' <<<"$review_profile"
	} >"$TMP/home/fixture.toml"
	file_lacks "$TMP/home/fixture.toml" '1password' "no live backend in smoke test"
	TEST_MONOSECRET="$(command -v monosecret)" OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE review review-submit ||
		{
			cat "$TMP/review.out" >&2
			fail "env-only MonoSecret child failed"
		}
	printf 'Real %s env-only fixture passed with scrubbed provider token and mock Apple CLI.\n' "$(monosecret --version)"
else
	OP_SERVICE_ACCOUNT_TOKEN=TOKEN_FIXTURE review review-submit
fi
[[ -d $SLOT/submitted && $(grep -c -- '--declarations-confirmed$' "$REVIEW_LOG") == 1 ]] ||
	fail "expected one automatic delivery"
file_lacks "$REVIEW_LOG" "--resume" "fresh preapproved upload"
file_lacks "$TMP/review.out" "PRIVATE_FIXTURE" "credential scrubbing"
file_lacks "$TMP/review.out" "TOKEN_FIXTURE" "token scrubbing"
# The same reviewed tree cannot reopen its slot under another final commit.
git -C "$repo" commit --allow-empty -qm "replayed reviewed tree"
git -C "$repo" update-ref refs/remotes/origin/main HEAD
git -C "$repo" update-ref refs/tags/v0.1.0 HEAD
EXPECTED_SHA="$(git -C "$repo" rev-parse HEAD)"
jq --arg sha "$EXPECTED_SHA" '.workflow_run.head_sha=$sha' "$GITHUB_EVENT_PATH" >"$TMP/event.new"
mv "$TMP/event.new" "$GITHUB_EVENT_PATH"
reject_review check-custody
file_has "$TMP/review.out" "conflicting release binding" "same-tree replay"
printf 'Pre-merge tree approval, automatic private capture, submission and replay tests passed.\n'
printf 'iOS store tests passed\n'
