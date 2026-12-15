#!/usr/bin/env bash
# Prepare the Rust workspace and the pinned development shell.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

bash "$ROOT/.cursor/setup-toolchain.sh"

export PATH="/usr/local/bin:${HOME}/.nix-profile/bin:${PATH}"
if [ -f "${HOME}/.nix-profile/etc/profile.d/nix.sh" ]; then
	# shellcheck disable=SC1091
	. "${HOME}/.nix-profile/etc/profile.d/nix.sh"
fi

devenv shell -- cargo fetch --locked
