#!/usr/bin/env bash
# Starts the built macOS app and drives it to the sign-in screen through
# System Events, keeping a screenshot of each screen. GitHub's macOS runners
# let osascript use accessibility and screencapture record the screen.
#
# usage: check-macos.sh <App.app> <output folder>
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
app="$(cd "$1" && pwd)"
mkdir -p "$2"
out="$(cd "$2" && pwd)"

"$app/Contents/MacOS/App" >"$out/app.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
osascript -l JavaScript "$here/check-macos.js" "$pid" "$out"
kill -0 "$pid" || {
	echo "FAIL: the app exited"
	exit 1
}
echo PASS
