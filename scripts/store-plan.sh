#!/usr/bin/env bash
# Run only with the protected job's pinned lk, before exposing signing secrets.
set -euo pipefail

case "${LK_RELEASE_PLAN:-false}" in
false)
	echo "Using the existing store bootstrap (planner disabled)."
	exit 0
	;;
true) ;;
*)
	echo "LK_RELEASE_PLAN must be true or false" >&2; exit 1
	;;
esac

target="${1:?missing target}"
case "$target" in
ios) distribution=app-store ;;
macos) distribution=mac-app-store ;;
android) distribution=google-play ;;
*)
	echo "Unsupported store target" >&2; exit 1
	;;
esac
[[ $EXPECTED_SHA =~ ^[0-9a-f]{40}$ && $(git rev-parse HEAD) == "$EXPECTED_SHA" ]]
bash scripts/check-release-version.sh --expect-version "$EXPECTED_VERSION" --expect-build "$BUILD_NUMBER"
input="$(mktemp)"
trap 'rm -f "$input"' EXIT
jq -n --arg target "$target" --arg distribution "$distribution" --arg commit "$EXPECTED_SHA" \
	--arg version "$EXPECTED_VERSION" --argjson build "$BUILD_NUMBER" '
	{app_id:"com.openbudget.app", target:$target, platform:$target, distribution:$distribution,
	 intent:"bootstrap", candidate:{commit:$commit, version:$version, build:$build}, shipped:null}' >"$input"
lk release plan --input "$input" |
	jq -es --slurpfile request "$input" '
		length == 1 and (.[0] |
			.route == "store" and (.release_id | type == "string" and test("\\S"))
			and has("shipped")
			and ({app_id, target, platform, distribution, intent, shipped,
				candidate: (.candidate | {commit, version, build})} == $request[0]))
	' >/dev/null ||
	{
		echo "Planner did not authorize a store bootstrap" >&2; exit 1
	}
