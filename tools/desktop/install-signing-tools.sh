#!/usr/bin/env bash
# Installs the pinned Monosecret and 1Password CLIs on the Mac that signs the
# downloads. Reads no credentials.
set -euo pipefail

MONOSECRET_VERSION=0.5.4
OP_VERSION=2.43.0

[[ $(uname -sm) == "Darwin arm64" ]] || {
	echo "::error::the signing tools are pinned for an Apple silicon Mac" >&2
	exit 1
}
tools="$(mktemp -d "${RUNNER_TEMP:-/tmp}/openbudget-signing-tools.XXXXXXXX")"
fetch() { # <address> <file> <sha256>
	curl --fail --silent --show-error --location --retry 3 --proto '=https' --tlsv1.2 \
		--output "$tools/$2" "$1"
	echo "$3  $tools/$2" | shasum --algorithm 256 --check --strict
}
fetch "https://github.com/ifiokjr/monosecret/releases/download/v$MONOSECRET_VERSION/monosecret-aarch64-apple-darwin-v$MONOSECRET_VERSION.tar.gz" \
	monosecret.tar.gz 1309b6ac8703ee510671c7e31321ea0a5ebbe71b3c578728078abb68fa7db18b
fetch "https://cache.agilebits.com/dist/1P/op2/pkg/v$OP_VERSION/op_darwin_arm64_v$OP_VERSION.zip" \
	op.zip daa3d58fd20852a40607c1f0f7b4e1cc982c266e0894568d7ac3fdc8e70b9a3e
mkdir "$tools/bin"
tar -xzf "$tools/monosecret.tar.gz" -C "$tools/bin" monosecret
unzip -q "$tools/op.zip" op -d "$tools/bin"
[[ $("$tools/bin/monosecret" --version) == "monosecret $MONOSECRET_VERSION" ]]
[[ $("$tools/bin/op" --version) == "$OP_VERSION" ]]
echo "$tools/bin" >>"$GITHUB_PATH"
