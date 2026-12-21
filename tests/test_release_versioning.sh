#!/usr/bin/env bash
# Offline regression tests for release version and build-counter synchronization.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CHECK="$ROOT/scripts/check-release-version.sh"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/openbudget-release-version-test.XXXXXXXX")"
trap 'rm -rf "$TMP"' EXIT

fail() {
	echo "FAIL: $*" >&2
	exit 1
}
file_has() {
	grep -Fq -- "$2" "$1" || fail "$3: missing [$2] in $1"
}
file_lacks() {
	! grep -Fq -- "$2" "$1" || fail "$3: unexpected [$2] in $1"
}
replace_in_file() {
	local expression="$1" path="$2" tmp
	tmp="$path.tmp.$$"
	sed "$expression" "$path" >"$tmp"
	mv "$tmp" "$path"
}
replace_lock_root_version() {
	local path="$1" version="$2" tmp
	tmp="$path.tmp.$$"
	awk -v version="$version" '
		/^\[\[package\]\]$/ { in_pkg = 1; is_root = 0; print; next }
		in_pkg && /^name = "openbudget_kit"$/ { is_root = 1; print; next }
		in_pkg && is_root && /^version = "/ {
			print "version = \"" version "\""
			is_root = 0
			next
		}
		{ print }
	' "$path" >"$tmp"
	mv "$tmp" "$path"
}
lock_other_packages() {
	awk '
		function finish() {
			if (in_pkg && name != "" && name != "openbudget_kit") {
				print name " " version
			}
			in_pkg = 0
			name = ""
			version = ""
		}
		/^\[\[package\]\]$/ {
			finish()
			in_pkg = 1
			next
		}
		in_pkg && /^name = ".*"$/ {
			name = $0
			sub(/^name = "/, "", name)
			sub(/"$/, "", name)
			next
		}
		in_pkg && /^version = ".*"$/ {
			version = $0
			sub(/^version = "/, "", version)
			sub(/"$/, "", version)
			next
		}
		END { finish() }
	' "$1"
}

[ -x "$CHECK" ] || fail "scripts/check-release-version.sh must be executable"
bash -n "$CHECK" || fail "scripts/check-release-version.sh has syntax errors"
file_has "$CHECK" "jq -es" "checker must use jq -es for strict build.json validation"
file_has "$CHECK" "2100000000" "checker build maximum"
file_has "$CHECK" "die \"\$path is missing\"" "checker missing build message"
file_has "$CHECK" "build.json must contain a single positive integer build field" "checker build guard"
file_lacks "$CHECK" "monochange.toml" "checker must not normalize monochange config"
file_lacks "$CHECK" "normalized=" "checker must not use normalized exact config checks"
file_lacks "$CHECK" "gsub(/[[:space:]]+" "checker must not collapse JSON whitespace"
py_cmd="py""thon"
for file in \
	"$CHECK" \
	"$ROOT/tests/test_release_versioning.sh" \
	"$ROOT/tests/test_android_store.sh" \
	"$ROOT/tests/test_ios_store.sh" \
	"$ROOT/tools/store/android/release.sh" \
	"$ROOT/tools/store/ios/release.sh" \
	"$ROOT/.github/workflows/android-store.yml" \
	"$ROOT/.github/workflows/ios-store.yml"; do
	file_lacks "$file" "$py_cmd" "no new Python in release checks: $file"
done

bash "$CHECK" >"$TMP/current.out" ||
	{
		cat "$TMP/current.out" >&2
		fail "checked-in release metadata failed the drift check"
	}
file_has "$TMP/current.out" "Release metadata aligned" "drift check success message"

version="$(awk '
	/^\[package\]$/ { f = 1; next }
	/^\[/ { f = 0 }
	f && /^version = "/ { sub(/^[^"]*"/, ""); sub(/".*/, ""); print; exit }
' "$ROOT/Cargo.toml")"
build_number="$(jq -er '.build' "$ROOT/build.json")"
[ -n "$version" ] || fail "could not read root Cargo.toml version"
[ "$(bash "$CHECK" --root "$ROOT" --format values)" = "$version $build_number" ] ||
	fail "checker --format values did not report the checked-in version and build"
bash "$CHECK" --root "$ROOT" --expect-version "$version" --expect-build "$build_number" \
	>/dev/null || fail "checker rejected matching expected version and build"

expect_check_fail() {
	local label="$1" needle="$2"
	shift 2
	if bash "$CHECK" "$@" >"$TMP/check-fail.out" 2>&1; then
		fail "drift check accepted $label"
	fi
	file_has "$TMP/check-fail.out" "$needle" "drift rejection: $label"
}
next_build=$((build_number + 1))
expect_check_fail "expected version mismatch" \
	"expected version 9.9.9 does not match leptoskit.toml app.version $version" \
	--root "$ROOT" --expect-version 9.9.9
expect_check_fail "expected build mismatch" \
	"expected build number $next_build does not match build.json build $build_number" \
	--root "$ROOT" --expect-build "$next_build"

# GITHUB_TOKEN release publication cannot start tag/release event workflows:
# store signing stays on the single guarded main workflow_run at exact head_sha.
file_has "$ROOT/.github/workflows/release.yml" "GITHUB_TOKEN: \${{ secrets.GITHUB_TOKEN }}" "release publication token"
file_has "$ROOT/.github/workflows/release.yml" "bash scripts/release-gate.sh publish" "release publication gate"
file_has "$ROOT/scripts/release-gate.sh" "monochange run publish-release" "release publication command"
for workflow in ios-store android-store; do
	path="$ROOT/.github/workflows/$workflow.yml"
	file_has "$path" "  workflow_run:" "$workflow workflow_run trigger"
	file_has "$path" "    workflows: [release]" "$workflow release workflow source"
	file_has "$path" "    types: [completed]" "$workflow completion trigger"
	file_has "$path" "    branches: [main]" "$workflow main branch trigger"
	file_has "$path" "github.event.workflow_run.head_sha" "$workflow exact head_sha checkout"
	file_has "$path" "github.event.workflow_run.head_branch == 'main'" "$workflow main branch guard"
	file_has "$path" "github.event.workflow_run.path == '.github/workflows/release.yml'" "$workflow release file guard"
	file_has "$path" "bash scripts/release-gate.sh ${workflow%-store}" "$workflow release authentication"
	file_has "$path" "bash scripts/store-plan.sh ${workflow%-store}" "$workflow protected bootstrap plan"
	file_has "$path" "scripts/check-release-version.sh" "$workflow centralized metadata checker"
	file_lacks "$path" "github.run_number" "$workflow checked-in counter instead of run number"
	file_lacks "$path" "read_build_number" "$workflow must reuse checked-in build parser"
	file_lacks "$path" "read_lock_version" "$workflow must reuse checked-in lock parser"
	file_lacks "$path" "  push:" "$workflow no duplicate push signing trigger"
	file_lacks "$path" "  release:" "$workflow no duplicate release signing trigger"
done
for script in tools/store/ios/release.sh tools/store/android/release.sh; do
	file_has "$ROOT/$script" "scripts/check-release-version.sh" "$script reuses checked-in metadata checker"
	file_lacks "$ROOT/$script" "read_build_number" "$script must reuse checked-in build parser"
	file_lacks "$ROOT/$script" "read_lock_version" "$script must reuse checked-in lock parser"
done

make_fixture() {
	local dir="$1"
	rm -rf "$dir"
	mkdir -p "$dir"
	cp "$ROOT/Cargo.toml" "$ROOT/Cargo.lock" "$ROOT/leptoskit.toml" \
		"$ROOT/build.json" "$dir/"
}

drift="$TMP/drift"
make_fixture "$drift"
replace_in_file 's/^version = "[^"]*"/version = "9.9.9"/' "$drift/Cargo.toml"
expect_check_fail "mismatched Cargo.toml version" "does not match root Cargo.toml" --root "$drift"

make_fixture "$drift"
replace_in_file 's/^version = "[^"]*"/version = "9.9.9"/' "$drift/leptoskit.toml"
expect_check_fail "mismatched leptoskit.toml version" "does not match root Cargo.toml" --root "$drift"

make_fixture "$drift"
replace_lock_root_version "$drift/Cargo.lock" 9.9.9
expect_check_fail "mismatched Cargo.lock root version" "Cargo.lock openbudget_kit version 9.9.9" --root "$drift"

make_fixture "$drift"
printf '{\n  "build": %s\n}\n' "$build_number" >"$drift/build.json"
bash "$CHECK" --root "$drift" >/dev/null ||
	fail "checker rejected a valid multiline build.json"

for bad in '{"build":0}' '{"build":-1}' '{"build":"1"}' '{"build":1.5}' \
	'{"build":1,"other":2}' '{}' '[]' '{"build":1 2}' '{"build":01}' \
	'{"build":1.0}' '{"build":2100000001}' '{"build":1}{"build":1}'; do
	make_fixture "$drift"
	printf '%s\n' "$bad" >"$drift/build.json"
	expect_check_fail "invalid build.json $bad" \
		"build.json must contain a single positive integer build field" --root "$drift"
done
make_fixture "$drift"
rm "$drift/build.json"
expect_check_fail "missing build.json" "build.json is missing" --root "$drift"

# Disposable monochange 0.26.0 full-release fixture: a historical breaking
# changeset would otherwise advance the major version; the explicit 1.0.0
# changeset selects 1.0.0 and keeps both historical release notes. Prepare
# stamps version/build together without member crate churn, and a synthetic
# patch then advances to 1.0.1 build 3.
if command -v monochange >/dev/null 2>&1 &&
	[ "$(monochange --version 2>/dev/null | awk '{print $2}')" = "0.26.0" ]; then
	fixture="$TMP/monochange-fixture"
	mkdir -p "$fixture/.changeset" "$fixture/scripts"
	cp "$ROOT/monochange.toml" "$ROOT/scripts/check-release-version.sh" "$fixture/"
	cat >"$fixture/Cargo.toml" <<'EOF'
[package]
name = "openbudget_kit"
version = "0.1.0"
edition = "2024"
publish = false
EOF
	cat >"$fixture/leptoskit.toml" <<'EOF'
[app]
name = "openbudget_kit"
version = "0.1.0"

[native]
package_id = "com.openbudget.app"
EOF
	cat >"$fixture/Cargo.lock" <<'EOF'
# This file is automatically @generated by Cargo.
version = 4

[[package]]
name = "openbudget_kit"
version = "0.1.0"

[[package]]
name = "openbudget_kit_app"
version = "0.1.0"
EOF
	printf '{\n  "build": 1\n}\n' >"$fixture/build.json"
	cat >"$fixture/.changeset/zz-historical-breaking.md" <<'EOF'
---
openbudget: breaking
---

# Historical breaking change

A historical breaking change would otherwise advance the major version.
EOF
	cat >"$fixture/.changeset/zz-historical-feature-user.md" <<'EOF'
---
openbudget: user_feat
---

# Historical user feature

A historical user-visible feature stays in the release notes.
EOF
	cat >"$fixture/.changeset/zz-release-1-0-0.md" <<'EOF'
---
openbudget:
  version: "1.0.0"
---

# Set the OpenBudget 1.0.0 release version

Prepare the stable OpenBudget 1.0.0 release after the historical changesets.
EOF
	git init -q "$fixture"
	git -C "$fixture" config user.name "OpenBudget Test"
	git -C "$fixture" config user.email "test@openbudget.invalid"
	git -C "$fixture" add .
	git -C "$fixture" commit -q -m "fixture baseline"
	git -C "$fixture" update-ref refs/remotes/origin/main HEAD
	(cd "$fixture" && monochange check >"$TMP/mc-check.out") ||
		{
			cat "$TMP/mc-check.out" >&2
			fail "monochange check rejected release fixture"
		}
	(cd "$fixture" && monochange next --format json >"$TMP/mc-next.json") ||
		fail "monochange next failed in release fixture"
	[ "$(jq -r '.groups.openbudget' "$TMP/mc-next.json")" = "1.0.0" ] ||
		fail "monochange next did not honor explicit 1.0.0 version"
	[ "$(jq -r '.packages["cargo:Cargo.toml"]' "$TMP/mc-next.json")" = "1.0.0" ] ||
		fail "monochange next did not select 1.0.0 for root Cargo.toml"
	(cd "$fixture" && monochange preview --format json >"$TMP/mc-preview.json") ||
		fail "monochange preview failed in release fixture"
	[ "$(jq -r '.version' "$TMP/mc-preview.json")" = "1.0.0" ] ||
		fail "monochange preview version was not 1.0.0"
	[ "$(jq -r '.values["openbudget_kit.build"]' "$TMP/mc-preview.json")" = "2" ] ||
		fail "monochange preview build was not 2"
	jq -e '
		.changed_files | index("Cargo.toml") != null and index("Cargo.lock") != null and
		index("leptoskit.toml") != null
	' "$TMP/mc-preview.json" >/dev/null ||
		fail "monochange preview changed_files omitted synchronized version sources"
	jq -e '
		[.changelogs[].rendered? // empty] |
		any(contains("Historical breaking change")) and
		any(contains("Historical user feature"))
	' "$TMP/mc-preview.json" >/dev/null ||
		fail "monochange preview did not preserve historical release notes"
	lock_other_packages "$fixture/Cargo.lock" >"$TMP/lock-before.txt"
	(cd "$fixture" && monochange prepare --format json >"$TMP/mc-prepare.json") ||
		fail "monochange prepare failed in release fixture"
	[ "$(jq -r '.version' "$TMP/mc-prepare.json")" = "1.0.0" ] ||
		fail "monochange prepare version was not 1.0.0"
	[ "$(jq -r '.values["openbudget_kit.build"]' "$TMP/mc-prepare.json")" = "2" ] ||
		fail "monochange prepare build was not 2"
	jq -e '
		.changed_files | index("Cargo.toml") != null and index("Cargo.lock") != null and
		index("leptoskit.toml") != null and index("build.json") != null
	' "$TMP/mc-prepare.json" >/dev/null ||
		fail "monochange prepare changed_files omitted synchronized sources"
	[ "$(bash "$CHECK" --root "$fixture" --format values)" = "1.0.0 2" ] ||
		fail "prepared 1.0.0 fixture metadata did not match lockfile and app"
	lock_other_packages "$fixture/Cargo.lock" >"$TMP/lock-after.txt"
	cmp -s "$TMP/lock-before.txt" "$TMP/lock-after.txt" ||
		fail "monochange prepare changed member crate entries in Cargo.lock"

	cat >"$fixture/.changeset/zz-synthetic-patch.md" <<'EOF'
---
openbudget: fix
---

# Keep the next patch release aligned

After the 1.0.0 release, a patch change moves the version to 1.0.1.
EOF
	(cd "$fixture" && monochange next --format json >"$TMP/mc-next-patch.json") ||
		fail "monochange next failed after adding synthetic patch changeset"
	[ "$(jq -r '.groups.openbudget' "$TMP/mc-next-patch.json")" = "1.0.1" ] ||
		fail "monochange next did not propose 1.0.1 after the patch changeset"
	[ "$(jq -r '.packages["cargo:Cargo.toml"]' "$TMP/mc-next-patch.json")" = "1.0.1" ] ||
		fail "monochange next did not select 1.0.1 for root Cargo.toml"
	(cd "$fixture" && monochange preview --format json >"$TMP/mc-preview-patch.json") ||
		fail "monochange preview failed after the patch changeset"
	[ "$(jq -r '.version' "$TMP/mc-preview-patch.json")" = "1.0.1" ] ||
		fail "monochange preview version was not 1.0.1"
	[ "$(jq -r '.values["openbudget_kit.build"]' "$TMP/mc-preview-patch.json")" = "3" ] ||
		fail "monochange preview build was not 3"
	(cd "$fixture" && monochange prepare --format json >"$TMP/mc-prepare-patch.json") ||
		fail "monochange prepare failed after the patch changeset"
	[ "$(jq -r '.version' "$TMP/mc-prepare-patch.json")" = "1.0.1" ] ||
		fail "monochange prepare version was not 1.0.1"
	[ "$(jq -r '.values["openbudget_kit.build"]' "$TMP/mc-prepare-patch.json")" = "3" ] ||
		fail "monochange prepare build was not 3"
	[ "$(bash "$CHECK" --root "$fixture" --format values)" = "1.0.1 3" ] ||
		fail "prepared 1.0.1 fixture metadata did not match lockfile and app"
	lock_other_packages "$fixture/Cargo.lock" >"$TMP/lock-after-patch.txt"
	cmp -s "$TMP/lock-before.txt" "$TMP/lock-after-patch.txt" ||
		fail "monochange prepare changed member crate entries after patch"
	printf 'monochange fixture validated: explicit 1.0.0 build 2, then patch 1.0.1 build 3.\n'
else
	printf 'monochange 0.26.0 not available; skipping disposable preview/prepare fixture.\n'
fi

bash "$ROOT/tests/test_release_gate.sh"
echo "Release version synchronization tests passed."
