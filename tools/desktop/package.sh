#!/usr/bin/env bash
# Puts the `openbudget` command inside a built desktop app and lays both out
# as they are downloaded:
#
#   macOS    the app, with the command in OpenBudget.app/Contents/Helpers/openbudget
#   Linux    bin/openbudget and bin/openbudget-app, which starts the app in
#            lib/openbudget
#   Windows  OpenBudgetApp.exe with openbudget.exe beside it
#
# The app is never called openbudget: that is the command, and on Windows and
# macOS a name differs by more than its capitals. This runs after `lk build`,
# so the Mac App Store build, which may hold one program only, never has it.
#
# usage: package.sh <macos|linux|windows> <built app> <command> <output folder>
set -euo pipefail

platform="$1" built="$2" command="$3" out="$4"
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
