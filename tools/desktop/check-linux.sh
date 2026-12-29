#!/usr/bin/env bash
# Starts the built Linux app on a virtual display with its own session bus and
# an unlocked, empty keyring, then drives it to the sign-in screen.
#
# usage: check-linux.sh <app folder> <output folder>
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ ${1:-} != --inside ]]; then
	app="$(cd "$1" && pwd)"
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
openbox >"$out/openbox.log" 2>&1 &
status=0
python3 "$here/check_linux.py" "$app/openbudget_kit" "$out" || status=$?
# Temporary: finds out which part of a field takes a click.
python3 "$here/probe_linux_fields.py" "$app/openbudget_kit" "$out"
exit "$status"
