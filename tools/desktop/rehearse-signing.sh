#!/usr/bin/env bash
# Signs the Mac downloads with a certificate made here, through the same script
# as a release. It is for a pull request's own Mac and asks Apple for nothing
# but the time.
#
# usage: rehearse-signing.sh <folder of unsigned files> <output folder>
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
sums=("$1"/openbudget-app-*.sha256)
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

before="$(security list-keychains -d user)"
rehearse() {
	local certificate
	certificate="$(base64 -i "$made/certificate.p12")"
	LEPTOSKIT_MACOS_CERTIFICATE_P12="$certificate" LEPTOSKIT_MACOS_CERTIFICATE_PASSWORD="$1" \
		bash "$here/sign-macos.sh" rehearse "$2" "$version" "$3"
}
if rehearse wrong "$1" "$made/refused"; then
	echo "::error::a wrong password was accepted" >&2
	exit 1
fi
[[ -z $(ls "$made/refused") ]]
rehearse "$password" "$1" "$2"
[[ $(security list-keychains -d user) == "$before" ]]
echo "The keychains are as they were."
