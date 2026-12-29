#!/usr/bin/env bash
# Attach built files to a made-up release without network.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export FIXTURE="$tmp" VERSION=1.0.0 EXPECTED_SHA=0123456789abcdef0123456789abcdef01234567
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
reject() {
	rm -f "$tmp/uploaded"
	if "$@" >"$tmp/error" 2>&1; then
		echo "Unexpected success for $*" >&2
		exit 1
	fi
	[[ ! -e $tmp/uploaded ]]
}
attach=(bash "$root/scripts/attach-cli.sh" "$tmp/dist")

for file in aarch64-apple-darwin-v1.0.0.tar.gz x86_64-unknown-linux-musl-v1.0.0.tar.gz \
	aarch64-unknown-linux-musl-v1.0.0.tar.gz x86_64-pc-windows-msvc-v1.0.0.zip; do
	echo "$file" >"$tmp/dist/openbudget-$file"
	(cd "$tmp/dist" && sha256sum "openbudget-$file" >"openbudget-$file.sha256")
done
jq -n --arg sha "$EXPECTED_SHA" '{sha:$sha}' >"$tmp/commit"
echo '{"tag_name":"v1.0.0","draft":false,"prerelease":false,"assets":[]}' >"$tmp/empty"
cp "$tmp/empty" "$tmp/release"

"${attach[@]}" >/dev/null
[[ $(grep -c '^openbudget-' "$tmp/uploaded") == 8 && $(head -1 "$tmp/uploaded") == v1.0.0 ]]
if grep -q clobber "$tmp/uploaded"; then exit 1; fi

# An interrupted upload continues with what is missing.
name=openbudget-aarch64-apple-darwin-v1.0.0.tar.gz
digest="$(sha256sum <"$tmp/dist/$name")"
jq --arg name "$name" --arg digest "sha256:${digest%% *}" \
	'.assets=[{name:$name,digest:$digest}]' "$tmp/empty" >"$tmp/release"
"${attach[@]}" >/dev/null
[[ $(grep -c '^openbudget-' "$tmp/uploaded") == 7 ]]
if grep -Fxq "$name" "$tmp/uploaded"; then exit 1; fi

# Nothing is written over, even when the other files are missing.
# shellcheck disable=SC2016 # These are jq variables.
for asset in '{name:$name,digest:"sha256:00"}' '{name:$name,digest:null}'; do
	jq --arg name "$name" ".assets=[$asset]" "$tmp/empty" >"$tmp/release"
	reject "${attach[@]}"
	grep -Fq 'already on v1.0.0 with other contents' "$tmp/error"
done
for mutation in '.draft=true' '.prerelease=true' '.tag_name="v2.0.0"'; do
	jq "$mutation" "$tmp/empty" >"$tmp/release"
	reject "${attach[@]}"
done

# Everything there already is a success with no write.
for file in "$tmp/dist/"*; do
	digest="$(sha256sum <"$file")"
	jq -n --arg name "${file##*/}" --arg digest "sha256:${digest%% *}" '{name:$name,digest:$digest}'
done | jq -s '{tag_name:"v1.0.0",draft:false,prerelease:false,assets:.}' >"$tmp/release"
"${attach[@]}" >/dev/null
[[ ! -e $tmp/uploaded ]]
cp "$tmp/empty" "$tmp/release"

echo '{"sha":"moved"}' >"$tmp/commit"
reject "${attach[@]}"
jq -n --arg sha "$EXPECTED_SHA" '{sha:$sha}' >"$tmp/commit"
VERSION='1.0.0 --clobber' reject "${attach[@]}"
touch "$tmp/dist/extra"
reject "${attach[@]}"
rm "$tmp/dist/extra"
echo changed >>"$tmp/dist/$name"
reject "${attach[@]}"
rm "$tmp/dist/$name"
reject "${attach[@]}"
echo "Command-line attachment tests passed."
