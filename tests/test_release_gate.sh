#!/usr/bin/env bash
# Exercise both workflow boundaries in a disposable repository without network.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
gate="$root/scripts/release-gate.sh"
plan="$root/scripts/store-plan.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export FIXTURE="$tmp" GITHUB_REPOSITORY=openbudgetfun/openbudget GITHUB_REF=refs/heads/main
export GITHUB_EVENT_PATH="$tmp/event" GITHUB_OUTPUT="$tmp/out" GITHUB_EVENT_NAME=push
mkdir -p "$tmp/bin" "$tmp/repo/scripts"
export PATH="$tmp/bin:$PATH"
cd "$tmp/repo"
git init -q -b main
git remote add origin "$PWD"
if ! git config --get user.name >/dev/null; then
	export GIT_AUTHOR_NAME=Fixture GIT_COMMITTER_NAME=Fixture
	export GIT_AUTHOR_EMAIL=test@example.invalid GIT_COMMITTER_EMAIL=test@example.invalid
fi
cp "$root/scripts/check-release-version.sh" scripts/
printf '{"build":1}\n' >build.json
git add .
git commit -qm baseline
cat >"$tmp/bin/gh" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
case "$*" in
*"commits/"*"/pulls") cat "$FIXTURE/pr" ;;
*"git/commits/"*) cat "$FIXTURE/head" ;;
*"releases?per_page="*) cat "$FIXTURE/releases" ;;
*"actions/workflows/"*) cat "$FIXTURE/runs" ;;
*"actions/runs/12/jobs?"*) cat "$FIXTURE/jobs" ;;
*) echo "Unexpected API call $*" >&2; exit 2 ;;
esac
MOCK
cat >"$tmp/bin/monochange" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
case "$*" in
"step release-record --from HEAD --format json")
	jq --arg sha "$(git rev-parse HEAD)" --arg record "$(git rev-parse "${RECORD_REF:-HEAD}")" \
		'{resolved_commit:$sha,record_commit:$record,record:.}' "$RECORD"
	exit ;;
"run publish-release")
	echo tag >>"$FIXTURE/writes"
	git tag -a v1.0.0 -m fixture
	[[ ! -f $FIXTURE/interrupt ]] || exit 13 ;;
"step publish-release --from-ref HEAD --format json") ;;
*) exit 3 ;;
esac
echo publish >>"$FIXTURE/writes"
cp "$FIXTURE/stable" "$FIXTURE/releases"
MOCK
cat >"$tmp/bin/lk" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
[[ $# == 4 && $1 == release && $2 == plan && $3 == --input ]]
cp "$4" "$FIXTURE/request"
if [[ -f $FIXTURE/response ]]; then
	cat "$FIXTURE/response"
else
	jq '. + {release_id:"r1",route:"store"}' "$4"
fi
MOCK
chmod +x "$tmp/bin/"*

workflow="$root/.github/workflows/release.yml"
if grep -q '^concurrency:' "$workflow"; then
	echo "A shared workflow queue can replace a pending release" >&2
	exit 1
fi
grep -Fxq "      group: \${{ needs.classify.outputs.group }}" "$workflow"
grep -Fxq '      cancel-in-progress: false' "$workflow"
workflow_step() {
	awk -v name="$1" '
		$0 == "      - name: " name { found = 1 }
		found && $0 == "        run: |" { body = 1; next }
		body && NF && !/^          / { exit }
		body { print substr($0, 11) }
		END { if (!body) exit 1 }
	' "$workflow"
}
workflow_step "Select concurrency group" >"$tmp/classify"
workflow_step "open or refresh the release PR" >"$tmp/refresh"
check_group() {
	: >"$tmp/group"
	GITHUB_OUTPUT="$tmp/group" bash "$tmp/classify"
	[[ $(cat "$tmp/group") == "group=$1" ]]
}

reject() {
	if "$@" >"$tmp/error" 2>&1; then
		echo "Unexpected success for $*" >&2
		exit 1
	fi
}
commit_main() {
	git add .
	git commit --allow-empty -qm "$1"
	GITHUB_SHA="$(git rev-parse HEAD)"
	export GITHUB_SHA
	git update-ref refs/remotes/origin/main HEAD
}
commit_main ordinary
ordinary="$GITHUB_SHA"
check_group release-pr-refresh
bash "$gate" publish
grep -Fxq 'is_release_commit=false' "$GITHUB_OUTPUT"
commit_main '<!-- monochange:release-record:start -->'
reject bash "$gate" publish
printf '[package]\nname = "openbudget_kit"\nversion = "1.0.0"\n' >Cargo.toml
printf '[[package]]\nname = "openbudget_kit"\nversion = "1.0.0"\n' >Cargo.lock
printf '[app]\nversion = "1.0.0"\n' >leptoskit.toml
printf '{"build":2}\n' >build.json
export RECORD=.monochange/releases/abcd1234/release.json
mkdir -p "$(dirname "$RECORD")"
cat >"$RECORD" <<'JSON'
{"command":"release-pr","kind":"monochange.releaseRecord","version":"1.0.0",
 "provider":{"owner":"openbudgetfun","repo":"openbudget","kind":"github","host":null},
 "versions":{"openbudget":"1.0.0"},"values":{"openbudget_kit.build":"2"},
 "release_targets":[{"id":"openbudget","tag":true,"release":true,"tag_name":"v1.0.0","version":"1.0.0"}]}
JSON
commit_main release
sha="$GITHUB_SHA"
check_group "release-publish-$sha"
GITHUB_RUN_ATTEMPT=2 check_group "release-publish-$sha"
GITHUB_SHA="$ordinary" reject bash "$tmp/classify"
jq -n --arg repo "$GITHUB_REPOSITORY" --arg sha "$sha" '
	[[{merge_commit_sha:$sha,merged_at:"today",state:"closed",user:{id:41898282,login:"github-actions[bot]"},
	base:{ref:"main",repo:{full_name:$repo}},head:{ref:"chore/release/release-pr",sha:$sha,repo:{full_name:$repo}}}]]' >"$tmp/authentic"
jq -n --arg tree "$(git rev-parse 'HEAD^{tree}')" --arg base "$(git rev-parse HEAD^)" '
	{tree:{sha:$tree},parents:[{sha:$base}]}' >"$tmp/head"
echo '[[{"author":{"id":41898282},"tag_name":"v1.0.0","target_commitish":"main","draft":false,"prerelease":false,"published_at":"today"}]]' >"$tmp/stable"
echo '[[]]' >"$tmp/releases"
echo '[{"workflow_runs":[]}]' >"$tmp/runs"
for mutation in '[[]]' '.[0][0].user.id=99' '.[0][0].head.repo.full_name="fork/example"' \
	'.[0][0].head.ref="chore/release/fake"' '.[0][0].merge_commit_sha="other"' '. + .'; do
	jq "$mutation" "$tmp/authentic" >"$tmp/pr"
	reject bash "$gate" publish
done
cp "$tmp/authentic" "$tmp/pr"
cp "$tmp/head" "$tmp/original"
jq '.tree.sha="different"' "$tmp/original" >"$tmp/head"
reject bash "$gate" publish
cp "$tmp/original" "$tmp/head"
GITHUB_REF=refs/heads/feature reject bash "$gate" publish
GITHUB_SHA="$(git rev-parse HEAD^)" reject bash "$gate" publish
GITHUB_REPOSITORY=fork/example reject bash "$gate" publish
RECORD_REF=HEAD^ reject bash "$gate" publish
[[ ! -e $tmp/writes ]]
touch "$tmp/interrupt"
bash "$gate" publish >"$tmp/interrupted" 2>&1 && exit 1
[[ $(cat "$tmp/writes") == tag ]]
rm "$tmp/interrupt"
bash "$gate" publish
bash "$gate" publish
grep -Fxq 'is_release_commit=true' "$GITHUB_OUTPUT"
[[ $(cat "$tmp/writes") == $'tag\npublish' ]]
for mutation in '. + .' '.[0][0].draft=true' '.[0][0].prerelease=true' \
	'.[0][0].author.id=99' '.[0][0].target_commitish="unrelated"' '.[0][0].published_at=null'; do
	jq "$mutation" "$tmp/stable" >"$tmp/releases"
	reject bash "$gate" publish
done
rm "$tmp/releases"
reject bash "$gate" publish
cp "$tmp/stable" "$tmp/releases"
git tag v2.0.0
reject bash "$gate" publish
git tag -d v2.0.0 >/dev/null
git tag -f v1.0.0 HEAD^ >/dev/null
reject bash "$gate" publish
git tag -f v1.0.0 HEAD >/dev/null
[[ $(cat "$tmp/writes") == $'tag\npublish' ]]
git tag -d v1.0.0 >/dev/null
reject bash "$gate" publish # Never recreate a missing tag for an existing release.
echo '[[]]' >"$tmp/releases"
: >"$tmp/writes"
bash "$gate" publish
[[ $(cat "$tmp/writes") == $'tag\npublish' ]]
echo "Ordinary main, spoof, fork, tag conflicts, partial retry and duplicate publication tests passed."

export GITHUB_EVENT_NAME=workflow_run
jq -n --arg repo "$GITHUB_REPOSITORY" --arg sha "$sha" '
	{action:"completed",repository:{full_name:$repo},workflow_run:{event:"push",head_branch:"main",
	path:".github/workflows/release.yml",head_repository:{full_name:$repo},repository:{full_name:$repo},
	conclusion:"success",head_sha:$sha}}' >"$tmp/upstream"
for mutation in '.workflow_run.event="pull_request"' '.workflow_run.head_branch="feature"' \
	'.workflow_run.head_repository.full_name="fork/example"' '.workflow_run.conclusion="failure"' \
	'.workflow_run.path="other.yml"' '.workflow_run.head_sha="bad"'; do
	jq "$mutation" "$tmp/upstream" >"$GITHUB_EVENT_PATH"
	reject bash "$gate" ios
	reject bash "$gate" macos
done
cp "$tmp/upstream" "$GITHUB_EVENT_PATH"
: >"$GITHUB_OUTPUT"
bash "$gate" macos
[[ $(cat "$GITHUB_OUTPUT") == "$(printf 'is_release_commit=true\nsha=%s\ntree=%s\nversion=1.0.0\nbuild_number=2' \
	"$sha" "$(git rev-parse 'HEAD^{tree}')")" ]]
GITHUB_EVENT_NAME=workflow_dispatch reject bash "$gate" macos
jq '.tree.sha="different"' "$tmp/original" >"$tmp/head"
reject bash "$gate" macos
cp "$tmp/original" "$tmp/head"
jq --arg sha "$ordinary" '.workflow_run.head_sha=$sha' "$tmp/upstream" >"$GITHUB_EVENT_PATH"
git checkout -q --detach "$ordinary"
: >"$GITHUB_OUTPUT"
bash "$gate" macos
[[ $(cat "$GITHUB_OUTPUT") == is_release_commit=false ]]
git checkout -q main
cp "$tmp/upstream" "$GITHUB_EVENT_PATH"
: >"$GITHUB_OUTPUT"
bash "$gate" ios
[[ $(cat "$GITHUB_OUTPUT") == ipa_pending=true ]]
: >"$GITHUB_OUTPUT"
echo "[{\"workflow_runs\":[{\"event\":\"workflow_run\",\"id\":12,\"display_title\":\"android-store $sha\"}]}]" >"$tmp/runs"
echo '[{"jobs":[{"name":"Build and verify signed Play AAB","conclusion":"success"},
{"name":"Build and verify signed Solana APK","conclusion":"failure"}]}]' >"$tmp/jobs"
bash "$gate" android
[[ $(cat "$GITHUB_OUTPUT") == apk_pending=true ]]
: >"$GITHUB_OUTPUT"
sed 's/failure/success/' "$tmp/jobs" >"$tmp/all-done"
mv "$tmp/all-done" "$tmp/jobs"
bash "$gate" android
[[ ! -s $GITHUB_OUTPUT ]]
rm "$tmp/jobs"
reject bash "$gate" android
GITHUB_EVENT_NAME=workflow_dispatch reject bash "$gate" android
GITHUB_EVENT_NAME=workflow_dispatch bash "$gate" ios
echo "Workflow origin, manual dispatch and per-job retry tests passed."

export EXPECTED_SHA="$sha" EXPECTED_VERSION=1.0.0 BUILD_NUMBER=2
LK_RELEASE_PLAN=false bash "$plan" ios
[[ ! -e $tmp/request ]]
export LK_RELEASE_PLAN=true
for platform in ios android macos; do
	distribution=app-store
	if [[ $platform == android ]]; then distribution=google-play; fi
	if [[ $platform == macos ]]; then distribution=mac-app-store; fi
	bash "$plan" "$platform"
	jq -e --arg target "$platform" --arg distribution "$distribution" --arg sha "$sha" '
		. == {app_id:"com.openbudget.app",target:$target,platform:$target,distribution:$distribution,
		intent:"bootstrap",candidate:{commit:$sha,version:"1.0.0",build:2},shipped:null}' "$tmp/request" >/dev/null
	jq '. + {release_id:"r1",route:"store"}' "$tmp/request" >"$tmp/valid"
	for mutation in '.app_id="wrong"' '.target="wrong"' '.platform="wrong"' '.distribution="wrong"' \
		'.intent="update"' '.shipped={}' 'del(.shipped)' '.candidate.commit="other"' \
		'.candidate.version="1.0.1"' '.candidate.build=3' '.candidate.build="2"' \
		'.route="reject"' '.route="ota"' '.route="unknown"' 'del(.release_id)' '.release_id=" "' '. , .'; do
		jq "$mutation" "$tmp/valid" >"$tmp/response"
		reject bash "$plan" "$platform"
	done
	rm "$tmp/response"
done
BUILD_NUMBER=3 reject bash "$plan" ios
LK_RELEASE_PLAN=typo reject bash "$plan" ios
echo 'invalid' >"$tmp/response"
reject bash "$plan" ios
rm "$tmp/response"
echo 'exit 1' >>"$tmp/bin/lk"
reject bash "$plan" ios
echo "Protected planner input, fallback and fail-closed routing tests passed."

export GITHUB_EVENT_NAME=push
commit_main "ordinary push after release"
check_group release-pr-refresh
: >"$GITHUB_OUTPUT"
bash "$gate" publish
grep -Fxq 'is_release_commit=false' "$GITHUB_OUTPUT"
git checkout -q --detach "$ordinary"
git update-ref refs/remotes/origin/main "$ordinary"
GITHUB_SHA="$ordinary" bash "$tmp/refresh" >"$tmp/stale"
grep -Fq 'A newer main commit owns the release PR refresh' "$tmp/stale"
[[ $(git rev-parse origin/main) == "$GITHUB_SHA" ]]
git checkout -q --detach "$sha"
GITHUB_SHA="$sha" GITHUB_EVENT_NAME=workflow_dispatch reject bash "$gate" ios
# The prior push remains eligible even if origin/main moved during its run.
GITHUB_SHA="$sha" bash "$gate" publish
[[ $(cat "$tmp/writes") == $'tag\npublish' ]]

# Even a matching PR and tree cannot authorize a skipped build number.
git checkout -q --detach "$sha^"
git checkout "$sha" -- .
echo '{"build":3}' >build.json
commit_main "skip counter"
check_group "release-publish-$GITHUB_SHA"
echo "Per-SHA publication, same-SHA rerun and stale PR refresh tests passed."
jq --arg sha "$GITHUB_SHA" '.[0][0].merge_commit_sha=$sha | .[0][0].head.sha=$sha' \
	"$tmp/authentic" >"$tmp/pr"
jq --arg tree "$(git rev-parse 'HEAD^{tree}')" '.tree.sha=$tree' "$tmp/original" >"$tmp/head"
reject bash "$gate" publish
grep -Fq 'advance the build counter once' "$tmp/error"
