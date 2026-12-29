#!/usr/bin/env bash
# Signs the Mac downloads with a certificate made here, through the same script
# as a release. It is for a pull request's own Mac and asks Apple for nothing
# but the time.
#
# usage: rehearse-signing.sh refuse <folder of unsigned files>
#          a wrong password stops it, with nothing written
#        rehearse-signing.sh sign <folder of unsigned files> <output folder>
#
# The folder holds the app and the Apple silicon command. The Intel one is
# built on another computer, so a program made here takes its place.
set -euo pipefail

mode="$1" from="$2"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
sums=("$from"/openbudget-app-*.sha256)
version="$(basename "${sums[0]}" .sha256)"
version="${version##*-v}"

made="$(mktemp -d)"
trap 'rm -rf -- "$made"' EXIT
cat >"$made/request" <<'REQUEST'
[req]
distinguished_name = name
x509_extensions = use
prompt = no
[name]
CN = OpenBudget rehearsal
[use]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
REQUEST
# macOS's own openssl writes the kind of .p12 that Keychain Access exports.
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -config "$made/request" \
	-keyout "$made/key.pem" -out "$made/certificate.pem" 2>/dev/null
password="$(/usr/bin/openssl rand -hex 16)"
/usr/bin/openssl pkcs12 -export -inkey "$made/key.pem" -in "$made/certificate.pem" \
	-passout "pass:$password" -out "$made/certificate.p12"

cp -R "$from" "$made/unsigned"
intel="openbudget-x86_64-apple-darwin-v$version"
echo 'int main(void) { return 0; }' | cc -arch x86_64 -x c - -o "$made/openbudget"
tar -czf "$made/unsigned/$intel.tar.gz" -C "$made" openbudget
bash "$here/../../scripts/checksums.sh" "$made/unsigned" "$intel"

before="$(security list-keychains -d user)"
rehearse() { # <password> <output folder>
	local certificate
	certificate="$(base64 -i "$made/certificate.p12")"
	LEPTOSKIT_MACOS_CERTIFICATE_P12="$certificate" LEPTOSKIT_MACOS_CERTIFICATE_PASSWORD="$1" \
		bash "$here/sign-macos.sh" rehearse "$made/unsigned" "$version" "$2"
}
case "$mode" in
refuse)
	if said="$(rehearse wrong "$made/refused" 2>&1)"; then
		echo "::error::a wrong password was accepted" >&2
		exit 1
	fi
	grep -Fq 'could not import the certificate' <<<"$said" || {
		echo "::error::it stopped for another reason: $said" >&2
		exit 1
	}
	[[ -z $(ls "$made/refused") ]]
	echo "A wrong password is refused and nothing is written."
	;;
sign) rehearse "$password" "$3" ;;
*)
	echo "rehearse-signing: expected refuse or sign" >&2
	exit 1
	;;
esac
[[ $(security list-keychains -d user) == "$before" ]]
echo "The keychains are as they were."
