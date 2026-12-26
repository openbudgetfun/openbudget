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

export GIT_CONFIG_GLOBAL="$tmp/gitconfig"
export GIT_CONFIG_NOSYSTEM=1
export GIT_TERMINAL_PROMPT=0
export GITLEAKS_BIN="$gitleaks_bin"
: >"$GIT_CONFIG_GLOBAL"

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

init_git_repo() {
	local dir="$1"
	git init -q -b main "$dir"
	git -C "$dir" config user.name Test
	git -C "$dir" config user.email test@example.invalid
	git -C "$dir" config commit.gpgsign false
	git -C "$dir" config tag.gpgsign false
}

commit_file() {
	local dir="$1"
	local message="$2"
	shift 2
	git -C "$dir" add "$@"
	git -C "$dir" commit -qm "$message"
}

init_work_repo() {
	local dir="$1"
	init_git_repo "$dir"
	mkdir -p "$dir/scripts" "$dir/.git/hooks"
	cp "$root/scripts/check-push-secrets.sh" "$root/scripts/check-staged-format.sh" "$dir/scripts/"
	cp "$root/.gitleaks.toml" "$dir/.gitleaks.toml"
	cat >"$dir/.git/hooks/pre-push" <<EOF
#!/usr/bin/env bash
exec bash "$dir/scripts/check-push-secrets.sh" "\${GITLEAKS_BIN}" "\$@"
EOF
	chmod +x "$dir/.git/hooks/pre-push"
	commit_file "$dir" fixture scripts/check-push-secrets.sh scripts/check-staged-format.sh .gitleaks.toml
}

# A clean new remote and repository push.
work="$tmp/work"
origin="$tmp/origin.git"
git init --bare -q "$origin"
init_work_repo "$work"
git -C "$work" remote add origin "$origin"
run_expect_success "clean initial push" git -C "$work" push origin main
git -C "$work" fetch -q origin

git -C "$work" checkout -qb clean-feature
echo feature >"$work/feature.txt"
commit_file "$work" "clean feature" feature.txt
run_expect_success "clean new branch push" git -C "$work" push origin clean-feature
grep -Fq 'scanning 1 outgoing commit(s)' "$tmp/last.log" || fail "new branch did not scan only its new commit"

# Reject a fake secret that exists only in this disposable repository.
git -C "$work" checkout -q main
git -C "$work" checkout -qb secret-branch
write_secret "$work" secret.txt
commit_file "$work" "fake secret" secret.txt
run_expect_failure "new branch carrying fake secret" git -C "$work" push origin secret-branch
if git --git-dir "$origin" rev-parse --verify --quiet refs/heads/secret-branch >/dev/null; then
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
run_expect_failure "multi-ref push with secret in second ref" git -C "$work" push origin multi-clean multi-secret
if git --git-dir "$origin" rev-parse --verify --quiet refs/heads/multi-secret >/dev/null; then
	fail "rejected multi-ref secret reached the local bare remote"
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

# Detached HEAD clean and rejected pushes.
git -C "$work" checkout -q --detach main
echo detached >"$work/detached.txt"
commit_file "$work" "detached clean" detached.txt
run_expect_success "clean detached HEAD push" git -C "$work" push origin HEAD:refs/heads/detached-clean

git -C "$work" checkout -q --detach main
write_secret "$work" detached-secret.txt
commit_file "$work" "detached secret" detached-secret.txt
run_expect_failure "detached HEAD carrying fake secret" git -C "$work" push origin HEAD:refs/heads/detached-secret

# Deletions carry no commits to scan.
run_expect_success "branch deletion" git -C "$work" push origin :clean-feature
grep -Fq 'skipping deleted ref refs/heads/clean-feature' "$tmp/last.log" || fail "deletion was not skipped explicitly"

# An unknown remote tip is scanned conservatively from the pushed tip.
git -C "$work" checkout -q main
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

# Pre-commit/prek environment mode scans the provided commit range.
if (
	cd "$work"
	PRE_COMMIT_FROM_REF="$(git rev-parse main)" \
	PRE_COMMIT_TO_REF="$(git rev-parse multi-secret)" \
	PRE_COMMIT_REMOTE_NAME=origin \
	PRE_COMMIT_REMOTE_URL="$origin" \
		bash scripts/check-push-secrets.sh "$gitleaks_bin" </dev/null
) >"$tmp/last.log" 2>&1; then
	fail "environment pre-push range with fake secret was not rejected"
fi
pass "environment pre-push range rejected secret"

# A commit already known on another remote is still scanned when it is new to the actual destination.
upstream="$tmp/upstream.git"
fork="$tmp/fork.git"
seed="$tmp/seed"
git init --bare -q "$upstream"
git init --bare -q "$fork"
init_git_repo "$seed"
write_secret "$seed" upstream-secret.txt
commit_file "$seed" "upstream secret" upstream-secret.txt
git -C "$seed" remote add origin "$upstream"
git -C "$seed" push -q origin main

forkwork="$tmp/forkwork"
init_work_repo "$forkwork"
git -C "$forkwork" remote add origin "$upstream"
git -C "$forkwork" remote add fork "$fork"
git -C "$forkwork" fetch -q origin main
run_expect_success "seed fork baseline" git -C "$forkwork" push fork main
git -C "$forkwork" fetch -q fork
secret_commit="$(git -C "$forkwork" rev-parse refs/remotes/origin/main)"
git -C "$forkwork" branch leaky-fork "$secret_commit"
run_expect_failure "commit new to fork even if present on origin" git -C "$forkwork" push fork leaky-fork
if git --git-dir "$fork" rev-parse --verify --quiet refs/heads/leaky-fork >/dev/null; then
	fail "rejected fork branch reached the local bare remote"
fi

# Staged formatting tests use a stub dprint so no plugin download or real checkout is involved.
fmtwork="$tmp/fmtwork"
init_git_repo "$fmtwork"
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
