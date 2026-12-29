#!/usr/bin/env bash
# Starts the built Linux app on a virtual display with its own session bus and
# an unlocked, empty keyring, then drives it to the sign-in screen.
#
# usage: check-linux.sh <app> <output folder>
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ ${1:-} != --inside ]]; then
	app="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
	mkdir -p "$2"
	out="$(cd "$2" && pwd)"
	exec xvfb-run --auto-servernum --server-args='-screen 0 1440x900x24' \
		dbus-run-session -- bash "$0" --inside "$app" "$out"
fi

app="$2"
out="$3"
# The runner has no GPU; Cairo draws the same widgets without one.
export GSK_RENDERER=cairo GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1
export XDG_DATA_HOME="$out/profile/data" XDG_CONFIG_HOME="$out/profile/config"
export XDG_CACHE_HOME="$out/profile/cache"
mkdir -p "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
printf 'desktop-check' | gnome-keyring-daemon --unlock --components=secrets >/dev/null
# The window manager runs before the app, as on any desktop. One that is still
# starting while a GTK window opens can lose that window for good. Openbox runs
# its start-up command once it manages windows.
MANAGING="$(mktemp -d)/managing"
export MANAGING
mkfifo "$MANAGING"
exec 3<>"$MANAGING"
openbox --startup "sh -c 'echo >\"\$MANAGING\"'" >"$out/openbox.log" 2>&1 3>&- &
read -r -t 30 -u 3 || {
	echo "FAIL: the window manager did not start"
	exit 1
}
exec 3>&-
exec python3 "$here/check_linux.py" "$app" "$out"
