#!/usr/bin/env bash
# Signs every program in the Mac app, inside out: the app's own signature
# seals the command's.
#
# With the identity `-` the signature is ad-hoc, as lk's is. With a certificate
# each program also gets the hardened runtime and a secure timestamp, which
# Apple's notary service asks of every program in the app. The app then needs
# macos.entitlements, because it runs its guest as machine code.
#
# usage: seal-macos.sh <App.app> <identity>
set -euo pipefail

app="$1" identity="$2"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# A program nobody signed here would only be noticed by Apple.
programs="$(cd "$app" && find . -type f -exec file {} + | sed -n 's/^\(.*\): *Mach-O.*/\1/p' |
	grep -v ' (for architecture' | LC_ALL=C sort)"
[[ $programs == $'./Contents/Helpers/openbudget\n./Contents/MacOS/App' ]] || {
	echo "seal-macos: unexpected programs in the app:" "$programs" >&2
	exit 1
}

if [[ $identity == - ]]; then
	seal() { codesign --force --sign - --timestamp=none "$@"; }
	entitlements=()
else
	seal() { codesign --force --sign "$identity" --timestamp --options runtime "$@"; }
	entitlements=(--entitlements "$here/macos.entitlements")
fi
seal --identifier com.openbudget.cli "$app/Contents/Helpers/openbudget"
# macOS's own bash calls an empty array unset.
seal ${entitlements[@]+"${entitlements[@]}"} "$app"
codesign --verify --strict --deep "$app"
