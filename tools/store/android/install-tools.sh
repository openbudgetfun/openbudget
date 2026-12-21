#!/usr/bin/env bash
# Installs and verifies pinned tooling for the protected OpenBudget Android
# release workflow: LeptosKit 0.5.1, MonoSecret 0.5.4, 1Password CLI 2.43.0,
# Binaryen 132, bundletool 1.18.3, Android SDK packages and the
# checksum-verified Gradle wrapper JAR. No credentials are read or written.
set -euo pipefail

LEPTOSKIT_VERSION=0.5.1
LEPTOSKIT_SHA256=436c4c0e5c511fc51cf9bb742703c5672de77754ed1ab204b417b64f3664d36f
LEPTOSKIT_URL="https://github.com/leptoskit/leptoskit/releases/download/v${LEPTOSKIT_VERSION}/leptoskit-x86_64-unknown-linux-musl-v${LEPTOSKIT_VERSION}.tar.gz"
MONOSECRET_VERSION=0.5.4
MONOSECRET_SHA256=f7e74c520b04e198f7dd93334beefe8f3e061e346831b0e344469bd58bb7f1e7
MONOSECRET_URL="https://github.com/ifiokjr/monosecret/releases/download/v${MONOSECRET_VERSION}/monosecret-x86_64-unknown-linux-gnu-v${MONOSECRET_VERSION}.tar.gz"
OP_VERSION=2.43.0
OP_SHA256=bf8618bc435d44f024459f31c7e6c55f7497dcc4f05caf0168c59edd1facc751
OP_URL="https://cache.agilebits.com/dist/1P/op2/pkg/v${OP_VERSION}/op_linux_amd64_v${OP_VERSION}.zip"
BINARYEN_VERSION=132
BINARYEN_MIN_VERSION=110
BINARYEN_SHA256_X86_64=195ddc94f9bc89f45abdabb0b9eea86023d727ba90eac8b35b80f2544fc30572
BINARYEN_SHA256_AARCH64=c58562417836c5d0493d89bdefc434933bdc097db641b483df86bcfa557a107f
BUNDLETOOL_VERSION=1.18.3
BUNDLETOOL_SHA256=a099cfa1543f55593bc2ed16a70a7c67fe54b1747bb7301f37fdfd6d91028e29
BUNDLETOOL_URL="https://github.com/google/bundletool/releases/download/${BUNDLETOOL_VERSION}/bundletool-all-${BUNDLETOOL_VERSION}.jar"
GRADLE_WRAPPER_SHA256=3b8a25775a69158b5ad2b1d17a80a88dc7b40a352a73eb27d06c612a7ce68e98
ANDROID_PLATFORM_VERSION=android-36
ANDROID_BUILD_TOOLS_VERSION=36.0.0
ANDROID_NDK_VERSION=27.1.12297006
ANDROID_CMAKE_VERSION=3.31.11
ANDROID_PACKAGES=(
	"platforms;${ANDROID_PLATFORM_VERSION}"
	"build-tools;${ANDROID_BUILD_TOOLS_VERSION}"
	"ndk;${ANDROID_NDK_VERSION}"
	"cmake;${ANDROID_CMAKE_VERSION}"
)

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$script_dir/../../.." && pwd)"
tools_dir=""
published=false

die() {
	printf '::error::%s\n' "$*" >&2
	exit 1
}

cleanup() {
	local rc=$?
	trap - EXIT
	trap - INT
	trap - TERM
	if [ "$published" != true ] && [ -n "${tools_dir:-}" ] && [ -d "$tools_dir" ]; then
		rm -rf -- "$tools_dir" || true
	fi
	exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

verify_sha256() {
	local expected="$1" path="$2" label="$3"
	if ! printf '%s  %s\n' "$expected" "$path" | sha256sum --check --status; then
		die "SHA-256 verification failed for $label"
	fi
}

# Protected review runners already have the approved toolchain. Never replace
# their pinned planner/build binary with the legacy signing-only download.
if [[ ${REVIEW_ENABLED:-false} == true ]]; then
	lk="$(command -v lk)"
	[[ $lk == "$(jq -er .lk <<<"$ANDROID_REVIEW_LOCK")" ]] || die "unapproved protected build CLI"
	verify_sha256 "$(jq -er .lk_sha256 <<<"$ANDROID_REVIEW_LOCK")" "$lk" "protected lk"
	wrapper="$root/android/gradle/wrapper/gradle-wrapper.jar"
	[[ ! -L $wrapper && ! -e $wrapper ]] || die "unexpected existing Gradle wrapper JAR"
	verify_sha256 "$GRADLE_WRAPPER_SHA256" "${lk%/*}/gradle-wrapper.jar" "protected Gradle wrapper JAR"
	install -m 0644 "${lk%/*}/gradle-wrapper.jar" "$wrapper"
	exit 0
fi

java_version="$(java -version 2>&1 || true)"
java_major="$(printf '%s\n' "$java_version" | sed -nE 's/.*version "1\.([0-9]+).*/\1/p' | head -n 1)"
if [ -z "$java_major" ]; then
	java_major="$(printf '%s\n' "$java_version" | sed -nE 's/.*version "([0-9]+).*/\1/p' | head -n 1)"
fi
case "$java_major" in
"" | *[!0-9]*) die "could not determine the installed Java version" ;;
esac
[ "$java_major" -ge 17 ] || die "Java 17 or newer is required; found Java $java_major"
command -v keytool >/dev/null 2>&1 || die "keytool is required"
command -v jarsigner >/dev/null 2>&1 || die "jarsigner is required"
command -v base64 >/dev/null 2>&1 || die "base64 is required"
command -v unzip >/dev/null 2>&1 || die "unzip is required to extract the pinned 1Password CLI"

command -v rustup >/dev/null 2>&1 || die "rustup is required to verify the pinned Rust targets"
installed_targets="$(rustup target list --installed 2>/dev/null || true)"
grep -Fxq wasm32-unknown-unknown <<<"$installed_targets" ||
	die "the pinned Rust toolchain must include wasm32-unknown-unknown"
grep -Fxq aarch64-linux-android <<<"$installed_targets" ||
	die "the pinned Rust toolchain must include aarch64-linux-android"

sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
[ -n "$sdk" ] || die "ANDROID_HOME or ANDROID_SDK_ROOT must name the Android SDK"
[ -d "$sdk" ] || die "Android SDK directory does not exist: $sdk"
sdkmanager="$sdk/cmdline-tools/latest/bin/sdkmanager"
[ -x "$sdkmanager" ] || die "sdkmanager is missing at $sdkmanager"

tools_dir="$(mktemp -d "${RUNNER_TEMP:-/tmp}/openbudget-android-tools.XXXXXXXX")" ||
	die "could not create a temporary tools directory"
chmod 700 "$tools_dir"
archive_dir="$tools_dir/archives"
extract_dir="$tools_dir/extract"
bin_dir="$tools_dir/bin"
mkdir -p "$archive_dir" "$extract_dir" "$bin_dir"

lk_archive="$archive_dir/lk.tar.gz"
curl --fail --silent --show-error --location --retry 3 \
	--proto '=https' --tlsv1.2 \
	--output "$lk_archive" "$LEPTOSKIT_URL" ||
	die "could not download pinned lk ${LEPTOSKIT_VERSION}"
verify_sha256 "$LEPTOSKIT_SHA256" "$lk_archive" "lk archive"
tar -xzf "$lk_archive" -C "$extract_dir" lk || die "could not extract pinned lk"
install -m 0755 "$extract_dir/lk" "$bin_dir/lk" || die "could not install pinned lk"
lk_version="$("$bin_dir/lk" --version 2>/dev/null || true)"
[ "$lk_version" = "leptoskit $LEPTOSKIT_VERSION" ] ||
	die "unexpected lk version: $lk_version (expected leptoskit $LEPTOSKIT_VERSION)"

monosecret_archive="$archive_dir/monosecret.tar.gz"
curl --fail --silent --show-error --location --retry 3 \
	--proto '=https' --tlsv1.2 \
	--output "$monosecret_archive" "$MONOSECRET_URL" ||
	die "could not download pinned monosecret ${MONOSECRET_VERSION}"
verify_sha256 "$MONOSECRET_SHA256" "$monosecret_archive" "monosecret archive"
tar -xzf "$monosecret_archive" -C "$extract_dir" monosecret ||
	die "could not extract pinned monosecret"
install -m 0755 "$extract_dir/monosecret" "$bin_dir/monosecret" ||
	die "could not install pinned monosecret"
monosecret_version="$("$bin_dir/monosecret" --version 2>/dev/null || true)"
[ "$monosecret_version" = "monosecret $MONOSECRET_VERSION" ] ||
	die "unexpected monosecret version: $monosecret_version (expected monosecret $MONOSECRET_VERSION)"

# MonoSecret's 1Password provider shells out to the pinned op CLI in signed jobs.
op_archive="$archive_dir/op.zip"
curl --fail --silent --show-error --location --retry 3 \
	--proto '=https' --tlsv1.2 \
	--output "$op_archive" "$OP_URL" ||
	die "could not download pinned op ${OP_VERSION}"
verify_sha256 "$OP_SHA256" "$op_archive" "op ${OP_VERSION} archive"
op_extract="$extract_dir/op"
mkdir -p "$op_extract"
unzip -q -o "$op_archive" op op.sig -d "$op_extract" ||
	die "could not extract pinned op ${OP_VERSION}"
[ -f "$op_extract/op" ] || die "pinned op archive did not contain op"
[ -f "$op_extract/op.sig" ] || die "pinned op archive did not contain op.sig"
install -m 0755 "$op_extract/op" "$bin_dir/op" || die "could not install pinned op"
install -m 0644 "$op_extract/op.sig" "$bin_dir/op.sig" ||
	die "could not install pinned op.sig"
op_version="$("$bin_dir/op" --version 2>/dev/null || true)"
[ "$op_version" = "$OP_VERSION" ] ||
	die "unexpected op version: ${op_version:-unknown} (expected $OP_VERSION)"

case "$(uname -m)" in
x86_64)
	binaryen_arch=x86_64
	binaryen_sha256="$BINARYEN_SHA256_X86_64"
	;;
aarch64 | arm64)
	binaryen_arch=aarch64
	binaryen_sha256="$BINARYEN_SHA256_AARCH64"
	;;
*) die "unsupported host architecture for pinned binaryen: $(uname -m)" ;;
esac
binaryen_url="https://github.com/WebAssembly/binaryen/releases/download/version_${BINARYEN_VERSION}/binaryen-version_${BINARYEN_VERSION}-${binaryen_arch}-linux.tar.gz"
binaryen_archive="$archive_dir/binaryen.tar.gz"
curl --fail --silent --show-error --location --retry 3 \
	--proto '=https' --tlsv1.2 \
	--output "$binaryen_archive" "$binaryen_url" ||
	die "could not download pinned binaryen ${BINARYEN_VERSION}"
verify_sha256 "$binaryen_sha256" "$binaryen_archive" "binaryen archive"
binaryen_extract="$extract_dir/binaryen"
mkdir -p "$binaryen_extract"
tar -xzf "$binaryen_archive" -C "$binaryen_extract" ||
	die "could not extract pinned binaryen"
wasm_opt_source="$binaryen_extract/binaryen-version_${BINARYEN_VERSION}/bin/wasm-opt"
[ -f "$wasm_opt_source" ] || die "pinned binaryen archive did not contain wasm-opt"
install -m 0755 "$wasm_opt_source" "$bin_dir/wasm-opt" || die "could not install wasm-opt"
wasm_opt_version="$("$bin_dir/wasm-opt" --version 2>/dev/null || true)"
case "$wasm_opt_version" in
"wasm-opt version $BINARYEN_VERSION" | "wasm-opt version $BINARYEN_VERSION "*) ;;
*) die "unexpected wasm-opt version: $wasm_opt_version (expected binaryen $BINARYEN_VERSION)" ;;
esac
binaryen_release="$(printf '%s\n' "$wasm_opt_version" | sed -nE 's/^wasm-opt version ([0-9]+).*/\1/p')"
case "$binaryen_release" in
"" | *[!0-9]*) die "wasm-opt --version did not name a binaryen release: $wasm_opt_version" ;;
esac
[ "$binaryen_release" -ge "$BINARYEN_MIN_VERSION" ] ||
	die "wasm-opt version $binaryen_release is older than required binaryen $BINARYEN_MIN_VERSION"

# Pinned bundletool inspects AAB manifests and validates bundles during signing verification.
bundletool_archive="$archive_dir/bundletool-all-${BUNDLETOOL_VERSION}.jar"
curl --fail --silent --show-error --location --retry 3 \
	--proto '=https' --tlsv1.2 \
	--output "$bundletool_archive" "$BUNDLETOOL_URL" ||
	die "could not download pinned bundletool ${BUNDLETOOL_VERSION}"
verify_sha256 "$BUNDLETOOL_SHA256" "$bundletool_archive" "bundletool ${BUNDLETOOL_VERSION} jar"
bundletool_jar="$bin_dir/bundletool-all-${BUNDLETOOL_VERSION}.jar"
install -m 0644 "$bundletool_archive" "$bundletool_jar" ||
	die "could not install pinned bundletool jar"
bundletool_version="$(java -jar "$bundletool_jar" version 2>/dev/null | tr -d '[:space:]' || true)"
[ "$bundletool_version" = "$BUNDLETOOL_VERSION" ] ||
	die "unexpected bundletool version: ${bundletool_version:-unknown} (expected $BUNDLETOOL_VERSION)"
cat >"$bin_dir/bundletool" <<EOF
#!/usr/bin/env bash
exec java -jar "$bundletool_jar" "\$@"
EOF
chmod 0755 "$bin_dir/bundletool" || die "could not install bundletool wrapper"

installed_sdk_packages() {
	"$sdkmanager" --list_installed 2>/dev/null | awk '
		index($0, "|") {
			n = split($0, cols, "|")
			if (n >= 3) {
				gsub(/ /, "", cols[1])
				if (cols[1] != "" && cols[1] != "Path" && cols[1] !~ /^-+$/) print cols[1]
			}
			next
		}
		/^[[:space:]]+[^[:space:]]+/ {
			path = $1
			gsub(/\//, ";", path)
			print path
		}
	'
}

installed_listing="$(installed_sdk_packages || true)"
missing_packages=()
for package in "${ANDROID_PACKAGES[@]}"; do
	if ! grep -Fxq -- "$package" <<<"$installed_listing"; then
		missing_packages+=("$package")
	fi
done
if [ "${#missing_packages[@]}" -gt 0 ]; then
	yes | "$sdkmanager" --licenses >/dev/null 2>&1 || true
	attempts="${ANDROID_SDK_INSTALL_ATTEMPTS:-3}"
	case "$attempts" in
	"" | *[!0-9]* | 0) die "ANDROID_SDK_INSTALL_ATTEMPTS must be a positive integer" ;;
	esac
	installed=false
	for attempt in $(seq 1 "$attempts"); do
		rm -rf -- "$sdk/.temp" "$sdk/.downloadIntermediates"
		if "$sdkmanager" --install "${missing_packages[@]}" >/dev/null 2>&1; then
			installed_listing="$(installed_sdk_packages || true)"
			left=()
			for package in "${missing_packages[@]}"; do
				if ! grep -Fxq -- "$package" <<<"$installed_listing"; then
					left+=("$package")
				fi
			done
			if [ "${#left[@]}" -eq 0 ]; then
				installed=true
				break
			fi
			missing_packages=("${left[@]}")
			printf 'Android SDK install attempt %s of %s left packages missing.\n' "$attempt" "$attempts" >&2
		fi
		if [ "$attempt" -lt "$attempts" ]; then
			sleep $((attempt * ${ANDROID_SDK_RETRY_DELAY:-10}))
		fi
	done
	[ "$installed" = true ] ||
		die "could not install pinned Android SDK packages: ${missing_packages[*]}"
fi

[ -d "$sdk/platforms/$ANDROID_PLATFORM_VERSION" ] ||
	die "Android SDK platform $ANDROID_PLATFORM_VERSION is missing"
[ -x "$sdk/build-tools/$ANDROID_BUILD_TOOLS_VERSION/apksigner" ] ||
	die "Android build-tools $ANDROID_BUILD_TOOLS_VERSION apksigner is missing"
[ -x "$sdk/build-tools/$ANDROID_BUILD_TOOLS_VERSION/aapt2" ] ||
	die "Android build-tools $ANDROID_BUILD_TOOLS_VERSION aapt2 is missing"
[ -f "$sdk/ndk/$ANDROID_NDK_VERSION/source.properties" ] ||
	die "Android NDK $ANDROID_NDK_VERSION is missing"
[ -d "$sdk/cmake/$ANDROID_CMAKE_VERSION" ] ||
	die "Android SDK cmake $ANDROID_CMAKE_VERSION is missing"

android_dir="$root/android"
wrapper="$android_dir/gradle/wrapper/gradle-wrapper.jar"
[ -d "$android_dir" ] || die "Android host directory is missing: $android_dir"
[ -x "$android_dir/gradlew" ] || die "Android Gradle wrapper script is missing or not executable in $android_dir"
if [ -L "$wrapper" ]; then
	die "Android Gradle wrapper JAR must not be a symlink"
fi
if [ -e "$wrapper" ]; then
	[ -f "$wrapper" ] || die "Android Gradle wrapper JAR is not a regular file"
	verify_sha256 "$GRADLE_WRAPPER_SHA256" "$wrapper" "Android Gradle wrapper JAR"
else
	scaffold="$tools_dir/wrapper-scaffold"
	if ! PATH="$bin_dir:$PATH" "$bin_dir/lk" new "$scaffold" --name wrapper \
		>"$tools_dir/wrapper-scaffold.log" 2>&1; then
		die "pinned lk could not scaffold the Android Gradle wrapper"
	fi
	scaffold_jar="$scaffold/android/gradle/wrapper/gradle-wrapper.jar"
	[ -f "$scaffold_jar" ] || die "pinned lk scaffold did not write the Gradle wrapper JAR"
	verify_sha256 "$GRADLE_WRAPPER_SHA256" "$scaffold_jar" "scaffolded Android Gradle wrapper JAR"
	mkdir -p "$(dirname "$wrapper")" || die "could not create the Gradle wrapper directory"
	install -m 0644 "$scaffold_jar" "$wrapper" || die "could not install the Gradle wrapper JAR"
fi

rm -rf -- "$archive_dir" "$extract_dir" "$tools_dir/wrapper-scaffold" \
	"$tools_dir/wrapper-scaffold.log"
if [ -n "${GITHUB_PATH:-}" ]; then
	printf '%s\n' "$bin_dir" >>"$GITHUB_PATH"
fi
if [ -n "${GITHUB_ENV:-}" ]; then
	printf 'ANDROID_NDK_HOME=%s\n' "$sdk/ndk/$ANDROID_NDK_VERSION" >>"$GITHUB_ENV"
fi
published=true
printf 'Pinned Android store tools verified: %s; %s; op %s; %s; bundletool %s; Gradle wrapper SHA-256; Android SDK %s, build-tools %s, NDK %s, cmake %s.\n' \
	"$lk_version" "$monosecret_version" "$op_version" "$wasm_opt_version" "$bundletool_version" \
	"$ANDROID_PLATFORM_VERSION" "$ANDROID_BUILD_TOOLS_VERSION" \
	"$ANDROID_NDK_VERSION" "$ANDROID_CMAKE_VERSION"
