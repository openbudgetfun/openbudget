#!/usr/bin/env bash
# Validates an installed stable Xcode >= 26 with iPhoneOS SDK >= 26 and writes
# DEVELOPER_DIR to GITHUB_ENV when the default installation must be overridden.
# This script is credential-free and is run only after the inline preflight
# source gate has verified the immutable release commit.
set -euo pipefail
die() {
	printf '::error::%s\n' "$*" >&2
	exit 1
}
note() { printf '::notice::%s\n' "$*"; }
default_developer_dir="${DEVELOPER_DIR:-}"
if [ -z "$default_developer_dir" ]; then
	default_developer_dir="$(xcode-select -p 2>/dev/null || true)"
fi
[ -n "$default_developer_dir" ] ||
	die "Xcode is unavailable: xcode-select -p returned no developer directory"
xcode_error=""
xcode_version=""
xcode_major=""
xcode_sdk=""
xcode_sdk_major=""
check_xcode() {
	local developer_dir="$1"
	local output first_line
	xcode_error=""
	xcode_version=""
	xcode_major=""
	xcode_sdk=""
	xcode_sdk_major=""
	if [ ! -d "$developer_dir" ]; then
		xcode_error="developer directory is unavailable: $developer_dir"
		return 1
	fi
	if ! output="$(DEVELOPER_DIR="$developer_dir" xcodebuild -version 2>/dev/null)"; then
		xcode_error="xcodebuild is unavailable for $developer_dir"
		return 1
	fi
	first_line="$(printf '%s\n' "$output" | awk 'NR == 1 { print; exit }')"
	if printf '%s\n%s\n' "$output" "$developer_dir" |
		grep -Eiq '(^|[^[:alnum:]])beta([^[:alnum:]]|$)'; then
		xcode_error="beta Xcode is not allowed: $first_line ($developer_dir)"
		return 2
	fi
	if ! [[ "$first_line" =~ ^Xcode[[:space:]]+([0-9]+)(\.[0-9]+)*$ ]]; then
		xcode_error="Xcode is unavailable or not stable: $first_line ($developer_dir)"
		return 2
	fi
	xcode_major="${BASH_REMATCH[1]}"
	xcode_version="$(printf '%s\n' "$first_line" | sed -E 's/^Xcode[[:space:]]+//')"
	if [ "$xcode_major" -lt 26 ]; then
		xcode_error="Xcode $xcode_version is older than 26 ($developer_dir)"
		return 3
	fi
	if ! xcode_sdk="$(DEVELOPER_DIR="$developer_dir" xcrun --sdk iphoneos --show-sdk-version 2>/dev/null)"; then
		xcode_error="iPhoneOS SDK is unavailable for $developer_dir"
		return 4
	fi
	xcode_sdk="$(printf '%s' "$xcode_sdk" | tr -d '[:space:]')"
	if ! [[ "$xcode_sdk" =~ ^([0-9]+)(\.[0-9]+)*$ ]]; then
		xcode_error="iPhoneOS SDK version is unavailable or invalid: $xcode_sdk ($developer_dir)"
		return 4
	fi
	xcode_sdk_major="${BASH_REMATCH[1]}"
	if [ "$xcode_sdk_major" -lt 26 ]; then
		xcode_error="iPhoneOS SDK $xcode_sdk is older than 26 ($developer_dir)"
		return 5
	fi
	return 0
}
default_status=0
check_xcode "$default_developer_dir" || default_status=$?
selected_developer_dir=""
selected_version=""
selected_sdk=""
if [ "$default_status" -eq 0 ]; then
	selected_developer_dir="$default_developer_dir"
	selected_version="$xcode_version"
	selected_sdk="$xcode_sdk"
elif [ "$default_status" -eq 3 ] || [ "$default_status" -eq 5 ]; then
	default_old_error="$xcode_error"
	apps_dir="${XCODE_APPLICATIONS_DIR:-/Applications}"
	for app in "$apps_dir"/Xcode*.app; do
		[ -d "$app/Contents/Developer" ] || continue
		candidate="$app/Contents/Developer"
		if [ "$candidate" = "$default_developer_dir" ]; then
			continue
		fi
		candidate_status=0
		check_xcode "$candidate" || candidate_status=$?
		if [ "$candidate_status" -eq 0 ]; then
			selected_developer_dir="$candidate"
			selected_version="$xcode_version"
			selected_sdk="$xcode_sdk"
			break
		fi
	done
	[ -n "$selected_developer_dir" ] ||
		die "no qualifying stable Xcode >= 26 with iPhoneOS SDK >= 26 is installed; refusing unavailable or beta Xcode (default: $default_old_error)"
else
	die "default Xcode is not usable: $xcode_error"
fi
[ -n "$selected_developer_dir" ] || die "no qualifying Xcode was selected"
if [ "$selected_developer_dir" != "$default_developer_dir" ]; then
	[ -n "${GITHUB_ENV:-}" ] ||
		die "GITHUB_ENV is required to select an installed Xcode with DEVELOPER_DIR"
	printf 'DEVELOPER_DIR=%s\n' "$selected_developer_dir" >>"$GITHUB_ENV"
	note "Selected stable Xcode $selected_version (iPhoneOS SDK $selected_sdk) with DEVELOPER_DIR=$selected_developer_dir"
else
	note "Using default stable Xcode $selected_version (iPhoneOS SDK $selected_sdk) at $selected_developer_dir"
fi
