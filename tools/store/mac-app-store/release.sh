#!/usr/bin/env bash
# Private Mac App Store builds and App Review. No Developer ID distribution.
set -euo pipefail
umask 077
die() {
	printf 'Mac App Store: %s\n' "$*" >&2
	exit 1
}
phase="${1:?expected prepare, package, preflight or submit}"
token="${OP_SERVICE_ACCOUNT_TOKEN:-}"
export -n token
unset OP_SERVICE_ACCOUNT_TOKEN
case "$phase" in
prepare | preflight) [[ -z $token ]] || die "preflight must be credential-free" ;;
package | submit) [[ -n $token ]] || die "missing protected provider token" ;;
*) die "invalid phase" ;;
esac
[[ -z ${!LEPTOSKIT_PUBLISH_@} && -z ${!LEPTOSKIT_APPLE_@} && -z ${!IOS_@} &&
	-z ${MAC_STORE_PROFILE_BASE64:-} && -z ${MAC_STORE_ENTITLEMENTS_BASE64:-} &&
	-z ${GH_TOKEN:-} ]] || die "unexpected ambient credentials"

bundle=com.openbudget.app
root="$(pwd -P)"
tools="$root/tools/store/mac-app-store"
digest() { shasum -a 256 "$@" | awk '{print $1}'; }
absent() { [[ ! -e $1 && ! -L $1 ]]; }
matches() { [[ -f $1 && ! -L $1 ]] && printf '%s\n' "$2" | cmp -s - "$1"; }
private_dir() { [[ -d $1 && ! -L $1 && $(stat -f %Lp "$1") == 700 ]]; }
field() {
	jq -er --arg key "$1" '.[$key] | select(type == "string" and test("\\S") and
		(test("[[:cntrl:]]") | not))' <<<"$MAC_STORE_LOCK" || die "missing lock field $1"
}

verify_source() {
	[[ ${MAC_APP_STORE_ENABLED:-} == true && ${LK_RELEASE_PLAN:-} == true &&
		${GITHUB_EVENT_NAME:-} == workflow_run && ${GITHUB_REPOSITORY:-} == openbudgetfun/openbudget &&
		${GITHUB_REF:-} == refs/heads/main && ${GITHUB_RUN_ID:-} =~ ^[1-9][0-9]*$ &&
		${GITHUB_RUN_ATTEMPT:-} =~ ^[1-9][0-9]*$ ]] || die "requires enabled automatic main release and plan"
	jq -e --arg repo "$GITHUB_REPOSITORY" --arg sha "$EXPECTED_SHA" '
		.action == "completed" and .repository.full_name == $repo and
		(.workflow_run | .event == "push" and .path == ".github/workflows/release.yml"
			and .conclusion == "success" and .head_sha == $sha and .head_branch == "main"
			and .repository.full_name == $repo and .head_repository.full_name == $repo)
	' "$GITHUB_EVENT_PATH" >/dev/null || die "untrusted release origin"
	[[ $EXPECTED_SHA =~ ^[a-f0-9]{40}$ && $EXPECTED_TREE =~ ^[a-f0-9]{40}$ &&
		$(git rev-parse HEAD) == "$EXPECTED_SHA" && $(git rev-parse 'HEAD^{tree}') == "$EXPECTED_TREE" &&
		-z $(git status --porcelain) ]] || die "release commit, tree or checkout mismatch"
	git rev-list --first-parent refs/remotes/origin/main | grep -Fx "$EXPECTED_SHA" >/dev/null ||
		die "release is not on main"
	bash scripts/check-release-version.sh --expect-version "$EXPECTED_VERSION" --expect-build "$BUILD_NUMBER"
	[[ $(git rev-parse --verify "refs/tags/v$EXPECTED_VERSION^{commit}") == "$EXPECTED_SHA" ]] ||
		die "immutable tag mismatch"
	awk '
		/^\[/ { section=$0 }
		section=="[app]" && /^name *= *"openbudget_kit"$/ {app++}
		section=="[native]" && /^package_id *= *"com\.openbudget\.app"$/ {id++}
		section=="[targets.macos]" && /^platform *= *"macos"$/ {mac++}
		END {exit !(app==1 && id==1 && mac==1)}
	' leptoskit.toml || die "unexpected app, bundle or macos target"
}

verify_lock() {
	jq -es 'length == 1 and (.[0] | type == "object" and
		(.non_exempt_encryption | type == "boolean") and (.network_client | type == "boolean"))' \
		<<<"${MAC_STORE_LOCK:-}" >/dev/null || die "missing protected lock or capability declarations"
	team="$(field team_id)"
	app_id="$(field app_id)"
	category="$(field category)"
	encryption="$(jq -r .non_exempt_encryption <<<"$MAC_STORE_LOCK")"
	network="$(jq -r .network_client <<<"$MAC_STORE_LOCK")"
	app_identity="$(field app_identity)"
	installer="$(field installer_identity)"
	[[ $team =~ ^[A-Z0-9]{10}$ && $app_id =~ ^[1-9][0-9]*$ &&
		$category =~ ^public\.app-category\.[a-z][a-z0-9-]*$ &&
		$app_identity == "Apple Distribution: "?*" ($team)" &&
		$installer == "3rd Party Mac Developer Installer: "?*" ($team)" ]] ||
		die "invalid category, team, Apple app ID or certificate class"
	profile_sha="$(field profile_sha256)"
	entitlements_sha="$(field entitlements_sha256)"
	lk_sha="$(field lk_sha256)"
	local pin revision
	for pin in "$profile_sha" "$entitlements_sha" "$lk_sha"; do
		[[ $pin =~ ^[a-f0-9]{64}$ && ! $pin =~ ^0+$ ]] || die "invalid SHA-256 pin"
	done
	revision="$(field lk_revision)"
	lk="$(command -v lk)" || die "missing pinned LeptosKit"
	[[ $revision =~ ^[0-9a-f]{40}$ && ! $revision =~ ^0+$ && $lk == /* &&
		-f $lk && ! -L $lk && $lk != "$root/"* && $lk != "$RUNNER_TEMP/"* &&
		$(digest "$lk") == "$lk_sha" ]] || die "untrusted LeptosKit binary or revision"
	volume="$(field root)"
	pin="$(field volume_id)"
	[[ $volume == /* && $volume != / && $volume != "$root" && $volume != "$root/"* &&
		$volume != "$RUNNER_TEMP" && $volume != "$RUNNER_TEMP/"* && -d $volume &&
		$(cd "$volume" && pwd -P) == "$volume" && $pin =~ ^[a-f0-9]{32}$ ]] || die "unsafe volume"
	local device parent
	device="$(stat -f %d "$volume")"
	parent="$(stat -f %d "$volume/..")"
	[[ $device =~ ^[0-9]+$ && $parent =~ ^[0-9]+$ && $device != "$parent" ]] || die "private volume missing"
	matches "$volume/.openbudget-mac-volume" "$pin" || die "private volume identifier mismatch"
}

verify_approval() {
	local expected expires now
	approval="macos:$EXPECTED_TREE:$bundle:$EXPECTED_VERSION:$BUILD_NUMBER:$team:$app_id"
	approval="$approval:$category:encryption=$encryption:sandbox:network-client=$network:$(printf '%s' "$MAC_STORE_LOCK" | digest)"
	[[ ${STORE_PLAN_SHA256:-} =~ ^[0-9a-f]{64}$ && ! $STORE_PLAN_SHA256 =~ ^0+$ ]] || die "missing approved request digest"
	approval="$approval:$STORE_PLAN_SHA256"
	binding="$approval:$EXPECTED_SHA"
	case "$phase" in
	prepare | package)
		consent="${MAC_STORE_CAPTURE:-}"
		expected="$approval:sign"
		;;
	preflight | submit)
		consent="${MAC_STORE_DECLARATIONS:-}"
		expected="$approval:declarations-confirmed:mac-screenshots:manual-release"
		;;
	esac
	expires="${consent##*:}"
	now="$(date +%s)"
	[[ $expires =~ ^[1-9][0-9]{9}$ && $expires -gt $now && $expires -le $((now + 604800)) &&
		$consent == "$expected:$expires" ]] || die "owner approval missing, expired or mismatched"
}

# The approval is for the PR tree. Bind the final merge and tool pins once,
# before signing, across all run IDs for this package and build.
open_slot() {
	slot="$volume/macos-$bundle-$BUILD_NUMBER"
	custody="$slot/signing"
	pkg="$custody/OpenBudget.pkg"
	attempt="$slot/attempted"
	if [[ $phase == prepare ]] && absent "$slot"; then
		mkdir "$slot"
		printf '%s\n' "$binding" >"$slot/source"
		chmod 400 "$slot/source"
	fi
	private_dir "$slot" || die "missing or unsafe release slot"
	matches "$slot/source" "$binding" || die "missing or conflicting release binding"
}

check_receipt() {
	local receipt
	receipt="$(printf '%s' "$GITHUB_RUN_ID:$GITHUB_RUN_ATTEMPT:$consent:$1:$2" | digest)"
	[[ $receipt =~ ^[0-9a-f]{64}$ ]] || die "invalid preflight receipt"
	if [[ $phase == prepare || $phase == preflight ]]; then
		printf 'receipt=%s\n' "$receipt" >>"$GITHUB_OUTPUT"
	else
		[[ ${MAC_STORE_RECEIPT:-} == "$receipt" ]] || die "missing matching preflight"
	fi
}

read_package() {
	private_dir "$custody" && [[ -s $pkg && -f $pkg && ! -L $pkg ]] || die "missing or interrupted signing"
	sha="$(digest "$pkg")"
	identity="$binding:$sha"
	[[ $sha =~ ^[0-9a-f]{64}$ ]] || die "invalid installer digest"
	matches "$custody/ready" "$identity" || die "incomplete signing or installer digest mismatch"
}

check_signers() {
	local identities
	identities="$(security find-identity -v 2>/dev/null)" || die "signing keychain unavailable"
	for name in "$app_identity" "$installer"; do
		[[ $(grep -Fc "\"$name\"" <<<"$identities") == 1 ]] || die "missing or ambiguous signing identity"
	done
}

resolve_signing_files() {
	# Decode only into the private job temp directory. Never expose the profile
	# or entitlements in process arguments, the build environment or job logs.
	# shellcheck disable=SC2016
	OP_SERVICE_ACCOUNT_TOKEN="$token" monosecret --file "$tools/monosecret.toml" \
		--reason "OpenBudget Mac App Store signing $EXPECTED_SHA build $BUILD_NUMBER" run --profile mac_store \
		--include MAC_STORE_PROFILE_BASE64 --include MAC_STORE_ENTITLEMENTS_BASE64 \
		-- env -u OP_SERVICE_ACCOUNT_TOKEN bash -euo pipefail -c '
			umask 077
			profile=${MAC_STORE_PROFILE_BASE64:?}
			entitlements=${MAC_STORE_ENTITLEMENTS_BASE64:?}
			unset MAC_STORE_PROFILE_BASE64 MAC_STORE_ENTITLEMENTS_BASE64
			printf "%s" "$profile" | base64 --decode >"$1"
			printf "%s" "$entitlements" | base64 --decode >"$2"
		' mac-store "$profile" "$entitlements" >/dev/null 2>&1 || die "signing material unavailable"
	unset token
}

package() {
	if ! absent "$attempt" || ! absent "$slot/submitted"; then die "refusing to replace an attempted installer"; fi
	check_signers
	check_receipt sign "$binding"
	if [[ $phase == prepare ]]; then return; fi
	local copy="$work/source" profile="$work/profile.provisionprofile" entitlements="$work/Store.entitlements"
	local app=.leptoskit/macos/App.app out="$work/OpenBudget.pkg"
	mkdir "$copy"
	git checkout-index --all --prefix="$copy/"
	(
		cd "$copy"
		prepare_plist macos/Info.plist
		"$lk" --app-target macos native build macos --release --unsigned --build-number "$BUILD_NUMBER" \
			>/dev/null 2>&1 || die "unsigned Mac build failed"
		verify_app "$app"
	)
	resolve_signing_files
	verify_profile "$profile"
	[[ $(digest "$entitlements") == "$entitlements_sha" ]] || die "approved entitlements digest mismatch"
	verify_entitlements "$entitlements"
	verify_approval
	[[ $(digest "$lk") == "$lk_sha" ]] || die "packager changed"
	# An interrupted signer leaves this reservation in place. Never re-sign.
	mkdir "$custody" || die "signing already claimed"
	(
		cd "$copy"
		"$lk" --app-target macos native package-mac-app-store --app "$app" --build-number "$BUILD_NUMBER" \
			--approved-entitlements "$entitlements" --provisioning-profile "$profile" --team-id "$team" \
			--app-identity "$app_identity" --installer-identity "$installer" --out "$out" \
			>/dev/null 2>&1 || die "packaging interrupted, do not re-sign"
	)
	[[ -s $out && -f $out && ! -L $out ]] || die "missing installer"
	cp "$out" "$pkg"
	chmod 400 "$pkg"
	[[ $(digest "$pkg") == "$(digest "$out")" ]] || die "installer copy mismatch"
	verify_package "$pkg"
	printf '%s:%s\n' "$binding" "$(digest "$pkg")" >"$custody/ready"
	chmod 400 "$custody/ready"
	echo "Verified private Mac App Store installer."
}

review() {
	local mode=submit
	if ! absent "$attempt"; then
		private_dir "$attempt" || die "unsafe attempt record"
		matches "$attempt/identity" "$identity" || die "damaged attempt record"
		if matches "$slot/submitted" "$identity"; then
			echo "Review already submitted."
			return
		fi
		mode=resume
	fi
	absent "$slot/submitted" || die "inconsistent review state"
	local args=(--app-target macos publish apple --platform macos --artifact "$pkg" --sha256 "$sha"
		--team-id "$team" --app-id "$app_id" --bundle-id "$bundle"
		--marketing-version "$EXPECTED_VERSION" --build-number "$BUILD_NUMBER")
	if [[ $phase == preflight ]]; then
		verify_package "$pkg"
		"$lk" "${args[@]}" --preflight >/dev/null 2>&1 || die "credential-free Mac review preflight failed"
	fi
	check_receipt "$mode" "$identity"
	if [[ $phase == preflight ]]; then return; fi
	args+=(--submit --declarations-confirmed)
	if [[ $mode == resume ]]; then args+=(--resume); fi
	# Claim only after resolution. Every subsequent attempt must use upload-free resume.
	# shellcheck disable=SC2016
	OP_SERVICE_ACCOUNT_TOKEN="$token" monosecret --file "$tools/monosecret.toml" \
		--reason "OpenBudget Mac App Review $mode $EXPECTED_SHA build $BUILD_NUMBER" run --profile mac_review \
		--include LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID --include LEPTOSKIT_PUBLISH_APPLE_KEY_ID \
		--include LEPTOSKIT_PUBLISH_APPLE_KEY -- env -u OP_SERVICE_ACCOUNT_TOKEN bash -euo pipefail -c '
			: "${LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID:?}" "${LEPTOSKIT_PUBLISH_APPLE_KEY_ID:?}" "${LEPTOSKIT_PUBLISH_APPLE_KEY:?}"
			slot=$1 mode=$2 identity=$3
			shift 3
			(
				unset LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID LEPTOSKIT_PUBLISH_APPLE_KEY_ID LEPTOSKIT_PUBLISH_APPLE_KEY
				umask 077
				[[ ! -e $slot/submitted && ! -L $slot/submitted ]]
				if [[ $mode == submit ]]; then
					mkdir "$slot/attempted"
					printf "%s\n" "$identity" >"$slot/attempted/identity"
				else
					printf "%s\n" "$identity" | cmp -s - "$slot/attempted/identity"
				fi
			)
			exec "$@"
		' mac-review "$slot" "$mode" "$identity" "$lk" "${args[@]}" >/dev/null 2>&1 || {
		absent "$attempt" && die "credentials or preparation failed before upload"
		die "review outcome uncertain, only resume is allowed"
	}
	(
		set -C
		printf '%s\n' "$identity" >"$slot/submitted"
	)
	echo "Submitted for Mac App Review with manual public release."
}

verify_source
verify_lock
verify_approval
if [[ $phase == prepare || $phase == preflight ]]; then
	bash scripts/store-plan.sh macos mac-app-store "$volume" "$lk"
fi
open_slot
work="$(mktemp -d "${RUNNER_TEMP:?}/openbudget-mac.XXXXXXXX")"
trap 'rm -rf -- "$work"' EXIT
# shellcheck source=tools/store/mac-app-store/verify.sh
source "$tools/verify.sh"
case "$phase" in
prepare | package)
	if absent "$custody"; then
		package
	else
		read_package
		echo "Reusing verified private installer."
	fi
	;;
preflight | submit)
	read_package
	review
	;;
esac
