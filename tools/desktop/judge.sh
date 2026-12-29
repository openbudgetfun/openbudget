#!/usr/bin/env bash
# Compares what a check found with the faults that are already known.
#
# A check that got to the end leaves results.txt, one test a line:
#   <test> <tab> ok|fault <tab> <what it saw>
#
# usage: judge.sh <platform> <output folder>
set -euo pipefail

platform="$1"
results="$2/results.txt"
known="$(dirname "${BASH_SOURCE[0]}")/known-faults.txt"
status=0

say() { # <warning|error> <title> <message>
	printf '::%s title=%s::%s\n' "$1" "$2" "$3"
	printf -- '- **%s:** %s\n' "$2" "$3" >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
}
# Windows writes, and may check out, its own line endings.
lines() { if [[ -f $1 ]]; then tr -d '\r' <"$1"; fi; }

listed=" "
while IFS='|' read -r on test fault link; do
	[[ $on == "$platform "* ]] || continue
	test="${test// /}"
	fault="${fault# }" link="${link# }"
	listed+="$test "
	outcome="$(lines "$results" | awk -F'\t' -v test="$test" '$1 == test { print $2 }')"
	case "$outcome" in
	fault) say warning "Known fault, $test" "${fault% } Fix: $link" ;;
	ok)
		say error "Fixed, $test" "Fixed, remove it from the list: tools/desktop/known-faults.txt"
		status=1
		;;
	*)
		say error "Not tested, $test" "The list names this test, but the check did not report it once."
		status=1
		;;
	esac
done < <(lines "$known" | grep -v '^#')

while IFS=$'\t' read -r test outcome saw; do
	if [[ $outcome != ok && $listed != *" $test "* ]]; then
		say error "New fault, $test" "$saw"
		status=1
	fi
done < <(lines "$results")

exit "$status"
