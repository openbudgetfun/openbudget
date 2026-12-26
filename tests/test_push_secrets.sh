#!/usr/bin/env bash
# Isolated tests for staged formatting and pushed-commit secret scanning.
# Every repository and remote is disposable and lives under a temporary directory.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd -P)"
gitleaks_bin="${GITLEAKS_BIN:-$(command -v gitleaks || true)}"
if [ -z "$gitleaks_bin" ]; then
	echo "gitleaks is required for tests/test_push_secrets.sh" >&2
	exit 2
fi

tmp="$(mktemp -d)"
tmp="$(cd "$tmp" && pwd -P)"
trap 'rm -rf "$tmp"' EXIT

export GIT_TERMINAL_PROMPT=0
export GIT_ALLOW_PROTOCOL=file
export GITLEAKS_BIN="$gitleaks_bin"

unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES || true

fail() {
	printf 'FAIL: %s\n' "$*" >&2
	exit 1
}

pass() {
	printf 'ok: %s\n' "$*"
}

run_expect_success() {
	local description="$1"
	shift
	if ! "$@" >"$tmp/last.log" 2>&1; then
		cat "$tmp/last.log" >&2
		fail "$description"
	fi
	pass "$description"
}

run_expect_failure() {
	local description="$1"
	shift
	if "$@" >"$tmp/last.log" 2>&1; then
		fail "$description unexpectedly succeeded"
	fi
	pass "$description rejected"
}

grep -Fq 'useDefault = true' "$root/.gitleaks.toml" || fail "gitleaks default rules are not enabled"
if grep -Eq '^[[:space:]]*commits[[:space:]]*=' "$root/.gitleaks.toml"; then
	fail "gitleaks config still contains whole-commit suppressions"
fi
if grep -Ev '^[0-9a-f]{40}:[^:]+:[^:]+:[0-9]+$' "$root/.gitleaksignore" >/dev/null; then
	fail "gitleaks ignore contains a non-fingerprint entry"
fi

fake_secret="ghp_$(printf 'aB3dE5fG7hI9jK1lM3nO5pQ7rS9tU1vW2xZ4y' | cut -c1-36)"

write_secret() {
	local dir="$1"
	local name="$2"
	printf 'api_token = "%s"\n' "$fake_secret" >"$dir/$name"
}

commit_file() {
	local dir="$1"
	local message="$2"
	shift 2
	git -C "$dir" add -- "$@"
	git -C "$dir" commit -qm "$message"
}

remote_has_ref() {
	local remote="$1"
	local ref="$2"
	git --git-dir "$remote" rev-parse --verify --quiet "$ref" >/dev/null
}

template="$tmp/template"
git init -q -b main "$template"
mkdir -p "$template/scripts"
install -m 0755 "$root/scripts/check-push-secrets.sh" "$template/scripts/check-push-secrets.sh"
install -m 0755 "$root/scripts/check-staged-format.sh" "$template/scripts/check-staged-format.sh"
install -m 0644 "$root/.gitleaks.toml" "$template/.gitleaks.toml"
commit_file "$template" "fixture" scripts/check-push-secrets.sh scripts/check-staged-format.sh .gitleaks.toml

clone_work_repo() {
	local dir="$1"
	git clone -q "$template" "$dir"
	git -C "$dir" remote remove origin
	install -m 0755 "$root/scripts/check-push-secrets.sh" "$dir/.git/hooks/pre-push"
}

init_bare_remote() {
	git init --bare -q "$1"
}

# A clean new remote and repository push, through the real installed Git hook.
work="$tmp/work"
origin="$tmp/origin.git"
init_bare_remote "$origin"
clone_work_repo "$work"
git -C "$work" remote add origin "$origin"
run_expect_success "clean initial push" git -C "$work" push origin main
grep -Fq 'scanning 1 outgoing commit(s) for new ref refs/heads/main' "$tmp/last.log" || fail "initial push did not scan its outgoing commit"

git -C "$work" checkout -qb clean-feature
echo feature >"$work/feature.txt"
commit_file "$work" "clean feature" feature.txt
run_expect_success "clean new branch push" git -C "$work" push origin clean-feature
grep -Fq 'scanning 1 outgoing commit(s) for new ref refs/heads/clean-feature' "$tmp/last.log" || fail "new branch did not scan only its new commit"

# Reject a fake secret that exists only in this disposable repository.
git -C "$work" checkout -q main
git -C "$work" checkout -qb secret-branch
write_secret "$work" secret.txt
commit_file "$work" "fake secret" secret.txt
run_expect_failure "new branch carrying fake secret" git -C "$work" push origin secret-branch
if remote_has_ref "$origin" refs/heads/secret-branch; then
	fail "rejected secret branch reached the local bare remote"
fi

# Reject a multi-ref push when only the last ref carries the fake secret.
git -C "$work" checkout -q main
git -C "$work" checkout -qb multi-clean
echo clean >"$work/multi-clean.txt"
commit_file "$work" "multi clean" multi-clean.txt
git -C "$work" checkout -q main
git -C "$work" checkout -qb multi-secret
write_secret "$work" multi-secret.txt
commit_file "$work" "multi secret" multi-secret.txt
run_expect_failure "multi-ref push with secret only in last ref" git -C "$work" push origin multi-clean multi-secret
grep -Fq 'for new ref refs/heads/multi-clean with gitleaks' "$tmp/last.log" || fail "first multi-ref branch was not scanned"
grep -Fq 'for new ref refs/heads/multi-secret with gitleaks' "$tmp/last.log" || fail "last multi-ref branch was not scanned"
if remote_has_ref "$origin" refs/heads/multi-clean || remote_has_ref "$origin" refs/heads/multi-secret; then
	fail "rejected multi-ref secret push reached the local bare remote"
fi

git -C "$work" checkout -q main
git -C "$work" checkout -qb multi-clean-2
echo two >"$work/multi-clean-2.txt"
commit_file "$work" "multi clean two" multi-clean-2.txt
git -C "$work" checkout -q main
git -C "$work" checkout -qb multi-clean-3
echo three >"$work/multi-clean-3.txt"
commit_file "$work" "multi clean three" multi-clean-3.txt
run_expect_success "clean multi-ref push" git -C "$work" push origin multi-clean-2 multi-clean-3
remote_has_ref "$origin" refs/heads/multi-clean-2 || fail "clean multi-ref branch 2 missing"
remote_has_ref "$origin" refs/heads/multi-clean-3 || fail "clean multi-ref branch 3 missing"

# Non-HEAD pushes use the ref's target commit rather than the current HEAD.
git -C "$work" checkout -q main
git -C "$work" checkout -qb not-head-clean
echo nonhead >"$work/not-head-clean.txt"
commit_file "$work" "non-head clean" not-head-clean.txt
git -C "$work" checkout -q main
run_expect_success "clean non-HEAD branch push" git -C "$work" push origin not-head-clean
remote_has_ref "$origin" refs/heads/not-head-clean || fail "clean non-HEAD branch missing"
git -C "$work" checkout -q main
git -C "$work" checkout -qb not-head-secret
write_secret "$work" not-head-secret.txt
commit_file "$work" "non-head secret" not-head-secret.txt
git -C "$work" checkout -q main
run_expect_failure "secret non-HEAD branch push" git -C "$work" push origin not-head-secret
if remote_has_ref "$origin" refs/heads/not-head-secret; then
	fail "rejected non-HEAD secret branch reached the local bare remote"
fi

# Detached HEAD clean and rejected pushes.
git -C "$work" checkout -q --detach main
echo detached >"$work/detached.txt"
commit_file "$work" "detached clean" detached.txt
run_expect_success "clean detached HEAD push" git -C "$work" push origin HEAD:refs/heads/detached-clean
remote_has_ref "$origin" refs/heads/detached-clean || fail "clean detached branch missing"

git -C "$work" checkout -q --detach main
write_secret "$work" detached-secret.txt
commit_file "$work" "detached secret" detached-secret.txt
run_expect_failure "detached HEAD carrying fake secret" git -C "$work" push origin HEAD:refs/heads/detached-secret
if remote_has_ref "$origin" refs/heads/detached-secret; then
	fail "rejected detached secret branch reached the local bare remote"
fi

# Updates scan the old destination OID range; deletions carry no commits to scan.
git -C "$work" checkout -q clean-feature
echo updated >"$work/feature-update.txt"
commit_file "$work" "clean feature update" feature-update.txt
clean_feature_sha="$(git -C "$work" rev-parse HEAD)"
run_expect_success "updated branch clean push" git -C "$work" push origin clean-feature
grep -Fq 'for ref refs/heads/clean-feature with gitleaks' "$tmp/last.log" || fail "updated branch did not scan its outgoing range"
[ "$(git --git-dir "$origin" rev-parse refs/heads/clean-feature)" = "$clean_feature_sha" ] || fail "clean feature update missing on remote"

write_secret "$work" feature-secret.txt
commit_file "$work" "feature secret update" feature-secret.txt
run_expect_failure "updated branch carrying fake secret" git -C "$work" push origin clean-feature
[ "$(git --git-dir "$origin" rev-parse refs/heads/clean-feature)" = "$clean_feature_sha" ] || fail "rejected updated branch changed the local bare remote"

run_expect_success "branch deletion" git -C "$work" push origin :clean-feature
grep -Fq 'skipping deleted ref refs/heads/clean-feature' "$tmp/last.log" || fail "deletion was not skipped explicitly"
if remote_has_ref "$origin" refs/heads/clean-feature; then
	fail "deleted branch still present on local bare remote"
fi

# An unknown remote tip is scanned conservatively from the pushed tip.
secret_sha="$(git -C "$work" rev-parse multi-secret)"
unknown_sha="1111111111111111111111111111111111111111"
if (
	cd "$work"
	printf 'refs/heads/multi-secret %s refs/heads/unknown-test %s\n' "$secret_sha" "$unknown_sha" |
		bash scripts/check-push-secrets.sh "$gitleaks_bin"
) >"$tmp/last.log" 2>&1; then
	fail "unknown remote commit was not rejected"
fi
grep -Fq 'unavailable locally' "$tmp/last.log" || fail "unknown remote commit did not force a conservative full scan"
pass "unknown remote commit rejected conservatively"

# A missing destination falls back to scanning the pushed tip conservatively.
missing_origin="$tmp/missing-origin.git"
zero_sha="0000000000000000000000000000000000000000"
if (
	cd "$work"
	printf 'refs/heads/multi-secret %s refs/heads/conservative-test %s\n' "$secret_sha" "$zero_sha" |
		bash scripts/check-push-secrets.sh "$gitleaks_bin" origin "$missing_origin"
) >"$tmp/last.log" 2>&1; then
	fail "unreachable destination was not rejected conservatively"
fi
grep -Fq 'scanning conservatively' "$tmp/last.log" || fail "missing destination did not report conservative fallback"
pass "missing destination rejected conservatively"

# A failing destination query must not echo credentials and must stay conservative.
sentinel_user="sentinel-user-7f3a"
sentinel_pass="sentinel-pass-9c2e"
sentinel_url="file://${sentinel_user}:${sentinel_pass}@$tmp/missing-sentinel-origin.git"
if (
	cd "$work"
	printf 'refs/heads/multi-secret %s refs/heads/sentinel-destination %s\n' "$secret_sha" "$zero_sha" |
		PRE_COMMIT_REMOTE_NAME=origin \
			PRE_COMMIT_REMOTE_URL="$sentinel_url" \
			bash scripts/check-push-secrets.sh "$gitleaks_bin"
) >"$tmp/last.log" 2>&1; then
	fail "credentialed unreachable destination was not rejected conservatively"
fi
if grep -Fq "$sentinel_user" "$tmp/last.log" || grep -Fq "$sentinel_pass" "$tmp/last.log" || grep -Fq "$sentinel_url" "$tmp/last.log"; then
	fail "destination URL credentials leaked in hook output"
fi
grep -Fq 'cannot query destination; scanning conservatively' "$tmp/last.log" || fail "destination query failure did not report generic diagnostic"
grep -Fq 'scanning full history' "$tmp/last.log" || fail "credentialed destination failure did not force conservative scan"
pass "failing destination did not leak credentials and rejected conservatively"

# Prek-compatible environment range mode still scans the provided range.
if (
	cd "$work"
	PRE_COMMIT_FROM_REF="$(git rev-parse main)" \
		PRE_COMMIT_TO_REF="$secret_sha" \
		PRE_COMMIT_REMOTE_NAME=origin \
		PRE_COMMIT_REMOTE_URL="$origin" \
		bash scripts/check-push-secrets.sh "$gitleaks_bin" </dev/null
) >"$tmp/last.log" 2>&1; then
	fail "environment pre-push range with fake secret was not rejected"
fi
pass "environment pre-push range rejected secret"

# A split fetch/push remote must scan against the actual push URL, not fetch-side tracking refs.
upstream="$tmp/upstream.git"
fork="$tmp/fork.git"
init_bare_remote "$fork"
seed="$tmp/seed"
clone_work_repo "$seed"
git -C "$seed" checkout -qb leak
write_secret "$seed" upstream-secret.txt
commit_file "$seed" "upstream secret" upstream-secret.txt
git clone -q --bare "$seed" "$upstream"

splitwork="$tmp/splitwork"
clone_work_repo "$splitwork"
git -C "$splitwork" remote add origin "$upstream"
git -C "$splitwork" fetch -q origin
git -C "$splitwork" remote set-url --push origin "$fork"
leak_sha="$(git -C "$splitwork" rev-parse refs/remotes/origin/leak)"
git -C "$splitwork" branch leaky-fork "$leak_sha"
run_expect_failure "split fetch/push URL rejects commit known only on fetch side" git -C "$splitwork" push origin leaky-fork
if remote_has_ref "$fork" refs/heads/leaky-fork; then
	fail "rejected split-URL secret branch reached the push destination"
fi
grep -Fq 'for new ref refs/heads/leaky-fork with gitleaks' "$tmp/last.log" || fail "split-URL push destination branch was not scanned"

# Destination listings larger than the exclusion bound stay bounded and conservative.
cap_repo="$tmp/cap-repo"
git clone -q "$template" "$cap_repo"
git -C "$cap_repo" remote remove origin
cap_stream="$tmp/cap-stream"
: >"$cap_stream"
i=1
while [ "$i" -le 1025 ]; do
	mark=$((i + 1))
	{
		printf 'commit refs/heads/fill/%04d\n' "$i"
		printf 'mark :%d\n' "$mark"
		printf 'committer Probe <probe@example.invalid> %d +0000\n' "$i"
		message="fill $i"
		printf 'data %d\n%s\n' "$((${#message} + 1))" "$message"
		if [ "$i" -gt 1 ]; then
			printf 'from :%d\n' "$((mark - 1))"
		fi
		if [ "$i" -eq 1025 ]; then
			secret_content="$(printf 'api_token = "%s"' "$fake_secret")"
			printf 'M 100644 inline secret.txt\n'
			printf 'data %d\n%s\n' "$((${#secret_content} + 1))" "$secret_content"
		fi
	} >>"$cap_stream"
	i=$((i + 1))
done
git -C "$cap_repo" fast-import --quiet <"$cap_stream"
rm -f "$cap_stream"
cap_remote="$tmp/cap-origin.git"
git clone -q --bare "$cap_repo" "$cap_remote"
install -m 0755 "$root/scripts/check-push-secrets.sh" "$cap_repo/.git/hooks/pre-push"
git -C "$cap_repo" remote add origin "$cap_remote"
git -C "$cap_repo" branch cap-leak refs/heads/fill/1025
run_expect_failure "destination listing over 1024 refs stays conservative" git -C "$cap_repo" push origin cap-leak
if remote_has_ref "$cap_remote" refs/heads/cap-leak; then
	fail "rejected over-limit secret branch reached the local bare remote"
fi
grep -Fq 'destination ref listing exceeded 1024 commits; scanning the rest conservatively' "$tmp/last.log" || fail "destination ref exclusion bound was not reported"
grep -Fq 'scanning 1 outgoing commit(s) for new ref refs/heads/cap-leak with gitleaks' "$tmp/last.log" || fail "over-limit destination listing did not scan the unexcluded secret commit"
pass "destination ref exclusions bounded at 1024 conservatively"

# Staged formatting tests use a stub dprint so no plugin download or real checkout is involved.
fmtwork="$tmp/fmtwork"
git init -q -b main "$fmtwork"
mkdir -p "$fmtwork/scripts"
cp "$root/scripts/check-staged-format.sh" "$fmtwork/scripts/"
stub="$tmp/dprint-stub"
cat >"$stub" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$@" >"${DPRINT_LOG:?}"
seen=0
for arg in "$@"; do
  if [ "$seen" -eq 0 ]; then
    if [ "$arg" = "--" ]; then
      seen=1
    fi
    continue
  fi
  if [ ! -f "$arg" ]; then
    echo "missing $arg" >&2
    exit 2
  fi
  if grep -q 'BAD' "$arg"; then
    echo "bad format: $arg" >&2
    exit 1
  fi
done
EOF
chmod +x "$stub"
export DPRINT_LOG="$tmp/dprint.log"
printf 'ok\n' >"$fmtwork/ok.txt"
printf 'ok\n' >"$fmtwork/gone.txt"
commit_file "$fmtwork" fixture scripts/check-staged-format.sh ok.txt gone.txt

rm -f "$DPRINT_LOG"
if ! (cd "$fmtwork" && bash scripts/check-staged-format.sh "$stub") >"$tmp/last.log" 2>&1; then
	fail "no staged files should pass"
fi
grep -Fq 'no staged files to check.' "$tmp/last.log" || fail "missing no-staged-files message"
if [ -e "$DPRINT_LOG" ]; then
	fail "dprint ran with no staged files"
fi
pass "no staged files"

git -C "$fmtwork" rm -q gone.txt
rm -f "$DPRINT_LOG"
if ! (cd "$fmtwork" && bash scripts/check-staged-format.sh "$stub") >"$tmp/last.log" 2>&1; then
	fail "staged deletion should pass without formatting a deleted file"
fi
if [ -e "$DPRINT_LOG" ]; then
	fail "dprint ran for a staged deletion"
fi
git -C "$fmtwork" reset -q HEAD -- gone.txt
git -C "$fmtwork" checkout -- gone.txt
pass "staged deletion"

printf 'ok\n' >>"$fmtwork/ok.txt"
printf 'ok\n' >"$fmtwork/with space.txt"
printf 'BAD\n' >"$fmtwork/unstaged.txt"
git -C "$fmtwork" add ok.txt "with space.txt"
rm -f "$DPRINT_LOG"
if ! (cd "$fmtwork" && bash scripts/check-staged-format.sh "$stub") >"$tmp/last.log" 2>&1; then
	fail "clean staged files should pass"
fi
[ "$(sed -n '1p' "$DPRINT_LOG")" = "check" ] || fail "wrong dprint subcommand"
[ "$(sed -n '2p' "$DPRINT_LOG")" = "--allow-no-files" ] || fail "missing --allow-no-files"
[ "$(sed -n '3p' "$DPRINT_LOG")" = "--" ] || fail "missing -- separator"
grep -Fxq 'ok.txt' "$DPRINT_LOG" || fail "staged clean file missing"
grep -Fxq 'with space.txt' "$DPRINT_LOG" || fail "staged path with spaces missing"
if grep -Fq 'unstaged.txt' "$DPRINT_LOG"; then
	fail "unstaged file was passed to dprint"
fi
pass "staged clean files only"

printf 'BAD\n' >"$fmtwork/bad.txt"
git -C "$fmtwork" add bad.txt
rm -f "$DPRINT_LOG"
if (cd "$fmtwork" && bash scripts/check-staged-format.sh "$stub") >"$tmp/last.log" 2>&1; then
	fail "staged bad format should fail"
fi
grep -Fq 'bad format: bad.txt' "$tmp/last.log" || fail "bad staged file did not reach dprint"
pass "staged bad format rejected"

printf 'all push secret and staged format tests passed\n'
