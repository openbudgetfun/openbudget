#!/usr/bin/env bash
# Installs each downloaded file the way a person would, on a computer that did
# not build it, starts the app, runs the command and removes both again. It
# changes the computer it runs on, so it is for a CI machine only.
#
# usage: check-install.sh <macos|linux|windows> <folder of files> <name> <output folder>
#   <name> is openbudget-app-<target>-v<version>
set -euo pipefail

platform="$1" name="$3"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
version="${name##*-v}"
[[ ${GITHUB_ACTIONS:-} == true ]] || {
	echo "check-install: this installs and removes OpenBudget; it runs only in CI" >&2
	exit 1
}
mkdir -p "$4"
out="$(cd "$4" && pwd)"
cd "$2"

is() { # <what> <value> <expected value>
	echo "$1: $2"
	[[ $2 == "$3" ]] || {
		echo "::error::$1 is $2, not $3"
		exit 1
	}
}

if command -v sha512sum >/dev/null 2>&1; then
	sha256sum --check --strict "$name.sha256"
	sha512sum --check --strict "$name.sha512"
else
	shasum --algorithm 256 --check --strict "$name.sha256"
	shasum --algorithm 512 --check --strict "$name.sha512"
fi

case "$platform" in
macos)
	mkdir -p "$HOME/Applications"
	# The signed app is checked on the Mac that has just checked this one.
	rm -rf "$HOME/Applications/OpenBudget.app"
	tar -xzf "$name.tar.gz" -C "$HOME/Applications"
	app="$HOME/Applications/OpenBudget.app"
	codesign --verify --strict --deep --verbose=2 "$app"
	is "The app's version" "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" "$version"
	is "The command" "$("$app/Contents/Helpers/openbudget" --version)" "openbudget $version"
	if [[ ${GATEKEEPER:-} == true ]]; then
		# What a browser marks a download with, so macOS judges both copies.
		xattr -w com.apple.quarantine "0081;$(printf '%x' "$(date +%s)");Safari;" "$name.dmg"
		spctl --assess --type open --context context:primary-signature --verbose=2 "$name.dmg"
		spctl --assess --type execute --verbose=2 "$app"
		xcrun stapler validate "$app"
		# The command on its own has no ticket to show, so this asks Apple.
		alone="$(mktemp -d)"
		tar -xzf "openbudget-aarch64-apple-darwin-v$version.tar.gz" -C "$alone"
		codesign --verify --strict --check-notarization -R=notarized "$alone/openbudget"
		is "The command on its own" "$("$alone/openbudget" --version)" "openbudget $version"
	fi
	if [[ -f $name.dmg ]]; then
		disk="$(mktemp -d)"
		hdiutil attach -quiet -nobrowse -readonly -mountpoint "$disk" "$name.dmg"
		diff --recursive "$disk/OpenBudget.app/Contents/MacOS" "$app/Contents/MacOS"
		is "The disk image's link" "$(readlink "$disk/Applications")" /Applications
		is "The disk image's command" \
			"$("$disk/OpenBudget.app/Contents/Helpers/openbudget" --version)" "openbudget $version"
		codesign --verify --strict --deep "$disk/OpenBudget.app"
		hdiutil detach -quiet "$disk"
	fi
	bash "$here/check-macos.sh" "$app" "$out"
	;;
linux)
	unpacked="$(mktemp -d)"
	tar -xzf "$name.tar.gz" -C "$unpacked"
	is "The unpacked command" "$("$unpacked/bin/openbudget" --version)" "openbudget $version"

	# First, so nothing but the package brings in what the app needs.
	sudo apt-get update
	sudo apt-get install --yes "./$name.deb"
	sudo apt-get install --yes --no-install-recommends \
		xvfb openbox xdotool imagemagick dbus-daemon gnome-keyring \
		at-spi2-core gir1.2-atspi-2.0 python3-gi desktop-file-utils
	# shellcheck disable=SC2016 # This is dpkg's own variable.
	is "The app's version" "$(dpkg-query --show --showformat='${Version}' openbudget)" "$version"
	is "The command" "$(openbudget --version)" "openbudget $version"
	desktop-file-validate /usr/share/applications/com.openbudget.app.desktop
	[[ -f /usr/share/icons/hicolor/128x128/apps/com.openbudget.app.png ]]
	diff --recursive "$unpacked/lib/openbudget" /usr/lib/openbudget
	bash "$here/check-linux.sh" /usr/bin/openbudget-app "$out"
	bash "$here/check-linux.sh" "$unpacked/bin/openbudget-app" "$out/unpacked"

	installed="$(dpkg --listfiles openbudget | grep -i openbudget)"
	sudo apt-get remove --yes openbudget
	while read -r path; do
		[[ ! -e $path && ! -L $path ]] || {
			echo "::error::$path is still there after removal"
			exit 1
		}
	done <<<"$installed"
	echo "Nothing is left of $(wc -l <<<"$installed") installed paths."
	;;
windows)
	pwsh -NoProfile -File "$(cygpath -w "$here/check-install.ps1")" \
		-Files "$(cygpath -w "$PWD")" -Name "$name" -Out "$(cygpath -w "$out")"
	;;
*)
	echo "check-install: unknown platform $platform" >&2
	exit 1
	;;
esac
