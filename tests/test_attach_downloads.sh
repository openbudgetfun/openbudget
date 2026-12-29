#!/usr/bin/env bash
# Attach built files to a made-up release without network.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export FIXTURE="$tmp" MAC_SIGNED=false VERSION=1.0.0 EXPECTED_SHA=0123456789abcdef0123456789abcdef01234567
mkdir -p "$tmp/bin" "$tmp/dist"
export PATH="$tmp/bin:$PATH"
cat >"$tmp/bin/gh" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
case "$1 $2" in
"api repos/openbudgetfun/openbudget/commits/refs%2Ftags%2Fv1.0.0") cat "$FIXTURE/commit" ;;
"api repos/openbudgetfun/openbudget/releases/tags/v1.0.0") cat "$FIXTURE/release" ;;
"release upload") printf '%s\n' "${@:3}" >"$FIXTURE/uploaded" ;;
*) echo "Unexpected call $*" >&2; exit 2 ;;
esac
MOCK
chmod +x "$tmp/bin/gh"
reject() { # <what it says> <command...>
	rm -f "$tmp/uploaded"
	if "${@:2}" >"$tmp/error" 2>&1; then
		echo "Unexpected success for ${*:2}" >&2
		exit 1
	fi
	grep -Fq -- "$1" "$tmp/error" || {
		echo "Expected '$1' from ${*:2}, got:" >&2
		cat "$tmp/error" >&2
		exit 1
	}
	[[ ! -e $tmp/uploaded ]]
}
script="$root/scripts/attach-downloads.sh"
attach=(bash "$script" attach "$tmp/dist")
check=(bash "$script" check "$tmp/dist")

# The same names the builds make, with the script the builds use.
while read -r name extensions; do
	for extension in $extensions; do
		echo "$name.$extension" >"$tmp/dist/$name-v1.0.0.$extension"
	done
	bash "$root/scripts/checksums.sh" "$tmp/dist" "$name-v1.0.0" >/dev/null
done <<'NAMES'
openbudget-aarch64-apple-darwin tar.gz
openbudget-x86_64-apple-darwin tar.gz
openbudget-aarch64-unknown-linux-musl tar.gz
openbudget-x86_64-unknown-linux-musl tar.gz
openbudget-aarch64-pc-windows-msvc zip tar.gz
openbudget-x86_64-pc-windows-msvc zip tar.gz
openbudget-app-aarch64-apple-darwin tar.gz
openbudget-app-aarch64-unknown-linux-gnu tar.gz deb
openbudget-app-x86_64-unknown-linux-gnu tar.gz deb
openbudget-app-x86_64-pc-windows-msvc zip exe
NAMES
windows=openbudget-x86_64-pc-windows-msvc-v1.0.0
[[ $(cut -c65- "$tmp/dist/$windows.sha256") == " *$windows.tar.gz"$'\n'" *$windows.zip" ]]
(cd "$tmp/dist" && sha256sum --check --quiet --strict ./*.sha256 && sha512sum --check --quiet --strict ./*.sha512)
reject 'no file is called openbudget-other' bash "$root/scripts/checksums.sh" "$tmp/dist" openbudget-other

jq -n --arg sha "$EXPECTED_SHA" '{sha:$sha}' >"$tmp/commit"
echo '{"tag_name":"v1.0.0","draft":false,"prerelease":false,"assets":[]}' >"$tmp/empty"
cp "$tmp/empty" "$tmp/release"

"${check[@]}" >/dev/null
[[ ! -e $tmp/uploaded ]]
"${attach[@]}" >/dev/null
[[ $(grep -c '^openbudget-' "$tmp/uploaded") == 35 && $(head -1 "$tmp/uploaded") == v1.0.0 ]]
if grep -q clobber "$tmp/uploaded"; then exit 1; fi

# An interrupted upload continues with what is missing.
name=openbudget-app-x86_64-pc-windows-msvc-v1.0.0.exe
digest="$(sha256sum <"$tmp/dist/$name")"
jq --arg name "$name" --arg digest "sha256:${digest%% *}" \
	'.assets=[{name:$name,digest:$digest}]' "$tmp/empty" >"$tmp/release"
"${attach[@]}" >/dev/null
[[ $(grep -c '^openbudget-' "$tmp/uploaded") == 34 ]]
if grep -Fxq "$name" "$tmp/uploaded"; then exit 1; fi

# Nothing is written over, even when the other files are missing.
# shellcheck disable=SC2016 # These are jq variables.
for asset in '{name:$name,digest:"sha256:00"}' '{name:$name,digest:null}'; do
	jq --arg name "$name" ".assets=[$asset]" "$tmp/empty" >"$tmp/release"
	reject 'already on v1.0.0 with other contents' "${attach[@]}"
done
for mutation in '.draft=true' '.prerelease=true' '.tag_name="v2.0.0"'; do
	jq "$mutation" "$tmp/empty" >"$tmp/release"
	reject 'not a published stable release' "${attach[@]}"
done

# Everything there already is a success with no write.
rm -f "$tmp/uploaded"
for file in "$tmp/dist/"*; do
	digest="$(sha256sum <"$file")"
	jq -n --arg name "${file##*/}" --arg digest "sha256:${digest%% *}" '{name:$name,digest:$digest}'
done | jq -s '{tag_name:"v1.0.0",draft:false,prerelease:false,assets:.}' >"$tmp/release"
"${attach[@]}" >/dev/null
[[ ! -e $tmp/uploaded ]]
cp "$tmp/empty" "$tmp/release"

echo '{"sha":"moved"}' >"$tmp/commit"
reject 'no longer points at the built commit' "${attach[@]}"
jq -n --arg sha "$EXPECTED_SHA" '{sha:$sha}' >"$tmp/commit"
VERSION='1.0.0 --clobber' reject 'invalid release' "${attach[@]}"
EXPECTED_SHA=main reject 'invalid release' "${attach[@]}"
reject 'expected check or attach' bash "$script" upload "$tmp/dist"

# The wrong set of files, or a file that is not what its checksum says, stops
# both the pull request's check and the upload.
broken() { # <what it says>
	reject "$1" "${check[@]}"
	reject "$1" "${attach[@]}"
}
MAC_SIGNED=yes broken 'expected MAC_SIGNED to be true or false'
# A release that signs must have the disk image, and one that does not must not.
mac=openbudget-app-aarch64-apple-darwin-v1.0.0
MAC_SIGNED=true broken "< $mac.dmg"
echo image >"$tmp/dist/$mac.dmg"
bash "$root/scripts/checksums.sh" "$tmp/dist" "$mac" >/dev/null
broken "> $mac.dmg"
MAC_SIGNED=true "${attach[@]}" >/dev/null
[[ $(grep -c '^openbudget-' "$tmp/uploaded") == 36 ]]
rm "$tmp/dist/$mac.dmg"
bash "$root/scripts/checksums.sh" "$tmp/dist" "$mac" >/dev/null
touch "$tmp/dist/extra"
broken '> extra'
rm "$tmp/dist/extra"
for name in openbudget-app-aarch64-unknown-linux-gnu-v1.0.0.deb openbudget-aarch64-apple-darwin-v1.0.0.sha512; do
	mv "$tmp/dist/$name" "$tmp/kept"
	broken "< $name"
	mv "$tmp/kept" "$tmp/dist/$name"
done
for sums in "$windows.sha256" "$windows.sha512"; do
	cp "$tmp/dist/$sums" "$tmp/kept"
	head -1 "$tmp/kept" >"$tmp/dist/$sums"
	broken "$sums does not match"
	cp "$tmp/kept" "$tmp/dist/$sums"
done
echo changed >>"$tmp/dist/$windows.zip"
broken "$windows.sha256 does not match"
echo "Download attachment tests passed."
