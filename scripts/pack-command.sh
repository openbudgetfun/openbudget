#!/usr/bin/env bash
# Packs a built `openbudget` command into the files people download, after
# checking that it runs, is the right version and needs nothing installed.
# It runs the command, so use it on the kind of computer the command is for.
#
# usage: pack-command.sh <program> <target> <version> <output folder>
set -euo pipefail

program="$1" target="$2" version="$3" out="$4"
name="openbudget-$target-v$version"

reports() { # <program>
	local reported
	reported="$("$1" --version | tr -d '\r')"
	echo "$1: $reported"
	[[ $reported == "openbudget $version" ]] || {
		echo "::error::$1 is '$reported', not 'openbudget $version'." >&2
		exit 1
	}
}

reports "$program"
"$program" completions bash >/dev/null
case "$target" in
*-linux-*) linked="$(readelf -d "$program")" pattern="NEEDED" allowed='^$' ;;
*-apple-*) linked="$(otool -L "$program" | tail -n +2)" pattern=. allowed='^[[:space:]]+(/usr/lib/|/System/)' ;;
*-windows-*) linked="$(tr -c '[:print:]' '\n' <"$program")" pattern='[Vv][Cc][Rr][Uu][Nn][Tt][Ii][Mm][Ee]140' allowed='^$' ;;
*)
	echo "::error::Unknown target $target." >&2
	exit 1
	;;
esac
needs="$(grep -E "$pattern" <<<"$linked" | grep -Ev "$allowed" || true)"
[[ -z $needs ]] || {
	echo "::error::$program needs more than the system has: $needs" >&2
	exit 1
}

mkdir -p "$out"
folder="$(dirname "$program")" file="$(basename "$program")"
# Keeps macOS metadata files out of the archive.
COPYFILE_DISABLE=1 tar -czf "$out/$name.tar.gz" -C "$folder" "$file"
if [[ $target == *-windows-* ]]; then
	7z a -bso0 "$out/$name.zip" "./$program"
fi
bash "$(dirname "${BASH_SOURCE[0]}")/checksums.sh" "$out" "$name"

unpacked="$(mktemp -d)"
trap 'rm -rf -- "$unpacked"' EXIT
mkdir "$unpacked/tar" "$unpacked/zip"
tar -xzf "$out/$name.tar.gz" -C "$unpacked/tar"
reports "$unpacked/tar/openbudget"
if [[ -f $out/$name.zip ]]; then
	7z x -bso0 "-o$unpacked/zip" "$out/$name.zip"
	reports "$unpacked/zip/openbudget"
fi
ls -l "$out"
