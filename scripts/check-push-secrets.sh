#!/usr/bin/env bash
# Scan only the commits being pushed to the actual destination with gitleaks.
set -euo pipefail

gitleaks="gitleaks"
remote_name="${PRE_COMMIT_REMOTE_NAME:-}"
remote_url="${PRE_COMMIT_REMOTE_URL:-}"
destination_refs=()

if [ "$#" -gt 0 ]; then
	first="$1"
	if [[ "$first" == */* || "$first" == "gitleaks" || -x "$first" ]] ||
		{ [ "$#" -eq 1 ] && command -v -- "$first" >/dev/null 2>&1; }; then
		gitleaks="$first"
		shift
	fi
fi
if [ -z "$remote_name" ] && [ "$#" -gt 0 ]; then
	remote_name="$1"
	shift
fi
if [ -z "$remote_url" ] && [ "$#" -gt 0 ]; then
	remote_url="$1"
	shift
fi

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

destination_is_actual() {
	[ -n "$remote_name" ] || return 1
	git remote get-url "$remote_name" >/dev/null 2>&1 || return 1
	if [ -n "$remote_url" ]; then
		local candidate
		while IFS= read -r candidate; do
			if [ "$remote_url" = "$candidate" ]; then
				return 0
			fi
		done < <(
			git remote get-url --all --push "$remote_name" 2>/dev/null || true
			git remote get-url --all "$remote_name" 2>/dev/null || true
		)
		return 1
	fi
	return 0
}

load_destination_refs() {
	destination_refs=()
	destination_is_actual || return 0
	local ref
	while IFS= read -r ref; do
		[ -n "$ref" ] || continue
		destination_refs+=("^${ref}")
	done < <(git for-each-ref --format='%(refname)' "refs/remotes/${remote_name}/" 2>/dev/null || true)
}

scan_revisions() {
	local description="$1"
	shift
	local -a rev_args=("$@")
	local count
	if ! count="$(git rev-list --count "${rev_args[@]}" 2>/dev/null)"; then
		echo "secrets:push: cannot enumerate commits for $description; refusing to skip secret scan." >&2
		return 1
	fi
	if [ "$count" = "0" ]; then
		echo "secrets:push: no outgoing commits to scan for $description."
		return 0
	fi
	local log_opts="${rev_args[*]}"
	echo "secrets:push: scanning $count outgoing commit(s) for $description with gitleaks."
	"$gitleaks" detect --source . --log-opts="$log_opts" --verbose --redact --config .gitleaks.toml
}

scan_new_ref() {
	local description="$1"
	local local_commit="$2"
	if [ "${#destination_refs[@]}" -gt 0 ]; then
		local -a rev_args=("$local_commit" "${destination_refs[@]}")
		scan_revisions "$description" "${rev_args[@]}"
	else
		echo "secrets:push: destination history for $description is unknown locally; scanning full history at $local_commit." >&2
		scan_revisions "$description" "$local_commit"
	fi
}

scan_ref() {
	local local_ref="$1"
	local local_sha="$2"
	local remote_ref="$3"
	local remote_sha="$4"

	if [ "$local_ref" = "(delete)" ] || is_zero_oid "$local_sha"; then
		echo "secrets:push: skipping deleted ref $remote_ref."
		return 0
	fi

	local local_commit
	if ! local_commit="$(resolve_commit "$local_sha")"; then
		echo "secrets:push: cannot resolve $local_sha for $local_ref to a commit; refusing to skip secret scan." >&2
		return 1
	fi

	if [ -z "$remote_sha" ] || is_zero_oid "$remote_sha"; then
		if ! scan_new_ref "new ref $remote_ref" "$local_commit"; then
			return 1
		fi
		return 0
	fi

	local remote_commit
	if remote_commit="$(resolve_commit "$remote_sha")"; then
		if [ "$remote_commit" = "$local_commit" ]; then
			echo "secrets:push: no new commits to scan for $remote_ref."
			return 0
		fi
		if ! scan_revisions "$remote_ref" "${remote_commit}..${local_commit}"; then
			return 1
		fi
	else
		echo "secrets:push: remote commit $remote_sha for $remote_ref is unavailable locally; scanning full history at $local_commit." >&2
		if ! scan_revisions "$remote_ref" "$local_commit"; then
			return 1
		fi
	fi
}

scan_env_ref() {
	local from="${PRE_COMMIT_FROM_REF:-}"
	local to="${PRE_COMMIT_TO_REF:-}"
	if [ -z "$to" ] || is_zero_oid "$to"; then
		echo "secrets:push: malformed pre-push destination ref: ${to:-<empty>}" >&2
		return 1
	fi

	local local_commit
	if ! local_commit="$(resolve_commit "$to")"; then
		echo "secrets:push: cannot resolve $to to a commit; refusing to skip secret scan." >&2
		return 1
	fi

	if [ -z "$from" ] || is_zero_oid "$from"; then
		if ! scan_new_ref "new ref $to" "$local_commit"; then
			return 1
		fi
		return 0
	fi

	local from_commit
	if from_commit="$(resolve_commit "$from")"; then
		if [ "$from_commit" = "$local_commit" ]; then
			echo "secrets:push: no new commits to scan for $to."
			return 0
		fi
		if ! scan_revisions "$from..$to" "${from_commit}..${local_commit}"; then
			return 1
		fi
	else
		echo "secrets:push: remote commit $from is unavailable locally; scanning full history at $local_commit." >&2
		if ! scan_revisions "$to" "$local_commit"; then
			return 1
		fi
	fi
}

load_destination_refs

status=0
saw_ref=0
if [ ! -t 0 ]; then
	while IFS= read -r line || [ -n "$line" ]; do
		[ -n "$line" ] || continue
		local_ref=""
		local_sha=""
		remote_ref=""
		remote_sha=""
		extra=""
		IFS=$' \t' read -r local_ref local_sha remote_ref remote_sha extra <<<"$line" || true
		saw_ref=1
		if [ -z "$local_ref" ] || [ -z "$local_sha" ] || [ -z "$remote_ref" ] || [ -z "$remote_sha" ] || [ -n "$extra" ]; then
			echo "secrets:push: malformed pre-push input: $line" >&2
			status=1
			continue
		fi
		if ! scan_ref "$local_ref" "$local_sha" "$remote_ref" "$remote_sha"; then
			status=1
		fi
	done
fi

if [ "$saw_ref" -eq 0 ]; then
	if [ -n "${PRE_COMMIT_FROM_REF:-}" ] || [ -n "${PRE_COMMIT_TO_REF:-}" ]; then
		if ! scan_env_ref; then
			status=1
		fi
	elif [ -t 0 ]; then
		echo "secrets:push: no pre-push refs were provided; refusing to skip secret scan." >&2
		exit 1
	else
		echo "secrets:push: no refs received from pre-push; refusing to skip secret scan." >&2
		exit 1
	fi
fi

exit "$status"
