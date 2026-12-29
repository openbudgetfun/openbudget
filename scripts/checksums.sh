#!/usr/bin/env bash
# Writes <name>.sha256 and <name>.sha512 for the files that share a name and
# differ in their extension, one line each: `<hash> *<file>`.
#
# usage: checksums.sh <folder> <name>
set -euo pipefail
export LC_ALL=C

cd "$1"
name="$2"
rm -f -- "$name.sha256" "$name.sha512"
files=("$name".*)
[[ -f ${files[0]} ]] || {
	echo "checksums: no file is called $name" >&2
	exit 1
}
for bits in 256 512; do
	# macOS has shasum, Git for Windows sha256sum, and Linux both.
	if command -v "sha${bits}sum" >/dev/null 2>&1; then
		hashes="$("sha${bits}sum" --binary "${files[@]}")"
	else
		hashes="$(shasum --algorithm "$bits" --binary "${files[@]}")"
	fi
	printf '%s\n' "$hashes" | tee "$name.sha$bits"
done
