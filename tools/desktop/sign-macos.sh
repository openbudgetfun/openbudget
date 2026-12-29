#!/usr/bin/env bash
# Signs the built Mac downloads with the Developer ID certificate, has Apple
# notarize them and writes the files people get: the app as .tar.gz and .dmg,
# and the command as .tar.gz for each kind of Mac. It builds nothing and runs
# nothing that was built.
#
# usage: sign-macos.sh <release|rehearse> <folder of unsigned files> <version> <output folder>
#
# The certificate and the notary key come from the environment, where
# Monosecret puts them for this one command. `rehearse` does the same with a
# certificate made for the test and stops before Apple is asked. It works in a
# pull request only and accepts no real certificate.
set -euo pipefail
# Monosecret's own key to the vault. Nothing below may have it.
unset OP_SERVICE_ACCOUNT_TOKEN

die() {
	printf '::error::sign-macos: %s\n' "$*" >&2
	exit 1
}

mode="$1" version="$3"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
from="$(cd "$2" && pwd)"
mkdir -p "$4"
out="$(cd "$4" && pwd)"
case "$mode" in
release) owner="Developer ID Application: " valid=(-v) ;;
rehearse)
	[[ ${GITHUB_EVENT_NAME:-} == pull_request ]] || die "a rehearsal belongs to a pull request"
	owner="OpenBudget rehearsal" valid=()
	;;
*) die "expected release or rehearse" ;;
esac
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "invalid version"

app_name="openbudget-app-aarch64-apple-darwin-v$version"
commands=("openbudget-aarch64-apple-darwin-v$version" "openbudget-x86_64-apple-darwin-v$version")
for name in "$app_name" "${commands[@]}"; do
	[[ -f $from/$name.tar.gz ]] || die "$name.tar.gz is missing"
	(cd "$from" && shasum --algorithm 256 --check --strict --status "$name.sha256") ||
		die "$name.sha256 does not match its files"
done

# Read once, then out of the environment of every tool below.
take() {
	local name="LEPTOSKIT_MACOS_$1"
	[[ -n ${!name:-} ]] || die "$name is missing"
	taken="${!name}"
	unset "$name"
}
take CERTIFICATE_P12 && certificate="$taken"
take CERTIFICATE_PASSWORD && certificate_password="$taken"
if [[ $mode == release ]]; then
	take NOTARY_KEY && notary_key="$taken"
	take NOTARY_KEY_ID && notary_key_id="$taken"
	take NOTARY_ISSUER && notary_issuer="$taken"
fi
unset taken LEPTOSKIT_MACOS_NOTARY_KEY LEPTOSKIT_MACOS_NOTARY_KEY_ID LEPTOSKIT_MACOS_NOTARY_ISSUER

work="$(mktemp -d "${RUNNER_TEMP:-/tmp}/openbudget-sign.XXXXXXXX")"
chmod 700 "$work"
keychain="$work/signing.keychain-db"
searched=()
clean() {
	local status=$?
	trap - EXIT
	if ((${#searched[@]})); then
		security list-keychains -d user -s "${searched[@]}" || status=1
	fi
	if [[ -e $keychain ]]; then
		security delete-keychain "$keychain" || status=1
	fi
	rm -rf -- "$work" || status=1
	exit "$status"
}
trap clean EXIT
trap 'exit 130' INT TERM

# `security` can repeat what it was given, so nothing it says is shown.
quiet() { "$@" >/dev/null 2>&1; }
umask 077
printf '%s' "$certificate" | quiet base64 -D -o "$work/certificate.p12" ||
	die "the certificate is not base64"
certificate=""
keychain_password="$(openssl rand -hex 24)"
quiet security create-keychain -p "$keychain_password" "$keychain" || die "could not make a keychain"
quiet security set-keychain-settings -lut 7200 "$keychain" || die "could not set up the keychain"
quiet security unlock-keychain -p "$keychain_password" "$keychain" || die "could not unlock the keychain"
quiet security import "$work/certificate.p12" -k "$keychain" -P "$certificate_password" -T /usr/bin/codesign ||
	die "could not import the certificate. Is its password right?"
rm "$work/certificate.p12"
certificate_password=""
quiet security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" ||
	die "could not let codesign use the certificate"
while read -r path; do
	path="${path#\"}"
	searched+=("${path%\"}")
done < <(security list-keychains -d user)
((${#searched[@]})) || die "no keychain to go back to"
quiet security list-keychains -d user -s "$keychain" "${searched[@]}" || die "could not add the keychain"

found="$(security find-identity ${valid[@]+"${valid[@]}"} -p codesigning "$keychain" |
	sed -n 's/^ *[0-9]*) \([0-9A-F]\{40\}\) "\(.*\)".*/\1 \2/p' | sort -u)"
[[ -n $found && $(wc -l <<<"$found") -eq 1 ]] || die "expected exactly one usable certificate"
read -r identity name <<<"$found"
[[ $name == "$owner"* ]] || die "expected a certificate called \"$owner...\""
echo "Signing as $name."
umask 022

# What Apple asks of each program, checked before it is asked.
signed() {
	local details
	details="$(codesign --display --verbose=4 "$1" 2>&1)"
	grep -Eq '^CodeDirectory .*flags=0x[0-9a-f]+\([a-z,]*runtime' <<<"$details" ||
		die "${1##*/} has no hardened runtime"
	grep -q '^Timestamp=' <<<"$details" || die "${1##*/} has no secure timestamp"
	grep -Fq "Authority=$name" <<<"$details" || die "${1##*/} has another signer"
}

app="$work/app/OpenBudget.app"
mkdir "$work/app" "$work/commands"
tar -xzf "$from/$app_name.tar.gz" -C "$work/app"
bash "$here/seal-macos.sh" "$app" "$identity"
signed "$app"
signed "$app/Contents/Helpers/openbudget"
for command in "${commands[@]}"; do
	mkdir "$work/commands/$command"
	tar -xzf "$from/$command.tar.gz" -C "$work/commands/$command"
	program="$work/commands/$command/openbudget"
	codesign --force --sign "$identity" --timestamp --options runtime \
		--identifier com.openbudget.cli "$program"
	codesign --verify --strict "$program"
	signed "$program"
done

# Holds the app and a link to drag it to.
mkdir "$work/disk"
ditto "$app" "$work/disk/OpenBudget.app"
ln -s /Applications "$work/disk/Applications"
dmg="$work/$app_name.dmg"
hdiutil create -quiet -volname OpenBudget -srcfolder "$work/disk" -format UDZO "$dmg"
codesign --force --sign "$identity" --timestamp "$dmg"

if [[ $mode == release ]]; then
	key="$work/notary.p8"
	(umask 077 && printf '%s\n' "$notary_key" >"$key")
	notary_key=""
	notary=(--key "$key" --key-id "$notary_key_id" --issuer "$notary_issuer")
	notarize() {
		local answer id
		answer="$(xcrun notarytool submit "$1" "${notary[@]}" --wait --timeout 45m --output-format json)" ||
			die "Apple's notary service did not take ${1##*/}"
		[[ $(jq -r .status <<<"$answer") != Accepted ]] || return 0
		id="$(jq -r '.id // empty' <<<"$answer")"
		[[ -z $id ]] || xcrun notarytool log "$id" "${notary[@]}" >&2 || true
		die "Apple did not accept ${1##*/}: $(jq -r .status <<<"$answer")"
	}
	# The disk image covers the app in it. A bare program cannot carry a
	# ticket, so macOS asks Apple about the commands instead.
	notarize "$dmg"
	ditto -c -k "$work/commands" "$work/commands.zip"
	notarize "$work/commands.zip"
	rm "$key"

	for stapled in "$app" "$dmg"; do
		xcrun stapler staple "$stapled"
		xcrun stapler validate "$stapled"
	done
	codesign --verify --strict --deep "$app"
	spctl --assess --type execute --verbose=2 "$app"
	spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
	for command in "${commands[@]}"; do
		codesign --verify --strict --check-notarization -R=notarized "$work/commands/$command/openbudget"
	done
fi

mv "$dmg" "$out"
COPYFILE_DISABLE=1 tar -czf "$out/$app_name.tar.gz" -C "$work/app" ./OpenBudget.app
for command in "${commands[@]}"; do
	tar -czf "$out/$command.tar.gz" -C "$work/commands/$command" openbudget
done
for file in "$app_name" "${commands[@]}"; do
	bash "$here/../../scripts/checksums.sh" "$out" "$file"
done
