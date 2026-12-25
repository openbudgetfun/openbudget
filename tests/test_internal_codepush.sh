#!/usr/bin/env bash
# Local Git history, simulated mount identities and strict offline SDK doubles.
set -euo pipefail
umask 077
root="$(cd "$(dirname "$0")/.." && pwd -P)"
tmp="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$tmp"' EXIT
fail() {
	echo "FAIL $*" >&2
	exit 1
}
hash() { sha256sum | cut -d' ' -f1; }
wf="$root/.github/workflows/internal-codepush.yml"
for needle in 'workflow_run:' 'workflows: [release]' 'fetch-depth: 0' 'persist-credentials: false' \
	"vars.INTERNAL_LOCK != ''" "vars.INTERNAL_APPROVAL_SHA256 != ''" 'bash scripts/release-gate.sh internal' \
	"steps.check.outputs.permit != ''" 'release.sh check' 'release.sh deliver' 'release.sh prepare'; do
	grep -Fq "$needle" "$wf" || fail "$needle"
done
for os in ios android; do
	grep -Fq "vars.INTERNAL_${os^^}_ENABLED == 'true'" "$wf" || fail "opt-in"
	grep -Fq "needs.prepare_$os.outputs.handoff" "$wf" || fail "crossed handoff"
	for phase in prepare sign; do
		grep -Fq "group: openbudget-$os-internal-$phase" "$wf" || fail "runner isolation"
		grep -Fq "environment: $os-internal-$phase" "$wf" || fail "environment"
	done
done
[[ $(grep -c 'cancel-in-progress: false' "$wf") == 4 && $(grep -c 'secrets\.' "$wf") == 1 ]] || fail "workflow"
if grep -Eq 'pull_request:|workflow_dispatch|upload-artifact|download-artifact|: write|curl |wget ' "$wf"; then fail "untrusted source"; fi
taplo get -f "$root/leptoskit.toml" -o json | jq -e '.codepush.enabled == false and
	.targets["ios-internal"] == null and .targets["android-internal"] == null' >/dev/null
export FIXTURE="$tmp" RUNNER_TEMP="$tmp/temp" PATH="$tmp/bin:$PATH" GITHUB_RUN_ID=491 GITHUB_RUN_ATTEMPT=1
export GITHUB_EVENT_NAME=workflow_run GITHUB_REPOSITORY=openbudgetfun/openbudget GITHUB_REF=refs/heads/main
export GITHUB_EVENT_PATH="$tmp/event" GITHUB_OUTPUT="$tmp/output"
mkdir -p "$tmp/bin" "$tmp/repo/scripts" "$tmp/repo/tools/store" "$RUNNER_TEMP"
cp -R "$root/tools/store/internal" "$tmp/repo/tools/store/"
cp "$root/scripts/check-release-version.sh" "$tmp/repo/scripts/"
cp "$root"/{Cargo.toml,Cargo.lock,leptoskit.toml} "$tmp/repo/"
cd "$tmp/repo"
echo '{"build":42}' >build.json
git init -q -b main
fixture_commit() {
	local tree
	git add .
	tree="$(git write-tree)"
	{
		echo "tree $tree"
		if [[ $# -gt 0 ]]; then echo "parent $1"; fi
		printf 'author Fixture <example@example.invalid> 1700000000 +0000\ncommitter Fixture <example@example.invalid> 1700000000 +0000\n\nfixture\n'
	} | git hash-object -t commit -w --stdin
}
native="$(fixture_commit)"
for os in ios android; do
	cat >>leptoskit.toml <<TOML

[targets.$os-internal]
frontend = "product"
platform = "$os"

[targets.$os-internal.codepush]
enabled = true
channel = "$os-staff"
server = "https://staff.example.invalid"

[targets.$os-internal.codepush.native_track]
distribution = "internal"
TOML
done
guest="$(fixture_commit "$native")"
echo merged >release
export EXPECTED_SHA EXPECTED_TREE EXPECTED_VERSION BUILD_NUMBER=42
EXPECTED_SHA="$(fixture_commit "$guest")"
git update-ref HEAD "$EXPECTED_SHA"
git update-ref refs/remotes/origin/main HEAD
EXPECTED_TREE="$(git rev-parse 'HEAD^{tree}')"
metadata="$(bash scripts/check-release-version.sh --format values)"
EXPECTED_VERSION="${metadata% *}"
git update-ref "refs/tags/v$EXPECTED_VERSION" HEAD
jq -n --arg repo "$GITHUB_REPOSITORY" --arg sha "$EXPECTED_SHA" '
	{action:"completed",repository:{full_name:$repo},workflow_run:{path:".github/workflows/release.yml",
		event:"push",head_branch:"main",head_sha:$sha,conclusion:"success",
		head_repository:{full_name:$repo},repository:{full_name:$repo}}}' >"$GITHUB_EVENT_PATH"
jq '.workflow_run.head_repository.full_name="fork/repo"' "$tmp/event" >"$tmp/fork"
jq '.workflow_run.path="other.yml"' "$tmp/event" >"$tmp/other"

cat >"$tmp/bin/stat" <<'MOCK'
#!/usr/bin/env bash
set -eu
case "$2" in
%d) if [[ $3 == */.. || ${UNMOUNTED:-} == yes ]]; then echo 1; else echo 2; fi ;;
%a) echo 700 ;;
*) exit 1 ;;
esac
MOCK
cat >"$tmp/bin/findmnt" <<'MOCK'
#!/usr/bin/env bash
set -eu
[[ $1 == -rn && $2 == -o && $3 == VFS-OPTIONS && $4 == --mountpoint ]]
case "$5" in
*/approvals) echo "${APPROVAL_MODE:-ro},noexec" ;;
*/transfer) if [[ -e $FIXTURE/$TARGET/origin ]]; then echo ro; else echo rw; fi ;;
*/origin) echo rw ;;
*) exit 1 ;;
esac
MOCK
cat >"$tmp/bin/monosecret" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
echo mono >>"$FIXTURE/access"
[[ $OP_SERVICE_ACCOUNT_TOKEN == TEST_PROVIDER && $1 == --file && $2 == "$PWD/tools/store/internal/monosecret.toml" &&
	$3 == --reason && $5 == run && $6 == --profile && $7 == "${TARGET%-internal}" &&
	$8 == --include && $9 == LEPTOSKIT_CODEPUSH_SIGNING_KEY && ${10} == -- ]]
taplo get -f "$2" -o json | jq -e --arg os "$7" --arg name "$TARGET" '
	.profiles[$os] | .defaults.inherit == false and
	(keys == ["LEPTOSKIT_CODEPUSH_SIGNING_KEY","OP_SERVICE_ACCOUNT_TOKEN","defaults"]) and
	.LEPTOSKIT_CODEPUSH_SIGNING_KEY.ref.item == $name' >/dev/null
echo "$*" >>"$FIXTURE/args"
echo TEST_PROVIDER >&2
shift 10
export LEPTOSKIT_CODEPUSH_SIGNING_KEY=TEST_PRIVATE
exec "$@"
MOCK
cat >"$tmp/bin/lk" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
hash() { sha256sum | cut -d' ' -f1; }
[[ $1 == release && $3 == --input && $4 == "$RUNNER_TEMP"/internal.*/*.json && ! -v OP_SERVICE_ACCOUNT_TOKEN ]]
[[ $2 == deliver || ! -v LEPTOSKIT_CODEPUSH_SIGNING_KEY ]]
echo "$*" >>"$FIXTURE/args"
dir="$(dirname "$4")"
id="$(printf '%s\n' "$TARGET" "$EXPECTED_SHA" | hash)"
channel="$(jq -er .channel "$dir/shipped/codepush.json")"
case "$2" in
plan)
	if [[ $4 == */request.json ]]; then
		[[ $# == 8 && $5 == --request-sha256 && $6 == "$(hash <"$4")" &&
			$7 == --merged-commit && $8 == "$(git rev-parse HEAD)" ]]
		jq -e '.candidate.commit | startswith("tree:")' "$4" >/dev/null
		jq --arg sha "$8" --arg id "$id" '
			.candidate.commit=$sha | . + {release_id:$id,route:"store",reasons:["missing_evidence"]} |
			if .previous == null then del(.previous) else . end' "$4" |
			jq "${INITIAL:-.}"
	else
		[[ $# == 4 && $4 == */complete.json ]]
		jq -e --arg sha "$EXPECTED_SHA" --arg pin "$(hash <"$dir/candidate/receipt.json")" '
			.candidate.commit == $sha and .candidate.evidence == {path:"candidate/receipt.json",sha256:$pin}
		' "$4" >/dev/null
		jq --arg id "$id" --arg channel "$channel" --arg config "$(hash <"$dir/shipped/codepush.json")" \
			--arg runtime "$(hash <"$dir/candidate/runtime.json")" --arg wasm "$(hash <"$dir/candidate/app.wasm")" '
			. + {release_id:$id,route:"ota",reasons:["verified_guest_change"],
			 ota:{app:"openbudget_kit",channel:$channel,
			  codepush:{path:"shipped/codepush.json",sha256:$config},
			  runtime:{path:"candidate/runtime.json",sha256:$runtime},
			  wasm:{path:"candidate/app.wasm",sha256:$wasm}}} |
			if .previous == null then del(.previous) else . end' "$4" |
			jq "${FINAL:-.}"
	fi ;;
evidence)
	[[ $# == 8 && $4 == */resolved.json && $5 == --data && $6 == "$dir/data.json" && $7 == --out && $8 == candidate ]]
	[[ ! -e $FIXTURE/$TARGET/origin ]]
	jq -e --arg sha "$EXPECTED_SHA" '.candidate.commit == $sha and .candidate.evidence == null' "$4" >/dev/null
	mkdir -p "$dir/candidate/native"
	cp "$6" "$dir/candidate/data.json"
	echo '{"runtime":"fixture"}' >"$dir/candidate/runtime.json"
	echo artifact >"$dir/candidate/app.wasm"
	echo '{}' >"$dir/candidate/native/inputs.json"
	echo '{"test":"candidate"}' >"$dir/candidate/receipt.json"
	jq -n --arg pin "$(hash <"$dir/candidate/receipt.json")" '{path:"candidate/receipt.json",sha256:$pin}' |
		jq "${EVIDENCE:-.}" ;;
deliver)
	[[ $LEPTOSKIT_CODEPUSH_SIGNING_KEY == TEST_PRIVATE && $# == 15 && $4 == */complete.json &&
		$5 == --request-sha256 && $6 == "$(hash <"$4")" && $7 == --store && $8 == "$FIXTURE/$TARGET/origin/store" &&
		$9 == --revision && ${10} == 7 && ${11} == --expires-unix && ${12} == "$DEADLINE" &&
		${13} == --basis-points && ${14} == 200 && ${15} == --policy-approved ]]
	echo TEST_PRIVATE >&2
	if [[ -f $8/journal ]]; then
		[[ $(cat "$8/journal") == "$6" ]]
	else
		echo "$6" >"$8/journal"
		echo signed >>"$FIXTURE/signed"
	fi
	[[ ${INTERRUPT:-} != yes ]] || exit 19
	jq --arg channel "$channel" --arg id "$id" --arg hash "$6" --argjson expiry "$DEADLINE" '
		{release_id:$id,app:"openbudget_kit",channel:$channel,version:.candidate.version,
		 build:.candidate.build,bundle_hash:$hash,rollout:{basis_points:200,revision:7,
		  expires_unix:$expiry,status:"running",requirement:"optional"}}' "$4" | jq "${RESULT:-.}" ;;
*) exit 3 ;;
esac
MOCK
chmod +x "$tmp/bin/"*
touch "$tmp/args" "$tmp/access" "$tmp/signed"
export INTERNAL_ENABLED=true TARGET INTERNAL_LOCK INTERNAL_APPROVAL_SHA256 HANDOFF_SHA256 PERMIT DEADLINE
DEADLINE=$(($(date +%s) + 3600))
attempt() {
	: >"$GITHUB_OUTPUT"
	bash tools/store/internal/release.sh "$1" >>"$tmp/log" 2>&1
}
reject() {
	if attempt "$1"; then fail "accepted $1 ${2:-}"; fi
}
accept() {
	attempt "$1" || {
		tail -6 "$tmp/log" >&2
		fail "rejected $1"
	}
}
approve() {
	local request_mutation="${1:-.}" policy_mutation="${2:-.}"
	jq "$request_mutation" "$d/original" >"$d/request.json"
	jq -n --arg channel "$os-staff" --arg tree "$EXPECTED_TREE" --arg version "$EXPECTED_VERSION" \
		--arg target "$TARGET" --arg os "$os" --arg lock "$(printf '%s' "$INTERNAL_LOCK" | hash)" \
		--arg req "$(hash <"$d/request.json")" --arg data "$(hash <"$d/data.json")" --argjson expiry "$DEADLINE" '
		{app_id:"com.openbudget.app",platform:$os,channel:$channel,target:$target,tree:$tree,
		 policy:"internal-opt-in-only",version:$version,build:42,request_sha256:$req,data_sha256:$data,
		 lock_sha256:$lock,expires_unix:$expiry,revision:7,basis_points:200}' | jq "$policy_mutation" >"$d/approval.json"
	INTERNAL_APPROVAL_SHA256="$(hash <"$d/approval.json")"
	approved="$d/approvals/$TARGET/$INTERNAL_APPROVAL_SHA256"
	mkdir -p "$approved"
	cp "$d"/{request.json,approval.json,data.json} "$approved/"
	cp -R "$d/shipped" "$d/previous" "$approved/"
}
for os in ios android; do
	TARGET="$os-internal"
	d="$tmp/$TARGET"
	slot="$d/transfer/$TARGET-42"
	mkdir -p "$d"/{approvals,transfer,shipped,previous}
	printf '%032d\n' 1 >"$d/approvals/.openbudget-internal"
	printf '%032d\n' 2 >"$d/transfer/.openbudget-internal"
	echo '{"contract":1}' >"$d/data.json"
	jq -n --arg logical "$os-staff" --arg native "native-v1-$(printf '%s' "$TARGET" | hash)" '
		{enabled:true,app:"openbudget_kit",server:"https://staff.example.invalid",channel:$native,
		 track:{package_id:"com.openbudget.app",native_version:"0.1.0",native_build:40,
		  distribution:"internal",logical_channel:$logical}}' >"$d/shipped/codepush.json"
	echo '{"revision":"native"}' >"$d/shipped/receipt.json"
	echo '{"revision":"guest"}' >"$d/previous/receipt.json"
	INTERNAL_LOCK="$(jq -cn --arg d "$d" --arg bin "$tmp/bin" --arg target "$TARGET" --arg channel "$os-staff" \
		--arg lk "$(hash <"$tmp/bin/lk")" --arg mono "$(hash <"$tmp/bin/monosecret")" '
		{target:$target,channel:$channel,server:"https://staff.example.invalid",
		 approvals:($d+"/approvals"),transfer:($d+"/transfer"),origin:($d+"/origin"),
		 approvals_id:"00000000000000000000000000000001",transfer_id:"00000000000000000000000000000002",
		 origin_id:"00000000000000000000000000000003",lk:($bin+"/lk"),lk_sha256:$lk,
		 lk_revision:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",monosecret:($bin+"/monosecret"),monosecret_sha256:$mono}')"
	jq -n --arg target "$TARGET" --arg os "$os" --arg tree "$EXPECTED_TREE" --arg version "$EXPECTED_VERSION" \
		--arg native "$native" --arg guest "$guest" --arg shipped "$(hash <"$d/shipped/receipt.json")" \
		--arg prior "$(hash <"$d/previous/receipt.json")" '
		{app_id:"com.openbudget.app",target:$target,platform:$os,distribution:"internal",intent:"minor",
		 shipped:{commit:$native,version:"0.1.0",build:40,evidence:{path:"shipped/receipt.json",sha256:$shipped}},
		 previous:{commit:$guest,version:"0.1.1",build:41,evidence:{path:"previous/receipt.json",sha256:$prior}},
		 candidate:{commit:("tree:"+$tree),version:$version,build:42}} |
		 if $os == "android" then .previous=null | .intent="patch" else . end' >"$d/original"
	if [[ $os == ios ]]; then
		approve
		INTERNAL_ENABLED=false reject prepare
		GITHUB_EVENT_PATH="$tmp/fork" reject prepare
		GITHUB_EVENT_PATH="$tmp/other" reject prepare
		GITHUB_EVENT_NAME=workflow_dispatch reject prepare
		EXPECTED_SHA="$guest" reject prepare
		UNMOUNTED=yes reject prepare
		APPROVAL_MODE=rw reject prepare
		INTERNAL_APPROVAL_SHA256='' reject prepare
		INTERNAL_LOCK="$(jq '.lk_sha256="wrong"' <<<"$INTERNAL_LOCK")" reject prepare
		INTERNAL_LOCK="$(jq '.channel="different"' <<<"$INTERNAL_LOCK")" reject prepare
		for mutation in '.shipped=null' 'del(.shipped.evidence)' '.shipped.evidence.path="../receipt.json"' \
			'.target="ios"' '.platform="android"' '.distribution="app-store"' '.app_id="other"' \
			'.candidate.build=41' '.candidate.commit="tree:stale"' '.previous.commit=.shipped.commit | .shipped.commit=.candidate.commit'; do
			approve "$mutation"
			reject prepare "$mutation"
		done
		for mutation in '.policy="public"' '.channel="production"' '.expires_unix=1' '.basis_points=10000' '.lock_sha256="no"'; do
			approve . "$mutation"
			reject prepare "$mutation"
		done
		approve
		echo changed >>"$approved/data.json"
		reject prepare
		cp "$d/data.json" "$approved/"
		ln -s "$tmp" "$approved/shipped/escape"
		reject prepare
		rm "$approved/shipped/escape"
		echo changed >>"$approved/previous/receipt.json"
		reject prepare
		cp "$d/previous/receipt.json" "$approved/previous/"
		for mutation in '.enabled=false' '.app="com.openbudget.app"' '.server="https://other.invalid"' \
			'del(.channel)' '.channel=.track.logical_channel' '.track.logical_channel="production"' \
			'.track.distribution="app-store"' '.track.package_id="other"' \
			'.track.native_version="0.2.0"' '.track.native_build=41'; do
			jq "$mutation" "$d/shipped/codepush.json" >"$approved/shipped/codepush.json"
			reject prepare "$mutation"
		done
		cp "$d/shipped/codepush.json" "$approved/shipped/"
		[[ ! -s $tmp/args ]] || fail "invalid inputs reached CLI"
		for mutation in '.reasons+=["native_changed"]' '.route="ota"' '.candidate.build=1' '.route="reject"' \
			'.ota=null' '.release_id="invalid"'; do
			INITIAL="$mutation" reject prepare "$mutation"
		done
		! grep -q 'release evidence' "$tmp/args" || fail "blocked plan built evidence"
		EVIDENCE='.path="../other"' reject prepare
		EVIDENCE='.sha256=("f"*64)' reject prepare
		for mutation in '.route="store"' '.route="reject"' '.route="unknown"' '.candidate.evidence=null' '.target="ios"' \
			'.release_id=("a"*64)' 'del(.ota)' '.ota.channel="ios-staff"' '.ota.app=.app_id' '.reasons=[]' \
			'.ota.codepush.sha256=.ota.runtime.sha256' '.ota.runtime.path="../runtime.json"' \
			'.ota.wasm.sha256=.ota.codepush.sha256'; do
			FINAL="$mutation" reject prepare "$mutation"
		done
		[[ ! -e $slot ]] || fail "invalid handoff"
		mkdir "$slot"
		reject prepare
		rmdir "$slot"
		echo "Inactive, untrusted, stale, unsafe and non-OTA preparation paths blocked."
		echo "Shipped track, release ID, receipt digest and OTA file mismatches blocked."
	fi
	approve
	accept prepare
	HANDOFF_SHA256="$(sed -n 's/^handoff=//p' "$GITHUB_OUTPUT")"
	[[ $HANDOFF_SHA256 =~ ^[a-f0-9]{64}$ ]] || fail "missing handoff"
	count="$(grep -c 'release evidence' "$tmp/args")"
	accept prepare
	[[ $(grep -c 'release evidence' "$tmp/args") == "$count" ]] || fail "rebuilt a sealed candidate"
	mkdir -p "$d/origin/"{store,claims}
	printf '%032d\n' 3 >"$d/origin/.openbudget-internal"
	reject prepare
	cp "$tmp/bin/monosecret" "$tmp/clean-mono"
	echo '# changed' >>"$tmp/bin/monosecret"
	reject check
	cp "$tmp/clean-mono" "$tmp/bin/monosecret"
	ln -s "$tmp" "$d/origin/store/escape"
	reject check
	rm "$d/origin/store/escape"
	HANDOFF_SHA256=other reject check
	ln -s "$tmp" "$slot/candidate/escape"
	reject check
	rm "$slot/candidate/escape"
	echo changed >>"$slot/candidate/app.wasm"
	reject check
	echo artifact >"$slot/candidate/app.wasm"
	mkdir "$d/origin/claims/8"
	printf '%s\n' "$HANDOFF_SHA256" >"$d/origin/claims/8/identity"
	cp "$d/origin/claims/8/identity" "$d/origin/claims/8/delivered"
	reject check
	mv "$d/origin/claims/8" "$d/higher-revision"
	accept check
	PERMIT="$(sed -n 's/^permit=//p' "$GITHUB_OUTPUT")"
	[[ $PERMIT =~ ^[a-f0-9]{64}$ ]] || fail "missing permit"
	GITHUB_RUN_ATTEMPT=2 OP_SERVICE_ACCOUNT_TOKEN=TEST_PROVIDER reject deliver
	for mutation in '.route="store"' '.route="reject"' '.route="unknown"' '.reasons=["missing_evidence"]' \
		'.candidate.evidence=null' '.release_id=("b"*64)' 'del(.ota)' 'del(.ota.channel)' \
		'.ota.channel=("native-v1-"+("f"*64))' '.ota.runtime.sha256=.ota.wasm.sha256' \
		'.candidate.evidence.sha256=.ota.codepush.sha256'; do
		FINAL="$mutation" OP_SERVICE_ACCOUNT_TOKEN=TEST_PROVIDER reject deliver "$mutation"
	done
	[[ ! -s $tmp/access ]] || fail "premature provider access"
	INTERRUPT=yes OP_SERVICE_ACCOUNT_TOKEN=TEST_PROVIDER reject deliver
	[[ -f $d/origin/store/journal && ! -e $d/origin/claims/7/delivered ]] || fail "no interruption"
	cp "$d/origin/claims/7/identity" "$d/identity"
	echo different | hash >"$d/origin/claims/7/identity"
	reject check
	cp "$d/identity" "$d/origin/claims/7/identity"
	accept check
	if [[ $os == ios ]]; then
		bad_results=('.channel="ios-staff"' 'del(.channel)' '.app="com.openbudget.app"' '.rollout=200'
			'.rollout.status="paused"' 'del(.rollout.expires_unix)')
	else
		bad_results=('.rollout.revision=8' '.rollout.expires_unix+=1' '.rollout.basis_points=201'
			'.rollout.requirement="mandatory"' '.bundle_hash="short"' '.unknown=true')
	fi
	for mutation in "${bad_results[@]}"; do
		RESULT="$mutation" OP_SERVICE_ACCOUNT_TOKEN=TEST_PROVIDER reject deliver "$mutation"
		[[ ! -e $d/origin/claims/7/delivered ]] || fail "accepted incorrect result"
		reject check
		# Simulate owner reconciliation against the mock journal before exact retry.
		mv "$d/origin/claims/7/ambiguous" "$d/reconciled"
	done
	accept check
	OP_SERVICE_ACCOUNT_TOKEN=TEST_PROVIDER accept deliver
	accept check
	[[ ! -s $GITHUB_OUTPUT && $(grep -c mono "$tmp/access") == $((2 + ${#bad_results[@]})) && $(grep -c signed "$tmp/signed") == 1 ]] ||
		fail "duplicate signing"
	: >"$tmp/access"
	: >"$tmp/signed"
	echo "$TARGET verified exact SDK arguments, protected handoff, re-plan, interruption, replay and duplicate suppression."
done
if grep -E 'TEST_PROVIDER|TEST_PRIVATE' "$tmp/args" "$tmp/log" >/dev/null; then fail "secret in logs or argv"; fi
echo "Internal CodePush offline tests passed without live signing, publication or secret access."
