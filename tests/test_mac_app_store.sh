#!/usr/bin/env bash
# No keychain, network, real signing, secret provider or live Apple service.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd -P)"
wf="$root/.github/workflows/mac-app-store.yml"
tmp="$(mktemp -d)"
tmp="$(cd "$tmp" && pwd -P)"
trap 'rm -rf "$tmp"' EXIT
fail() {
	echo "FAIL: $*" >&2
	exit 1
}
digest() { shasum -a 256 "$@" | awk '{print $1}'; }
for required in 'workflow_run:' "vars.MAC_APP_STORE_ENABLED == 'true'" "github.event.workflow_run.path == '.github/workflows/release.yml'" \
	"needs.preflight.outputs.release == 'true'" 'environment: mac-app-store' 'environment: mac-app-review' \
	'group: openbudget-mac-app-store' 'group: openbudget-mac-app-review' "vars.MAC_STORE_DECLARATIONS != ''" "vars.STORE_PLAN_SHA256 != ''" "vars.LK_RELEASE_PLAN != ''" \
	'release.sh prepare' 'release.sh package' 'release.sh preflight' 'release.sh submit'; do
	grep -Fq "$required" "$wf" || fail "missing $required"
done
[[ $(grep -c 'bash scripts/release-gate.sh macos' "$wf") == 3 && $(grep -c 'persist-credentials: false' "$wf") == 3 &&
$(grep -c 'secrets.OP_SERVICE_ACCOUNT_TOKEN' "$wf") == 2 ]] || fail "workflow boundary"
if grep -Eq 'workflow_dispatch|^  (push|release|pull_request):|upload-artifact|download-artifact|: write|publish macos' "$wf"; then
	fail "unexpected trigger, public handoff or permissions"
fi

export FIXTURE="$tmp" PATH="$tmp/bin:$PATH" RUNNER_TEMP="$tmp/temp"
mkdir -p "$tmp/bin" "$tmp/repo/scripts" "$tmp/repo/tools/store" "$tmp/repo/macos" "$RUNNER_TEMP"
cp -R "$root/tools/store/mac-app-store" "$tmp/repo/tools/store/"
cp "$root/scripts/"{check-release-version,store-plan}.sh "$tmp/repo/scripts/"
cp "$root/macos/Info.plist" "$tmp/repo/macos/"
cp "$root/leptoskit.toml" "$root/Cargo.toml" "$root/Cargo.lock" "$tmp/repo/"
cd "$tmp/repo"
echo '{"build":42}' >build.json
git init -q -b main
git add .
export EXPECTED_TREE EXPECTED_SHA EXPECTED_VERSION BUILD_NUMBER=42
EXPECTED_TREE="$(git write-tree)"
EXPECTED_SHA="$(printf 'tree %s\nauthor Test <test@example.invalid> 1700000000 +0000\ncommitter Test <test@example.invalid> 1700000000 +0000\n\nfixture\n' \
	"$EXPECTED_TREE" | git hash-object -t commit -w --stdin)"
git update-ref HEAD "$EXPECTED_SHA"
git update-ref refs/remotes/origin/main HEAD
metadata="$(bash scripts/check-release-version.sh --format values)"
EXPECTED_VERSION="${metadata% *}"
git update-ref "refs/tags/v$EXPECTED_VERSION" HEAD
export GITHUB_EVENT_NAME=workflow_run GITHUB_REPOSITORY=openbudgetfun/openbudget GITHUB_REF=refs/heads/main
export GITHUB_RUN_ID=101 GITHUB_RUN_ATTEMPT=1 GITHUB_EVENT_PATH="$tmp/event" GITHUB_OUTPUT="$tmp/output"
jq -n --arg repo "$GITHUB_REPOSITORY" --arg sha "$EXPECTED_SHA" '
	{action:"completed",repository:{full_name:$repo},workflow_run:{path:".github/workflows/release.yml",
		event:"push",head_branch:"main",head_sha:$sha,conclusion:"success",
		head_repository:{full_name:$repo},repository:{full_name:$repo}}}' >"$GITHUB_EVENT_PATH"
jq '.workflow_run.head_repository.full_name="fork/repo"' "$tmp/event" >"$tmp/fork"

# Use the system plist utility on macOS. Synthetic tools never call Apple.
cat >"$tmp/bin/stat" <<'MOCK'
#!/usr/bin/env bash
set -eu
if [[ $2 == %d ]]; then
	if [[ $3 == */.. || ${UNMOUNTED:-} == yes ]]; then echo 1; else echo 2; fi
else
	/usr/bin/stat -f %Lp "$3"
fi
MOCK
cat >"$tmp/bin/security" <<'MOCK'
#!/usr/bin/env bash
set -eu
[[ -z ${OP_SERVICE_ACCOUNT_TOKEN:-} && -z ${MAC_STORE_PROFILE_BASE64:-} ]]
case "$1" in
find-identity)
	echo '  1) ABCD "Apple Distribution: Example (TEAM123456)"'
	if [[ ${NO_INSTALLER:-} != yes ]]; then echo '  2) EDFC "3rd Party Mac Developer Installer: Example (TEAM123456)"'; fi ;;
cms)
	[[ $2 == -D && $3 == -i && -s $4 ]]
	cat "$4" ;;
*) exit 1 ;;
esac
MOCK
cat >"$tmp/bin/monosecret" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
[[ $OP_SERVICE_ACCOUNT_TOKEN == synthetic-token && $1 == --file && $2 == */mac-app-store/monosecret.toml &&
	$3 == --reason && $5 == run && $6 == --profile ]]
echo "$7" >>"$FIXTURE/profiles"
echo "$*" >>"$FIXTURE/argv"
echo RAW_MONO_SECRET >&2
[[ ${SECRET_FAIL:-} != yes ]]
shift 6
case "$1" in
mac_store)
	[[ "$1 $2 $3 $4 $5 $6" == 'mac_store --include MAC_STORE_PROFILE_BASE64 --include MAC_STORE_ENTITLEMENTS_BASE64 --' ]]
	export MAC_STORE_PROFILE_BASE64="$(base64 <"$FIXTURE/profile")"
	export MAC_STORE_ENTITLEMENTS_BASE64="$(base64 <"$FIXTURE/entitlements")"
	shift 6 ;;
mac_review)
	[[ "$1 $2 $3 $4 $5 $6 $7 $8" == 'mac_review --include LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID --include LEPTOSKIT_PUBLISH_APPLE_KEY_ID --include LEPTOSKIT_PUBLISH_APPLE_KEY --' ]]
	export LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID=mock-issuer LEPTOSKIT_PUBLISH_APPLE_KEY_ID=mock-key-id LEPTOSKIT_PUBLISH_APPLE_KEY=mock-private-key
	shift 8 ;;
*) exit 1 ;;
esac
exec "$@"
MOCK
cat >"$tmp/bin/lk" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
[[ -z ${OP_SERVICE_ACCOUNT_TOKEN:-} && -z ${MAC_STORE_PROFILE_BASE64:-} && -z ${MAC_STORE_ENTITLEMENTS_BASE64:-} ]]
echo "$*" >>"$FIXTURE/argv"
if [[ $1 == release ]]; then
	[[ $# == 8 && $5 == --request-sha256 && $6 == "$STORE_PLAN_SHA256" && $7 == --merged-commit && $8 == "$EXPECTED_SHA" &&
		$2 == plan && $3 == --input && -z ${!LEPTOSKIT_PUBLISH_@} ]]
	jq -e '.platform=="macos" and .target=="macos" and .distribution=="mac-app-store"' "$4" >/dev/null
	jq --arg sha "$8" --arg store "${PLAN:-mac-app-store}" '.candidate.commit=$sha | . + {distribution:$store,route:"store",release_id:"fixture",reasons:[]}' "$4"
	exit
fi
echo RAW_LK_SECRET >&2
[[ $1 == --app-target && $2 == macos ]]
shift 2
app=.leptoskit/macos/App.app
if [[ $1 == native ]]; then
	[[ -z ${!LEPTOSKIT_PUBLISH_@} && $PWD == "$RUNNER_TEMP/"* ]]
	if [[ $2 == build ]]; then
		[[ $* == "native build macos --release --unsigned --build-number 42" ]]
		plutil -convert json -o - macos/Info.plist | jq -e '.CFBundleSupportedPlatforms==["MacOSX"] and
			.LSApplicationCategoryType=="public.app-category.finance" and .ITSAppUsesNonExemptEncryption==false and
			.CFBundleVersion=="42"' >/dev/null
		mkdir -p "$app/Contents/MacOS"
		cp macos/Info.plist "$app/Contents/"
		echo synthetic >"$app/Contents/MacOS/App"
		chmod +x "$app/Contents/MacOS/App"
		if [[ ${HELPER:-} == yes ]]; then mkdir "$app/Contents/Helpers"; fi
		if [[ ${WRONG_BUILD:-} == yes ]]; then plutil -replace CFBundleVersion -string 99 "$app/Contents/Info.plist"; fi
		exit 0
	fi
	[[ $# == 18 && $2 == package-mac-app-store && $3 == --app && $4 == "$app" &&
		$5 == --build-number && $6 == 42 && $7 == --approved-entitlements && $8 == /*/Store.entitlements &&
		$9 == --provisioning-profile && ${10} == /*/profile.provisionprofile && ${11} == --team-id &&
		${12} == TEAM123456 && ${13} == --app-identity && ${14} == 'Apple Distribution: Example (TEAM123456)' &&
		${15} == --installer-identity && ${16} == '3rd Party Mac Developer Installer: Example (TEAM123456)' &&
		${17} == --out && ${18} == /*/OpenBudget.pkg ]]
	echo sign >>"$FIXTURE/events"
	[[ ${INTERRUPT_SIGN:-} != yes ]]
	mkdir Payload
	cp -R "$app" Payload/
	cp "${10}" Payload/App.app/Contents/embedded.provisionprofile
	tar -cf "${18}" Payload
	exit
fi
[[ $1 == publish && $2 == apple && $3 == --platform && $4 == macos && $5 == --artifact &&
	$6 == /*/macos-com.openbudget.app-42/signing/OpenBudget.pkg && $7 == --sha256 &&
	$9 == --team-id && ${10} == TEAM123456 && ${11} == --app-id && ${12} == 123456 &&
	${13} == --bundle-id && ${14} == com.openbudget.app && ${15} == --marketing-version &&
	${16} == "$EXPECTED_VERSION" && ${17} == --build-number && ${18} == 42 ]]
pkg="$6" sha="$8"
shift 18
if [[ $* == --preflight ]]; then
	[[ -z ${!LEPTOSKIT_PUBLISH_@} && $(shasum -a 256 "$pkg" | awk '{print $1}') == "$sha" && ${REJECT_PREFLIGHT:-} != yes ]]
	exit
fi
[[ $LEPTOSKIT_PUBLISH_APPLE_KEY == mock-private-key && $LEPTOSKIT_PUBLISH_APPLE_ISSUER_ID == mock-issuer &&
	$LEPTOSKIT_PUBLISH_APPLE_KEY_ID == mock-key-id ]]
case "$*" in
'--submit --declarations-confirmed') echo upload >>"$FIXTURE/events" ;;
'--submit --declarations-confirmed --resume') echo resume >>"$FIXTURE/events" ;;
*) exit 1 ;;
esac
[[ ${INTERRUPT_UPLOAD:-} != yes ]]
MOCK
cat >"$tmp/bin/pkgutil" <<'MOCK'
#!/usr/bin/env bash
set -eu
case "$1" in
--check-signature)
	echo '  Status: signed by a certificate trusted by macOS'
	echo "    1. 3rd Party Mac Developer Installer: Example (${INSTALLER_TEAM:-TEAM123456})" ;;
--expand-full)
	mkdir "$3"
	tar -xf "$2" -C "$3" ;;
*) exit 1 ;;
esac
MOCK
cat >"$tmp/bin/codesign" <<'MOCK'
#!/usr/bin/env bash
set -eu
case "$1 $2" in
'--verify --deep') [[ $3 == --strict && ${BAD_SIGNATURE:-} != yes ]] ;;
'--display --verbose=4')
	echo "TeamIdentifier=${SIGNER_TEAM:-TEAM123456}"
	echo 'Authority=Apple Distribution: Example (TEAM123456)' ;;
'--display --entitlements')
	if [[ ${BAD_SIGNED_SANDBOX:-} == yes ]]; then cat "$FIXTURE/bad"; else cat "$FIXTURE/entitlements"; fi ;;
*) exit 1 ;;
esac
MOCK
chmod +x "$tmp/bin/"*
cat >"$tmp/profile" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>TeamIdentifier</key><array><string>TEAM123456</string></array>
<key>Platform</key><array><string>OSX</string></array>
<key>ExpirationDate</key><date>2099-01-01T00:00:00Z</date>
<key>Entitlements</key><dict>
<key>com.apple.application-identifier</key><string>TEAM123456.com.openbudget.app</string>
<key>com.apple.developer.team-identifier</key><string>TEAM123456</string>
</dict></dict></plist>
PLIST
cat >"$tmp/entitlements" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>com.apple.application-identifier</key><string>TEAM123456.com.openbudget.app</string>
<key>com.apple.developer.team-identifier</key><string>TEAM123456</string>
<key>com.apple.security.app-sandbox</key><true/>
<key>com.apple.security.network.client</key><true/>
</dict></plist>
PLIST
sed 's/network.client/network.server/' "$tmp/entitlements" >"$tmp/bad"
touch "$tmp/events" "$tmp/profiles" "$tmp/argv"
export MAC_APP_STORE_ENABLED=true LK_RELEASE_PLAN=true MAC_STORE_LOCK MAC_STORE_CAPTURE MAC_STORE_DECLARATIONS MAC_STORE_RECEIPT
approve_plan() {
	jq -n --arg tree "tree:$EXPECTED_TREE" --arg version "$EXPECTED_VERSION" '
		{app_id:"com.openbudget.app",target:"macos",platform:"macos",distribution:"mac-app-store",
		candidate:{commit:$tree,version:$version,build:42},shipped:null,intent:"bootstrap"}' >"$tmp/request"
	STORE_PLAN_SHA256="$(digest "$tmp/request")"
	export STORE_PLAN_SHA256
	mkdir -p "$volume/plans/mac-app-store/$STORE_PLAN_SHA256"
	mv "$tmp/request" "$volume/plans/mac-app-store/$STORE_PLAN_SHA256/request.json"
}
setup() {
	volume="$tmp/$1"
	mkdir "$volume"
	slot="$volume/macos-com.openbudget.app-42"
	echo '11111111111111111111111111111111' >"$volume/.openbudget-mac-volume"
	MAC_STORE_LOCK="$(jq -cn --arg root "$volume" --arg lk_sha256 "$(digest "$tmp/bin/lk")" --arg lk_revision "$EXPECTED_SHA" \
		--arg profile_sha256 "$(digest "$tmp/profile")" --arg entitlements_sha256 "$(digest "$tmp/entitlements")" '
		$ARGS.named + {volume_id:"11111111111111111111111111111111",team_id:"TEAM123456",app_id:"123456",
		category:"public.app-category.finance",non_exempt_encryption:false,network_client:true,
		app_identity:"Apple Distribution: Example (TEAM123456)",installer_identity:"3rd Party Mac Developer Installer: Example (TEAM123456)"}')"
	approve_plan
	approval="macos:$EXPECTED_TREE:com.openbudget.app:$EXPECTED_VERSION:42:TEAM123456:123456:public.app-category.finance:encryption=false:sandbox:network-client=true:$(printf '%s' "$MAC_STORE_LOCK" | digest):$STORE_PLAN_SHA256"
	expires="$(($(date +%s) + 3600))"
	MAC_STORE_CAPTURE="$approval:sign:$expires"
	MAC_STORE_DECLARATIONS="$approval:declarations-confirmed:mac-screenshots:manual-release:$expires"
	MAC_STORE_RECEIPT=""
}
run() {
	local status="$1" phase="$2" outcome=ok
	shift 2
	: >"$GITHUB_OUTPUT"
	(
		unset OP_SERVICE_ACCOUNT_TOKEN GH_TOKEN
		if [[ $phase == package || $phase == submit ]]; then export OP_SERVICE_ACCOUNT_TOKEN=synthetic-token; fi
		env "$@" bash tools/store/mac-app-store/release.sh "$phase"
	) >"$tmp/log" 2>&1 || outcome=failed
	if grep -Eq 'RAW_(LK|MONO)_SECRET|synthetic-token|mock-private-key|mock-issuer|mock-key-id' "$tmp/log" "$tmp/argv"; then
		fail "secret or raw tool output in logs or argv"
	fi
	[[ $outcome == "$status" ]] || {
		cat "$tmp/log" >&2
		fail "$phase expected $status, got $outcome"
	}
	[[ -z $(ls -A "$RUNNER_TEMP") ]] || fail "temporary signing data survived"
}
approved() {
	run ok "$1"
	MAC_STORE_RECEIPT="$(sed -n 's/^receipt=//p' "$GITHUB_OUTPUT")"
	[[ $MAC_STORE_RECEIPT =~ ^[a-f0-9]{64}$ ]] || fail "no approval receipt"
}

setup private
run failed prepare MAC_APP_STORE_ENABLED=false
run failed prepare LK_RELEASE_PLAN=false
run failed prepare STORE_PLAN_SHA256=
run failed prepare STORE_PLAN_SHA256="$(digest "$tmp/profile")"
run failed prepare PLAN=app-store
run failed prepare GITHUB_EVENT_NAME=workflow_dispatch
run failed prepare GITHUB_RUN_ATTEMPT=
run failed prepare GITHUB_EVENT_PATH="$tmp/fork"
run failed prepare EXPECTED_TREE="$EXPECTED_SHA"
run failed prepare EXPECTED_SHA="$EXPECTED_TREE"
run failed prepare EXPECTED_VERSION=9.9.9
run failed prepare BUILD_NUMBER=43
run failed prepare MAC_STORE_LOCK=
run failed prepare MAC_STORE_LOCK="$(jq -c 'del(.non_exempt_encryption)' <<<"$MAC_STORE_LOCK")"
run failed prepare MAC_STORE_LOCK="$(jq -c '.lk_sha256=.profile_sha256' <<<"$MAC_STORE_LOCK")"
run failed prepare MAC_STORE_LOCK="$(jq -c '.team_id="TEAM000000"' <<<"$MAC_STORE_LOCK")"
run failed prepare MAC_STORE_LOCK="$(jq -c '.app_identity="Developer ID Application: Example (TEAM123456)"' <<<"$MAC_STORE_LOCK")"
run failed prepare MAC_STORE_CAPTURE=
run failed prepare MAC_STORE_CAPTURE="$approval:sign:1000000000"
run failed prepare MAC_STORE_CAPTURE="${MAC_STORE_CAPTURE/finance/games}"
run failed prepare UNMOUNTED=yes
git update-ref -d "refs/tags/v$EXPECTED_VERSION"
run failed prepare
git update-ref "refs/tags/v$EXPECTED_VERSION" HEAD
[[ ! -e $slot && ! -s $tmp/profiles ]] || fail "ineligible source reached custody"
run failed prepare NO_INSTALLER=yes
run failed package
approved prepare
run failed package GITHUB_RUN_ATTEMPT=2
run failed package HELPER=yes
run failed package WRONG_BUILD=yes
[[ ! -s $tmp/profiles ]] || fail "secret before build verification"
run failed package SECRET_FAIL=yes
cp "$tmp/profile" "$tmp/original"
echo tampered >>"$tmp/profile"
run failed package
cp "$tmp/original" "$tmp/profile"
[[ ! -e $slot/signing ]] || fail "authentication failures claimed signing"
run ok package
cmp "$root/macos/Info.plist" macos/Info.plist || fail "checkout plist changed"
run ok prepare
[[ ! -s $GITHUB_OUTPUT ]] || fail "repeated signing authorized"
[[ $(cat "$tmp/events") == sign ]] || fail "unexpected signing count"
echo "Mac source, lock, owner approval, isolated plist, sandbox and signing tests passed."

run failed preflight STORE_PLAN_SHA256=
# The same tree and even semantically identical JSON cannot change the
# owner-approved bytes once custody is bound.
jq -c . "$volume/plans/mac-app-store/$STORE_PLAN_SHA256/request.json" >"$tmp/reformatted"
new_pin="$(digest "$tmp/reformatted")"
mkdir "$volume/plans/mac-app-store/$new_pin"
mv "$tmp/reformatted" "$volume/plans/mac-app-store/$new_pin/request.json"
for step in prepare preflight; do
	run failed "$step" STORE_PLAN_SHA256="$new_pin" \
		MAC_STORE_CAPTURE="${MAC_STORE_CAPTURE/$STORE_PLAN_SHA256/$new_pin}" \
		MAC_STORE_DECLARATIONS="${MAC_STORE_DECLARATIONS/$STORE_PLAN_SHA256/$new_pin}"
	grep -q 'conflicting release binding' "$tmp/log" || fail "request digest not bound to custody"
done
run failed preflight MAC_STORE_DECLARATIONS=
run failed preflight MAC_STORE_DECLARATIONS="${MAC_STORE_DECLARATIONS%:*}:1000000000"
run failed preflight MAC_STORE_DECLARATIONS="${MAC_STORE_DECLARATIONS/manual-release/automatic}"
run failed preflight MAC_STORE_DECLARATIONS="${MAC_STORE_DECLARATIONS/mac-screenshots/none}"
run failed preflight MAC_STORE_DECLARATIONS="${MAC_STORE_DECLARATIONS/encryption=false/encryption=true}"
run failed preflight INSTALLER_TEAM=TEAM999999
run failed preflight SIGNER_TEAM=TEAM999999
run failed preflight BAD_SIGNATURE=yes
run failed preflight BAD_SIGNED_SANDBOX=yes
run failed preflight REJECT_PREFLIGHT=yes
run failed preflight LEPTOSKIT_PUBLISH_APPLE_KEY=ambient
run failed submit
approved preflight
run failed submit GITHUB_RUN_ATTEMPT=2
pkg="$slot/signing/OpenBudget.pkg"
mv "$pkg" "$tmp/original.pkg"
echo replaced >"$pkg"
run failed submit
mv -f "$tmp/original.pkg" "$pkg"
if grep -q mac_review "$tmp/profiles"; then fail "premature review credentials"; fi
run failed submit SECRET_FAIL=yes
[[ ! -e $slot/attempted ]] || fail "credential failure claimed upload"
run failed submit INTERRUPT_UPLOAD=yes
[[ ! -e $slot/submitted && -s $slot/attempted/identity ]] || fail "lost interrupted upload"
run failed submit
mv "$slot/attempted/identity" "$tmp/id"
run failed preflight
mv "$tmp/id" "$slot/attempted/identity"
approved preflight
run ok submit
run ok preflight GITHUB_RUN_ID=999
[[ ! -s $GITHUB_OUTPUT && $(cat "$tmp/events") == $'sign\nupload\nresume' ]] || fail "duplicate upload"
[[ $(grep -c mac_review "$tmp/profiles") == 3 && $(grep -c mac_store "$tmp/profiles") == 3 ]] || fail "wrong secret batch count"
echo "Mac installer, declarations, interruption, resume and duplicate tests passed."

# Even a newly approved tree cannot open a second slot for the same build.
conflicting_release() {
	local old_tree="$EXPECTED_TREE" parent="$EXPECTED_SHA"
	local EXPECTED_TREE EXPECTED_SHA old_pin="$STORE_PLAN_SHA256" STORE_PLAN_SHA256 MAC_STORE_CAPTURE="$MAC_STORE_CAPTURE"
	export EXPECTED_TREE EXPECTED_SHA
	echo replacement >replacement
	git add replacement
	EXPECTED_TREE="$(git write-tree)"
	EXPECTED_SHA="$(printf 'tree %s\nparent %s\nauthor Test <test@example.invalid> 1700000001 +0000\ncommitter Test <test@example.invalid> 1700000001 +0000\n\nreplacement\n' \
		"$EXPECTED_TREE" "$parent" | git hash-object -t commit -w --stdin)"
	git update-ref HEAD "$EXPECTED_SHA"
	git update-ref refs/remotes/origin/main HEAD
	git update-ref "refs/tags/v$EXPECTED_VERSION" HEAD
	jq --arg sha "$EXPECTED_SHA" '.workflow_run.head_sha=$sha' "$tmp/event" >"$tmp/replacement"
	approve_plan
	MAC_STORE_CAPTURE="${MAC_STORE_CAPTURE/$old_pin/$STORE_PLAN_SHA256}"
	run failed prepare GITHUB_EVENT_PATH="$tmp/replacement" MAC_STORE_CAPTURE="${MAC_STORE_CAPTURE/$old_tree/$EXPECTED_TREE}"
	grep -q 'conflicting release binding' "$tmp/log" || fail "same-build collision did not reach custody"
}
conflicting_release
git update-ref HEAD "$EXPECTED_SHA"
git update-ref refs/remotes/origin/main HEAD
git update-ref "refs/tags/v$EXPECTED_VERSION" HEAD
git rm --cached -q replacement
rm replacement

setup interrupted
approved prepare
run failed package INTERRUPT_SIGN=yes
run failed prepare
run failed package
[[ $(grep -c sign "$tmp/events") == 2 ]] || fail "ambiguous signing retried"
sed 's/2099/2001/' "$tmp/original" >"$tmp/profile"
setup expired
approved prepare
run failed package
grep -q 'expired provisioning profile' "$tmp/log" || fail "expired profile accepted"
cp "$tmp/original" "$tmp/profile"
cp "$tmp/bad" "$tmp/entitlements"
setup disallowed
approved prepare
run failed package
grep -q 'invalid sandbox entitlements' "$tmp/log" || fail "unsupported sandbox capability was not rejected"
[[ ! -e $slot/signing ]] || fail "unauthorized sandbox was signed"
echo "Interrupted signing and prohibited capability tests passed."
