#!/usr/bin/env bash
# Installs the pinned LeptosKit CLI on a GitHub runner that builds a desktop
# app. Runs on macOS, Linux and Windows (Git Bash). Reads no credentials.
set -euo pipefail

VERSION=0.5.2

die() {
	printf '::error::%s\n' "$*" >&2
	exit 1
}

binary=lk
case "$(uname -s)-$(uname -m)" in
Darwin-arm64)
	target=aarch64-apple-darwin
	sha256=02259117c27e9de06d7eaaf72ff3fac9eace44c9d1a51389baf0e30c9903534a
	;;
Linux-x86_64)
	target=x86_64-unknown-linux-musl
	sha256=2596a88f88cd434d5bed6408b0700a2a5ead84c65d40504611248bdc3a8e2cc1
	;;
Linux-aarch64)
	target=aarch64-unknown-linux-musl
	sha256=4e1366655d1a8d2322f3f930fd88c0884e5fc80e3b2bc5ab5c89751daef122bb
	;;
MINGW*-x86_64 | MSYS*-x86_64)
	target=x86_64-pc-windows-msvc
	sha256=8452ab8c83d19152516293dde6ba77cbd1226746a876dd60d18830108399a5aa
	binary=lk.exe
	;;
*) die "no pinned LeptosKit CLI for $(uname -s) $(uname -m)" ;;
esac

# Git Bash reads D:\a\_temp as escapes; every path below is a POSIX one.
temp="${RUNNER_TEMP:-/tmp}"
if command -v cygpath >/dev/null 2>&1; then
	temp="$(cygpath -u "$temp")"
fi
tools="$(mktemp -d "$temp/openbudget-lk.XXXXXXXX")"
archive="$tools/lk.tar.gz"
curl --fail --silent --show-error --location --retry 3 --proto '=https' --tlsv1.2 \
	--output "$archive" \
	"https://github.com/leptoskit/leptoskit/releases/download/v$VERSION/leptoskit-$target-v$VERSION.tar.gz"
if command -v sha256sum >/dev/null 2>&1; then
	actual="$(sha256sum "$archive")"
else
	actual="$(shasum -a 256 "$archive")"
fi
[[ ${actual%% *} == "$sha256" ]] || die "SHA-256 verification failed for lk $VERSION ($target)"
tar -xzf "$archive" -C "$tools"
rm -f -- "$archive"
found="$(find "$tools" -name "$binary" -type f | head -n 1)"
[[ -n $found ]] || die "the lk archive holds no $binary"
bin="$(dirname "$found")"
[[ $("$found" --version) == "leptoskit $VERSION" ]] || die "unexpected lk version"

if [[ -n ${GITHUB_PATH:-} ]]; then
	if command -v cygpath >/dev/null 2>&1; then
		bin="$(cygpath -w "$bin")"
	fi
	printf '%s\n' "$bin" >>"$GITHUB_PATH"
fi
printf 'Installed lk %s for %s.\n' "$VERSION" "$target"
