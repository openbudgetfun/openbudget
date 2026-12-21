#!/usr/bin/env bash
# OpenBudget Android release source verification, public dry-run, and protected
# Play AAB / Solana APK signing verification. Credentials are resolved by
# MonoSecret into separate profiles and decoded only into a private temporary
# workspace outside the repository. This script never publishes or submits to
# a store.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(git rev-parse --show-toplevel 2>/dev/null || true)"
if [ -z "$root" ]; then
	root="$(cd "$script_dir/../../.." && pwd)"
fi
root="$(cd "$root" && pwd)"

PACKAGE_ID=com.openbudget.app
MAX_VERSION_CODE=2100000000
ANDROID_BUILD_TOOLS_VERSION="${ANDROID_BUILD_TOOLS_VERSION:-36.0.0}"
STAGE_REL=.leptoskit/android-store-artifacts

app_version=""
app_name=""
package_id=""
configured_build_number=""
secret_dir=""
stage_dir=""
build_succeeded=false

die() {
	printf 'error: %s\n' "$*" >&2
	exit 1
}

cleanup() {
	local rc=$?
	trap - EXIT
	trap - INT
	trap - TERM
	if [ -n "${secret_dir:-}" ] && [ -d "$secret_dir" ]; then
		rm -rf -- "$secret_dir" || true
	fi
	if [ "${build_succeeded:-false}" != true ] && [ -n "${stage_dir:-}" ] && [ -d "$stage_dir" ]; then
		rm -rf -- "$stage_dir" || true
	fi
	exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

require_sha() {
	local sha="$1"
	[[ $sha =~ ^[0-9a-f]{40}$ ]] || die "expected commit must be a lowercase 40-character SHA"
}

require_stable_version() {
	local version="$1"
	[[ $version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
		die "expected version must be a stable X.Y.Z version"
}

require_build_number() {
	local value="$1"
	[[ $value =~ ^[1-9][0-9]*$ ]] ||
		die "build number must be a positive decimal integer without leading zeros"
	if [ "${#value}" -gt 10 ] || { [ "${#value}" -eq 10 ] && [ "$value" -gt "$MAX_VERSION_CODE" ]; }; then
		die "build number exceeds Android's maximum versionCode"
	fi
}

toml_string() {
	local file="$1" section="$2" key="$3"
	awk -v section="$section" -v key="$key" '
		BEGIN { in_section = 0; count = 0; value = "" }
		{
			line = $0
			if (line ~ /^[[:space:]]*$/ || line ~ /^[[:space:]]*#/) next
			if (line ~ /^[[:space:]]*\[/) {
				header = line
				sub(/^[[:space:]]*\[/, "", header)
				sub(/\].*$/, "", header)
				gsub(/[[:space:]\r]/, "", header)
				in_section = (header == section)
				next
			}
			if (!in_section) next
			pattern = "^[[:space:]]*" key "[[:space:]]*="
			if (line ~ pattern) {
				rest = line
				sub(pattern, "", rest)
				sub(/^[[:space:]]*/, "", rest)
				if (rest !~ /^"[^"\\]*"/) exit 2
				rest = substr(rest, 2)
				end = index(rest, "\"")
				if (end == 0) exit 2
				value = substr(rest, 1, end - 1)
				tail = substr(rest, end + 1)
				if (tail !~ /^[[:space:]\r]*(#.*)?$/) exit 2
				count++
			}
		}
		END {
			if (count != 1) exit 3
			print value
		}
	' "$file"
}

toml_platforms_has_android() {
	awk '
		BEGIN { in_app = 0; in_array = 0; found = 0 }
		{
			line = $0
			if (line ~ /^[[:space:]]*\[/) {
				header = line
				sub(/^[[:space:]]*\[/, "", header)
				sub(/\].*$/, "", header)
				gsub(/[[:space:]\r]/, "", header)
				in_app = (header == "app")
				in_array = 0
				next
			}
			if (!in_app) next
			if (!in_array && line ~ /^[[:space:]]*platforms[[:space:]]*=/) {
				rest = line
				sub(/^[^=]*=[[:space:]]*/, "", rest)
				if (rest ~ /\[/) in_array = 1
			}
			if (in_array) {
				if (index(line, "\"android\"") > 0) found = 1
				if (line ~ /\]/) in_array = 0
			}
		}
		END { exit found ? 0 : 1 }
	' "$1"
}

load_config() {
	local toml="$root/leptoskit.toml"
	[ -f "$toml" ] || die "leptoskit.toml is missing"
	app_name="$(toml_string "$toml" app name)" ||
		die "leptoskit.toml has no single [app].name string"
	[[ $app_name =~ ^[A-Za-z0-9._-]+$ ]] || die "leptoskit.toml [app].name has unexpected characters"
	package_id="$(toml_string "$toml" native package_id)" ||
		die "leptoskit.toml has no single [native].package_id string"
	[ "$package_id" = "$PACKAGE_ID" ] || die "leptoskit.toml [native].package_id must be $PACKAGE_ID"
	local android_platform
	android_platform="$(toml_string "$toml" targets.android platform)" ||
		die "leptoskit.toml has no single [targets.android].platform string"
	[ "$android_platform" = android ] || die "leptoskit.toml [targets.android].platform must be android"
	toml_platforms_has_android "$toml" || die "leptoskit.toml [app].platforms must include android"
	local checker="$root/scripts/check-release-version.sh" metadata
	[ -f "$checker" ] || die "scripts/check-release-version.sh is missing"
	metadata="$(bash "$checker" --root "$root" --format values)" ||
		die "release version metadata check failed"
	read -r app_version configured_build_number <<<"$metadata"
	[ -n "$app_version" ] && [ -n "$configured_build_number" ] ||
		die "release version metadata is invalid"
	require_build_number "$configured_build_number"
}

verify_source() {
	local expected_sha="$1" mode="$2" head_sha origin_main tag tag_commit
	require_sha "$expected_sha"
	git -C "$root" rev-parse --git-dir >/dev/null 2>&1 ||
		die "repository root is not a git checkout: $root"
	head_sha="$(git -C "$root" rev-parse HEAD 2>/dev/null || true)"
	[ "$head_sha" = "$expected_sha" ] ||
		die "checked out commit ${head_sha:-unknown} does not match expected $expected_sha"
	[ -z "$(git -C "$root" status --porcelain --untracked-files=no)" ] ||
		die "working tree has tracked modifications; refusing to use non-immutable source"
	git -C "$root" cat-file -e "$expected_sha^{commit}" 2>/dev/null ||
		die "expected commit $expected_sha is missing"
	git -C "$root" show-ref --verify --quiet refs/remotes/origin/main ||
		die "origin/main is not available in the checkout; fetch full history before releasing"
	origin_main="$(git -C "$root" rev-parse refs/remotes/origin/main)"
	git -C "$root" merge-base --is-ancestor "$expected_sha" refs/remotes/origin/main ||
		die "commit $expected_sha is not on origin/main; refusing to build an unreviewed commit"
	load_config
	case "$mode" in
	workflow_run)
		tag="v${app_version}"
		tag_commit="$(git -C "$root" rev-parse -q --verify "refs/tags/${tag}^{commit}" 2>/dev/null || true)"
		[ "$tag_commit" = "$expected_sha" ] ||
			die "commit $expected_sha is not the tagged stable release $tag"
		;;
	workflow_dispatch)
		[ "$origin_main" = "$expected_sha" ] ||
			die "manual dry-run commit $expected_sha is not the immutable origin/main commit"
		;;
	*) die "unsupported source mode: $mode" ;;
	esac
}

cmd_source_check() {
	local expected_sha="" mode="" build_number="${BUILD_NUMBER:-}" output_file=""
	while [ "$#" -gt 0 ]; do
		case "$1" in
		--sha)
			[ "$#" -ge 2 ] || die "--sha requires a value"
			expected_sha="$2"
			shift 2
			;;
		--mode)
			[ "$#" -ge 2 ] || die "--mode requires a value"
			mode="$2"
			shift 2
			;;
		--build-number)
			[ "$#" -ge 2 ] || die "--build-number requires a value"
			build_number="$2"
			shift 2
			;;
		--output-file)
			[ "$#" -ge 2 ] || die "--output-file requires a value"
			output_file="$2"
			shift 2
			;;
		*) die "unknown source-check argument: $1" ;;
		esac
	done
	[ -n "$expected_sha" ] || die "source-check requires --sha"
	[ -n "$mode" ] || die "source-check requires --mode"
	if [ -n "$build_number" ]; then
		require_build_number "$build_number"
	fi
	verify_source "$expected_sha" "$mode"
	if [ -z "$build_number" ]; then
		build_number="$configured_build_number"
	fi
	require_build_number "$build_number"
	[ "$build_number" = "$configured_build_number" ] ||
		die "expected build number $build_number does not match build.json build $configured_build_number"
	local signing=false
	[ "$mode" = workflow_run ] && signing=true
	if [ -n "$output_file" ]; then
		printf 'sha=%s\nversion=%s\napp_name=%s\nbuild_number=%s\nsigning=%s\n' \
			"$expected_sha" "$app_version" "$app_name" "$build_number" "$signing" >>"$output_file"
	fi
	printf 'Verified %s source: commit=%s version=%s build=%s signing=%s.\n' \
		"$mode" "$expected_sha" "$app_version" "$build_number" "$signing"
}

cmd_dry_run() {
	local expected_sha="" expected_version="" build_number="${BUILD_NUMBER:-}"
	while [ "$#" -gt 0 ]; do
		case "$1" in
		--sha)
			[ "$#" -ge 2 ] || die "--sha requires a value"
			expected_sha="$2"
			shift 2
			;;
		--version)
			[ "$#" -ge 2 ] || die "--version requires a value"
			expected_version="$2"
			shift 2
			;;
		--build-number)
			[ "$#" -ge 2 ] || die "--build-number requires a value"
			build_number="$2"
			shift 2
			;;
		*) die "unknown dry-run argument: $1" ;;
		esac
	done
	[ -n "$expected_sha" ] || die "dry-run requires --sha"
	[ -n "$expected_version" ] || die "dry-run requires --version"
	if [ -n "$build_number" ]; then
		require_build_number "$build_number"
	fi
	for name in PLAY_KEYSTORE_BASE64 PLAY_KEYSTORE_PASSWORD PLAY_KEY_ALIAS PLAY_KEY_PASSWORD \
		SOLANA_KEYSTORE_BASE64 SOLANA_KEYSTORE_PASSWORD SOLANA_KEY_ALIAS SOLANA_KEY_PASSWORD \
		LEPTOSKIT_ANDROID_KEYSTORE LEPTOSKIT_ANDROID_KEYSTORE_BASE64 \
		LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD LEPTOSKIT_ANDROID_KEY_ALIAS \
		LEPTOSKIT_ANDROID_KEY_PASSWORD OP_SERVICE_ACCOUNT_TOKEN; do
		[ -z "${!name:-}" ] || die "public dry-run must be credential-free; $name is set"
	done
	verify_source "$expected_sha" workflow_dispatch
	[ "$app_version" = "$expected_version" ] ||
		die "expected version $expected_version does not match leptoskit.toml app.version $app_version"
	if [ -z "$build_number" ]; then
		build_number="$configured_build_number"
	fi
	require_build_number "$build_number"
	[ "$build_number" = "$configured_build_number" ] ||
		die "expected build number $build_number does not match build.json build $configured_build_number"
	printf 'Public dry-run passed: package=%s version=%s build=%s commit=%s.\n' \
		"$PACKAGE_ID" "$app_version" "$build_number" "$expected_sha"
}

xml_attr() {
	local tag="$1" name="$2" count value
	count="$(printf '%s\n' "$tag" | grep -oE "(^|[[:space:]])${name}=\"[^\"]*\"" | wc -l)"
	[ "$count" -eq 1 ] || return 1
	value="$(printf '%s\n' "$tag" | grep -oE "(^|[[:space:]])${name}=\"[^\"]*\"" | head -n 1)"
	value="${value#*=}"
	value="${value#\"}"
	value="${value%\"}"
	printf '%s' "$value"
}

verify_aab() {
	local aab="$1" expected_fp="$2" jarsigner_path="$3" keytool_path="$4"
	command -v bundletool >/dev/null 2>&1 ||
		die "bundletool is not installed; run tools/store/android/install-tools.sh first"
	[ -f "$aab" ] && [ -s "$aab" ] && [ ! -L "$aab" ] || die "signed AAB is missing or empty"
	local validate_err="$secret_dir/bundletool-validate.err"
	local manifest_file="$secret_dir/aab-manifest.xml" manifest_err="$secret_dir/bundletool-manifest.err"
	if ! bundletool validate --bundle="$aab" >/dev/null 2>"$validate_err"; then
		die "bundletool validation failed for the signed AAB"
	fi
	if ! bundletool dump manifest --bundle="$aab" --module=base >"$manifest_file" 2>"$manifest_err"; then
		die "bundletool could not inspect the signed AAB manifest"
	fi
	[ -s "$manifest_file" ] || die "bundletool produced an empty AAB manifest"
	local tag aab_package aab_code aab_version
	tag="$(tr '\n' ' ' <"$manifest_file" | grep -oE '<manifest([[:space:]][^>]*)?>' | head -n 1 || true)"
	[ -n "$tag" ] || die "AAB manifest does not contain a manifest element"
	aab_package="$(xml_attr "$tag" package)" ||
		die "AAB manifest must contain exactly one package attribute"
	aab_code="$(xml_attr "$tag" 'android:versionCode')" ||
		die "AAB manifest must contain exactly one android:versionCode attribute"
	aab_version="$(xml_attr "$tag" 'android:versionName')" ||
		die "AAB manifest must contain exactly one android:versionName attribute"
	[ "$aab_package" = "$PACKAGE_ID" ] || die "AAB package is not $PACKAGE_ID"
	[[ $aab_code =~ ^[1-9][0-9]*$ ]] || die "AAB versionCode is not a positive integer"
	[ "$aab_code" = "$build_number" ] || die "AAB versionCode is not $build_number"
	[ "$aab_version" = "$app_version" ] || die "AAB versionName is not $app_version"

	local js_out="$secret_dir/jarsigner.out" js_err="$secret_dir/jarsigner.err"
	if ! "$jarsigner_path" -verify "$aab" >"$js_out" 2>"$js_err"; then
		die "jarsigner failed to verify the signed AAB"
	fi
	if grep -Eqi 'jar is unsigned|signer errors|unsigned' "$js_out" "$js_err"; then
		die "jarsigner did not verify the AAB signature"
	fi
	grep -Eq '^jar verified\.([[:space:]]*)$' "$js_out" "$js_err" ||
		die "jarsigner did not confirm the AAB signature"

	local kc_out="$secret_dir/keytool-printcert.out" kc_err="$secret_dir/keytool-printcert.err"
	if ! "$keytool_path" -printcert -jarfile "$aab" >"$kc_out" 2>"$kc_err"; then
		die "keytool failed to inspect the signed AAB certificate"
	fi
	local signer_count fp_lines fp_count got
	signer_count="$(grep -Ec '^[[:space:]]*Signer #[0-9]+:' "$kc_out" || true)"
	[ "$signer_count" -eq 1 ] || die "AAB must have exactly one signer"
	fp_lines="$(grep -E '^[[:space:]]*SHA256:[[:space:]]*[0-9A-Fa-f:]+[[:space:]]*$' "$kc_out" || true)"
	fp_count="$(printf '%s\n' "$fp_lines" | grep -c . || true)"
	[ "$fp_count" -eq 1 ] || die "AAB must have exactly one signer certificate fingerprint"
	got="$(printf '%s\n' "$fp_lines" | sed -E 's/^[[:space:]]*SHA256:[[:space:]]*//' | tr -d '[:space:]:' | tr 'A-F' 'a-f')"
	[ "$got" = "$expected_fp" ] || die "AAB signing certificate fingerprint does not match the selected keystore"
	printf 'Verified signed AAB: package=%s version=%s build=%s; certificate fingerprint matches the selected keystore.\n' \
		"$PACKAGE_ID" "$app_version" "$build_number"
}

verify_apk() {
	local apk="$1" expected_fp="$2"
	local sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
	[ -n "$sdk" ] || die "ANDROID_HOME or ANDROID_SDK_ROOT must name the Android SDK"
	local build_tools="$sdk/build-tools/$ANDROID_BUILD_TOOLS_VERSION"
	local aapt2="$build_tools/aapt2" apksigner="$build_tools/apksigner"
	[ -f "$apk" ] && [ -s "$apk" ] && [ ! -L "$apk" ] || die "signed APK is missing or empty"
	[ -x "$aapt2" ] || die "aapt2 is missing from $build_tools"
	[ -x "$apksigner" ] || die "apksigner is missing from $build_tools"

	local badging="$secret_dir/aapt2-badging.out" badging_err="$secret_dir/aapt2-badging.err"
	if ! "$aapt2" dump badging "$apk" >"$badging" 2>"$badging_err"; then
		die "aapt2 failed to inspect the signed APK"
	fi
	local package_lines package_count line apk_name="" apk_code="" apk_version=""
	package_lines="$(grep '^package:' "$badging" || true)"
	package_count="$(printf '%s\n' "$package_lines" | grep -c '^package:' || true)"
	[ "$package_count" -eq 1 ] || die "aapt2 badging must report exactly one package"
	line="$package_lines"
	if [[ $line =~ name=\'([^\']*)\' ]]; then apk_name="${BASH_REMATCH[1]}"; fi
	if [[ $line =~ versionCode=\'([^\']*)\' ]]; then apk_code="${BASH_REMATCH[1]}"; fi
	if [[ $line =~ versionName=\'([^\']*)\' ]]; then apk_version="${BASH_REMATCH[1]}"; fi
	[ "$apk_name" = "$PACKAGE_ID" ] || die "APK package is not $PACKAGE_ID"
	[ "$apk_code" = "$build_number" ] || die "APK versionCode is not $build_number"
	[ "$apk_version" = "$app_version" ] || die "APK versionName is not $app_version"

	local signer_out="$secret_dir/apksigner.out" signer_err="$secret_dir/apksigner.err"
	if ! "$apksigner" verify --verbose --print-certs --min-sdk-version 26 "$apk" \
		>"$signer_out" 2>"$signer_err"; then
		die "apksigner failed to verify the signed APK"
	fi
	grep -Fxq 'Verifies' "$signer_out" || die "apksigner did not confirm the APK signature"
	grep -Fxq 'Number of signers: 1' "$signer_out" ||
		die "apksigner must report exactly one APK signer"
	local digest_lines digest_count got
	digest_lines="$(grep -E '^Signer #[0-9]+ certificate SHA-256 digest: ' "$signer_out" || true)"
	digest_count="$(printf '%s\n' "$digest_lines" | grep -c . || true)"
	[ "$digest_count" -eq 1 ] || die "apksigner must report exactly one SHA-256 signer certificate"
	[[ $digest_lines =~ ^Signer\ #1\ certificate\ SHA-256\ digest:\ (.*)$ ]] ||
		die "apksigner reported an unexpected signer"
	got="$(printf '%s' "${BASH_REMATCH[1]}" | tr -d '[:space:]:' | tr 'A-F' 'a-f')"
	[ "$got" = "$expected_fp" ] ||
		die "APK signing certificate fingerprint does not match the selected keystore"
	printf 'Verified signed APK: package=%s version=%s build=%s; certificate fingerprint matches the selected keystore.\n' \
		"$PACKAGE_ID" "$app_version" "$build_number"
}

cmd_build() {
	local kind="$1"
	shift
	local expected_sha="" expected_version="" build_number=""
	while [ "$#" -gt 0 ]; do
		case "$1" in
		--sha)
			[ "$#" -ge 2 ] || die "--sha requires a value"
			expected_sha="$2"
			shift 2
			;;
		--version)
			[ "$#" -ge 2 ] || die "--version requires a value"
			expected_version="$2"
			shift 2
			;;
		--build-number)
			[ "$#" -ge 2 ] || die "--build-number requires a value"
			build_number="$2"
			shift 2
			;;
		*) die "unknown $kind argument: $1" ;;
		esac
	done
	[ -n "$expected_sha" ] || die "$kind requires --sha"
	[ -n "$expected_version" ] || die "$kind requires --version"
	[ -n "$build_number" ] || die "$kind requires --build-number"
	require_sha "$expected_sha"
	require_stable_version "$expected_version"
	require_build_number "$build_number"
	verify_source "$expected_sha" workflow_run
	[ "$app_version" = "$expected_version" ] ||
		die "expected version $expected_version does not match leptoskit.toml app.version $app_version"
	[ "$build_number" = "$configured_build_number" ] ||
		die "expected build number $build_number does not match build.json build $configured_build_number"

	local prefix artifact_ext other_prefix artifact_label
	case "$kind" in
	play-aab)
		prefix=PLAY
		other_prefix=SOLANA
		artifact_ext=aab
		artifact_label=AAB
		;;
	solana-apk)
		prefix=SOLANA
		other_prefix=PLAY
		artifact_ext=apk
		artifact_label=APK
		;;
	*) die "unsupported build kind: $kind" ;;
	esac
	local name
	for name in KEYSTORE_BASE64 KEYSTORE_PASSWORD KEY_ALIAS KEY_PASSWORD; do
		local other_var="${other_prefix}_${name}"
		[ -z "${!other_var:-}" ] ||
			die "$kind build must not receive $other_var; signing profiles are separate"
	done
	local var="${prefix}_KEYSTORE_BASE64"
	local keystore_b64="${!var:-}"
	var="${prefix}_KEYSTORE_PASSWORD"
	local keystore_password="${!var:-}"
	var="${prefix}_KEY_ALIAS"
	local key_alias="${!var:-}"
	var="${prefix}_KEY_PASSWORD"
	local key_password="${!var:-}"
	[ -n "$keystore_b64" ] || die "missing MonoSecret field ${prefix}_KEYSTORE_BASE64"
	[ -n "$keystore_password" ] || die "missing MonoSecret field ${prefix}_KEYSTORE_PASSWORD"
	[ -n "$key_alias" ] || die "missing MonoSecret field ${prefix}_KEY_ALIAS"
	[ -n "$key_password" ] || die "missing MonoSecret field ${prefix}_KEY_PASSWORD"
	case "$key_alias" in
	*[[:cntrl:]]*) die "${prefix}_KEY_ALIAS must not contain control characters" ;;
	esac
	if [ "$(printf '%s' "$key_alias" | tr '[:upper:]' '[:lower:]')" = androiddebugkey ]; then
		die "${prefix}_KEY_ALIAS names Android's debug key, which no store accepts"
	fi

	# Remove all inherited signing fields and token from the environment before
	# processing only this profile's values.
	for name in PLAY_KEYSTORE_BASE64 PLAY_KEYSTORE_PASSWORD PLAY_KEY_ALIAS PLAY_KEY_PASSWORD \
		SOLANA_KEYSTORE_BASE64 SOLANA_KEYSTORE_PASSWORD SOLANA_KEY_ALIAS SOLANA_KEY_PASSWORD \
		LEPTOSKIT_ANDROID_KEYSTORE LEPTOSKIT_ANDROID_KEYSTORE_BASE64 \
		LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD LEPTOSKIT_ANDROID_KEY_ALIAS \
		LEPTOSKIT_ANDROID_KEY_PASSWORD OP_SERVICE_ACCOUNT_TOKEN; do
		unset "$name" || true
	done

	local keytool_path jarsigner_path lk_path
	keytool_path="$(command -v keytool 2>/dev/null || true)"
	jarsigner_path="$(command -v jarsigner 2>/dev/null || true)"
	lk_path="$(command -v lk 2>/dev/null || true)"
	[ -n "$keytool_path" ] || die "keytool is required"
	[ -n "$jarsigner_path" ] || die "jarsigner is required"
	[ -n "$lk_path" ] || die "lk is not installed; run tools/store/android/install-tools.sh first"

	umask 077
	local runner_temp="${RUNNER_TEMP:-${TMPDIR:-/tmp}}"
	[ -d "$runner_temp" ] || die "temporary directory does not exist: $runner_temp"
	secret_dir="$(mktemp -d "$runner_temp/openbudget-android-store.XXXXXXXX")" ||
		die "could not create a private signing workspace"
	chmod 700 "$secret_dir"
	local canonical_root canonical_secret
	canonical_root="$(cd "$root" && pwd -P)"
	canonical_secret="$(cd "$secret_dir" && pwd -P)"
	case "$canonical_secret/" in
	"$canonical_root/"*) die "private signing workspace must be outside the repository" ;;
	esac

	local keystore_path="$secret_dir/upload.jks"
	local compact="${keystore_b64//[[:space:]]/}"
	[ -n "$compact" ] || die "${prefix}_KEYSTORE_BASE64 must not be empty"
	case "$compact" in *[!A-Za-z0-9+/=]*) die "could not decode ${prefix}_KEYSTORE_BASE64" ;; esac
	[ $((${#compact} % 4)) -eq 0 ] || die "could not decode ${prefix}_KEYSTORE_BASE64"
	[ "${#compact}" -le 22369624 ] || die "${prefix}_KEYSTORE_BASE64 is too large"
	if ! printf '%s' "$compact" | base64 --decode >"$keystore_path" 2>/dev/null; then
		if ! printf '%s' "$compact" | base64 -D >"$keystore_path" 2>/dev/null; then
			die "could not decode ${prefix}_KEYSTORE_BASE64"
		fi
	fi
	chmod 600 "$keystore_path"
	[ -s "$keystore_path" ] || die "decoded ${prefix}_KEYSTORE_BASE64 is empty"
	[ "$(wc -c <"$keystore_path")" -le 16777216 ] || die "decoded ${prefix}_KEYSTORE_BASE64 is too large"
	keystore_b64=""

	local list_file="$secret_dir/keytool-list.txt" list_err="$secret_dir/keytool-list.err"
	if ! LC_ALL=C LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD="$keystore_password" \
		"$keytool_path" -list -v -keystore "$keystore_path" \
		-storepass:env LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD >"$list_file" 2>"$list_err"; then
		die "could not read the signing keystore with the supplied password"
	fi
	local expected_fp
	expected_fp="$(LC_ALL=C KEY_ALIAS="$key_alias" awk '
		function normalize(s) { gsub(/[:\r\n \t]/, "", s); return tolower(s) }
		function finish() {
			if (active) {
				hits++
				if (!entry_ok) entry_bad = 1
				if (fp_count != 1) fp_bad = 1
				else fp = fp_val
			}
			active = 0; entry_ok = 0; fp_count = 0; fp_val = ""
		}
		BEGIN { in_block = 0; active = 0; want = tolower(ENVIRON["KEY_ALIAS"]); hits = 0; entry_bad = 0; fp_bad = 0 }
		/^Alias name: / {
			if (in_block) finish()
			in_block = 1
			name = substr($0, length("Alias name: ") + 1)
			sub(/^[ \t]+/, "", name)
			sub(/[ \t\r]+$/, "", name)
			active = (tolower(name) == want)
			next
		}
		in_block && active && /^Entry type: / {
			val = substr($0, length("Entry type: ") + 1)
			sub(/[ \t\r]+$/, "", val)
			entry_ok = (val == "PrivateKeyEntry")
			next
		}
		in_block && active && /^[ \t]*SHA256: / {
			val = $0
			sub(/^[ \t]*SHA256:[ \t]*/, "", val)
			sub(/[ \t\r]+$/, "", val)
			fp_count++
			fp_val = normalize(val)
			next
		}
		END {
			if (in_block) finish()
			if (hits != 1 || entry_bad || fp_bad) exit 1
			if (length(fp) != 64 || fp ~ /[^0-9a-f]/ || fp ~ /^0+$/) exit 1
			print fp
		}
	' "$list_file" 2>/dev/null)" || expected_fp=""
	rm -f -- "$list_file" "$list_err"
	[ -n "$expected_fp" ] || die "could not verify the signing key alias and certificate fingerprint"

	local build_log="$secret_dir/lk-build.log"
	if ! LEPTOSKIT_ANDROID_KEYSTORE="$keystore_path" \
		LEPTOSKIT_ANDROID_KEYSTORE_PASSWORD="$keystore_password" \
		LEPTOSKIT_ANDROID_KEY_ALIAS="$key_alias" \
		LEPTOSKIT_ANDROID_KEY_PASSWORD="$key_password" \
		"$lk_path" build --app-target android --release --platform android --build-number "$build_number" \
		>"$build_log" 2>&1; then
		unset keystore_password key_password key_alias
		die "signed Android release build failed; raw build output suppressed"
	fi
	unset keystore_password key_password key_alias
	rm -f -- "$build_log"

	local release_dir="$root/.leptoskit/release/android"
	local collected="$release_dir/${app_name}-${app_version}.${artifact_ext}"
	if [ -L "$collected" ] || [ ! -f "$collected" ] || [ ! -s "$collected" ]; then
		die "lk did not produce the signed ${artifact_label} at .leptoskit/release/android/${app_name}-${app_version}.${artifact_ext}"
	fi
	stage_dir="$root/$STAGE_REL"
	rm -rf -- "$stage_dir"
	mkdir -p "$stage_dir" || die "could not create the Android artifact staging directory"
	chmod 700 "$stage_dir"
	local staged_name="openbudget-${app_version}-build-${build_number}-release.${artifact_ext}"
	local staged="$stage_dir/$staged_name"
	cp -- "$collected" "$staged" || die "could not stage the signed ${artifact_label}"
	chmod 600 "$staged"

	if [ "$artifact_ext" = aab ]; then
		verify_aab "$staged" "$expected_fp" "$jarsigner_path" "$keytool_path"
	else
		verify_apk "$staged" "$expected_fp"
	fi

	(
		cd "$stage_dir"
		if command -v sha256sum >/dev/null 2>&1; then
			sha256sum "$staged_name" >SHA256SUMS
			sha256sum --check --strict --status SHA256SUMS
		else
			shasum -a 256 "$staged_name" >SHA256SUMS
			shasum -a 256 -c SHA256SUMS >/dev/null 2>&1
		fi
	) || die "could not write or verify SHA256SUMS"
	chmod 600 "$stage_dir/SHA256SUMS"
	local listed expected_list path
	listed="$(
		cd "$stage_dir" || exit 1
		for path in * .[!.]* ..?*; do
			if [ -f "$path" ] && [ ! -L "$path" ]; then
				printf '%s\n' "$path"
			fi
		done | LC_ALL=C sort
	)" || die "could not list staged artifacts"
	expected_list="$(printf '%s\n' SHA256SUMS "$staged_name" | LC_ALL=C sort)"
	[ "$listed" = "$expected_list" ] || die "staged Android artifact directory contains unexpected files"

	if ! rm -rf -- "$secret_dir"; then
		die "could not remove the private signing workspace"
	fi
	secret_dir=""
	build_succeeded=true
	printf 'Built and verified signed %s: package=%s version=%s build=%s; staged %s and SHA256SUMS in %s.\n' \
		"$kind" "$PACKAGE_ID" "$app_version" "$build_number" "$staged_name" "$STAGE_REL"
}

# The private review path reuses the exact signing-time source and artifact checks.
if [[ ${BASH_SOURCE[0]} != "$0" ]]; then return; fi
command="${1:-}"
if [ "$#" -gt 0 ]; then shift; fi
case "$command" in
source-check) cmd_source_check "$@" ;;
dry-run) cmd_dry_run "$@" ;;
build-play-aab) cmd_build play-aab "$@" ;;
build-solana-apk) cmd_build solana-apk "$@" ;;
*)
	printf 'usage: release.sh <source-check|dry-run|build-play-aab|build-solana-apk> [options]\n' >&2
	exit 2
	;;
esac
