#!/usr/bin/env bash
# Protected callers supply an authenticated volume and a preverified CLI.
set -euo pipefail
die() {
	printf 'Store plan: %s\n' "$*" >&2
	exit 1
}
target="${1:?missing target}"
if [[ $# == 1 ]]; then
	# Existing optional signing-only check. It cannot authorize store delivery.
	[[ ${REVIEW_ENABLED:-false} != true && $target != macos ]] || die "review requires an approved request"
	case "${LK_RELEASE_PLAN:-false}" in
	false)
		echo "Using the existing store bootstrap (planner disabled)."
		exit 0
		;;
	true) ;;
	*) die "LK_RELEASE_PLAN must be true or false" ;;
	esac
	case "$target" in
	ios) distribution=app-store ;;
	android) distribution=google-play ;;
	*) die "unsupported signing target" ;;
	esac
elif [[ $# == 4 && ${LK_RELEASE_PLAN:-} == true ]]; then
	distribution="$2"
	volume="$3"
	lk="$4"
	case "$target:$distribution" in
	ios:app-store | macos:mac-app-store | android:google-play | android:solana-dapp-store) ;;
	*) die "unsupported target or distribution" ;;
	esac
else
	die "missing protected planner settings"
fi
[[ $EXPECTED_SHA =~ ^[0-9a-f]{40}$ && $(git rev-parse HEAD) == "$EXPECTED_SHA" ]] || die "wrong release commit"
bash scripts/check-release-version.sh --expect-version "$EXPECTED_VERSION" --expect-build "$BUILD_NUMBER"

if [[ $# == 1 ]]; then
	input="$(mktemp)"
	trap 'rm -f "$input"' EXIT
	jq -n --arg target "$target" --arg distribution "$distribution" --arg commit "$EXPECTED_SHA" \
		--arg version "$EXPECTED_VERSION" --argjson build "$BUILD_NUMBER" '
		{app_id:"com.openbudget.app", target:$target, platform:$target, distribution:$distribution,
		 intent:"bootstrap", candidate:{commit:$commit, version:$version, build:$build}, shipped:null}' >"$input"
	lk release plan --input "$input" |
		jq -es --slurpfile request "$input" '
			length == 1 and (.[0] |
				.route == "store" and (.release_id | type == "string" and test("\\S"))
				and has("shipped")
				and ({app_id, target, platform, distribution, intent, shipped,
					candidate: (.candidate | {commit, version, build})} == $request[0]))
		' >/dev/null ||
		{
			echo "Planner did not authorize a store bootstrap" >&2
			exit 1
		}
	exit 0
fi

# There is no discovery by tag, latest release, upload or directory order.
# Only read files beneath the owner's immutable, digest-addressed directory.
sha256() { shasum -a 256 <"$1" | awk '{print $1}'; }
verify_file() {
	[[ ! -L $1 && -f $1 && -s $1 && $(sha256 "$1") == "$2" ]] || die "missing or changed approved file"
}
digest="${STORE_PLAN_SHA256:-}"
[[ $digest =~ ^[0-9a-f]{64}$ && ! $digest =~ ^0+$ ]] || die "missing approved request digest"
[[ $(git rev-parse --is-shallow-repository) == false ]] || die "full Git history required"
tree="$(git rev-parse 'HEAD^{tree}')"
root="$(pwd -P)"
dir="$volume/plans/$distribution/$digest"
[[ $volume == /* && $volume != / && $volume != "$root" && $volume != "$root/"* &&
	$volume != "${RUNNER_TEMP:?}" && $volume != "$RUNNER_TEMP/"* &&
	! -L $volume/plans && ! -L $volume/plans/$distribution && ! -L $dir &&
	-d $dir && $(cd "$dir" && pwd -P) == "$dir" &&
	$lk == /* && -f $lk && -x $lk && ! -L $lk ]] || die "unsafe request directory or planner"
input="$dir/request.json"
verify_file "$input" "$digest"

jq -es --arg target "$target" --arg store "$distribution" --arg tree "tree:$tree" \
	--arg version "$EXPECTED_VERSION" --argjson build "$BUILD_NUMBER" '
	def full_sha: type == "string" and test("^[0-9a-f]{40}$") and length == 40;
	def evidence:
		type == "object" and keys == ["path","sha256"] and
		(.path | type == "string" and test("\\A[A-Za-z0-9][A-Za-z0-9_-]*(?:[.][A-Za-z0-9][A-Za-z0-9_-]*)*/receipt[.]json\\z")) and
		(.sha256 | type == "string" and test("^[0-9a-f]{64}$") and length == 64);
	def baseline:
		type == "object" and (.commit | full_sha) and
		(.version | type == "string" and test("^(0|[1-9][0-9]*)[.](0|[1-9][0-9]*)[.](0|[1-9][0-9]*)\\z")) and
		(.evidence == null or (.evidence | evidence));
	length == 1 and (.[0] |
		(keys - ["app_id","target","platform","distribution","candidate","intent","shipped","previous"] == []) and
		.app_id == "com.openbudget.app" and .target == $target and .platform == $target and
		.distribution == $store and .candidate == {commit:$tree,version:$version,build:$build} and
		has("shipped") and
		(if .intent == "bootstrap" then .shipped == null and .previous == null
		 else (.intent | IN("patch","minor","major","breaking")) and
			(.shipped | baseline and (keys - ["commit","version","build","evidence"] == []) and
				(.build | type == "number" and floor == . and . > 0 and . < $build)) and
			(.previous == null or (.previous | baseline)) and
			(.shipped.evidence == null or .previous.evidence == null or
				(.shipped.evidence.path | ascii_downcase) != (.previous.evidence.path | ascii_downcase))
		 end))
' "$input" >/dev/null || die "invalid request, destination or candidate"

# The CLI owns compatibility and intent policy. Verify ancestry and archived
# receipt bytes even when its decision is to route unknown evidence to store.
base="$(jq -r '.shipped.commit // empty' "$input")"
native_dir=""
for key in shipped previous; do
	commit="$(jq -r --arg key "$key" '.[$key].commit // empty' "$input")"
	[[ -n $commit ]] || continue
	[[ $commit != "$EXPECTED_SHA" && $(git cat-file -t "$commit") == commit ]] || die "invalid baseline commit"
	git merge-base --is-ancestor "$commit" "$EXPECTED_SHA" || die "baseline is not a prior release ancestor"
	if [[ $key == previous ]]; then
		git merge-base --is-ancestor "$base" "$commit" || die "previous guest predates shipped native"
	fi
	file="$(jq -r --arg key "$key" '.[$key].evidence.path // empty' "$input")"
	if [[ -n $file ]]; then
		folder="$dir/${file%/*}"
		[[ ! -L $folder && -d $folder && $(cd "$folder" && pwd -P) == "$folder" ]] ||
			die "unsafe evidence directory"
		if [[ $key == shipped ]]; then
			native_dir="$folder"
		elif [[ -n $native_dir && $folder -ef $native_dir ]]; then
			die "each revision requires a separate evidence directory"
		fi
		# lk verifies the files named by the receipt. Reject links anywhere
		# in its archive before handing the directory to the planner.
		links="$(find -P "$folder" -type l -print)"
		[[ -z $links ]] || die "symlink in evidence archive"
		verify_file "$dir/$file" "$(jq -r --arg key "$key" '.[$key].evidence.sha256' "$input")"
	fi
done

"$lk" release plan --input "$input" --request-sha256 "$digest" --merged-commit "$EXPECTED_SHA" |
	jq -es --arg sha "$EXPECTED_SHA" --slurpfile request "$input" '
		# The SDK omits absent optional fields. Preserve all supplied pins.
		def revision: if type == "object" and .evidence == null then del(.evidence) else . end;
		def identity: {app_id,target,platform,distribution,intent,candidate,
			shipped:(.shipped | revision),previous:(.previous | revision)};
		($request[0] | .candidate.commit = $sha) as $approved |
		length == 1 and (.[0] | .route == "store" and
			(.release_id | type == "string" and test("\\S")) and (.reasons | type == "array") and
			has("shipped") and identity == ($approved | identity))
	' >/dev/null || die "planner did not authorize this approved store request"
verify_file "$input" "$digest"
