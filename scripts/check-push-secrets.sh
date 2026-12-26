#!/usr/bin/env bash
# Scan only the commits being pushed to the actual destination with gitleaks.
set -euo pipefail

gitleaks="${GITLEAKS_BIN:-gitleaks}"
remote_name="${PRE_COMMIT_REMOTE_NAME:-}"
remote_url="${PRE_COMMIT_REMOTE_URL:-}"
destination_oids=()
destination_oids_loaded=0
destination_oids_known=0
max_destination_exclusions=1024

# The hook wrapper may pass the gitleaks binary before Git's pre-push arguments.
if [ "$#" -gt 0 ]; then
	case "$1" in
	gitleaks | */*)
		if [ "$#" -ne 2 ]; then
			gitleaks="$1"
			shift
		fi
		;;
	esac
fi
if [ "$#" -gt 0 ]; then
	remote_name="$1"
	shift
fi
if [ "$#" -gt 0 ]; then
	remote_url="$1"
	shift
fi
if [ "$#" -gt 0 ]; then
	echo "secrets:push: unexpected argument." >&2
	exit 1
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

actual_destination_url() {
	if [ -n "$remote_url" ]; then
		printf '%s\n' "$remote_url"
		return 0
	fi
	if [ -n "$remote_name" ]; then
		local push_url
		if push_url="$(git remote get-url --push "$remote_name" 2>/dev/null)"; then
			printf '%s\n' "$push_url"
			return 0
		fi
	fi
	return 1
}

run_bounded_ls_remote() {
	local url="$1"
	if command -v timeout >/dev/null 2>&1; then
		GIT_TERMINAL_PROMPT=0 timeout 10 git ls-remote --refs -- "$url"
	elif command -v gtimeout >/dev/null 2>&1; then
		GIT_TERMINAL_PROMPT=0 gtimeout 10 git ls-remote --refs -- "$url"
	else
		return 1
	fi
}

load_destination_oids() {
	if [ "$destination_oids_loaded" -eq 1 ]; then
		return 0
	fi
	destination_oids_loaded=1
	local url
	if ! url="$(actual_destination_url)"; then
		echo "secrets:push: destination is unavailable; scanning conservatively." >&2
		return 0
	fi
	local output
	if ! output="$(run_bounded_ls_remote "$url" 2>/dev/null)"; then
		echo "secrets:push: cannot query destination; scanning conservatively." >&2
		return 0
	fi

	local -a candidate_oids=()
	local seen_oids=$'\n'
	local oid ref truncated=0
	while read -r oid ref; do
		[ -n "$oid" ] && [ -n "$ref" ] || continue
		case "$oid" in
		*[!0-9a-f]*) continue ;;
		esac
		if [[ "$seen_oids" == *$'\n'"$oid"$'\n'* ]]; then
			continue
		fi
		if [ "${#candidate_oids[@]}" -ge "$max_destination_exclusions" ]; then
			truncated=1
			break
		fi
		seen_oids+="$oid"$'\n'
		candidate_oids+=("$oid")
	done <<<"$output"

	destination_oids=()
	if [ "${#candidate_oids[@]}" -gt 0 ]; then
		local batch_output
		if ! batch_output="$(printf '%s\n' "${candidate_oids[@]}" | git cat-file --batch-check='%(objectname) %(objecttype)' 2>/dev/null)"; then
			echo "secrets:push: cannot verify destination commits locally; scanning conservatively." >&2
			return 0
		fi
		local object_name object_type
		while read -r object_name object_type; do
			if [ "$object_type" = "commit" ] && [ -n "$object_name" ]; then
				destination_oids+=("^$object_name")
			fi
		done <<<"$batch_output"
	fi
	destination_oids_known=1
	if [ "$truncated" -eq 1 ]; then
		echo "secrets:push: destination ref listing exceeded $max_destination_exclusions commits; scanning the rest conservatively." >&2
	fi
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
	load_destination_oids
	local -a rev_args=("$local_commit")
	if [ "$destination_oids_known" -eq 1 ]; then
		if [ "${#destination_oids[@]}" -gt 0 ]; then
			rev_args+=("${destination_oids[@]}")
		fi
	else
		echo "secrets:push: destination history for $description is unknown; scanning full history at $local_commit." >&2
	fi
	scan_revisions "$description" "${rev_args[@]}"
}

scan_update() {
	local description="$1"
	local old_oid="$2"
	local local_commit="$3"
	local old_commit
	if old_commit="$(resolve_commit "$old_oid")"; then
		if [ "$old_commit" = "$local_commit" ]; then
			echo "secrets:push: no new commits to scan for $description."
			return 0
		fi
		scan_revisions "$description" "${old_commit}..${local_commit}"
	else
		echo "secrets:push: old commit $old_oid for $description is unavailable locally; scanning full history at $local_commit." >&2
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
		scan_new_ref "new ref $remote_ref" "$local_commit"
		return $?
	fi
	scan_update "ref $remote_ref" "$remote_sha" "$local_commit"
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
		scan_new_ref "new ref $to" "$local_commit"
		return $?
	fi
	scan_update "ref $to" "$from" "$local_commit"
}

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
