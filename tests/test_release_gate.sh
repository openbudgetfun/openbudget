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
"release create v1.0.0 --repo openbudgetfun/openbudget --verify-tag --target "*)
	[[ $8 == "$(git rev-parse HEAD)" && $9 == --title && ${11} == --notes ]]
	body="${12}"
	[[ ${#body} -lt 125000 && $body == *"/blob/$8/WHATS_NEW.md"* && $body == *"/blob/$8/CHANGELOG.md"* ]]
	echo bounded >>"$FIXTURE/writes"
	touch "$FIXTURE/published"
	cp "$FIXTURE/stable" "$FIXTURE/releases" ;;
*"commits/"*"/pulls") cat "$FIXTURE/pr" ;;
*"git/commits/"*) cat "$FIXTURE/head" ;;
*"releases?per_page="*)
	if [[ -f $FIXTURE/published && -s $FIXTURE/lag ]]; then
		lag="$(cat "$FIXTURE/lag")"
		if ((lag > 0)); then
			echo $((lag - 1)) >"$FIXTURE/lag"
			echo '[[]]'
			exit 0
		fi
	fi
	cat "$FIXTURE/releases" ;;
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
"step tag-release --from HEAD --push --format json")
	echo tag >>"$FIXTURE/writes"
	git tag v1.0.0
	exit ;;
"run publish-release")
	echo tag >>"$FIXTURE/writes"
	git tag -a v1.0.0 -m fixture
	[[ ! -f $FIXTURE/interrupt ]] || exit 13 ;;
"step publish-release --from-ref HEAD --format json") ;;
*) exit 3 ;;
esac
echo publish >>"$FIXTURE/writes"
touch "$FIXTURE/published"
cp "$FIXTURE/stable" "$FIXTURE/releases"
MOCK
cat >"$tmp/bin/sleep" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
echo "$*" >>"$FIXTURE/sleeps"
MOCK
cat >"$tmp/bin/lk" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == release && $2 == plan && $3 == --input ]]
if [[ $# == 8 ]]; then
	touch "$FIXTURE/planner-called"
	[[ $5 == --request-sha256 && $6 == "$STORE_PLAN_SHA256" && $7 == --merged-commit && $8 == "$(git rev-parse HEAD)" ]]
	[[ $(shasum -a 256 <"$4" | awk '{print $1}') == "$6" && $4 == */"$6/request.json" ]]
	jq -e --arg tree "tree:$(git rev-parse 'HEAD^{tree}')" '.candidate.commit==$tree' "$4" >/dev/null
	# This fixture contains a native change, so a patch is invalid.
	jq --arg sha "$8" '.candidate.commit=$sha |
		if .previous == null then del(.previous) else . end |
		if .shipped.evidence == null then del(.shipped.evidence) else . end |
		if .previous.evidence == null then del(.previous.evidence) else . end |
		. + {release_id:"r1",reasons:[],
		route:(if .intent=="patch" then "reject" else "store" end)}' "$4" | jq "${MOCK_PLAN:-.}"
	exit
fi
[[ $# == 4 ]]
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
! grep -Fq 'published=true' "$GITHUB_OUTPUT"
! grep -Fq 'sha=' "$GITHUB_OUTPUT"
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
: >"$GITHUB_OUTPUT"
bash "$gate" publish
[[ $(cat "$GITHUB_OUTPUT") == "$(printf 'is_release_commit=true\npublished=true\nsha=%s' "$sha")" ]]
: >"$GITHUB_OUTPUT"
bash "$gate" publish
[[ $(cat "$GITHUB_OUTPUT") == "$(printf 'is_release_commit=true\npublished=true\nsha=%s' "$sha")" ]]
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

# GitHub may not list a newly created release immediately.
cp "$tmp/stable" "$tmp/stable.orig"
rm -f "$tmp/published" "$tmp/lag" "$tmp/sleeps"
git tag -d v1.0.0 >/dev/null
: >"$tmp/writes"
echo '[[]]' >"$tmp/releases"
echo 2 >"$tmp/lag"
bash "$gate" publish
[[ $(cat "$tmp/writes") == $'tag\npublish' ]]
[[ $(wc -l <"$tmp/sleeps") == 2 ]]

# A release that never appears fails after bounded retries without rewriting.
rm -f "$tmp/published"
git tag -d v1.0.0 >/dev/null
: >"$tmp/writes"
echo '[[]]' >"$tmp/releases"
echo 100 >"$tmp/lag"
: >"$tmp/sleeps"
: >"$GITHUB_OUTPUT"
reject bash "$gate" publish
grep -Fq 'release was not published' "$tmp/error"
[[ ! -s $GITHUB_OUTPUT ]] || ! grep -Eq 'is_release_commit=true|published=true|sha=' "$GITHUB_OUTPUT"
[[ $(cat "$tmp/writes") == $'tag\npublish' ]]
[[ $(wc -l <"$tmp/sleeps") == 9 ]]

# A draft listed after publication fails immediately without sleeping.
rm -f "$tmp/published" "$tmp/lag"
git tag -d v1.0.0 >/dev/null
: >"$tmp/writes"
echo '[[]]' >"$tmp/releases"
jq '.[0][0].draft=true' "$tmp/stable.orig" >"$tmp/stable"
: >"$tmp/sleeps"
: >"$GITHUB_OUTPUT"
reject bash "$gate" publish
grep -Fq 'conflicting or duplicate release' "$tmp/error"
[[ ! -s $tmp/sleeps ]]
[[ ! -s $GITHUB_OUTPUT ]]
[[ $(cat "$tmp/writes") == $'tag\npublish' ]]

# Restore the shared publication fixture for the remaining cases.
cp "$tmp/stable.orig" "$tmp/stable"
cp "$tmp/stable" "$tmp/releases"
rm -f "$tmp/published" "$tmp/lag" "$tmp/sleeps" "$tmp/stable.orig"
git tag -f v1.0.0 HEAD >/dev/null
printf 'tag\npublish\n' >"$tmp/writes"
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
	reject bash "$gate" internal
	reject bash "$gate" downloads
done
cp "$tmp/upstream" "$GITHUB_EVENT_PATH"
: >"$GITHUB_OUTPUT"
bash "$gate" macos
[[ $(cat "$GITHUB_OUTPUT") == "$(printf 'is_release_commit=true\nsha=%s\ntree=%s\nversion=1.0.0\nbuild_number=2' \
	"$sha" "$(git rev-parse 'HEAD^{tree}')")" ]]
cp "$GITHUB_OUTPUT" "$tmp/authenticated"
: >"$GITHUB_OUTPUT"
bash "$gate" internal
cmp "$tmp/authenticated" "$GITHUB_OUTPUT"
GITHUB_EVENT_NAME=workflow_dispatch reject bash "$gate" internal
GITHUB_EVENT_NAME=workflow_dispatch reject bash "$gate" macos
jq '.tree.sha="different"' "$tmp/original" >"$tmp/head"
reject bash "$gate" macos
cp "$tmp/original" "$tmp/head"
jq --arg sha "$ordinary" '.workflow_run.head_sha=$sha' "$tmp/upstream" >"$GITHUB_EVENT_PATH"
git checkout -q --detach "$ordinary"
: >"$GITHUB_OUTPUT"
bash "$gate" macos
[[ $(cat "$GITHUB_OUTPUT") == is_release_commit=false ]]
: >"$GITHUB_OUTPUT"
bash "$gate" internal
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

# The downloads are built for a new release or, by hand, for an older tag.
: >"$GITHUB_OUTPUT"
reject bash "$gate" downloads
grep -Fq 'v1.0.0 came before the downloads' "$tmp/error"
[[ ! -s $GITHUB_OUTPUT ]]
(
	export GITHUB_OUTPUT="$tmp/downloads-out" GITHUB_EVENT_PATH="$tmp/downloads-event" GITHUB_SHA
	# A release that contains the scripts, then a later ordinary commit.
	git clone -q "$tmp/repo" "$tmp/downloads"
	cd "$tmp/downloads"
	git checkout -q -B main "$sha^"
	git checkout -q "$sha" -- .
	mkdir -p tools/desktop
	touch scripts/pack-command.sh
	git add .
	git commit -qm release
	release="$(git rev-parse HEAD)"
	git tag -f v1.0.0 >/dev/null
	git update-ref refs/remotes/origin/main HEAD
	jq --arg sha "$release" '.[0][0].merge_commit_sha=$sha' "$tmp/authentic" >"$tmp/pr"
	jq -n --arg tree "$(git rev-parse 'HEAD^{tree}')" --arg base "$(git rev-parse HEAD^)" '
		{tree:{sha:$tree},parents:[{sha:$base}]}' >"$tmp/head"
	jq --arg sha "$release" '.workflow_run.head_sha=$sha' "$tmp/upstream" >"$GITHUB_EVENT_PATH"
	expected="$(printf 'is_release_commit=true\nsha=%s\nversion=1.0.0' "$release")"
	: >"$GITHUB_OUTPUT"
	bash "$gate" downloads
	[[ $(cat "$GITHUB_OUTPUT") == "$expected" ]]

	git commit -q --allow-empty -m later
	GITHUB_SHA="$(git rev-parse HEAD)"
	git update-ref refs/remotes/origin/main HEAD
	jq --arg sha "$GITHUB_SHA" '.workflow_run.head_sha=$sha' "$tmp/upstream" >"$GITHUB_EVENT_PATH"
	: >"$GITHUB_OUTPUT"
	bash "$gate" downloads
	[[ $(cat "$GITHUB_OUTPUT") == is_release_commit=false ]]

	export GITHUB_EVENT_NAME=workflow_dispatch
	git tag v9.9.9
	git tag v8.0.0 "$(git commit-tree -m stray 'HEAD^{tree}')"
	: >"$GITHUB_OUTPUT"
	for tag in '' main 1.0.0 v1.0 v2.0.0 v8.0.0 v9.9.9 'v1.0.0 --help'; do
		git checkout -q main
		RELEASE_TAG="$tag" reject bash "$gate" downloads
	done
	git checkout -q main
	GITHUB_REF=refs/heads/feature RELEASE_TAG=v1.0.0 reject bash "$gate" downloads
	echo '[[]]' >"$tmp/none"
	mv "$tmp/releases" "$tmp/kept"
	mv "$tmp/none" "$tmp/releases"
	RELEASE_TAG=v1.0.0 reject bash "$gate" downloads
	mv "$tmp/kept" "$tmp/releases"
	[[ ! -s $GITHUB_OUTPUT ]]
	git checkout -q main
	RELEASE_TAG=v1.0.0 bash "$gate" downloads
	[[ $(cat "$GITHUB_OUTPUT") == "$expected" && $(git rev-parse HEAD) == "$release" ]]
)
cp "$tmp/authentic" "$tmp/pr"
cp "$tmp/original" "$tmp/head"
bash "$root/tests/test_attach_downloads.sh"
bash "$root/tests/test_sign_macos.sh"
echo "Command-line release and older tag tests passed."

export EXPECTED_SHA="$sha" EXPECTED_VERSION=1.0.0 BUILD_NUMBER=2
LK_RELEASE_PLAN=false bash "$plan" ios
[[ ! -e $tmp/request ]]
export LK_RELEASE_PLAN=true
for platform in ios android; do
	distribution=app-store
	if [[ $platform == android ]]; then distribution=google-play; fi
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
# Protected review plans always come from a pinned, external directory.
volume="$(cd "$tmp" && pwd -P)/private"
export RUNNER_TEMP="$tmp/temp" REVIEW_ENABLED=true STORE_PLAN_SHA256
mkdir -p "$volume" "$RUNNER_TEMP"
reject bash "$plan" ios
reject bash "$plan" android
for workflow in ios-store android-store mac-app-store; do
	file="$root/.github/workflows/$workflow.yml"
	grep -Fq "vars.LK_RELEASE_PLAN != ''" "$file"
	grep -Fq "vars.STORE_PLAN_SHA256 != ''" "$file"
done
tree="$(git rev-parse 'HEAD^{tree}')"
shipped="$(git rev-parse "$ordinary^")"
for revision in shipped previous; do
	mkdir -p "$tmp/$revision/native"
	printf '{"revision":"%s"}\n' "$revision" >"$tmp/$revision/receipt.json"
	for member in native/inputs.json host.json runtime.json app.wasm data.json codepush.json; do
		echo synthetic >"$tmp/$revision/$member"
	done
done
digest() { shasum -a 256 <"$1" | awk '{print $1}'; }
archive() {
	jq "$1" "$tmp/approved" >"$tmp/approved-bytes"
	STORE_PLAN_SHA256="$(digest "$tmp/approved-bytes")"
	dir="$volume/plans/$distribution/$STORE_PLAN_SHA256"
	mkdir -p "$dir"
	cp "$tmp/approved-bytes" "$dir/request.json"
	cp -R "$tmp/shipped" "$tmp/previous" "$dir/"
}
reject_archive() {
	rm -f "$tmp/planner-called"
	reject "${protected[@]}"
	[[ ! -e $tmp/planner-called ]] || {
		echo "unsafe evidence reached the planner" >&2
		exit 1
	}
}
for destination in ios:app-store macos:mac-app-store android:google-play android:solana-dapp-store; do
	platform="${destination%:*}"
	distribution="${destination#*:}"
	protected=(bash "$plan" "$platform" "$distribution" "$volume" "$tmp/bin/lk")
	jq -n --arg target "$platform" --arg distribution "$distribution" --arg tree "tree:$tree" '
		{app_id:"com.openbudget.app",target:$target,platform:$target,distribution:$distribution,
		intent:"bootstrap",candidate:{commit:$tree,version:"1.0.0",build:2},shipped:null}' >"$tmp/approved"
	archive .
	"${protected[@]}" >/dev/null
	if [[ $platform == ios ]]; then
		echo "$sha" >.git/shallow
		reject "${protected[@]}"
		grep -q 'full Git history required' "$tmp/error"
		rm .git/shallow
	fi
	STORE_PLAN_SHA256='' reject "${protected[@]}"
	LK_RELEASE_PLAN=false reject "${protected[@]}"
	EXPECTED_SHA="$ordinary" reject "${protected[@]}"
	reject bash "$plan" "$platform" "$distribution" "$PWD" "$tmp/bin/lk"
	for mutation in 'del(.shipped)' '.candidate.commit="tree:abc"' '.candidate.build="2"' '.candidate.version="1.0.1"' \
		'.platform="other"' '.target="other"' '.app_id="other"' '.distribution="other"' '.intent="minor"'; do
		archive "$mutation"
		reject "${protected[@]}"
	done
	jq --arg base "$shipped" --arg guest "$ordinary" --arg native "$(digest "$tmp/shipped/receipt.json")" \
		--arg receipt "$(digest "$tmp/previous/receipt.json")" '
		.intent="major" | .shipped={commit:$base,version:"0.9.0",build:1,evidence:{path:"shipped/receipt.json",sha256:$native}} |
		.previous={commit:$guest,version:"0.9.1",evidence:{path:"previous/receipt.json",sha256:$receipt}}' \
		"$tmp/approved" >"$tmp/next"
	mv "$tmp/next" "$tmp/approved"
	archive .
	"${protected[@]}" >/dev/null
	for mutation in '.route="ota"' '.route="reject"' '.intent="bootstrap"' '.shipped=null' '.shipped.build=2' \
		'.previous.commit="stale"' 'del(.previous)' '.shipped.evidence.sha256="changed"' '.candidate.commit="stale"' \
		'del(.shipped.evidence)' 'del(.previous.evidence)' '.previous.evidence.path="other/receipt.json"' \
		'.candidate.build=99' '.candidate.version="stale"' '.reasons={}' '.release_id=""' '.,.'; do
		MOCK_PLAN="$mutation" reject "${protected[@]}"
	done
	printf ' ' >>"$dir/request.json"
	reject "${protected[@]}"
	archive .
	for revision in shipped previous; do
		echo changed >"$dir/$revision/receipt.json"
		reject_archive
		cp "$tmp/$revision/receipt.json" "$dir/$revision/receipt.json"
	done
	for link in previous/receipt.json shipped previous/native; do
		mv "$dir/$link" "$dir/$link.orig"
		ln -s "$tmp/$link" "$dir/$link"
		reject_archive
		rm "$dir/$link"
		mv "$dir/$link.orig" "$dir/$link"
	done
	for path in receipt.json /shipped/receipt.json ../receipt.json shipped/../receipt.json \
		shipped//receipt.json shipped/nested/receipt.json .hidden/receipt.json shipped/other.json \
		'shipped\receipt.json' 'shipped /receipt.json' shipped./receipt.json; do
		archive ".shipped.evidence.path=\"${path//\\/\\\\}\""
		reject_archive
	done
	archive '.previous.evidence=.shipped.evidence'
	reject_archive
	archive '.previous.evidence.path="SHIPPED/receipt.json"'
	reject_archive
	archive .
	mv "$dir" "$dir.orig"
	ln -s "$dir.orig" "$dir"
	reject "${protected[@]}"
	rm "$dir"
	mv "$dir.orig" "$dir"
	for mutation in '.intent="bootstrap"' '.intent="patch"' '.shipped.build=2' '.shipped.commit="main"' \
		".shipped.commit=\"$sha\"" '.previous.evidence.path="/tmp/receipt.json"' \
		'.shipped.commit="ffffffffffffffffffffffffffffffffffffffff"' '.shipped.evidence.sha256="bad"'; do
		archive "$mutation"
		reject "${protected[@]}"
	done
	# A planner may conservatively require store delivery with no archived evidence.
	archive 'del(.previous,.shipped.evidence)'
	"${protected[@]}" >/dev/null
	archive '.previous=null | .shipped.evidence=null'
	"${protected[@]}" >/dev/null
	archive '.previous.evidence=null'
	"${protected[@]}" >/dev/null
done
unset REVIEW_ENABLED STORE_PLAN_SHA256
echo "Four protected destinations passed approved bootstrap, shipped ancestry, guest evidence and stale plan tests."
echo "Separate SDK receipt archives, omitted optional fields, traversal, symlink and tampering tests passed."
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
: >"$GITHUB_OUTPUT"
GITHUB_SHA="$sha" bash "$gate" publish
[[ $(cat "$GITHUB_OUTPUT") == "$(printf 'is_release_commit=true\npublished=true\nsha=%s' "$sha")" ]]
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

# Use the real launch backlog, with a disposable fixture commit in place of
# the pinned production commit. No network access or production tag changes.
git checkout -q --detach "$sha^"
git checkout "$sha" -- .
cp "$root/.monochange/releases/3139d99a18b7ad49/release.json" "$RECORD"
commit_main "large release"
large="$GITHUB_SHA"
jq --arg sha "$large" '.[0][0].merge_commit_sha=$sha | .[0][0].head.sha=$sha' \
	"$tmp/authentic" >"$tmp/pr"
jq --arg tree "$(git rev-parse 'HEAD^{tree}')" '.tree.sha=$tree' "$tmp/original" >"$tmp/head"
git tag -d v1.0.0 >/dev/null
echo '[[]]' >"$tmp/releases"
: >"$tmp/writes"
bash "$gate" publish
[[ $(cat "$tmp/writes") == $'tag\nbounded' ]]

commit_main "later main"
export RECOVER_1_0_0=true
pin=4c6263d06f3a6e617d470b47300ea79f408121e8
check_group "release-publish-$pin"
sed "s/$pin/$large/g" "$gate" >"$tmp/recover"
: >"$tmp/writes"
echo '[[]]' >"$tmp/releases"
reject bash "$tmp/recover" publish # No recovery on push.
export GITHUB_EVENT_NAME=workflow_dispatch
reject bash "$gate" publish # Wrong tag for the production pin.
git tag -d v1.0.0 >/dev/null
reject bash "$tmp/recover" publish
[[ ! -s $tmp/writes ]]
git tag v1.0.0 "$large"
bash "$tmp/recover" publish
[[ $(git rev-parse HEAD) == "$large" ]]
git checkout -q --detach "$GITHUB_SHA"
bash "$tmp/recover" publish
[[ $(cat "$tmp/writes") == bounded ]]
echo "Large release, pinned manual recovery and idempotent retry passed."
