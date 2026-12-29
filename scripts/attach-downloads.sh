#!/usr/bin/env bash
# Add the built files to their published release. A file already there is kept
# when it is identical and stops the run when it is not.
#
# usage: attach-downloads.sh <check|attach> <directory of built files>
#
# `check` stops once the files are known to be the exact set, each with the
# right checksums. It touches no release.
#
# MAC_SIGNED says whether the Mac files were signed and notarized. Only then is
# there a disk image, which macOS refuses to open from a browser otherwise.
set -euo pipefail
export LC_ALL=C

die() {
	printf 'attach downloads: %s\n' "$*" >&2
	exit 1
}

mode="${1:?expected check or attach}"
dir="${2:?expected the directory of built files}"
repo=openbudgetfun/openbudget
[[ $mode == check || $mode == attach ]] || die "expected check or attach"
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "invalid release"
tag="v$VERSION"
case "$MAC_SIGNED" in
true) mac="dmg tar.gz" ;;
false) mac="tar.gz" ;;
*) die "expected MAC_SIGNED to be true or false" ;;
esac

# Each download and its archives, in sorted order. The archives of one
# download share its two checksum files.
downloads=(
	"openbudget-aarch64-apple-darwin tar.gz"
	"openbudget-x86_64-apple-darwin tar.gz"
	"openbudget-aarch64-unknown-linux-musl tar.gz"
	"openbudget-x86_64-unknown-linux-musl tar.gz"
	"openbudget-aarch64-pc-windows-msvc tar.gz zip"
	"openbudget-x86_64-pc-windows-msvc tar.gz zip"
	"openbudget-app-aarch64-apple-darwin $mac"
	"openbudget-app-aarch64-unknown-linux-gnu deb tar.gz"
	"openbudget-app-x86_64-unknown-linux-gnu deb tar.gz"
	"openbudget-app-x86_64-pc-windows-msvc exe zip"
)

cd "$dir"
expected="$(for download in "${downloads[@]}"; do
	read -r name extensions <<<"$download"
	for extension in $extensions sha256 sha512; do
		echo "$name-$tag.$extension"
	done
done | sort)"
found="$(find . -mindepth 1 | sed 's|^\./||' | sort)"
[[ $found == "$expected" ]] || {
	diff <(echo "$expected") <(echo "$found") >&2 || true
	die "unexpected set of files (< missing, > extra)"
}
for download in "${downloads[@]}"; do
	read -r name extensions <<<"$download"
	read -ra files <<<"$extensions"
	files=("${files[@]/#/$name-$tag.}")
	for bits in 256 512; do
		[[ $(cat "$name-$tag.sha$bits") == "$("sha${bits}sum" --binary "${files[@]}")" ]] ||
			die "$name-$tag.sha$bits does not match its files"
	done
done
if [[ $mode == check ]]; then
	echo "Every file is here and matches its checksums."
	exit 0
fi

[[ $EXPECTED_SHA =~ ^[0-9a-f]{40}$ ]] || die "invalid release"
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
