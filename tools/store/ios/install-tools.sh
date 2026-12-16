#!/usr/bin/env bash
# Installs the pinned, verified tooling for the OpenBudget iOS store workflow.
# No credentials are read or written here.
set -euo pipefail

LEPTOSKIT_VERSION=0.5.1
MONOSECRET_VERSION=0.5.4
ONEPASSWORD_VERSION=2.43.0
BINARYEN_MIN_VERSION=110

die() {
	printf '::error::%s\n' "$*" >&2
	exit 1
}
usage() {
	printf 'usage: %s [--with-monosecret]\n' "$0" >&2
	exit 2
}

install_monosecret=false
if [ "$#" -gt 1 ]; then
	usage
fi
if [ "$#" -eq 1 ]; then
	case "$1" in
	--with-monosecret) install_monosecret=true ;;
	*) usage ;;
	esac
fi

case "$(uname -m)" in
arm64 | aarch64)
	target=aarch64-apple-darwin
	op_platform=darwin_arm64
	op_sha256=daa3d58fd20852a40607c1f0f7b4e1cc982c266e0894568d7ac3fdc8e70b9a3e
	;;
x86_64 | amd64)
	target=x86_64-apple-darwin
	op_platform=darwin_amd64
	op_sha256=6ca833956fc1a7f87e957f94285557205f97e0cd741bc0bd8e3cc9e60f24ea7e
	;;
*) die "unsupported macOS architecture: $(uname -m)" ;;
esac

tools_dir="$(mktemp -d "${RUNNER_TEMP:-/tmp}/openbudget-ios-tools.XXXXXXXX")" ||
	die "could not create a temporary tools directory"
chmod 700 "$tools_dir"
archives="$tools_dir/archives"
extract="$tools_dir/extract"
bin_dir="$tools_dir/bin"
mkdir -p "$archives" "$extract" "$bin_dir"

sha256_file() {
	if command -v sha256sum >/dev/null 2>&1; then
		sha256sum "$1" | awk '{ print $1 }'
	else
		shasum -a 256 "$1" | awk '{ print $1 }'
	fi
}

download_verified() {
	local name="$1" url="$2" archive="$3" checksum_url="$4" expected actual
	local sidecar="$archives/$name.sha256"
	curl --fail --silent --show-error --location --retry 3 \
		--proto '=https' --tlsv1.2 \
		--output "$archive" "$url" ||
		die "could not download pinned $name release"
	curl --fail --silent --show-error --location --retry 3 \
		--proto '=https' --tlsv1.2 \
		--output "$sidecar" "$checksum_url" ||
		die "could not download SHA-256 checksum for pinned $name release"
	expected="$(awk 'NR == 1 { print $1 }' "$sidecar")"
	[[ "$expected" =~ ^[0-9a-f]{64}$ ]] ||
		die "invalid SHA-256 checksum file for pinned $name release"
	actual="$(sha256_file "$archive")" ||
		die "could not hash pinned $name release archive"
	[ "$actual" = "$expected" ] ||
		die "SHA-256 verification failed for pinned $name release"
}

download_pinned() {
	local name="$1" url="$2" archive="$3" expected="$4" actual
	curl --fail --silent --show-error --location --retry 3 \
		--proto '=https' --tlsv1.2 \
		--output "$archive" "$url" ||
		die "could not download pinned $name release"
	[[ "$expected" =~ ^[0-9a-f]{64}$ ]] ||
		die "invalid pinned SHA-256 checksum for $name release"
	actual="$(sha256_file "$archive")" ||
		die "could not hash pinned $name release archive"
	[ "$actual" = "$expected" ] ||
		die "SHA-256 verification failed for pinned $name release"
}

install_member() {
	local name="$1" archive="$2" member="$3" listing="$4" destination="$5"
	tar -tzf "$archive" >"$listing" 2>/dev/null ||
		die "could not inspect pinned $name release archive"
	grep -Fxq "$member" "$listing" ||
		die "pinned $name release archive does not contain $member"
	tar -xzf "$archive" -C "$extract" "$member" ||
		die "could not extract pinned $name release archive"
	install -m 0755 "$extract/$member" "$destination" ||
		die "could not install pinned $name release binary"
}

install_op() {
	local archive="$1" listing="$2" destination="$3" actual expected
	command -v unzip >/dev/null 2>&1 ||
		die "unzip is required to install pinned 1Password CLI"
	unzip -Z1 "$archive" >"$listing" 2>/dev/null ||
		die "could not inspect pinned 1Password CLI release archive"
	actual="$(LC_ALL=C sort "$listing")"
	expected="$(printf '%s\n%s\n' op op.sig)"
	[ "$actual" = "$expected" ] ||
		die "pinned 1Password CLI release archive has unexpected members"
	unzip -q -o "$archive" op -d "$extract" ||
		die "could not extract pinned 1Password CLI release archive"
	install -m 0755 "$extract/op" "$destination" ||
		die "could not install pinned 1Password CLI binary"
}

lk_base="https://github.com/leptoskit/leptoskit/releases/download/v${LEPTOSKIT_VERSION}/leptoskit-${target}-v${LEPTOSKIT_VERSION}"
download_verified "lk" "$lk_base.tar.gz" "$archives/lk.tar.gz" "$lk_base.sha256"
install_member "lk" "$archives/lk.tar.gz" "lk" "$archives/lk.list" "$bin_dir/lk"
lk_version="$("$bin_dir/lk" --version)" || die "could not read lk version"
[ "$lk_version" = "leptoskit $LEPTOSKIT_VERSION" ] ||
	die "unexpected lk version: $lk_version (expected leptoskit $LEPTOSKIT_VERSION)"

monosecret_version=""
op_version=""
if [ "$install_monosecret" = true ]; then
	monosecret_base="https://github.com/ifiokjr/monosecret/releases/download/v${MONOSECRET_VERSION}/monosecret-${target}-v${MONOSECRET_VERSION}"
	download_verified "monosecret" "$monosecret_base.tar.gz" "$archives/monosecret.tar.gz" "$monosecret_base.sha256"
	install_member "monosecret" "$archives/monosecret.tar.gz" "monosecret" "$archives/monosecret.list" "$bin_dir/monosecret"
	monosecret_version="$("$bin_dir/monosecret" --version)" || die "could not read monosecret version"
	[ "$monosecret_version" = "monosecret $MONOSECRET_VERSION" ] ||
		die "unexpected monosecret version: $monosecret_version (expected monosecret $MONOSECRET_VERSION)"
	op_url="https://cache.agilebits.com/dist/1P/op2/pkg/v${ONEPASSWORD_VERSION}/op_${op_platform}_v${ONEPASSWORD_VERSION}.zip"
	download_pinned "1Password CLI" "$op_url" "$archives/op.zip" "$op_sha256"
	install_op "$archives/op.zip" "$archives/op.list" "$bin_dir/op"
	op_version="$("$bin_dir/op" --version)" || die "could not read 1Password CLI version"
	[ "$op_version" = "$ONEPASSWORD_VERSION" ] ||
		die "unexpected 1Password CLI version: $op_version (expected $ONEPASSWORD_VERSION)"
fi

wasm_version=""
if command -v wasm-opt >/dev/null 2>&1; then
	wasm_version="$(wasm-opt --version)" || die "could not read wasm-opt version"
else
	if command -v brew >/dev/null 2>&1; then
		HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_CLEANUP=1 brew install binaryen ||
			die "could not install binaryen for the release guest optimization"
		wasm_version="$(wasm-opt --version)" || die "could not read wasm-opt version"
	else
		die "wasm-opt (binaryen $BINARYEN_MIN_VERSION or newer) is required"
	fi
fi
binaryen_release="$(printf '%s\n' "$wasm_version" | sed -nE 's/^wasm-opt version ([0-9]+).*/\1/p')"
case "$binaryen_release" in
"" | *[!0-9]*) die "wasm-opt --version did not name a binaryen release: $wasm_version" ;;
esac
if [ "$binaryen_release" -lt "$BINARYEN_MIN_VERSION" ]; then
	die "wasm-opt version $binaryen_release is older than required binaryen $BINARYEN_MIN_VERSION"
fi

if [ -n "${GITHUB_PATH:-}" ]; then
	printf '%s\n' "$bin_dir" >>"$GITHUB_PATH"
fi
if [ -n "$monosecret_version" ]; then
	printf 'Pinned iOS build tools verified: %s; %s; 1Password CLI %s; %s\n' \
		"$lk_version" "$monosecret_version" "$op_version" "$wasm_version"
else
	printf 'Pinned iOS build tools verified: %s; %s\n' "$lk_version" "$wasm_version"
fi
