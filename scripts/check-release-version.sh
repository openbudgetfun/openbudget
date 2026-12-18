#!/usr/bin/env bash
# Single source for parsed checked-in release metadata. Verifies that the root
# Cargo.toml version, Cargo.lock openbudget_kit entry, leptoskit.toml app
# version and build.json build counter are internally consistent. Callers use
# this after their trusted source gates instead of duplicating metadata parsers.
set -euo pipefail

usage() {
	printf 'usage: %s [--root <repo>] [--format text|values] [--expect-version <X.Y.Z>] [--expect-build <n>]\n' \
		"${BASH_SOURCE[0]}"
}

die() {
	printf 'release-version drift: %s\n' "$*" >&2
	exit 1
}

root=""
format="text"
expect_version=""
expect_build=""
while [ "$#" -gt 0 ]; do
	case "$1" in
	--root)
		[ "$#" -ge 2 ] || {
			usage >&2
			exit 2
		}
		root="$2"
		shift 2
		;;
	--format)
		[ "$#" -ge 2 ] || {
			usage >&2
			exit 2
		}
		format="$2"
		shift 2
		;;
	--expect-version)
		[ "$#" -ge 2 ] || {
			usage >&2
			exit 2
		}
		expect_version="$2"
		shift 2
		;;
	--expect-build)
		[ "$#" -ge 2 ] || {
			usage >&2
			exit 2
		}
		expect_build="$2"
		shift 2
		;;
	-h | --help)
		usage
		exit 0
		;;
	*)
		printf 'unknown argument: %s\n' "$1" >&2
		usage >&2
		exit 2
		;;
	esac
done
case "$format" in
text | values) ;;
*)
	printf 'unsupported format: %s\n' "$format" >&2
	usage >&2
	exit 2
	;;
esac

if [ -z "$root" ]; then
	root="$(git rev-parse --show-toplevel 2>/dev/null || true)"
	if [ -z "$root" ]; then
		root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
	fi
fi
root="$(cd "$root" && pwd)"

toml_value() {
	local file="$1" section="$2" key="$3"
	awk -v section="$section" -v key="$key" '
		BEGIN { in_section = 0; count = 0; value = "" }
		{
			line = $0
			sub(/\r$/, "", line)
			if (line ~ /^[[:space:]]*$/ || line ~ /^[[:space:]]*#/) next
			if (line ~ /^[[:space:]]*\[/) {
				header = line
				sub(/^[[:space:]]*\[/, "", header)
				sub(/\].*$/, "", header)
				gsub(/[[:space:]]/, "", header)
				in_section = (header == section)
				next
			}
			if (!in_section) next
			pattern = "^[[:space:]]*" key "[[:space:]]*="
			if (line ~ pattern) {
				rest = line
				sub(pattern, "", rest)
				sub(/^[[:space:]]*/, "", rest)
				if (rest !~ /^"[^"\\]*"/) exit 2
				rest = substr(rest, 2)
				end = index(rest, "\"")
				if (end == 0) exit 2
				value = substr(rest, 1, end - 1)
				tail = substr(rest, end + 1)
				if (tail !~ /^[[:space:]]*(#.*)?$/) exit 2
				count++
			}
		}
		END {
			if (count != 1) exit 3
			print value
		}
	' "$file"
}

read_lock_version() {
	awk -v want="openbudget_kit" '
		function finish() {
			if (in_pkg && pkg_name == want) {
				count++
				value = pkg_version
			}
		}
		{
			line = $0
			sub(/\r$/, "", line)
			if (line == "[[package]]") {
				finish()
				in_pkg = 1
				pkg_name = ""
				pkg_version = ""
				next
			}
			if (!in_pkg) next
			if (line ~ /^name = "/) {
				pkg_name = substr(line, 9)
				sub(/"$/, "", pkg_name)
				next
			}
			if (line ~ /^version = "/) {
				pkg_version = substr(line, 12)
				sub(/"$/, "", pkg_version)
				next
			}
		}
		END {
			finish()
			if (count != 1 || value == "") exit 1
			print value
		}
	' "$1"
}

read_build_number() {
	local file="$1" value
	value="$(
		jq -es --rawfile raw "$file" '
			if ($raw | test("^[[:space:]]*\\{[[:space:]]*\"build\"[[:space:]]*:[[:space:]]*[1-9][0-9]*[[:space:]]*\\}[[:space:]]*$")) and
			   (length == 1 and
			    (.[0] | type == "object" and
			     keys == ["build"] and
			     (.build | type == "number" and . == floor and . >= 1 and . <= 2100000000)))
			then .[0].build
			else error("invalid build.json")
			end
		' "$file" 2>/dev/null
	)" || return 1
	[ -n "$value" ] || return 1
	printf '%s\n' "$value"
}

for path in Cargo.toml Cargo.lock leptoskit.toml build.json; do
	[ -f "$root/$path" ] || die "$path is missing"
done

cargo_version="$(toml_value "$root/Cargo.toml" package version)" ||
	die "Cargo.toml is missing a single [package].version"
[[ $cargo_version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
	die "Cargo.toml [package].version must be stable X.Y.Z (got '$cargo_version')"

app_version="$(toml_value "$root/leptoskit.toml" app version)" ||
	die "leptoskit.toml is missing a single [app].version"
[[ $app_version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
	die "leptoskit.toml [app].version must be stable X.Y.Z (got '$app_version')"
[ "$app_version" = "$cargo_version" ] ||
	die "leptoskit.toml [app].version $app_version does not match root Cargo.toml [package].version $cargo_version"

lock_version="$(read_lock_version "$root/Cargo.lock")" ||
	die "Cargo.lock must contain exactly one openbudget_kit package"
[ "$lock_version" = "$cargo_version" ] ||
	die "Cargo.lock openbudget_kit version $lock_version does not match root Cargo.toml [package].version $cargo_version"

command -v jq >/dev/null 2>&1 || die "jq is required to validate build.json"
build_number="$(read_build_number "$root/build.json")" ||
	die "build.json must contain a single positive integer build field"
[[ $build_number =~ ^[1-9][0-9]*$ ]] ||
	die "build.json must contain a single positive integer build field"
if [ "${#build_number}" -gt 10 ] || { [ "${#build_number}" -eq 10 ] && [ "$build_number" -gt 2100000000 ]; }; then
	die "build.json build exceeds Android versionCode maximum"
fi

if [ -n "$expect_version" ]; then
	[[ $expect_version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] ||
		die "expected version must be stable X.Y.Z (got '$expect_version')"
	[ "$expect_version" = "$cargo_version" ] ||
		die "expected version $expect_version does not match leptoskit.toml app.version $cargo_version"
fi
if [ -n "$expect_build" ]; then
	[[ $expect_build =~ ^[1-9][0-9]*$ ]] ||
		die "expected build number must be a positive integer (got '$expect_build')"
	[ "$expect_build" = "$build_number" ] ||
		die "expected build number $expect_build does not match build.json build $build_number"
fi

case "$format" in
values)
	printf '%s %s\n' "$cargo_version" "$build_number"
	;;
text)
	printf 'Release metadata aligned: version %s, build %s.\n' "$cargo_version" "$build_number"
	;;
esac
