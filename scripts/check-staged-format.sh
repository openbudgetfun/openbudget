#!/usr/bin/env bash
# Check only staged, non-deleted files with dprint. Used by the pre-commit hook.
set -euo pipefail

dprint="${1:-dprint}"
cd "$(git rev-parse --show-toplevel)"

staged=()
while IFS= read -r -d '' path; do
	staged+=("$path")
done < <(git diff --cached --name-only --diff-filter=ACMR -z)

if [ "${#staged[@]}" -eq 0 ]; then
	echo "format:check: no staged files to check."
	exit 0
fi

exec "$dprint" check --allow-no-files -- "${staged[@]}"
