#!/usr/bin/env bash
# Builds and validates OpenBudget iOS releases from an immutable verified source.
#
# `dry-run` is unsigned and credential-free. `signed-build` uses an ephemeral
# signing keychain and an isolated provisioning profile, validates the archive
# and IPA, and cleans up. Neither command uploads or submits to any store.
set -euo pipefail

# Never pass the service token to source checks, the planner or Apple.
case "${1:-}" in
review-submit | review-preflight | check-custody)
	if [[ $1 != review-submit && -n ${OP_SERVICE_ACCOUNT_TOKEN:-} ]]; then
		echo "preflight must be credential-free" >&2
		exit 1
	fi
	review_token="${OP_SERVICE_ACCOUNT_TOKEN:-}"
	unset OP_SERVICE_ACCOUNT_TOKEN
	if [[ -n ${IOS_TEAM_ID:-}${IOS_DISTRIBUTION_CERTIFICATE_P12:-}${IOS_DISTRIBUTION_CERTIFICATE_PASSWORD:-}${IOS_PROVISIONING_PROFILE:-} ||
		-n ${LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID:-}${LEPTOSKIT_PUBLISH_APPLE_KEY_ID:-}${LEPTOSKIT_PUBLISH_APPLE_KEY:-} ]]; then
		echo "unexpected ambient signing or Apple credentials" >&2
		exit 1
	fi
	;;
esac

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(git rev-parse --show-toplevel 2>/dev/null || true)"
if [ -z "$root" ]; then
	root="$(cd "$script_dir/../../.." && pwd)"
fi
cd "$root"

BUNDLE_ID_VALUE=com.openbudget.app
# Resolve the macOS system utility directly so PATH changes made by build tools
# or fixtures cannot shadow profile validation.
readonly SYSTEM_PLUTIL=/usr/bin/plutil
work_dir=""
keychain_path=""
keychain_created=false
keychain_list_modified=false
default_keychain_modified=false
original_keychains=()
original_default_keychain=""
profile_installed=false
installed_profile=""
p12_file=""
profile_file=""
profile_plist_file=""
embedded_profile_plist_file=""

die() {
	printf 'error: %s\n' "$*" >&2
	exit 1
}

usage() {
	cat >&2 <<'EOF'
usage: release.sh dry-run --sha <40-hex> --version <X.Y.Z> --app-name <name> --bundle-id <id> --build-number <n>
       release.sh signed-build --sha <40-hex> --version <X.Y.Z> --app-name <name> --bundle-id <id> --build-number <n>
       release.sh check-custody | review-preflight | review-submit
EOF
}

cleanup_signing() {
	local rc=0
	if [ "$keychain_list_modified" = true ]; then
		if [ "${#original_keychains[@]}" -gt 0 ]; then
			if security list-keychains -d user -s "${original_keychains[@]}" >/dev/null 2>&1; then
				keychain_list_modified=false
			else
				rc=1
			fi
		else
			if security list-keychains -d user -s >/dev/null 2>&1; then
				keychain_list_modified=false
			else
				rc=1
			fi
		fi
	fi
	if [ "$default_keychain_modified" = true ] && [ -n "$original_default_keychain" ]; then
		if security default-keychain -d user -s "$original_default_keychain" >/dev/null 2>&1; then
			default_keychain_modified=false
		else
			rc=1
		fi
	fi
	if [ "$keychain_created" = true ]; then
		if security delete-keychain "$keychain_path" >/dev/null 2>&1; then
			keychain_created=false
		else
			rc=1
		fi
	fi
	if [ "$profile_installed" = true ] && [ -n "$installed_profile" ]; then
		rm -f "$installed_profile" 2>/dev/null || rc=1
		profile_installed=false
	fi
	if [ -n "$p12_file" ]; then rm -f "$p12_file" 2>/dev/null || rc=1; fi
	if [ -n "$profile_file" ]; then rm -f "$profile_file" 2>/dev/null || rc=1; fi
	if [ -n "$profile_plist_file" ]; then rm -f "$profile_plist_file" 2>/dev/null || rc=1; fi
	if [ -n "$embedded_profile_plist_file" ]; then rm -f "$embedded_profile_plist_file" 2>/dev/null || rc=1; fi
	return "$rc"
}

cleanup_all() {
	local rc=$?
	set +e
	cleanup_signing
	if [ -n "$work_dir" ] && [ -d "$work_dir" ]; then
		rm -rf "$work_dir"
	fi
	exit "$rc"
}

# Explains a failed signed build in a public workflow log. The raw log never leaves
# the private work directory: build-diagnostics.awk prints only fixed words it
# recognises. Each known value is passed to it as well, as a second mask.
explain_build_failure() {
	local log="$1" signer="$2" names="$work_dir/public-names.txt" report
	shift 2
	# Names already public in this checkout: locked crates and tracked sources.
	{
		sed -n 's/^name = "\(.*\)"$/\1/p' Cargo.lock
		git ls-files -- '*.rs' '*.swift' | sed 's|.*/||'
	} >"$names" 2>/dev/null || true
	# An awk error could quote its input, so it is dropped and only said to have happened.
	if report="$(LC_ALL=C DIAGNOSTIC_SIGNER="$signer" DIAGNOSTIC_SECRETS="$(printf '%s\n' "$@")" \
		awk -f "$script_dir/build-diagnostics.awk" "$names" "$log" 2>/dev/null)"; then
		printf 'What the build reported, with everything unrecognised masked:\n%s\n' "$report" >&2
	else
		echo "The build log could not be summarised safely." >&2
	fi
}

toml_value() {
	awk -v section="$2" -v key="$3" '
		{
			line = $0
			sub(/[[:space:]]*#.*/, "", line)
			gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
			if (line ~ /^\[/) {
				in_section = (line == section)
				next
			}
			if (!in_section) next
			eq = index(line, "=")
			if (eq == 0) next
			name = substr(line, 1, eq - 1)
			gsub(/[[:space:]]+$/, "", name)
			if (name != key) next
			value = substr(line, eq + 1)
			gsub(/^[[:space:]]+|[[:space:]]+$/, "", value)
			if (substr(value, 1, 1) == "\"") {
				value = substr(value, 2)
				sub(/".*/, "", value)
			} else if (substr(value, 1, 1) == "\047") {
				value = substr(value, 2)
				sub(/\047.*/, "", value)
			}
			print value
			found = 1
			exit
		}
		END { if (!found) exit 1 }
	' "$1"
}

plist_raw() {
	"$SYSTEM_PLUTIL" -extract "$2" raw -expect string -o - "$1" 2>/dev/null
}

parse_common_args() {
	COMMON_SHA=""
	COMMON_VERSION=""
	COMMON_APP_NAME=""
	COMMON_BUNDLE_ID=""
	COMMON_BUILD_NUMBER=""
	while [ "$#" -gt 0 ]; do
		case "$1" in
		--sha)
			[ "$#" -ge 2 ] || die "--sha requires a value"
			COMMON_SHA="$2"
			shift 2
			;;
		--version)
			[ "$#" -ge 2 ] || die "--version requires a value"
			COMMON_VERSION="$2"
			shift 2
			;;
		--app-name)
			[ "$#" -ge 2 ] || die "--app-name requires a value"
			COMMON_APP_NAME="$2"
			shift 2
			;;
		--bundle-id)
			[ "$#" -ge 2 ] || die "--bundle-id requires a value"
			COMMON_BUNDLE_ID="$2"
			shift 2
			;;
		--build-number)
			[ "$#" -ge 2 ] || die "--build-number requires a value"
			COMMON_BUILD_NUMBER="$2"
			shift 2
			;;
		*) die "unknown argument: $1" ;;
		esac
	done
}

validate_common_args() {
	[[ "$COMMON_SHA" =~ ^[0-9a-f]{40}$ ]] ||
		die "expected commit must be a lowercase 40-character SHA"
	[[ "$COMMON_VERSION" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
		die "expected version must be a stable X.Y.Z version"
	[[ "$COMMON_APP_NAME" =~ ^[A-Za-z0-9._-]+$ ]] ||
		die "app name must be a simple non-empty name"
	[ "$COMMON_BUNDLE_ID" = "$BUNDLE_ID_VALUE" ] ||
		die "expected bundle ID must be $BUNDLE_ID_VALUE"
	[[ "$COMMON_BUILD_NUMBER" =~ ^[1-9][0-9]*$ ]] ||
		die "build number must be a positive integer"
}

verify_source() {
	local head_sha app_version app_name bundle_id build_number checker metadata
	head_sha="$(git rev-parse HEAD)" || die "could not resolve checked-out commit"
	[ "$head_sha" = "$COMMON_SHA" ] ||
		die "checked out commit $head_sha does not match expected $COMMON_SHA"
	[ -z "$(git status --porcelain --untracked-files=no)" ] ||
		die "working tree has tracked modifications; refusing non-immutable source"
	checker="$root/scripts/check-release-version.sh"
	[ -f "$checker" ] || die "scripts/check-release-version.sh is missing"
	metadata="$(bash "$checker" --root "$root" --format values)" ||
		die "release version metadata check failed"
	read -r app_version build_number <<<"$metadata"
	[ -n "$app_version" ] && [ -n "$build_number" ] ||
		die "release version metadata is invalid"
	[ "$app_version" = "$COMMON_VERSION" ] ||
		die "leptoskit.toml [app].version $app_version does not match expected $COMMON_VERSION"
	[ "$build_number" = "$COMMON_BUILD_NUMBER" ] ||
		die "build.json build $build_number does not match expected $COMMON_BUILD_NUMBER"
	app_name="$(toml_value leptoskit.toml '[app]' name)" ||
		die "leptoskit.toml is missing [app].name"
	bundle_id="$(toml_value leptoskit.toml '[native]' package_id)" ||
		die "leptoskit.toml is missing [native].package_id"
	[ "$app_name" = "$COMMON_APP_NAME" ] ||
		die "leptoskit.toml [app].name $app_name does not match expected $COMMON_APP_NAME"
	[ "$bundle_id" = "$COMMON_BUNDLE_ID" ] ||
		die "leptoskit.toml [native].package_id $bundle_id does not match expected $COMMON_BUNDLE_ID"
}

verify_bundle_plist() {
	local plist="$1" label="$2" bundle_id="$3" version="$4" build="$5"
	local actual_bundle actual_version actual_build executable
	[ -f "$plist" ] || die "$label is missing Info.plist at $plist"
	"$SYSTEM_PLUTIL" -lint "$plist" >/dev/null 2>&1 ||
		die "$label Info.plist is not a valid property list"
	actual_bundle="$(plist_raw "$plist" CFBundleIdentifier)" ||
		die "$label Info.plist is missing CFBundleIdentifier"
	actual_version="$(plist_raw "$plist" CFBundleShortVersionString)" ||
		die "$label Info.plist is missing CFBundleShortVersionString"
	actual_build="$(plist_raw "$plist" CFBundleVersion)" ||
		die "$label Info.plist is missing CFBundleVersion"
	executable="$(plist_raw "$plist" CFBundleExecutable)" ||
		die "$label Info.plist is missing CFBundleExecutable"
	[ "$actual_bundle" = "$bundle_id" ] ||
		die "$label CFBundleIdentifier is $actual_bundle, expected $bundle_id"
	[ "$actual_version" = "$version" ] ||
		die "$label CFBundleShortVersionString is $actual_version, expected $version"
	[ "$actual_build" = "$build" ] ||
		die "$label CFBundleVersion is $actual_build, expected $build"
	[ "$executable" = "App" ] ||
		die "$label CFBundleExecutable is $executable, expected App"
}

verify_project() {
	local bundle_id="$1" version="$2"
	local project=".leptoskit/ios/Host.xcodeproj/project.pbxproj"
	local scheme=".leptoskit/ios/Host.xcodeproj/xcshareddata/xcschemes/App.xcscheme"
	local generated_info=".leptoskit/ios/Info.plist"
	local owned_info="ios/Info.plist"
	local path
	for path in "$project" "$scheme" "$generated_info" "$owned_info"; do
		[ -f "$path" ] || die "generated Xcode build is missing $path"
	done
	grep -Fq 'PRODUCT_NAME = App;' "$project" ||
		die "generated Host.xcodeproj does not build product App"
	grep -Fq "PRODUCT_BUNDLE_IDENTIFIER = $bundle_id;" "$project" ||
		die "generated Host.xcodeproj does not set PRODUCT_BUNDLE_IDENTIFIER = $bundle_id"
	grep -Fq "MARKETING_VERSION = $version;" "$project" ||
		die "generated Host.xcodeproj does not set MARKETING_VERSION = $version"
	grep -Fq '.leptoskit/ios/Info.plist' "$project" ||
		die "generated Host.xcodeproj does not use .leptoskit/ios/Info.plist"
	if ! grep -Fq 'BuildableName="App.app"' "$scheme" &&
		! grep -Fq 'BuildableName = "App.app"' "$scheme"; then
		die "generated App scheme does not build App.app"
	fi
	if ! grep -Fq 'BlueprintName="App"' "$scheme" &&
		! grep -Fq 'BlueprintName = "App"' "$scheme"; then
		die "generated App scheme does not reference the App target"
	fi
	"$SYSTEM_PLUTIL" -lint "$generated_info" >/dev/null 2>&1 ||
		die "generated .leptoskit/ios/Info.plist is not a valid property list"
	local generated_bundle generated_version_key generated_build_key generated_executable owned_bundle
	generated_bundle="$(plist_raw "$generated_info" CFBundleIdentifier)" ||
		die "generated Info.plist is missing CFBundleIdentifier"
	generated_version_key="$(plist_raw "$generated_info" CFBundleShortVersionString)" ||
		die "generated Info.plist is missing CFBundleShortVersionString"
	generated_build_key="$(plist_raw "$generated_info" CFBundleVersion)" ||
		die "generated Info.plist is missing CFBundleVersion"
	generated_executable="$(plist_raw "$generated_info" CFBundleExecutable)" ||
		die "generated Info.plist is missing CFBundleExecutable"
	[ "$generated_bundle" = "$bundle_id" ] ||
		die "generated Info.plist CFBundleIdentifier is $generated_bundle, expected $bundle_id"
	[ "$generated_version_key" = "\$(MARKETING_VERSION)" ] ||
		die "generated Info.plist does not take CFBundleShortVersionString from MARKETING_VERSION"
	[ "$generated_build_key" = "\$(CURRENT_PROJECT_VERSION)" ] ||
		die "generated Info.plist does not take CFBundleVersion from CURRENT_PROJECT_VERSION"
	[ "$generated_executable" = "App" ] ||
		die "generated Info.plist CFBundleExecutable must be App"
	"$SYSTEM_PLUTIL" -lint "$owned_info" >/dev/null 2>&1 ||
		die "ios/Info.plist is not a valid property list"
	owned_bundle="$(plist_raw "$owned_info" CFBundleIdentifier)" ||
		die "ios/Info.plist is missing CFBundleIdentifier"
	[ "$owned_bundle" = "$bundle_id" ] ||
		die "ios/Info.plist CFBundleIdentifier must be $bundle_id"
	printf 'Verified generated Xcode project Host.xcodeproj (scheme App, bundle %s, version %s).\n' \
		"$bundle_id" "$version"
}

verify_profile() {
	local plist_path="$1" team_id="$2" bundle_id="$3" label="$4"
	local uuid team_type team_count team_value expected_application application task_allow expiration now
	"$SYSTEM_PLUTIL" -lint "$plist_path" >/dev/null 2>&1 ||
		die "$label is not a valid property list"
	uuid="$(plist_raw "$plist_path" UUID)" || die "$label is missing UUID"
	[[ "$uuid" =~ ^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$ ]] ||
		die "$label UUID is malformed"
	team_type="$("$SYSTEM_PLUTIL" -type TeamIdentifier "$plist_path" 2>/dev/null)" ||
		die "$label is missing TeamIdentifier"
	[ "$team_type" = array ] || die "$label TeamIdentifier must be an array"
	team_count="$("$SYSTEM_PLUTIL" -extract TeamIdentifier raw -expect array -o - "$plist_path" 2>/dev/null)" ||
		die "$label TeamIdentifier must be an array"
	[ "$team_count" = 1 ] || die "$label TeamIdentifier must identify exactly one Apple team"
	team_value="$("$SYSTEM_PLUTIL" -extract TeamIdentifier.0 raw -expect string -o - "$plist_path" 2>/dev/null)" ||
		die "$label TeamIdentifier must contain a team ID string"
	[ "$team_value" = "$team_id" ] || die "$label is not for the expected Apple team"
	expected_application="$team_id.$bundle_id"
	application="$(plist_raw "$plist_path" "Entitlements.application-identifier")" ||
		die "$label is missing application-identifier entitlement"
	[ "$application" = "$expected_application" ] ||
		die "$label application-identifier does not match the expected team and bundle ID"
	if "$SYSTEM_PLUTIL" -type Entitlements.get-task-allow "$plist_path" >/dev/null 2>&1; then
		task_allow="$("$SYSTEM_PLUTIL" -extract Entitlements.get-task-allow raw -expect bool -o - "$plist_path" 2>/dev/null)" ||
			die "$label get-task-allow entitlement is not a boolean"
		[ "$task_allow" = false ] ||
			die "$label must be an App Store distribution profile (get-task-allow is true)"
	fi
	if "$SYSTEM_PLUTIL" -type ProvisionedDevices "$plist_path" >/dev/null 2>&1; then
		die "$label must not be a development or ad hoc profile with ProvisionedDevices"
	fi
	expiration="$("$SYSTEM_PLUTIL" -extract ExpirationDate raw -expect date -o - "$plist_path" 2>/dev/null)" ||
		die "$label is missing ExpirationDate"
	[[ "$expiration" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ ]] ||
		die "$label ExpirationDate is malformed"
	now="$(/bin/date -u +%Y-%m-%dT%H:%M:%SZ)"
	[[ "$expiration" > "$now" ]] || die "$label is expired"
	printf '%s\n' "$uuid"
}

verify_app() {
	local app_path="$1" bundle_id="$2" version="$3" build="$4" label="$5"
	[ -d "$app_path" ] || die "$label bundle is missing $app_path"
	verify_bundle_plist "$app_path/Info.plist" "$label" "$bundle_id" "$version" "$build"
	[ -x "$app_path/App" ] || die "$label is missing executable App at $app_path/App"
	printf 'Verified %s App.app (bundle %s, version %s, build %s).\n' \
		"$label" "$bundle_id" "$version" "$build"
}

verify_ipa() {
	local ipa_path="$1" bundle_id="$2" version="$3" build="$4"
	local entries_file="$work_dir/ipa-entries.txt"
	local ipa_info="$work_dir/ipa-Info.plist"
	[ -f "$ipa_path" ] || die "exported IPA is missing $ipa_path"
	unzip -Z1 "$ipa_path" >"$entries_file" 2>/dev/null ||
		die "exported IPA is not a readable zip archive"
	if grep -Eq '(^/|(^|/)\.\.(/|$))' "$entries_file"; then
		die "exported IPA contains an unsafe path"
	fi
	grep -Fxq 'Payload/App.app/Info.plist' "$entries_file" ||
		die "exported IPA does not contain Payload/App.app/Info.plist"
	grep -Fxq 'Payload/App.app/App' "$entries_file" ||
		die "exported IPA does not contain Payload/App.app/App"
	unzip -p "$ipa_path" 'Payload/App.app/Info.plist' >"$ipa_info" 2>/dev/null ||
		die "could not read exported IPA Info.plist"
	verify_bundle_plist "$ipa_info" "exported IPA" "$bundle_id" "$version" "$build"
	printf 'Verified exported IPA %s (bundle %s, version %s, build %s).\n' \
		"$(basename "$ipa_path")" "$bundle_id" "$version" "$build"
}

cmd_dry_run() {
	parse_common_args "$@"
	validate_common_args
	verify_source
	work_dir="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/openbudget-ios.XXXXXXXX")" ||
		die "could not create a private work directory"
	chmod 700 "$work_dir"
	local log_file="$work_dir/lk-dry-run.log"
	if ! env -u LD -u LDPLUSPLUS \
		lk build --release --platform ios --app-target ios --unsigned --build-number "$COMMON_BUILD_NUMBER" \
		>"$log_file" 2>&1; then
		cat "$log_file" >&2
		die "unsigned iOS dry-run build failed"
	fi
	verify_project "$COMMON_BUNDLE_ID" "$COMMON_VERSION"
	local app_path=".leptoskit/ios/build/Build/Products/Release-iphoneos/App.app"
	verify_app "$app_path" "$COMMON_BUNDLE_ID" "$COMMON_VERSION" "$COMMON_BUILD_NUMBER" "built app"
	printf 'Dry run passed: OpenBudget %s (%s) build %s; no credentials were used and nothing was uploaded.\n' \
		"$COMMON_VERSION" "$COMMON_BUNDLE_ID" "$COMMON_BUILD_NUMBER"
}

# Validate the owner-provisioned mount before creating any release state.
# A leftover directory at an unmounted path must never become a new store.
verify_volume() {
	local volume="${IOS_REVIEW_ROOT:?missing protected review volume}" device parent pin
	[[ $volume == /* && -d $volume && $(cd "$volume" && pwd -P) == "$volume" &&
	$volume != "$root" && $volume != "$root/"* && $volume != / ]] ||
		die "missing or unsafe private review volume"
	device="$(stat -f %d "$volume")"
	parent="$(stat -f %d "$volume/..")"
	[[ $device =~ ^[0-9]+$ && $parent =~ ^[0-9]+$ && $device != "$parent" ]] ||
		die "private review volume is not mounted"
	pin="$volume/.openbudget-ios-volume"
	[[ ${IOS_REVIEW_VOLUME_ID:-} =~ ^[0-9a-f]{32}$ && -f $pin && ! -L $pin &&
		$(cat "$pin") == "$IOS_REVIEW_VOLUME_ID" ]] || die "private review volume identity mismatch"
}

review_slot() {
	local tree
	[[ ${GITHUB_REPOSITORY:-} == openbudgetfun/openbudget && ${GITHUB_REF:-} == refs/heads/main &&
		${GITHUB_EVENT_NAME:-} == workflow_run && ${LK_RELEASE_PLAN:-} == true ]] ||
		die "review requires a trusted automatic release with planning enabled"
	jq -e --arg sha "$COMMON_SHA" --arg repo "$GITHUB_REPOSITORY" '
		.action == "completed" and .repository.full_name == $repo and
		(.workflow_run | .path == ".github/workflows/release.yml" and .event == "push"
			and .conclusion == "success" and .head_branch == "main" and .head_sha == $sha
			and .head_repository.full_name == $repo and .repository.full_name == $repo)
	' "$GITHUB_EVENT_PATH" >/dev/null || die "invalid review workflow origin"
	git merge-base --is-ancestor "$COMMON_SHA" refs/remotes/origin/main ||
		die "review requires a main commit"
	[[ $(git rev-parse --verify "refs/tags/v$COMMON_VERSION^{commit}") == "$COMMON_SHA" ]] ||
		die "review tag mismatch"
	tree="$(git rev-parse --verify 'HEAD^{tree}')"
	[[ $tree =~ ^[0-9a-f]{40}$ && ${IOS_REVIEW_TEAM_ID:-} =~ ^[A-Z0-9]{10}$ &&
		${IOS_REVIEW_APP_ID:-} =~ ^[1-9][0-9]*$ ]] || die "invalid release tree, team or Apple app ID"
	approval="ios:$tree:$BUNDLE_ID_VALUE:$COMMON_VERSION:$COMMON_BUILD_NUMBER:$IOS_REVIEW_TEAM_ID:$IOS_REVIEW_APP_ID"
	[[ ${STORE_PLAN_SHA256:-} =~ ^[0-9a-f]{64}$ && ! $STORE_PLAN_SHA256 =~ ^0+$ &&
		${IOS_REVIEW_LK_SHA256:-} =~ ^[0-9a-f]{64}$ && ! $IOS_REVIEW_LK_SHA256 =~ ^0+$ ]] ||
		die "missing request or LeptosKit pin"
	review_lk="$(command -v lk)" || die "missing protected LeptosKit"
	[[ $review_lk == /* && -f $review_lk && ! -L $review_lk &&
		$review_lk != "$root/"* && $review_lk != "${RUNNER_TEMP:?}/"* &&
		$(ipa_digest "$review_lk") == "$IOS_REVIEW_LK_SHA256" ]] || die "untrusted LeptosKit binary"
	approval="$approval:$IOS_REVIEW_LK_SHA256:$STORE_PLAN_SHA256"
	release_key="$approval:$COMMON_SHA"
	verify_volume
	# One reviewed tree can bind to only one final commit and Apple identity.
	slot="$IOS_REVIEW_ROOT/ios-$tree"
	custody="$slot/custody"
	if [[ ${1:-} == capture ]]; then
		[[ ${IOS_REVIEW_CAPTURE:-} == "$approval" ]] || die "capture not approved for this release tree"
		bash scripts/store-plan.sh ios app-store "$IOS_REVIEW_ROOT" "$review_lk"
		if [[ ! -e $slot && ! -L $slot ]]; then
			umask 077
			mkdir "$slot" || die "could not reserve private release directory"
			printf '%s\n' "$release_key" >"$slot/source"
			chmod 400 "$slot/source"
		fi
	fi
	[[ -d $slot && ! -L $slot && -f $slot/source && ! -L $slot/source &&
		$(cat "$slot/source") == "$release_key" ]] || die "missing or conflicting release binding"
}

review_source() {
	COMMON_SHA="${EXPECTED_SHA:?}"
	COMMON_VERSION="${EXPECTED_VERSION:?}"
	COMMON_BUILD_NUMBER="${BUILD_NUMBER:?}"
	COMMON_BUNDLE_ID="$BUNDLE_ID_VALUE"
	COMMON_APP_NAME=openbudget_kit
	validate_common_args
	verify_source
}

cmd_check_custody() {
	review_source
	review_slot capture
	if [[ -d $custody/ready && ! -L $custody && -f $custody/signed.ipa && -f $custody/identity ]]; then
		echo "Reusing the private signed IPA. Review will verify its approved digest."
		echo 'sign=false' >>"$GITHUB_OUTPUT"
	else
		[[ ! -e $custody && ! -L $custody && ! -e $slot/attempted && ! -e $slot/submitted ]] ||
			die "incomplete custody or previous attempt, refusing to sign replacement bytes"
		echo 'sign=true' >>"$GITHUB_OUTPUT"
	fi
}

ipa_digest() {
	shasum -a 256 "$1" | awk '{print $1}'
}

capture_ipa() {
	local ipa="$1" digest
	review_slot
	[[ -s $ipa && ! -L $ipa ]] || die "missing signed IPA"
	digest="$(ipa_digest "$ipa")"
	[[ $digest =~ ^[a-f0-9]{64}$ ]] || die "invalid IPA digest"
	mkdir -m 700 "$custody" || die "refusing to overwrite private custody"
	cp "$ipa" "$custody/signed.ipa"
	[[ $(ipa_digest "$custody/signed.ipa") == "$digest" ]] || die "private IPA copy mismatch"
	printf '%s:%s\n' "$release_key" "$digest" >"$custody/identity"
	chmod 400 "$custody/signed.ipa" "$custody/identity"
}

cmd_review() {
	local phase="$1" mode="${IOS_REVIEW_MODE:-}" team="${IOS_REVIEW_TEAM_ID:-}" app="${IOS_REVIEW_APP_ID:-}"
	local ipa digest identity receipt
	umask 077
	review_source
	review_slot
	[[ $mode == submit || $mode == resume ]] || die "review is disabled or mode is invalid"
	ipa="$custody/signed.ipa"
	[[ -d $custody/ready && ! -L $custody && ! -L $custody/ready && -s $ipa && ! -L $ipa &&
		-f $custody/identity && ! -L $custody/identity ]] || die "incomplete private custody"
	digest="$(ipa_digest "$ipa")"
	identity="$release_key:$digest"
	[[ $digest =~ ^[a-f0-9]{64}$ && $(cat "$custody/identity") == "$identity" ]] ||
		die "digest or signed release identity mismatch"
	[[ ${IOS_REVIEW_DECLARATIONS:-} == "$identity" ||
		($mode == submit && ${IOS_REVIEW_DECLARATIONS:-} == "$approval") ]] ||
		die "owner declarations do not match the reviewed tree or exact IPA"
	if [[ -e $slot/attempted || -L $slot/attempted ]]; then
		[[ -d $slot/attempted && ! -L $slot/attempted && -f $slot/attempted/identity &&
			! -L $slot/attempted/identity && $(cat "$slot/attempted/identity") == "$identity" ]] ||
			die "incomplete or mismatched attempt record"
		if [[ -d $slot/submitted && ! -L $slot/submitted ]]; then
			echo "Review was already submitted. No credentials or upload needed."
			return
		fi
		# A rerun with unchanged tree approval can only resume the original upload.
		mode=resume
	else
		[[ $mode == submit ]] || die "resume requires a recorded attempt"
	fi
	[[ ! -e $slot/submitted && ! -L $slot/submitted ]] || die "inconsistent submission record"
	receipt="$(printf '%s' "$GITHUB_RUN_ID:$GITHUB_RUN_ATTEMPT:$mode:$identity:$IOS_REVIEW_VOLUME_ID" | shasum -a 256 | awk '{print $1}')"
	local args=(publish apple --platform ios --artifact "$ipa" --sha256 "$digest" --team-id "$team"
		--app-id "$app" --bundle-id "$BUNDLE_ID_VALUE" --marketing-version "$COMMON_VERSION" --build-number "$COMMON_BUILD_NUMBER")
	if [[ $phase == review-preflight ]]; then
		bash scripts/store-plan.sh ios app-store "$IOS_REVIEW_ROOT" "$review_lk"
		work_dir="$(mktemp -d "${RUNNER_TEMP:?}/openbudget-ios.XXXXXXXX")"
		verify_ipa "$ipa" "$BUNDLE_ID_VALUE" "$COMMON_VERSION" "$COMMON_BUILD_NUMBER"
		ditto -x -k "$ipa" "$work_dir/export" >/dev/null 2>&1 || die "IPA extraction failed"
		local exported="$work_dir/export/Payload/App.app"
		codesign --verify --deep --strict "$exported" >/dev/null 2>&1 || die "IPA signature verification failed"
		local signer
		signer="$(codesign --display --verbose=4 "$exported" 2>&1)" || die "IPA signer unavailable"
		grep -Fxq "TeamIdentifier=$team" <<<"$signer" ||
			die "IPA signing team mismatch"
		grep -Eq '^Authority=(Apple Distribution|iPhone Distribution): ' <<<"$signer" ||
			die "IPA must carry an Apple Distribution signature"
		security cms -D -i "$exported/embedded.mobileprovision" >"$work_dir/export.plist" 2>/dev/null ||
			die "IPA profile verification failed"
		verify_profile "$work_dir/export.plist" "$team" "$BUNDLE_ID_VALUE" "IPA profile" >/dev/null
		if "$SYSTEM_PLUTIL" -type ProvisionsAllDevices "$work_dir/export.plist" >/dev/null 2>&1; then
			die "enterprise profile cannot be submitted for review"
		fi
		"$review_lk" "${args[@]}" --preflight >/dev/null 2>&1 || die "credential-free Apple preflight failed"
		echo "receipt=$receipt" >>"$GITHUB_OUTPUT"
		return
	fi

	[[ ${REVIEW_RECEIPT:-} == "$receipt" && -n $review_token ]] || die "missing matching preflight or review token"
	args+=(--submit --declarations-confirmed)
	if [[ $mode == resume ]]; then
		args+=(--resume)
	fi
	# Only MonoSecret's successfully resolved child may claim an upload.
	# Scrub the provider token before the shell starts and keep key material
	# out of the filesystem helpers. Expand variables only in the child shell.
	# shellcheck disable=SC2016
	OP_SERVICE_ACCOUNT_TOKEN="$review_token" monosecret --file tools/store/ios/monosecret.toml \
		--reason "OpenBudget iOS review $mode for $release_key" run --profile ios_review \
		--include LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID --include LEPTOSKIT_PUBLISH_APPLE_KEY_ID \
		--include LEPTOSKIT_PUBLISH_APPLE_KEY -- env -u OP_SERVICE_ACCOUNT_TOKEN bash -euc '
			: "${LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID:?}" "${LEPTOSKIT_PUBLISH_APPLE_KEY_ID:?}" "${LEPTOSKIT_PUBLISH_APPLE_KEY:?}"
			slot=$1 identity=$2 mode=$3
			shift 3
			(
				unset LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID LEPTOSKIT_PUBLISH_APPLE_KEY_ID LEPTOSKIT_PUBLISH_APPLE_KEY
				umask 077
				[[ ! -e $slot/submitted && ! -L $slot/submitted ]]
				if [[ $mode == submit ]]; then
					mkdir "$slot/attempted"
					printf "%s\n" "$identity" >"$slot/attempted/identity"
				else
					[[ $(cat "$slot/attempted/identity") == "$identity" ]]
				fi
			)
			exec "$@"
		' ios-review "$slot" "$identity" "$mode" "$review_lk" "${args[@]}" >/dev/null 2>&1 || {
		[[ -e $slot/attempted ]] || die "review credentials or preparation failed before upload"
		die "review outcome uncertain, reruns can only resume"
	}
	mkdir "$slot/submitted"
	echo "Review submission completed."
}

cmd_signed_build() {
	parse_common_args "$@"
	local team_id="${IOS_TEAM_ID:-}"
	local p12_b64="${IOS_DISTRIBUTION_CERTIFICATE_P12:-}"
	local p12_password="${IOS_DISTRIBUTION_CERTIFICATE_PASSWORD:-}"
	local profile_b64="${IOS_PROVISIONING_PROFILE:-}"
	unset IOS_TEAM_ID IOS_DISTRIBUTION_CERTIFICATE_P12 \
		IOS_DISTRIBUTION_CERTIFICATE_PASSWORD IOS_PROVISIONING_PROFILE \
		OP_SERVICE_ACCOUNT_TOKEN
	validate_common_args
	local missing="" field_name
	for field_name in IOS_TEAM_ID IOS_DISTRIBUTION_CERTIFICATE_P12 \
		IOS_DISTRIBUTION_CERTIFICATE_PASSWORD IOS_PROVISIONING_PROFILE; do
		case "$field_name" in
		IOS_TEAM_ID) [ -n "$team_id" ] || missing="${missing:+$missing, }$field_name" ;;
		IOS_DISTRIBUTION_CERTIFICATE_P12) [ -n "$p12_b64" ] || missing="${missing:+$missing, }$field_name" ;;
		IOS_DISTRIBUTION_CERTIFICATE_PASSWORD) [ -n "$p12_password" ] || missing="${missing:+$missing, }$field_name" ;;
		IOS_PROVISIONING_PROFILE) [ -n "$profile_b64" ] || missing="${missing:+$missing, }$field_name" ;;
		esac
	done
	[ -z "$missing" ] || die "missing required MonoSecret ios_store fields: $missing"
	[[ "$team_id" =~ ^[A-Z0-9]{10}$ ]] ||
		die "IOS_TEAM_ID must be a 10-character Apple team ID"
	verify_source
	if [[ ${REVIEW_ENABLED:-false} == true ]]; then
		review_slot
		[[ ${IOS_REVIEW_CAPTURE:-} == "$approval" && $team_id == "$IOS_REVIEW_TEAM_ID" ]] ||
			die "signing identity or tree differs from approved capture"
		[[ ! -e $custody && ! -L $custody && ! -e $slot/attempted && ! -e $slot/submitted ]] ||
			die "refusing to replace a captured or attempted release"
	fi

	umask 077
	work_dir="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/openbudget-ios.XXXXXXXX")" ||
		die "could not create a private release workspace"
	chmod 700 "$work_dir"
	keychain_path="$work_dir/signing.keychain-db"
	p12_file="$work_dir/certificate.p12"
	profile_file="$work_dir/profile.mobileprovision"
	profile_plist_file="$work_dir/profile.plist"
	embedded_profile_plist_file="$work_dir/embedded-profile.plist"

	printf '%s' "$p12_b64" | base64 -D >"$p12_file" 2>/dev/null ||
		die "could not decode IOS_DISTRIBUTION_CERTIFICATE_P12"
	unset p12_b64
	chmod 600 "$p12_file" || die "could not protect decoded certificate"
	printf '%s' "$profile_b64" | base64 -D >"$profile_file" 2>/dev/null ||
		die "could not decode IOS_PROVISIONING_PROFILE"
	unset profile_b64
	chmod 600 "$profile_file" || die "could not protect decoded provisioning profile"

	security cms -D -i "$profile_file" >"$profile_plist_file" 2>/dev/null ||
		die "could not decode the provisioning profile; raw security output suppressed"
	local profile_uuid
	profile_uuid="$(verify_profile "$profile_plist_file" "$team_id" "$COMMON_BUNDLE_ID" "provisioning profile")" ||
		die "provisioning profile does not match the OpenBudget team or bundle ID"
	# Only masks the name in a failure report, so a profile without one is fine.
	local profile_name
	profile_name="$(plist_raw "$profile_plist_file" Name)" || profile_name=""
	rm -f "$profile_plist_file"
	profile_plist_file=""

	local keychain_password
	keychain_password="$(openssl rand -hex 24)" ||
		die "could not generate an ephemeral keychain password"
	[ "${#keychain_password}" -ge 48 ] ||
		die "could not generate an ephemeral keychain password"
	security create-keychain -p "$keychain_password" "$keychain_path" >/dev/null 2>&1 ||
		die "could not create an ephemeral signing keychain"
	keychain_created=true
	security set-keychain-settings -lut 21600 "$keychain_path" >/dev/null 2>&1 ||
		die "could not configure the ephemeral signing keychain"
	security unlock-keychain -p "$keychain_password" "$keychain_path" >/dev/null 2>&1 ||
		die "could not unlock the ephemeral signing keychain"
	if ! security import "$p12_file" -k "$keychain_path" -P "$p12_password" \
		-T /usr/bin/codesign >/dev/null 2>&1; then
		p12_password=""
		die "could not import the Apple Distribution certificate; raw security output suppressed"
	fi
	p12_password=""
	if ! security set-key-partition-list -S apple-tool:,apple:,codesign: -s \
		-k "$keychain_password" "$keychain_path" >/dev/null 2>&1; then
		die "could not set the ephemeral keychain partition list; raw security output suppressed"
	fi

	local identity_output identity_hash="" identity_name="" identity_count=0 line hash_part
	identity_output="$(security find-identity -v -p codesigning "$keychain_path" 2>/dev/null)" ||
		die "could not list code signing identities in the ephemeral keychain"
	while IFS= read -r line; do
		[ -n "$line" ] || continue
		hash_part="$(printf '%s\n' "$line" | sed -nE 's/^[[:space:]]*[0-9]+\)[[:space:]]+([0-9A-Fa-f]{40})[[:space:]]+"(.*)"$/\1/p')"
		if [ -n "$hash_part" ]; then
			identity_count=$((identity_count + 1))
			identity_hash="$hash_part"
			identity_name="$(printf '%s\n' "$line" | sed -nE 's/^[[:space:]]*[0-9]+\)[[:space:]]+[0-9A-Fa-f]{40}[[:space:]]+"(.*)"$/\1/p')"
		fi
	done <<EOF
$identity_output
EOF
	[ "$identity_count" -eq 1 ] ||
		die "ephemeral keychain must contain exactly one code signing identity"
	case "$identity_name" in
	"Apple Distribution: "* | "iPhone Distribution: "*) ;;
	*) die "ephemeral keychain identity is not an Apple Distribution certificate" ;;
	esac

	local original_keychains_raw keychain_line trimmed
	original_keychains_raw="$(security list-keychains -d user 2>/dev/null || true)"
	original_keychains=()
	if [ -n "$original_keychains_raw" ]; then
		while IFS= read -r keychain_line; do
			[ -n "$keychain_line" ] || continue
			trimmed="$(printf '%s' "$keychain_line" | sed -E 's/^[[:space:]]*"//; s/"[[:space:]]*$//')"
			if [ -n "$trimmed" ]; then
				original_keychains+=("$trimmed")
			fi
		done <<EOF
$original_keychains_raw
EOF
	fi
	keychain_list_modified=true
	if [ "${#original_keychains[@]}" -gt 0 ]; then
		security list-keychains -d user -s "$keychain_path" "${original_keychains[@]}" >/dev/null 2>&1 ||
			die "could not add the ephemeral keychain to the search list"
	else
		security list-keychains -d user -s "$keychain_path" >/dev/null 2>&1 ||
			die "could not add the ephemeral keychain to the search list"
	fi
	original_default_keychain="$(security default-keychain -d user 2>/dev/null | sed -E 's/^[[:space:]]*"//; s/"[[:space:]]*$//' || true)"
	if [ -n "$original_default_keychain" ]; then
		default_keychain_modified=true
		security default-keychain -d user -s "$keychain_path" >/dev/null 2>&1 ||
			die "could not select the ephemeral default keychain"
	fi

	local profile_dir="$HOME/Library/MobileDevice/Provisioning Profiles"
	mkdir -p "$profile_dir" || die "could not create the provisioning profile directory"
	installed_profile="$profile_dir/$profile_uuid.mobileprovision"
	if [ -e "$installed_profile" ]; then
		die "provisioning profile is already installed; refusing to overwrite it"
	fi
	cp "$profile_file" "$installed_profile" || die "could not install the provisioning profile"
	profile_installed=true
	chmod 600 "$installed_profile" || die "could not protect the installed provisioning profile"

	local build_log="$work_dir/lk-signed-build.log"
	if ! env -u LD -u LDPLUSPLUS \
		-u IOS_TEAM_ID -u IOS_DISTRIBUTION_CERTIFICATE_P12 \
		-u IOS_DISTRIBUTION_CERTIFICATE_PASSWORD -u IOS_PROVISIONING_PROFILE \
		-u OP_SERVICE_ACCOUNT_TOKEN \
		LEPTOSKIT_IOS_SIGNING_STYLE=manual \
		LEPTOSKIT_IOS_TEAM_ID="$team_id" \
		LEPTOSKIT_IOS_CODE_SIGN_IDENTITY="$identity_hash" \
		LEPTOSKIT_IOS_PROVISIONING_PROFILE="$profile_uuid" \
		lk build --release --platform ios --app-target ios --export-method app-store-connect \
		--build-number "$COMMON_BUILD_NUMBER" >"$build_log" 2>&1; then
		explain_build_failure "$build_log" "$identity_name" "$team_id" "$identity_hash" "$identity_name" \
			"$profile_uuid" "$profile_name" "$keychain_password" "$work_dir" "$HOME"
		die "signed iOS build failed; raw build output suppressed"
	fi

	verify_project "$COMMON_BUNDLE_ID" "$COMMON_VERSION"
	local archive_app=".leptoskit/release/ios/App.xcarchive/Products/Applications/App.app"
	verify_app "$archive_app" "$COMMON_BUNDLE_ID" "$COMMON_VERSION" "$COMMON_BUILD_NUMBER" "archived app"
	local ipa_path=".leptoskit/release/ios/${COMMON_APP_NAME}-${COMMON_VERSION}.ipa"
	verify_ipa "$ipa_path" "$COMMON_BUNDLE_ID" "$COMMON_VERSION" "$COMMON_BUILD_NUMBER"
	codesign --verify --deep --strict "$archive_app" >/dev/null 2>&1 ||
		die "code signature verification failed for the archived OpenBudget app"
	local embedded_profile="$archive_app/embedded.mobileprovision"
	[ -f "$embedded_profile" ] ||
		die "signed archive is missing its embedded provisioning profile"
	security cms -D -i "$embedded_profile" >"$embedded_profile_plist_file" 2>/dev/null ||
		die "could not decode the embedded provisioning profile; raw security output suppressed"
	local built_profile_uuid
	built_profile_uuid="$(verify_profile "$embedded_profile_plist_file" "$team_id" "$COMMON_BUNDLE_ID" "embedded provisioning profile")" ||
		die "embedded provisioning profile does not match the OpenBudget team or bundle ID"
	[ "$built_profile_uuid" = "$profile_uuid" ] ||
		die "signed build embedded a different provisioning profile"
	rm -f "$embedded_profile_plist_file"
	embedded_profile_plist_file=""

	if [[ ${REVIEW_ENABLED:-false} == true ]]; then
		capture_ipa "$ipa_path"
	fi
	if ! cleanup_signing; then
		die "could not clean up the ephemeral signing keychain and profile"
	fi
	if [[ ${REVIEW_ENABLED:-false} == true ]]; then
		mkdir "$custody/ready"
	fi
	printf 'Signed IPA verified: OpenBudget %s (%s) build %s; no upload performed.\n' \
		"$COMMON_VERSION" "$COMMON_BUNDLE_ID" "$COMMON_BUILD_NUMBER"
}

trap 'cleanup_all' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

command="${1:-}"
if [ "$#" -gt 0 ]; then shift; fi
case "$command" in
dry-run) cmd_dry_run "$@" ;;
signed-build) cmd_signed_build "$@" ;;
check-custody) cmd_check_custody ;;
review-preflight | review-submit) cmd_review "$command" ;;
*)
	usage
	exit 2
	;;
esac
