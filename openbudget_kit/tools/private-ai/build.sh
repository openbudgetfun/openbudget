#!/usr/bin/env bash
# Rebuilds the Tinfoil browser bridge privacy mode loads, from the exact
# versions in package-lock.json. Bump `tinfoil` in package.json, run
# `npm install`, then this script, and update VERSION below and the file name
# the app loads (`services::private_ai::BRIDGE`).
set -euo pipefail

VERSION=1.4.0
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out="$here/../../assets/private-ai/tinfoil-bridge-$VERSION.js"

cd "$here"
npm ci --ignore-scripts --no-audit --no-fund
# `zlib` is only the SDK's Node fallback; browsers use DecompressionStream.
npx esbuild entry.js \
	--bundle \
	--format=esm \
	--platform=browser \
	--minify \
	--legal-comments=eof \
	--external:zlib \
	--outfile="$out"
echo "wrote $out"
