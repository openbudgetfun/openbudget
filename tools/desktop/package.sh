#!/usr/bin/env bash
# Puts the `openbudget` command inside a built desktop app and lays both out
# as they are downloaded:
#
#   macOS    the app, with the command in OpenBudget.app/Contents/Helpers/openbudget
#   Linux    bin/openbudget and bin/openbudget-app, which starts the app in
#            lib/openbudget, with the menu entry and icons in share
#   Windows  OpenBudgetApp.exe with openbudget.exe beside it
#
# The app is never called openbudget: that is the command, and on Windows and
# macOS a name differs by more than its capitals. This runs after `lk build`,
# so the Mac App Store build, which may hold one program only, never has it.
#
# usage: package.sh <macos|linux|windows> <built app> <command> <output folder>
set -euo pipefail

platform="$1" built="$2" command="$3" out="$4"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
[[ -d $built && -f $command ]] || {
	echo "package: needs a built app and the openbudget command" >&2
	exit 1
}
[[ ! -e $out ]] || {
	echo "package: $out is already there" >&2
	exit 1
}
mkdir -p "$out"

case "$platform" in
macos)
	app="$out/OpenBudget.app"
	ditto "$built" "$app"
	# The host's own Info.plist never changes; the release's version is set here.
	metadata="$(bash "$root/scripts/check-release-version.sh" --root "$root" --format values)"
	read -r version build <<<"$metadata"
	plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
	plutil -replace CFBundleVersion -string "$build" "$app/Contents/Info.plist"
	mkdir "$app/Contents/Helpers"
	install -m 755 "$command" "$app/Contents/Helpers/openbudget"
	# Inside out: the app's signature seals the command's. Ad-hoc, as lk does.
	codesign --force --sign - --timestamp=none --identifier com.openbudget.cli \
		"$app/Contents/Helpers/openbudget"
	codesign --force --sign - --timestamp=none "$app"
	codesign --verify --strict --deep "$app"
	;;
linux)
	mkdir -p "$out/bin" "$out/lib"
	cp -R "$built" "$out/lib/openbudget"
	mv "$out/lib/openbudget/openbudget_kit" "$out/lib/openbudget/openbudget-app"
	ln -s ../lib/openbudget/openbudget-app "$out/bin/openbudget-app"
	install -m 755 "$command" "$out/bin/openbudget"
	mkdir -p "$out/share/applications"
	install -m 644 "$root/linux/com.openbudget.app.desktop" "$out/share/applications"
	mv "$out/lib/openbudget/icons" "$out/share/icons"
	for icon in "$out"/share/icons/hicolor/*/apps/app.png; do
		mv "$icon" "${icon%app.png}com.openbudget.app.png"
	done
	;;
windows)
	cp -R "$built/." "$out"
	mv "$out/openbudget_kit.exe" "$out/OpenBudgetApp.exe"
	cp "$command" "$out/openbudget.exe"
	;;
*)
	echo "package: unknown platform $platform" >&2
	exit 1
	;;
esac
