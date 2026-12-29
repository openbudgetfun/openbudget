#!/usr/bin/env bash
# Runs the release path of the Mac signing against stand-ins for Apple's tools.
# It proves the order, the refusals and the clean-up, not that Apple agrees.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export FIXTURE="$tmp" RUNNER_TEMP="$tmp/runner"
mkdir -p "$tmp/bin" "$tmp/unsigned" "$tmp/runner"
# The first tool the script runs: the key to the vault must be gone by then.
cat >"$tmp/bin/dirname" <<MOCK
#!/bin/bash
[[ -z \${OP_SERVICE_ACCOUNT_TOKEN+set} ]] || echo dirname >>"$tmp/leaked"
exec "$(command -v dirname)" "\$@"
MOCK
chmod +x "$tmp/bin/dirname"
export PATH="$tmp/bin:$PATH"

# Each tool notes its call, and that no secret reached its environment.
cat >"$tmp/bin/tool" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
tool="${0##*/}"
line="$tool $*"
printf '%s\n' "${line//$RUNNER_TEMP\/openbudget-sign.????????/WORK}" >>"$FIXTURE/calls"
if env | grep -Eq '^(LEPTOSKIT_MACOS_|OP_SERVICE_ACCOUNT_TOKEN)'; then
	echo "$tool" >>"$FIXTURE/leaked"
fi
case "$tool $1" in
"base64 -D") cat >"$3" ;;
"security create-keychain") touch "${@: -1}" ;;
"security delete-keychain") rm "$2" ;;
"security list-keychains") if (($# == 3)); then echo '    "/Users/runner/Library/Keychains/login.keychain-db"'; fi ;;
"security find-identity") cat "$FIXTURE/identities" ;;
"security import") [[ $* == *"-P right "* ]] ;;
"file "*) for f in "$@"; do case "$f" in */App | */openbudget | */extra) echo "$f: Mach-O 64-bit executable arm64" ;; *) echo "$f: XML" ;; esac; done ;;
"codesign --display") cat "$FIXTURE/details" >&2 ;;
"ditto -c") touch "${@: -1}" ;;
"ditto "*) cp -R "$1" "$2" ;;
"hdiutil create") touch "${@: -1}" ;;
"xcrun notarytool")

	if [[ $2 == submit ]]; then cat "$FIXTURE/answer"; else echo "the log from Apple"; fi
	;;
"xcrun stapler") [[ ! -e $FIXTURE/no-ticket ]] ;;
"spctl --assess") [[ ! -e $FIXTURE/refused ]] ;;
esac
MOCK
chmod +x "$tmp/bin/tool"
for tool in base64 security file codesign ditto hdiutil xcrun spctl; do
	ln -s tool "$tmp/bin/$tool"
done

app="$tmp/app/OpenBudget.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers"
echo app >"$app/Contents/MacOS/App"
echo command | tee "$app/Contents/Helpers/openbudget" >"$tmp/app/openbudget"
echo plist >"$app/Contents/Info.plist"
pack() {
	tar -czf "$tmp/unsigned/openbudget-app-aarch64-apple-darwin-v1.0.0.tar.gz" -C "$tmp/app" ./OpenBudget.app
	for target in aarch64 x86_64; do
		tar -czf "$tmp/unsigned/openbudget-$target-apple-darwin-v1.0.0.tar.gz" -C "$tmp/app" openbudget
	done
	for name in openbudget-app-aarch64 openbudget-aarch64 openbudget-x86_64; do
		bash "$root/scripts/checksums.sh" "$tmp/unsigned" "$name-apple-darwin-v1.0.0" >/dev/null
	done
}
pack

identity='  1) 0123456789ABCDEF0123456789ABCDEF01234567 "Developer ID Application: Example (TEAM123456)"'
good() {
	printf '%s\n     1 valid identities found\n' "$identity" >"$tmp/identities"
	cat >"$tmp/details" <<-'DETAILS'
		CodeDirectory v=20500 size=1 flags=0x10000(runtime) hashes=1+7 location=embedded
		Authority=Developer ID Application: Example (TEAM123456)
		Timestamp=29 Dec 2026 at 12:00:00
	DETAILS
	echo '{"id":"n-1","status":"Accepted"}' >"$tmp/answer"
	rm -f "$tmp/no-ticket" "$tmp/refused"
}
sign() { # [NAME=value...]
	: >"$tmp/calls"
	rm -rf "$tmp/signed" "$tmp/leaked"
	env LEPTOSKIT_MACOS_CERTIFICATE_P12=s3cret-p12 LEPTOSKIT_MACOS_CERTIFICATE_PASSWORD=right \
		LEPTOSKIT_MACOS_NOTARY_KEY=s3cret-key LEPTOSKIT_MACOS_NOTARY_KEY_ID=KEY1 \
		LEPTOSKIT_MACOS_NOTARY_ISSUER=issuer-1 OP_SERVICE_ACCOUNT_TOKEN=s3cret-token "$@" \
		bash "$root/tools/desktop/sign-macos.sh" "${mode:-release}" "$tmp/unsigned" 1.0.0 "$tmp/signed"
}
# Whatever happens, the keychain and every key file are gone, and no secret was
# shown or passed on.
clean() {
	[[ -z $(ls -A "$tmp/runner") && ! -e $tmp/leaked ]]
	if grep -q s3cret "$tmp/calls" "$tmp/said"; then exit 1; fi
	if grep -q '^security create-keychain' "$tmp/calls"; then
		grep -q '^security delete-keychain' "$tmp/calls"
	fi
}
reject() { # <what it says> [NAME=value...]
	if sign "${@:2}" >"$tmp/said" 2>&1; then
		echo "Unexpected success, expected: $1" >&2
		exit 1
	fi
	grep -Fq -- "$1" "$tmp/said" || {
		cat "$tmp/said" >&2
		exit 1
	}
	[[ -z $(ls -A "$tmp/signed" 2>/dev/null) ]]
	clean
}

good
sign >"$tmp/said" 2>&1 || {
	cat "$tmp/said" >&2
	exit 1
}
clean
[[ $(ls "$tmp/signed") == "$(printf '%s\n' \
	openbudget-aarch64-apple-darwin-v1.0.0.{sha256,sha512,tar.gz} \
	openbudget-app-aarch64-apple-darwin-v1.0.0.{dmg,sha256,sha512,tar.gz} \
	openbudget-x86_64-apple-darwin-v1.0.0.{sha256,sha512,tar.gz})" ]]
(cd "$tmp/signed" && sha256sum --check --quiet --strict ./*.sha256)
# Every program, from the inside out, and Apple only after all of them.
order="$(grep -E '^(codesign --force|xcrun|spctl)' "$tmp/calls")"
diff - <(printf '%s\n' "$order") <<ORDER
codesign --force --sign 0123456789ABCDEF0123456789ABCDEF01234567 --timestamp --options runtime --identifier com.openbudget.cli WORK/app/OpenBudget.app/Contents/Helpers/openbudget
codesign --force --sign 0123456789ABCDEF0123456789ABCDEF01234567 --timestamp --options runtime --entitlements $root/tools/desktop/macos.entitlements WORK/app/OpenBudget.app
codesign --force --sign 0123456789ABCDEF0123456789ABCDEF01234567 --timestamp --options runtime --identifier com.openbudget.cli WORK/commands/openbudget-aarch64-apple-darwin-v1.0.0/openbudget
codesign --force --sign 0123456789ABCDEF0123456789ABCDEF01234567 --timestamp --options runtime --identifier com.openbudget.cli WORK/commands/openbudget-x86_64-apple-darwin-v1.0.0/openbudget
codesign --force --sign 0123456789ABCDEF0123456789ABCDEF01234567 --timestamp WORK/openbudget-app-aarch64-apple-darwin-v1.0.0.dmg
xcrun notarytool submit WORK/openbudget-app-aarch64-apple-darwin-v1.0.0.dmg --key WORK/notary.p8 --key-id KEY1 --issuer issuer-1 --wait --timeout 45m --output-format json
xcrun notarytool submit WORK/commands.zip --key WORK/notary.p8 --key-id KEY1 --issuer issuer-1 --wait --timeout 45m --output-format json
xcrun stapler staple WORK/app/OpenBudget.app
xcrun stapler validate WORK/app/OpenBudget.app
xcrun stapler staple WORK/openbudget-app-aarch64-apple-darwin-v1.0.0.dmg
xcrun stapler validate WORK/openbudget-app-aarch64-apple-darwin-v1.0.0.dmg
spctl --assess --type execute --verbose=2 WORK/app/OpenBudget.app
spctl --assess --type open --context context:primary-signature --verbose=2 WORK/openbudget-app-aarch64-apple-darwin-v1.0.0.dmg
ORDER

for name in CERTIFICATE_P12 CERTIFICATE_PASSWORD NOTARY_KEY NOTARY_KEY_ID NOTARY_ISSUER; do
	reject "LEPTOSKIT_MACOS_$name is missing" "LEPTOSKIT_MACOS_$name="
done
reject 'could not import the certificate' LEPTOSKIT_MACOS_CERTIFICATE_PASSWORD=wrong
echo '     0 valid identities found' >"$tmp/identities"
reject 'expected exactly one usable certificate'
printf '%s\n' "$identity" "${identity//0123/9999}" >"$tmp/identities"
reject 'expected exactly one usable certificate'
for name in 'Apple Distribution: Example (TEAM123456)' 'OpenBudget rehearsal'; do
	printf '  1) 0123456789ABCDEF0123456789ABCDEF01234567 "%s"\n' "$name" >"$tmp/identities"
	reject 'expected a certificate called "Developer ID Application: '
done
good
for detail in 's/runtime/none/=has no hardened runtime' '/^Timestamp/d=has no secure timestamp' \
	's/Example/Other/=has another signer'; do
	sed -i.kept "${detail%=*}" "$tmp/details"
	reject "${detail##*=}"
	good
done
echo '{"id":"n-2","status":"Invalid"}' >"$tmp/answer"
reject 'the log from Apple'
grep -q 'did not accept openbudget-app-aarch64-apple-darwin-v1.0.0.dmg: Invalid' "$tmp/said"
good
for stop in no-ticket refused; do
	touch "$tmp/$stop"
	reject ''
	good
done

# A rehearsal belongs to a pull request and takes no real certificate.
mode=rehearse reject 'a rehearsal belongs to a pull request' GITHUB_EVENT_NAME=workflow_run
mode=rehearse reject 'expected a certificate called "OpenBudget rehearsal' GITHUB_EVENT_NAME=pull_request

# A program that nobody signs, or a file that is not what was built.
echo extra >"$app/Contents/Helpers/extra"
pack
reject 'unexpected programs in the app'
rm "$app/Contents/Helpers/extra"
pack
echo changed >>"$tmp/unsigned/openbudget-x86_64-apple-darwin-v1.0.0.tar.gz"
reject 'does not match its files'
echo "Mac signing tests passed."
