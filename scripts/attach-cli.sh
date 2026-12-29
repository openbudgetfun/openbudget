#!/usr/bin/env bash
# Add the built `openbudget` files to their published release. A file already
# there is kept when it is identical and stops the run when it is not.
set -euo pipefail

die() {
	printf 'attach cli: %s\n' "$*" >&2
	exit 1
}

dir="${1:?expected the directory of built files}"
repo=openbudgetfun/openbudget
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && $EXPECTED_SHA =~ ^[0-9a-f]{40}$ ]] || die "invalid release"
tag="v$VERSION"

names=()
for target in aarch64-apple-darwin x86_64-unknown-linux-musl aarch64-unknown-linux-musl; do
	names+=("openbudget-$target-$tag.tar.gz")
done
names+=("openbudget-x86_64-pc-windows-msvc-$tag.zip")

cd "$dir"
expected="$(printf '%s\n' "${names[@]}" "${names[@]/%/.sha256}" | LC_ALL=C sort)"
[[ $(find . -mindepth 1 | sed 's|^\./||' | LC_ALL=C sort) == "$expected" ]] || die "unexpected set of files"
for name in "${names[@]}"; do
	[[ $(cat "$name.sha256") == "$(sha256sum "$name")" ]] || die "$name does not match its checksum"
done

[[ $(gh api "repos/$repo/commits/refs%2Ftags%2F$tag" | jq -r .sha) == "$EXPECTED_SHA" ]] ||
	die "$tag no longer points at the built commit"
release="$(gh api "repos/$repo/releases/tags/$tag")"
jq -e --arg tag "$tag" '.tag_name == $tag and .draft == false and .prerelease == false' \
	<<<"$release" >/dev/null || die "$tag is not a published stable release"

missing=()
while read -r name; do
	there="$(jq -r --arg name "$name" '.assets[] | select(.name == $name) | .digest // "unknown"' <<<"$release")"
	digest="$(sha256sum "$name")"
	if [[ -z $there ]]; then
		missing+=("$name")
	elif [[ $there != "sha256:${digest%% *}" ]]; then
		die "$name is already on $tag with other contents. Rerun the failed jobs of the run that built it."
	fi
done <<<"$expected"
if ((${#missing[@]} == 0)); then
	echo "Every file is already on $tag."
	exit 0
fi
gh release upload "$tag" "${missing[@]}" --repo "$repo"
printf 'Added to %s: %s\n' "$tag" "${missing[*]}"
