#!/usr/bin/env bash
# Sourced by release.sh. All paths come from the protected lock or fixed names.
# The caller sets phase, root, temp and work and consumes the verified policy.
# shellcheck disable=SC2154,SC2034
die() { printf 'Internal delivery: %s\n' "$*" >&2; exit 1; }
hash() { sha256sum | cut -d' ' -f1; }
hex() { [[ $1 =~ ^[a-f0-9]{64}$ && ! $1 =~ ^0+$ ]] || die "invalid digest"; }
absent() { [[ ! -e $1 && ! -L $1 ]]; }
regular() { [[ ! -L $1 && -f $1 && -s $1 ]] || die "missing or unsafe file"; }
verify_file() {
	regular "$1"
	hex "$2"
	[[ $(hash <"$1") == "$2" ]] || die "file digest mismatch"
}
field() {
	jq -er --arg key "$1" '.[$key] | select(type == "string" and test("\\S") and
		(test("[[:cntrl:]]") | not))' <<<"$INTERNAL_LOCK" || die "missing lock field $1"
}
safe_path() {
	[[ $1 == /* && $1 != / && $1 != "$root" && $1 != "$root/"* &&
		$1 != "$temp" && $1 != "$temp/"* && $(realpath "$1") == "$1" ]] || die "unsafe protected path"
}
mount_check() {
	local path="$1" id="$2" mode="$3" device parent options
	safe_path "$path"
	[[ -d $path && $id =~ ^[a-f0-9]{32}$ && ! $id =~ ^0+$ && $(stat -c %a "$path") == 700 ]] ||
		die "invalid private mount"
	options="$(findmnt -rn -o VFS-OPTIONS --mountpoint "$path")"
	[[ ,$options, == *,"$mode",* ]] || die "unexpected mount permissions"
	device="$(stat -c %d "$path")"
	parent="$(stat -c %d "$path/..")"
	[[ $device =~ ^[0-9]+$ && $parent =~ ^[0-9]+$ && $device != "$parent" ]] || die "unmounted storage"
	regular "$path/.openbudget-internal"
	printf '%s\n' "$id" | cmp -s - "$path/.openbudget-internal" || die "wrong volume identity"
}
directory() {
	[[ ! -L $1 && -d $1 && $(realpath "$1") == "$1" ]] || die "unsafe private directory"
}
# Reject links, devices, FIFOs and multiply linked data before reading an archive.
safe_files() {
	local unsafe
	directory "$1"
	unsafe="$(find -P "$1" ! -type d \( ! -type f -o -links +1 \) -print)"
	[[ -z $unsafe ]] || die "unsafe archive member"
}
archive() {
	safe_files "$1"
	regular "$1/receipt.json"
}
verify_source() {
	case "$TARGET" in
	ios-internal | android-internal) platform="${TARGET%-internal}" ;;
	*) die "unsupported target" ;;
	esac
	[[ ${INTERNAL_ENABLED:-} == true && ${GITHUB_REPOSITORY:-} == openbudgetfun/openbudget &&
		${GITHUB_REF:-} == refs/heads/main && ${GITHUB_EVENT_NAME:-} == workflow_run &&
		$EXPECTED_SHA =~ ^[a-f0-9]{40}$ && $EXPECTED_TREE =~ ^[a-f0-9]{40}$ ]] || die "inactive or untrusted delivery"
	jq -e --arg sha "$EXPECTED_SHA" --arg repo "$GITHUB_REPOSITORY" '
		.action == "completed" and .repository.full_name == $repo and
		(.workflow_run | .event == "push" and .path == ".github/workflows/release.yml" and
		 .conclusion == "success" and .head_sha == $sha and .head_branch == "main" and
		 .repository.full_name == $repo and .head_repository.full_name == $repo)
	' "$GITHUB_EVENT_PATH" >/dev/null || die "wrong upstream workflow"
	[[ $(git rev-parse --is-shallow-repository) == false && $(git rev-parse HEAD) == "$EXPECTED_SHA" &&
		$(git rev-parse 'HEAD^{tree}') == "$EXPECTED_TREE" && -z $(git status --porcelain) ]] ||
		die "checkout differs from release"
	git rev-list --first-parent refs/remotes/origin/main | grep -Fx "$EXPECTED_SHA" >/dev/null || die "not on main"
	bash scripts/check-release-version.sh --expect-version "$EXPECTED_VERSION" --expect-build "$BUILD_NUMBER"
	[[ $(git rev-parse --verify "refs/tags/v$EXPECTED_VERSION^{commit}") == "$EXPECTED_SHA" ]] || die "wrong tag"
}

verify_lock() {
	jq -es 'length == 1 and (.[0] | type == "object")' <<<"${INTERNAL_LOCK:-}" >/dev/null || die "missing protected lock"
	logical_channel="$(field channel)"
	sdk_app=openbudget_kit
	server="$(field server)"
	[[ $(field target) == "$TARGET" && $logical_channel =~ ^[a-z0-9][a-z0-9_-]{0,63}$ &&
		$logical_channel != production && $logical_channel != public && $server =~ ^https://[a-zA-Z0-9.-]+(:[0-9]+)?(/[a-zA-Z0-9_-]+)*/?$ ]] ||
		die "invalid internal channel"
	lk="$(field lk)"
	safe_path "$lk"
	verify_file "$lk" "$(field lk_sha256)"
	[[ -x $lk && $(field lk_revision) =~ ^[a-f0-9]{40}$ && ! $(field lk_revision) =~ ^0+$ ]] || die "untrusted SDK"
	approvals="$(field approvals)"
	transfer="$(field transfer)"
	origin="$(field origin)"
	[[ $approvals != "$transfer" && $approvals != "$origin" && $transfer != "$origin" &&
		$(field approvals_id) != "$(field transfer_id)" && $(field origin_id) != "$(field approvals_id)" &&
		$(field origin_id) != "$(field transfer_id)" ]] || die "overlapping storage identities"
	mount_check "$approvals" "$(field approvals_id)" ro
	if [[ $phase == prepare ]]; then
		mount_check "$transfer" "$(field transfer_id)" rw
		absent "$origin" || die "preparation runner must not have the origin"
	else
		mount_check "$transfer" "$(field transfer_id)" ro
		mono="$(field monosecret)"
		safe_path "$mono"
		verify_file "$mono" "$(field monosecret_sha256)"
		[[ -x $mono ]] || die "unavailable MonoSecret"
		mount_check "$origin" "$(field origin_id)" rw
		store="$origin/store"
		claims="$origin/claims"
		safe_files "$store"
		directory "$claims"
	fi
	# Require a dedicated internal native track. Never infer policy or a store
	# path from a URL or reuse the public mobile target.
	regular leptoskit.toml
	taplo get -f leptoskit.toml -o json | jq -e --arg target "$TARGET" --arg platform "$platform" \
		--arg server "$server" --arg channel "$logical_channel" --arg app "$sdk_app" '
		.app.name == $app and .native.package_id == "com.openbudget.app" and
		.codepush.enabled == false and .codepush.staging_dir == "codepush" and
		([.targets.ios.codepush.enabled,.targets.android.codepush.enabled] | all(. == false or . == null)) and
		(.targets[$target] | .platform == $platform and
		 (.codepush | .native_track.distribution == "internal" and
		  .enabled == true and .channel == $channel and .server == $server and
		  (.allow_http == false or .allow_http == null) and
		  (.staging_dir == null or .staging_dir == "codepush")))
	' >/dev/null || die "dedicated internal track not configured"
}

verify_approval() {
	hex "${INTERNAL_APPROVAL_SHA256:-}"
	directory "$approvals/$TARGET"
	source_dir="$approvals/$TARGET/$INTERNAL_APPROVAL_SHA256"
	directory "$source_dir"
	policy="$source_dir/approval.json"
	verify_file "$policy" "$INTERNAL_APPROVAL_SHA256"
	jq -es --arg platform "$platform" --arg target "$TARGET" --arg channel "$logical_channel" \
		--arg tree "$EXPECTED_TREE" --arg version "$EXPECTED_VERSION" --argjson build "$BUILD_NUMBER" \
		--arg lock "$(printf '%s' "$INTERNAL_LOCK" | hash)" '
		length == 1 and (.[0] | .policy == "internal-opt-in-only" and .channel == $channel and
		 .app_id == "com.openbudget.app" and .target == $target and .platform == $platform and
		 .tree == $tree and .version == $version and .build == $build and .lock_sha256 == $lock and
		 ([.revision,.expires_unix,.basis_points] | all(type == "number" and . == floor and . > 0)) and
		 .revision <= 9007199254740991 and .basis_points < 10000 and
		 .expires_unix > now and .expires_unix <= now + 604800)
	' "$policy" >/dev/null || die "stale, mismatched or unrestricted policy"
	revision="$(jq -r .revision "$policy")"
	expires="$(jq -r .expires_unix "$policy")"
	points="$(jq -r .basis_points "$policy")"
	request_pin="$(jq -er .request_sha256 "$policy")"
	data_pin="$(jq -er .data_sha256 "$policy")"
	verify_file "$source_dir/request.json" "$request_pin"
	verify_file "$source_dir/data.json" "$data_pin"
	request="$work/request.json"
	cp "$source_dir/request.json" "$request"
	cp "$source_dir/data.json" "$work/data.json"
	verify_file "$request" "$request_pin"
	verify_file "$work/data.json" "$data_pin"
	jq -es --arg target "$TARGET" --arg platform "$platform" --arg tree "tree:$EXPECTED_TREE" \
		--arg version "$EXPECTED_VERSION" --argjson build "$BUILD_NUMBER" '
		def prior($name):
			(.commit | type == "string" and test("\\A[a-f0-9]{40}\\z")) and
			(.version | type == "string" and test("\\A[0-9]+[.][0-9]+[.][0-9]+\\z")) and
			.evidence.path == ($name + "/receipt.json") and (.evidence | keys == ["path","sha256"]);
		length == 1 and (.[0] |
		 (keys - ["app_id","target","platform","distribution","intent","candidate","shipped","previous"] == []) and
		 .app_id == "com.openbudget.app" and .target == $target and .platform == $platform and
		 .distribution == "internal" and (.intent == "patch" or .intent == "minor") and
		 .candidate == {commit:$tree,version:$version,build:$build} and
		 (.shipped | prior("shipped") and (.build | type == "number" and . == floor and . > 0 and . < $build)) and
		 (.previous == null or (.previous | prior("previous"))))
	' "$request" >/dev/null || die "invalid internal request or missing prior evidence"
	local key commit base pin
	base="$(jq -r .shipped.commit "$request")"
	for key in shipped previous; do
		commit="$(jq -r --arg key "$key" '.[$key].commit // empty' "$request")"
		[[ -n $commit ]] || continue
		[[ $commit != "$EXPECTED_SHA" && $(git cat-file -t "$commit") == commit ]] || die "bad prior commit"
		git merge-base --is-ancestor "$commit" "$EXPECTED_SHA" || die "stale ancestry"
		git merge-base --is-ancestor "$base" "$commit" || die "guest predates native"
		pin="$(jq -er --arg key "$key" '.[$key].evidence.sha256' "$request")"
		archive "$source_dir/$key"
		cp -R "$source_dir/$key" "$work/$key"
		archive "$work/$key"
		verify_file "$work/$key/receipt.json" "$pin"
	done

	# The shipped native track determines the wire channel. The SDK verifies
	# the receipt archive and channel derivation against the native baseline.
	regular "$work/shipped/codepush.json"
	native_channel="$(jq -ers --arg app "$sdk_app" --arg server "$server" \
		--arg logical "$logical_channel" --slurpfile request "$request" '
		$request[0] as $r | select(length == 1) | .[0] |
		select(.enabled == true and .server == $server and .app == $app and
		 (.channel | type == "string" and test("\\Anative-v1-[a-f0-9]{64}\\z")) and
		 .track.package_id == $r.app_id and .track.native_version == $r.shipped.version and
		 .track.native_build == $r.shipped.build and .track.distribution == "internal" and
		 .track.logical_channel == $logical) | .channel
	' "$work/shipped/codepush.json")" || die "wrong shipped native track"
	codepush_pin="$(hash <"$work/shipped/codepush.json")"
}
