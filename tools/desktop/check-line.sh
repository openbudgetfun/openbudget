#!/usr/bin/env bash
# Pastes the line the app shows under "Use OpenBudget in your terminal", twice
# as a person might, and starts the command from a new terminal by its name.
# It changes the setup of whoever runs it, so it is for a CI machine only.
#
# usage: check-line.sh <macos|linux|windows> <package folder> <version line>
set -euo pipefail

platform="$1"
package="$(cd "$2" && pwd)"
expected="$3"

[[ ${GITHUB_ACTIONS:-} == true ]] || {
	echo "check-line: this changes your own PATH setup; it runs only in CI" >&2
	exit 1
}

line() {
	cargo run --quiet --locked -p openbudget-terminal-setup --example line -- "$@"
}

case "$platform" in
macos)
	# Your own Applications folder, and a space in the name to be quoted.
	app="$HOME/Applications/Open Budget.app"
	mkdir -p "$HOME/Applications"
	ditto "$package/OpenBudget.app" "$app"
	pasted="$(line macos "$HOME" "$app/Contents/Helpers/openbudget")"
	echo "$pasted"
	zsh -c "$pasted"
	zsh -c "$pasted"
	reported="$(env -i HOME="$HOME" TERM=dumb zsh -lc 'openbudget --version')"
	;;
linux)
	# A home as Ubuntu makes one for a new account: its .profile adds
	# ~/.local/bin once the folder exists. The runner's own account has a
	# .bash_profile for nvm, which stops bash from reading .profile.
	home="$(mktemp -d)"
	cp /etc/skel/.profile /etc/skel/.bashrc "$home"
	pasted="$(line linux "$home" "$package/bin/openbudget")"
	echo "$pasted"
	env HOME="$home" sh -c "$pasted"
	env HOME="$home" sh -c "$pasted"
	reported="$(env -i HOME="$home" TERM=dumb bash -lc 'openbudget --version')"
	;;
windows)
	folder="$(cygpath -w "$package")"
	pasted="$(line windows "$USERPROFILE" "$folder\\openbudget.exe" | tr -d '\r')"
	echo "$pasted"
	export PASTED="$pasted" FOLDER="$folder"
	# Windows PowerShell, which every Windows has.
	reported="$(powershell.exe -NoProfile -ExecutionPolicy Bypass \
		-File "$(cygpath -w "$(dirname "${BASH_SOURCE[0]}")/check-line.ps1")" | tr -d '\r')"
	;;
*)
	echo "check-line: unknown platform $platform" >&2
	exit 1
	;;
esac

echo "A new terminal reports: $reported"
[[ $reported == "$expected" ]]
