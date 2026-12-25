#!/usr/bin/env bash
# The SDK alone signs and journals deliveries. This script binds both runners
# to one approved source, candidate archive and destination before key access.
set -euo pipefail
set +x
umask 077
unset token LEPTOSKIT_APP_TARGET
token="${OP_SERVICE_ACCOUNT_TOKEN:-}"
unset OP_SERVICE_ACCOUNT_TOKEN
# shellcheck source=tools/store/internal/verify.sh
source tools/store/internal/verify.sh
phase="${1:-}"
case "$phase" in
prepare | check) [[ -z $token ]] || die "unexpected provider access" ;;
deliver) [[ -n $token ]] || die "missing protected provider" ;;
*) die "expected prepare, check or deliver" ;;
esac
[[ ! -v LEPTOSKIT_CODEPUSH_SIGNING_KEY ]] || die "inherited signing key"
root="$(pwd -P)"
temp="$(cd "${RUNNER_TEMP:?}" && pwd -P)"
verify_source
verify_lock
work="$(mktemp -d "$temp/internal.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
verify_approval

# No key, provider token or target override reaches the planner or builder.
resolved="$work/resolved.json"
complete="$work/complete.json"
jq -cS --arg sha "$EXPECTED_SHA" '.candidate.commit = $sha' "$request" >"$resolved"
"$lk" release plan --input "$request" --request-sha256 "$request_pin" \
	--merged-commit "$EXPECTED_SHA" >"$work/plan"
release_id="$(jq -ers --slurpfile expected "$resolved" '
	($expected[0] | if .previous == null then del(.previous) else . end) as $request |
	select(length == 1) | .[0] |
	select((.release_id | type == "string" and test("\\A[a-f0-9]{64}\\z")) and
	 .route == "store" and .reasons == ["missing_evidence"] and
	 del(.release_id,.route,.reasons) == $request) | .release_id
' "$work/plan")" || die "expected only missing candidate evidence"

slot="$transfer/$TARGET-$BUILD_NUMBER"
new=false
if absent "$slot"; then
	[[ $phase == prepare ]] || die "missing protected handoff"
	"$lk" release evidence --input "$resolved" --data "$work/data.json" --out candidate >"$work/pin"
	new=true
else
	directory "$slot"
	regular "$slot/sealed"
	archive "$slot/candidate"
	cp -R "$slot/candidate" "$work/candidate"
fi
archive "$work/candidate"
receipt="$(hash <"$work/candidate/receipt.json")"
verify_file "$work/candidate/data.json" "$data_pin"
regular "$work/candidate/runtime.json"
regular "$work/candidate/app.wasm"
runtime_pin="$(hash <"$work/candidate/runtime.json")"
wasm_pin="$(hash <"$work/candidate/app.wasm")"
jq -cnS --arg sha "$receipt" '{path:"candidate/receipt.json",sha256:$sha}' >"$work/expected-pin"
if [[ $new == true ]]; then
	jq -es --slurpfile expected "$work/expected-pin" '. == $expected' "$work/pin" >/dev/null ||
		die "SDK returned a different evidence pin"
fi
# Rebuild from the approved bytes even on the signing runner. Never consume
# a request, executable or tool path supplied by the preparation runner.
jq -cS --arg sha "$EXPECTED_SHA" --slurpfile pin "$work/expected-pin" \
	'.candidate.commit = $sha | .candidate.evidence = $pin[0]' "$request" >"$complete"
digest="$(hash <"$complete")"
"$lk" release plan --input "$complete" >"$work/plan"
jq -es --slurpfile expected "$complete" --arg id "$release_id" --arg app "$sdk_app" \
	--arg channel "$native_channel" --arg config "$codepush_pin" --arg runtime "$runtime_pin" --arg wasm "$wasm_pin" '
	($expected[0] | if .previous == null then del(.previous) else . end) as $request |
	length == 1 and (.[0] | .release_id == $id and .route == "ota" and .reasons == ["verified_guest_change"] and
	 .ota == {app:$app,channel:$channel,
	  codepush:{path:"shipped/codepush.json",sha256:$config},
	  runtime:{path:"candidate/runtime.json",sha256:$runtime},
	  wasm:{path:"candidate/app.wasm",sha256:$wasm}} and
	 del(.release_id,.route,.reasons,.ota) == $request)
' "$work/plan" >/dev/null || die "unverified guest change or mismatched OTA evidence"
verify_file "$complete" "$digest"
verify_file "$work/shipped/codepush.json" "$codepush_pin"
verify_file "$work/candidate/runtime.json" "$runtime_pin"
verify_file "$work/candidate/app.wasm" "$wasm_pin"
archive_hash() {
	(cd "$1" && find -P candidate -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | hash)
}
contents="$(archive_hash "$work")"
binding="$(printf '%s\n' "$TARGET" "$EXPECTED_SHA" "$EXPECTED_TREE" "$INTERNAL_APPROVAL_SHA256" \
	"$digest" "$release_id" "$codepush_pin" "$contents" | hash)"
if [[ $new == true ]]; then
	# Exclusive claim, sealed last. A partial transfer requires inspection.
	mkdir "$slot"
	cp -R "$work/candidate" "$slot/"
	archive "$slot/candidate"
	[[ $(archive_hash "$slot") == "$contents" ]] || die "incomplete candidate copy"
	(
		set -C
		printf '%s\n' "$binding" >"$slot/sealed"
	)
fi
printf '%s\n' "$binding" | cmp -s - "$slot/sealed" || die "handoff changed or conflicting build"
if [[ $phase == prepare ]]; then
	echo "handoff=$binding" >>"$GITHUB_OUTPUT"
	exit 0
fi
[[ ${HANDOFF_SHA256:-} == "$binding" ]] || die "different preparation job"

# The private origin and its sibling ledger must persist together. GitHub
# serializes this destination. mkdir excludes duplicate first claims.
claim="$claims/$revision"
shopt -s nullglob dotglob
for prior in "$claims"/*; do
	directory "$prior"
	number="${prior##*/}"
	[[ $number =~ ^[1-9][0-9]{0,15}$ && $number -le $revision ]] || die "stale or unknown revision"
	regular "$prior/identity"
	hex "$(cat "$prior/identity")"
	absent "$prior/ambiguous" || die "operator reconciliation required"
	if [[ $prior != "$claim" ]]; then
		regular "$prior/delivered"
		cmp -s "$prior/identity" "$prior/delivered" || die "unresolved prior delivery"
	fi
done
if ! absent "$claim"; then
	printf '%s\n' "$binding" | cmp -s - "$claim/identity" || die "conflicting retry"
	if ! absent "$claim/delivered"; then
		regular "$claim/delivered"
		cmp -s "$claim/identity" "$claim/delivered" || die "ambiguous receipt"
		echo "Already delivered this exact internal revision."
		exit 0
	fi
fi
permit="$(printf '%s\n' "$binding" "${GITHUB_RUN_ID:?}" "${GITHUB_RUN_ATTEMPT:?}" | hash)"
if [[ $phase == check ]]; then
	echo "permit=$permit" >>"$GITHUB_OUTPUT"
	exit 0
fi
[[ ${PERMIT:-} == "$permit" && $(date +%s) -lt $expires ]] || die "missing or expired signing permit"
if absent "$claim"; then
	mkdir "$claim"
	(
		set -C
		printf '%s\n' "$binding" >"$claim/identity"
	)
fi

# Only the restricted profile runs the pinned deliver command. Keep provider
# diagnostics and malformed JSON out of logs even if they contain key bytes.
verify_file "$mono" "$(field monosecret_sha256)"
verify_file "$lk" "$(field lk_sha256)"
# The inner shell must check the injected key after MonoSecret starts.
# shellcheck disable=SC2016
OP_SERVICE_ACCOUNT_TOKEN="$token" "$mono" --file "$root/tools/store/internal/monosecret.toml" \
	--reason "Deliver approved $TARGET revision $revision" run --profile "$platform" \
	--include LEPTOSKIT_CODEPUSH_SIGNING_KEY -- env -u OP_SERVICE_ACCOUNT_TOKEN bash -euo pipefail -c '
		: "${LEPTOSKIT_CODEPUSH_SIGNING_KEY:?}"
		exec "$@"
	' internal "$lk" release deliver --input "$complete" --request-sha256 "$digest" \
	--store "$store" --revision "$revision" --expires-unix "$expires" --basis-points "$points" \
	--policy-approved >"$work/result" 2>/dev/null || die "delivery interrupted, reconcile the same revision"
jq -es --arg id "$release_id" --arg app "$sdk_app" --arg channel "$native_channel" --arg version "$EXPECTED_VERSION" \
	--argjson build "$BUILD_NUMBER" --argjson points "$points" --argjson revision "$revision" --argjson expires "$expires" '
	length == 1 and (.[0] |
	 (.bundle_hash | type == "string" and test("\\A[a-f0-9]{64}\\z")) and
	 del(.bundle_hash) == {release_id:$id,app:$app,channel:$channel,version:$version,build:$build,
	  rollout:{revision:$revision,expires_unix:$expires,basis_points:$points,status:"running",requirement:"optional"}})
' "$work/result" >/dev/null 2>&1 || {
	(
		set -C
		printf '%s\n' "$binding" >"$claim/ambiguous"
	)
	die "ambiguous response, inspect the private journal"
}
(
	set -C
	printf '%s\n' "$binding" >"$claim/delivered"
)
echo "Verified delivery to the private internal ReleaseStore."
