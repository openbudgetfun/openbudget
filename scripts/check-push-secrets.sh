#!/usr/bin/env bash
# Scan only the commits being pushed with gitleaks. Used by the pre-push hook.
set -euo pipefail

gitleaks="${1:-gitleaks}"
zero_oid="0000000000000000000000000000000000000000"

cd "$(git rev-parse --show-toplevel)"

is_zero_oid() {
	[[ "$1" =~ ^0+$ ]]
}

resolve_commit() {
	local oid="$1"
	if [ -z "$oid" ] || is_zero_oid "$oid"; then
		return 1
	fi
	git rev-parse --verify --quiet "${oid}^{commit}" 2>/dev/null
}

scan_range() {
	local from="$1"
	local to="$2"
	local to_commit
	if ! to_commit="$(resolve_commit "$to")"; then
		echo "secrets:push: cannot resolve $to to a commit; refusing to skip secret scan." >&2
		return 1
	fi

	local -a rev_args
	local mode="range"
	if [ -z "$from" ] || is_zero_oid "$from"; then
		rev_args=("$to_commit" --not --remotes)
		mode="new-ref"
	else
		local from_commit
		if from_commit="$(resolve_commit "$from")"; then
			if [ "$from_commit" = "$to_commit" ]; then
				echo "secrets:push: no new commits to scan for $to_commit."
				return 0
			fi
			rev_args=("${from_commit}..${to_commit}")
		else
			# The remote commit is not in our object database (for example,
			# pushing to a branch we never fetched). Scan everything not on a
			# local remote-tracking ref, falling back to the full history at
			# the pushed tip rather than silently covering nothing.
			rev_args=("$to_commit" --not --remotes)
			mode="unknown-remote"
		fi
	fi

	local count
	count="$(git rev-list --count "${rev_args[@]}")"
	if [ "$count" = "0" ]; then
		if [ "$mode" = "unknown-remote" ]; then
			echo "secrets:push: remote history is unknown locally; scanning full history at $to_commit." >&2
			rev_args=("$to_commit")
			count="$(git rev-list --count "${rev_args[@]}")"
		else
			echo "secrets:push: no outgoing commits to scan for $to_commit."
			return 0
		fi
	fi

	local log_opts="${rev_args[*]}"
	echo "secrets:push: scanning $count outgoing commit(s) with gitleaks."
	"$gitleaks" detect --source . --log-opts="$log_opts" --verbose --redact --config .gitleaks.toml
}

status=0

if [ -n "${PRE_COMMIT_FROM_REF:-}" ] || [ -n "${PRE_COMMIT_TO_REF:-}" ]; then
	scan_range "${PRE_COMMIT_FROM_REF:-$zero_oid}" "${PRE_COMMIT_TO_REF:-$zero_oid}" || status=$?
	exit "$status"
fi

if [ -t 0 ]; then
	echo "secrets:push: no pre-push refs were provided; refusing to skip secret scan." >&2
	exit 1
fi

saw_ref=0
while read -r local_ref local_sha remote_ref remote_sha; do
	[ -n "${local_ref:-}" ] || continue
	saw_ref=1
	if [ -z "${local_sha:-}" ] || [ -z "${remote_ref:-}" ] || [ -z "${remote_sha:-}" ]; then
		echo "secrets:push: malformed pre-push input: $local_ref ${local_sha:-} ${remote_ref:-} ${remote_sha:-}" >&2
		status=1
		continue
	fi
	if is_zero_oid "$local_sha"; then
		echo "secrets:push: skipping deleted ref $local_ref."
		continue
	fi
	if ! scan_range "$remote_sha" "$local_sha"; then
		status=1
	fi
done

if [ "$saw_ref" -eq 0 ]; then
	echo "secrets:push: no refs received from pre-push; refusing to skip secret scan." >&2
	exit 1
fi

exit "$status"
