#!/usr/bin/env bash
set -euo pipefail

install_monosecret=false
if [ "$#" -gt 1 ]; then
	echo "::error::usage: $0 [--with-monosecret]" >&2
	exit 2
fi
if [ "$#" -eq 1 ]; then
	case "$1" in
	--with-monosecret) install_monosecret=true ;;
	*)
		echo "::error::unsupported argument: $1" >&2
		exit 2
		;;
	esac
fi

tools_dir="$(mktemp -d "${RUNNER_TEMP:-/tmp}/openbudget-production-tools.XXXXXXXX")"
chmod 700 "$tools_dir"
archive_dir="$tools_dir/archives"
extract_dir="$tools_dir/extract"
bin_dir="$tools_dir/bin"
mkdir -p "$archive_dir" "$extract_dir" "$bin_dir"

lk_archive="$archive_dir/lk.tar.gz"
curl --fail --silent --show-error --location --retry 3 \
	--proto '=https' --tlsv1.2 \
	--output "$lk_archive" \
	"https://github.com/leptoskit/leptoskit/releases/download/v0.5.1/leptoskit-x86_64-unknown-linux-musl-v0.5.1.tar.gz"
if ! printf '%s  %s\n' \
	"436c4c0e5c511fc51cf9bb742703c5672de77754ed1ab204b417b64f3664d36f" \
	"$lk_archive" | sha256sum --check --status; then
	echo "::error::SHA-256 verification failed for lk archive" >&2
	exit 1
fi
tar -xzf "$lk_archive" -C "$extract_dir" lk
install -m 0755 "$extract_dir/lk" "$bin_dir/lk"
lk_version="$("$bin_dir/lk" --version)"
test "$lk_version" = "leptoskit 0.5.1"

if [ "$install_monosecret" = true ]; then
	monosecret_archive="$archive_dir/monosecret.tar.gz"
	curl --fail --silent --show-error --location --retry 3 \
		--proto '=https' --tlsv1.2 \
		--output "$monosecret_archive" \
		"https://github.com/ifiokjr/monosecret/releases/download/v0.5.4/monosecret-x86_64-unknown-linux-gnu-v0.5.4.tar.gz"
	if ! printf '%s  %s\n' \
		"f7e74c520b04e198f7dd93334beefe8f3e061e346831b0e344469bd58bb7f1e7" \
		"$monosecret_archive" | sha256sum --check --status; then
		echo "::error::SHA-256 verification failed for monosecret archive" >&2
		exit 1
	fi
	tar -xzf "$monosecret_archive" -C "$extract_dir" monosecret
	install -m 0755 "$extract_dir/monosecret" "$bin_dir/monosecret"
	monosecret_version="$("$bin_dir/monosecret" --version)"
	test "$monosecret_version" = "monosecret 0.5.4"
fi

if [ -n "${GITHUB_PATH:-}" ]; then
	printf '%s\n' "$bin_dir" >>"$GITHUB_PATH"
fi
if [ "$install_monosecret" = true ]; then
	printf 'Pinned tools verified: %s; %s\n' "$lk_version" "$monosecret_version"
else
	printf 'Pinned tools verified: %s\n' "$lk_version"
fi
