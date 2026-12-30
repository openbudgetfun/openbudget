#!/usr/bin/env bash
# Turns the built Windows downloads into signed ones. It signs nothing itself:
# a workflow signs the files that each step names before it runs the next. It
# builds no program and runs none that was built.
#
# usage: sign-windows.sh values
#          stops unless the signing account's values are all there
#        sign-windows.sh prepare <folder of unsigned files> <version> <work folder>
#          unpacks the programs, and names them and the uninstaller for signing
#        sign-windows.sh installer <work folder> <version> <signer>
#          checks those, packs the app and names its installer for signing
#        sign-windows.sh finish <work folder> <version> <signer> <output folder>
#          checks that, packs the rest, then checks every file as it is
#          downloaded and writes the checksums
#
# <signer> is the name on the certificate. A file that is not signed in that
# name, has no timestamp or was changed since stops the step.
set -euo pipefail

die() {
	printf '::error::sign-windows: %s\n' "$*" >&2
	exit 1
}
output() { printf '%s\n' "$@" | tee -a "${GITHUB_OUTPUT:-/dev/null}"; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mode="${1:-}"

if [[ $mode == values ]]; then
	id='^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$'
	for name in AZURE_CLIENT_ID AZURE_TENANT_ID AZURE_SUBSCRIPTION_ID; do
		[[ ${!name:-} =~ $id ]] || die "$name is missing or is not an ID. See docs/store/desktop-signing.md."
	done
	[[ ${WINDOWS_SIGNING_ENDPOINT:-} =~ ^https://[a-z0-9]+\.codesigning\.azure\.net/?$ ]] ||
		die "WINDOWS_SIGNING_ENDPOINT must be the address of the account's region"
	for name in WINDOWS_SIGNING_ACCOUNT WINDOWS_SIGNING_PROFILE; do
		[[ ${!name:-} =~ ^[A-Za-z][A-Za-z0-9-]+$ ]] || die "$name is missing or is not a name Azure allows"
	done
	[[ -n ${WINDOWS_SIGNER_NAME:-} ]] || die "WINDOWS_SIGNER_NAME is missing"
	output "signer=$WINDOWS_SIGNER_NAME"
	exit
fi

version="$3"
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "invalid version"
app_name="openbudget-app-x86_64-pc-windows-msvc-v$version"
commands=("openbudget-aarch64-pc-windows-msvc-v$version" "openbudget-x86_64-pc-windows-msvc-v$version")

# <file>... as the next step's `files`, in the form Windows tools take.
name_for_signing() { output "files<<END" "$(cygpath -aw "$@")" END; }
check() { # <signer> <file>...
	local signer="$1" files
	shift
	mapfile -t files < <(cygpath -aw "$@")
	pwsh -NoProfile -File "$(cygpath -w "$here/check-signatures.ps1")" -Signer "$signer" "${files[@]}"
}
# The app in its .zip and its installer, made as they are without signing.
pack_app() { # <output folder>
	UNINSTALLER="$work/uninstaller" bash "$here/archive.sh" windows "$work/app" "$app_name" "$1"
}
programs() { # what the first signature is for
	printf '%s\n' "$work/app/OpenBudgetApp.exe" "$work/app/openbudget.exe" "$work/uninstaller.exe"
	printf "$work/commands/%s/openbudget.exe\n" "${commands[@]}"
}

case "$mode" in
prepare)
	from="$(cd "$2" && pwd)"
	mkdir -p "$4"
	work="$(cd "$4" && pwd)"
	[[ -z $(ls -A "$work") ]] || die "the work folder is not empty"
	for name in "$app_name" "${commands[@]}"; do
		(cd "$from" && sha256sum --check --strict --status "$name.sha256") ||
			die "$name.sha256 does not match its files"
	done
	mkdir "$work/app" "$work/uninstaller"
	7z x -bso0 "-o$(cygpath -w "$work/app")" "$from/$app_name.zip"
	# A program that joins the app later must be signed here too.
	found="$(cd "$work/app" && find . -iname '*.exe' -o -iname '*.dll' | LC_ALL=C sort)"
	[[ $found == $'./OpenBudgetApp.exe\n./openbudget.exe' ]] || die "unexpected programs in the app: $found"
	for name in "${commands[@]}"; do
		mkdir -p "$work/commands/$name"
		tar -xzf "$from/$name.tar.gz" -C "$work/commands/$name"
		[[ $(ls "$work/commands/$name") == openbudget.exe ]] || die "unexpected files in $name.tar.gz"
	done

	# Inno Setup puts the uninstaller inside the installer. Without a signature
	# for it, Inno Setup leaves it in this folder to be signed and stops.
	if said="$(pack_app "$work/unsigned" 2>&1)"; then
		die "Inno Setup asked for no signed uninstaller"
	fi
	uninstaller=("$work"/uninstaller/uninst-*.e??)
	[[ ${#uninstaller[@]} == 1 && -f ${uninstaller[0]} ]] || die "Inno Setup stopped for another reason: $said"
	cp "${uninstaller[0]}" "$work/uninstaller.exe"
	mapfile -t files < <(programs)
	name_for_signing "${files[@]}"
	;;
installer)
	work="$(cd "$2" && pwd)"
	mapfile -t files < <(programs)
	check "$4" "${files[@]}"
	uninstaller=("$work"/uninstaller/uninst-*.e??)
	cp "$work/uninstaller.exe" "${uninstaller[0]}"
	pack_app "$work/signed"
	name_for_signing "$work/signed/$app_name.exe"
	;;
finish)
	work="$(cd "$2" && pwd)"
	mkdir -p "$5"
	out="$(cd "$5" && pwd)"
	mv "$work/signed/$app_name".{exe,zip} "$out"
	for name in "${commands[@]}"; do
		tar -czf "$out/$name.tar.gz" -C "$work/commands/$name" openbudget.exe
		(cd "$work/commands/$name" && 7z a -bso0 "$(cygpath -w "$out/$name.zip")" ./openbudget.exe)
	done

	# From the files people download, not from what they were made of.
	files=("$out/$app_name.exe")
	unpacked="$work/unpacked"
	for file in "$out"/*.zip "$out"/*.tar.gz; do
		folder="$unpacked/$(basename "$file")"
		mkdir -p "$folder"
		case "$file" in
		*.zip) 7z x -bso0 "-o$(cygpath -w "$folder")" "$file" ;;
		*) tar -xzf "$file" -C "$folder" ;;
		esac
	done
	while read -r file; do files+=("$file"); done < <(find "$unpacked" -iname '*.exe' | LC_ALL=C sort)
	# The installer, two programs in the app, and two archives for each command.
	[[ ${#files[@]} == 7 ]] || die "expected 7 programs to check, not ${#files[@]}"
	check "$4" "${files[@]}"
	for name in "$app_name" "${commands[@]}"; do
		bash "$here/../../scripts/checksums.sh" "$out" "$name"
	done
	;;
*) die "expected values, prepare, installer or finish" ;;
esac
