#!/usr/bin/env bash
# Sourced by release.sh. Only the input template in the isolated copy is writable.
: "${work:?}" "${bundle:?}" "${team:?}" "${installer:?}" "${app_identity:?}" "${profile_sha:?}"
: "${category:?}" "${encryption:?}" "${network:?}"

prepare_plist() {
	local plist="$1"
	[[ -f $plist && ! -L $plist && ! -L macos ]] || die "unsafe host plist"
	plutil -insert CFBundleSupportedPlatforms -json '["MacOSX"]' "$plist"
	plutil -insert LSApplicationCategoryType -string "$category" "$plist"
	plutil -insert ITSAppUsesNonExemptEncryption -bool "$encryption" "$plist"
	plutil -replace CFBundleShortVersionString -string "$EXPECTED_VERSION" "$plist"
	plutil -replace CFBundleVersion -string "$BUILD_NUMBER" "$plist"
	verify_plist "$plist"
}

verify_plist() {
	plutil -convert json -o - "$1" | jq -e --arg id "$bundle" --arg version "$EXPECTED_VERSION" \
		--arg build "$BUILD_NUMBER" --arg category "$category" --argjson encryption "$encryption" '
		.CFBundleIdentifier == $id and .CFBundleName == "OpenBudget" and
		.CFBundlePackageType == "APPL" and .CFBundleExecutable == "App" and
		.CFBundleShortVersionString == $version and .CFBundleVersion == $build and
		.CFBundleSupportedPlatforms == ["MacOSX"] and .LSApplicationCategoryType == $category and
		.ITSAppUsesNonExemptEncryption == $encryption
	' >/dev/null || die "Mac host identity or approved plist declaration mismatch"
}

verify_app() {
	local app="$1" main="$1/Contents/MacOS/App" other
	[[ -d $app && ! -L $app && -f $main && -x $main ]] || die "missing native Mac executable"
	other="$(find "$app" -mindepth 1 \( -type l -o -iname '*.app' -o -iname '*.appex' -o -iname '*.xpc' \
		-o -iname '*.framework' -o -iname '*.dylib' -o -iname '*.bundle' -o -iname Helpers -o -iname PlugIns \
		-o -iname LaunchDaemons -o -iname LaunchAgents -o -iname LoginItems -o -iname XPCServices \
		-o \( -type f ! -path "$main" \( -perm -100 -o -perm -010 -o -perm -001 \) \) \) -print)"
	[[ -z $other ]] || die "only a single sandboxed executable is allowed"
	verify_plist "$app/Contents/Info.plist"
}

verify_entitlements() {
	# Exact comparison rejects extra capabilities, strings masquerading as
	# booleans, debug entitlements and network access without explicit consent.
	plutil -convert json -o - "$1" | jq -e --arg team "$team" --arg id "$team.$bundle" --argjson network "$network" '
		. == ({"com.apple.security.app-sandbox":true, "com.apple.application-identifier":$id,
			"com.apple.developer.team-identifier":$team} +
			(if $network then {"com.apple.security.network.client":true} else {} end))
	' >/dev/null || die "invalid sandbox entitlements or application identity"
}

verify_profile() {
	local decoded="$work/decoded.plist" expiry
	[[ -s $1 && ! -L $1 && $(digest "$1") == "$profile_sha" ]] || die "provisioning profile digest mismatch"
	security cms -D -i "$1" >"$decoded" 2>/dev/null || die "invalid provisioning profile"
	expiry="$(plutil -extract ExpirationDate raw -expect date -o - "$decoded")"
	[[ $expiry =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$ &&
		$expiry > $(date -u +%Y-%m-%dT%H:%M:%SZ) ]] || die "expired provisioning profile"
	plutil -extract TeamIdentifier json -o - "$decoded" | jq -e --arg team "$team" '. == [$team]' >/dev/null ||
		die "profile team mismatch"
	plutil -extract Platform json -o - "$decoded" | jq -e '. == ["OSX"]' >/dev/null ||
		die "profile is not for macOS"
	if plutil -type ProvisionedDevices "$decoded" >/dev/null 2>&1 ||
		plutil -type ProvisionsAllDevices "$decoded" >/dev/null 2>&1; then
		die "development or enterprise profile"
	fi
	plutil -extract Entitlements json -o - "$decoded" | jq -e --arg team "$team" --arg id "$team.$bundle" '
		.["com.apple.application-identifier"] == $id and .["com.apple.developer.team-identifier"] == $team and
		([.["get-task-allow"], .["com.apple.security.get-task-allow"]] | all(. == null or . == false))
	' >/dev/null || die "profile entitlement mismatch"
}

verify_package() {
	local expanded="$work/expanded" info signer app
	info="$(LC_ALL=C pkgutil --check-signature "$1" 2>/dev/null)" || die "unverified installer"
	grep -Eq '^[[:space:]]*Status: signed by a certificate trusted by (macOS|Mac OS X)$' <<<"$info" ||
		die "untrusted installer certificate"
	[[ $(sed -n 's/^[[:space:]]*1\. //p' <<<"$info") == "$installer" ]] || die "wrong installer identity"
	pkgutil --expand-full "$1" "$expanded" >/dev/null 2>&1 || die "installer extraction failed"
	app="$(find "$expanded" -type d -name '*.app' -print)"
	[[ $app == */Payload/*.app && $app != *$'\n'* && -d $app ]] || die "expected one Mac app payload"
	local extra
	extra="$(find "$expanded" -path "$app" -prune -o \( -type l -o -name Scripts -o -path '*/Payload/*' \) -print)"
	[[ -z $extra ]] || die "unexpected installer payload or scripts"
	verify_app "$app"
	codesign --verify --deep --strict "$app" >/dev/null 2>&1 || die "invalid application signature"
	signer="$(codesign --display --verbose=4 "$app" 2>&1)" || die "unavailable application signer"
	[[ $(sed -n 's/^TeamIdentifier=//p' <<<"$signer") == "$team" &&
		$(sed -n 's/^Authority=//p' <<<"$signer" | sed -n '1p') == "$app_identity" ]] || die "wrong application signer"
	codesign --display --entitlements :- "$app" >"$work/signed.entitlements" 2>/dev/null ||
		die "cannot extract signed entitlements"
	verify_entitlements "$work/signed.entitlements"
	verify_profile "$app/Contents/embedded.provisionprofile"
}
