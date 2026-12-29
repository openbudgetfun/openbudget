#!/usr/bin/env bash
# Authenticate the same immutable release for publication and store preflights.
set -euo pipefail

die() {
	printf 'release gate: %s\n' "$*" >&2
	exit 1
}

mode="${1:?expected publish, ios, macos, android, internal or downloads}"
repo=openbudgetfun/openbudget
[[ $GITHUB_REPOSITORY == "$repo" && $GITHUB_REF == refs/heads/main ]] || die "expected OpenBudget main"
case "$mode:$GITHUB_EVENT_NAME" in
publish:push | publish:workflow_dispatch | ios:workflow_dispatch | downloads:workflow_dispatch)
	sha="$GITHUB_SHA"
	;;
ios:workflow_run | macos:workflow_run | android:workflow_run | internal:workflow_run | downloads:workflow_run)
	sha="$(jq -er --arg repo "$repo" '
		select(.action == "completed" and .repository.full_name == $repo)
		| .workflow_run
		| select(.path == ".github/workflows/release.yml" and .event == "push"
			and .conclusion == "success" and .head_branch == "main"
			and .head_repository.full_name == $repo and .repository.full_name == $repo)
		| .head_sha' "$GITHUB_EVENT_PATH")" || die "unexpected upstream release event"
	;;
*) die "unsupported release event" ;;
esac
[[ $sha =~ ^[0-9a-f]{40}$ && $(git rev-parse HEAD) == "$sha" ]] || die "wrong checkout"
[[ -z $(git status --porcelain --untracked-files=no) ]] || die "modified checkout"
main="$(git rev-parse --verify refs/remotes/origin/main)"
git rev-list --first-parent "$main" | grep -Fx "$sha" >/dev/null || die "not on main's first-parent history"
if [[ $GITHUB_EVENT_NAME == workflow_dispatch && $sha != "$main" ]]; then
	die "manual runs require current main"
fi

# The first tag exists, but GitHub rejected the oversized release body.
# Run this trusted main script in the disposable Actions checkout, retaining
# every release-record and merged-PR check below against the original tree.
if [[ $mode == publish && ${RECOVER_1_0_0:-} == true ]]; then
	[[ $GITHUB_EVENT_NAME == workflow_dispatch ]] || die "manual recovery only"
	sha=4c6263d06f3a6e617d470b47300ea79f408121e8
	[[ $(git rev-parse 'refs/tags/v1.0.0^{commit}') == "$sha" ]] || die "expected original v1.0.0 tag"
	git rev-list --first-parent "$main" | grep -Fx "$sha" >/dev/null || die "not a main release"
	git switch --detach "$sha"
fi

# A manual build of the downloads names an existing release. As above, current
# main's script checks the original commit.
if [[ $mode == downloads && $GITHUB_EVENT_NAME == workflow_dispatch ]]; then
	[[ ${RELEASE_TAG:-} =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "expected a release tag such as v1.3.0"
	sha="$(git rev-parse --verify --quiet "refs/tags/$RELEASE_TAG^{commit}")" || die "no tag $RELEASE_TAG"
	git rev-list --first-parent "$main" | grep -Fx "$sha" >/dev/null || die "not a main release"
	git switch --quiet --detach "$sha"
	[[ -n $(git diff --name-only HEAD^1 HEAD -- .monochange/releases) ]] || die "$RELEASE_TAG is not a release"
fi

# A normal push inherits old records. Only a single newly added record can
# authorize a release, never a marker in a commit message or an ancestor.
record="$(git diff --no-renames --name-only HEAD^1 HEAD -- .monochange/releases)"
if [[ -z $record && ($mode == publish || $mode == macos || $mode == internal || $mode == downloads) ]]; then
	message="$(git log -1 --format=%B)"
	[[ $message != *'<!-- monochange:release-record:start -->'* ]] || die "marker without release record"
	echo 'is_release_commit=false' >>"$GITHUB_OUTPUT"
	exit 0
fi
[[ $record =~ ^\.monochange/releases/[a-f0-9]+/release\.json$ && -f $record && ! -L $record ]] ||
	die "expected exactly one release record"
[[ $(git diff --diff-filter=A --name-only HEAD^1 HEAD -- "$record") == "$record" ]] ||
	die "expected a new release record"

# The association endpoint can return several PRs. Only the actual merge of
# the automation-owned branch is eligible, including after a squash merge.
head="$(gh api --paginate --slurp "repos/$repo/commits/$sha/pulls" |
	jq -er --arg repo "$repo" --arg sha "$sha" '
		add | map(select(.merge_commit_sha == $sha and .merged_at != null))
		| select(length == 1) | .[0]
		| select(.state == "closed" and .user.login == "github-actions[bot]" and .user.id == 41898282
			and .base.repo.full_name == $repo and .base.ref == "main"
			and .head.repo.full_name == $repo and .head.ref == "chore/release/release-pr")
		| .head.sha')" || die "not the merged MonoChange PR"
[[ $head =~ ^[0-9a-f]{40}$ ]] || die "invalid PR head"
gh api "repos/$repo/git/commits/$head" |
	jq -e --arg tree "$(git rev-parse 'HEAD^{tree}')" --arg parent "$(git rev-parse HEAD^1)" '
		.tree.sha == $tree and [.parents[].sha] == [$parent]' >/dev/null ||
	die "release tree or base differs from the PR"

metadata="$(bash scripts/check-release-version.sh --format values)"
read -r version build <<<"$metadata"
tag="v$version"
git show HEAD^1:build.json | jq -e --argjson build "$build" '.build + 1 == $build' >/dev/null ||
	die "release must advance the build counter once"
jq -es --arg version "$version" --arg build "$build" --arg tag "$tag" '
	length == 1 and (.[0] |
		.kind == "monochange.releaseRecord" and .command == "release-pr"
		and .provider == {kind:"github", owner:"openbudgetfun", repo:"openbudget", host:null}
		and .version == $version and .versions == {openbudget:$version}
		and .values["openbudget_kit.build"] == $build
		and (.release_targets | length == 1)
		and (.release_targets[0] | .id == "openbudget" and .version == $version
			and .tag == true and .release == true and .tag_name == $tag))
' "$record" >/dev/null || die "release record does not match version, build and stable tag"

# A failed API call is never evidence of absence. Include drafts and inspect
# every page before deciding whether either write is necessary.
release_state() {
	local tags
	tags="$(git tag --points-at "$sha" --list 'v[0-9]*')"
	[[ -z $tags || $tags == "$tag" ]] || die "conflicting tags on release commit"
	gh api --paginate --slurp "repos/$repo/releases?per_page=100" |
		jq -er --arg tag "$tag" --arg sha "$sha" '
			if length == 0 or any(.[]; type != "array") then error("invalid release list") else add end
			| map(select(.tag_name == $tag or .target_commitish == $sha))
			| if length == 0 then "missing"
			  elif length == 1 and (.[0] | .tag_name == $tag and .draft == false and .prerelease == false
				and (.published_at | type == "string" and length > 0)
				and (.target_commitish == "main" or .target_commitish == $sha)
				and .author.id == 41898282) then "published"
			  else error("conflicting or duplicate release") end'
}

if [[ $mode == publish ]]; then
	# MonoChange normalizes older schema versions while reading the record.
	monochange step release-record --from HEAD --format json |
		jq -e --arg sha "$sha" --slurpfile file "$record" '
			.resolved_commit == $sha and .record_commit == $sha
			and (.record | del(.schema_version)) == ($file[0] | del(.schema_version))' >/dev/null ||
		die "MonoChange resolved a different release record"
fi
# GitHub rejects bodies over 125,000 characters. Keep headroom for
# MonoChange formatting and never truncate the committed release notes.
bounded=false
if [[ $mode == publish ]]; then
	size="$(jq -er '[.changelogs[]? | select(.output == "default") | .rendered | utf8bytelength] | add // 0' "$record")"
	if ((size > 120000)); then bounded=true; fi
fi
state="$(release_state)"
if git show-ref --verify --quiet "refs/tags/$tag"; then
	[[ $(git rev-parse "refs/tags/$tag^{commit}") == "$sha" ]] || die "tag points elsewhere"
	if [[ $mode == publish && $state == missing && $bounded == false ]]; then
		# Recovery after TagRelease pushed the tag but PublishRelease failed.
		monochange step publish-release --from-ref HEAD --format json
	fi
elif [[ $mode == publish && $state == missing ]]; then
	if [[ $bounded == true ]]; then
		monochange step tag-release --from HEAD --push --format json
	else
		monochange run publish-release
	fi
else
	die "missing stable release tag"
fi
if [[ $mode == publish ]]; then
	git fetch --no-tags origin "refs/tags/$tag:refs/tags/$tag"
	[[ $(git rev-parse "refs/tags/$tag^{commit}") == "$sha" ]] || die "published tag mismatch"
	if [[ $state == missing && $bounded == true ]]; then
		base="https://github.com/$repo/blob/$sha"
		gh release create "$tag" --repo "$repo" --verify-tag --target "$sha" \
			--title "$(jq -er '.release_targets[0].rendered_title' "$record")" \
			--notes "OpenBudget $version (build $build)

[What's new]($base/WHATS_NEW.md) · [Full developer changelog]($base/CHANGELOG.md)"
	fi
	if [[ $state == missing ]]; then
		# GitHub may take a few seconds to list a release it just created.
		for attempt in {1..10}; do
			state="$(release_state)"
			[[ $state == missing ]] || break
			if ((attempt < 10)); then sleep 3; fi
		done
	fi
fi
[[ $state == published ]] || die "release was not published"
if [[ $mode == publish ]]; then
	printf 'is_release_commit=true\npublished=true\nsha=%s\n' "$sha" >>"$GITHUB_OUTPUT"
fi
printf 'Verified %s build %s at %s.\n' "$tag" "$build" "$sha"

if [[ $mode == downloads ]]; then
	[[ -f tools/desktop/archive.sh ]] || die "$tag came before the downloads"
	printf 'is_release_commit=true\nsha=%s\nversion=%s\n' "$sha" "$version" >>"$GITHUB_OUTPUT"
	exit 0
fi

# These destinations use private durable reservations for retries.
if [[ $mode == macos || $mode == internal ]]; then
	printf 'is_release_commit=true\nsha=%s\ntree=%s\nversion=%s\nbuild_number=%s\n' \
		"$sha" "$(git rev-parse 'HEAD^{tree}')" "$version" "$build" >>"$GITHUB_OUTPUT"
	exit 0
fi

# Serialized automatic runs share the upstream SHA in their display title.
# Check jobs (including prior attempts), since one Android job can fail after
# the other succeeded. Explicit manual iOS rebuilds remain operator-controlled.
completed=""
if [[ $mode != publish && $GITHUB_EVENT_NAME == workflow_run ]]; then
	runs="$(gh api --paginate --slurp "repos/$repo/actions/workflows/$mode-store.yml/runs?per_page=100" |
		jq -r --arg title "$mode-store $sha" '
			if length == 0 then error("missing run history") else .[] end
			| .workflow_runs[] | select(.event == "workflow_run" and .display_title == $title) | .id')"
	for run in $runs; do
		[[ $run =~ ^[0-9]+$ ]] || die "invalid workflow run ID"
		jobs="$(gh api --paginate --slurp "repos/$repo/actions/runs/$run/jobs?filter=all&per_page=100" |
			jq -r 'if length == 0 then error("missing job history") else .[] end
				| .jobs[] | select(.conclusion == "success") | .name')"
		completed+="$jobs"$'\n'
	done
fi
pending() {
	if ! grep -Fxq "$2" <<<"$completed"; then
		echo "$1_pending=true" >>"$GITHUB_OUTPUT"
	fi
}
case "$mode" in
ios) pending ipa 'Build and validate signed iOS IPA' ;;
android)
	pending aab 'Build and verify signed Play AAB'
	pending apk 'Build and verify signed Solana APK'
	;;
esac
