#!/usr/bin/env bash
# Private Android custody and review. Only the submit step receives a provider token.
set -euo pipefail
umask 077
store="${1:?expected store}"
phase="${2:?expected phase}"
token="${OP_SERVICE_ACCOUNT_TOKEN:-}"
export -n token
unset OP_SERVICE_ACCOUNT_TOKEN
if [[ $phase != submit && -n $token ]] ||
	[[ -n ${!LEPTOSKIT_PUBLISH_@} || -n ${!LEPTOSKIT_ANDROID_@} ||
		-n ${!PLAY_KEY@} || -n ${!SOLANA_KEY@} || -n ${GH_TOKEN:-} ]]; then
	echo "Unexpected ambient credentials" >&2
	exit 1
fi
# shellcheck source=tools/store/android/release.sh
source "$(dirname "${BASH_SOURCE[0]}")/release.sh"

digest() { sha256sum "$@" | cut -d' ' -f1; }
absent() { [[ ! -e $1 && ! -L $1 ]]; }
private_dir() { [[ -d $1 && ! -L $1 && $(stat -c %a "$1") == 700 ]]; }
matches() { [[ -f $1 && ! -L $1 ]] && printf '%s\n' "$2" | cmp -s - "$1"; }

# Both protected environments pin the same immutable tool and storage manifest.
field() {
	jq -er --arg key "$1" '.[$key] | select(type == "string" and test("\\S") and
		(test("[[:cntrl:]]") | not))' <<<"$ANDROID_REVIEW_LOCK" || die "invalid lock field $1"
}
hex() { [[ $1 =~ ^[a-f0-9]{64}$ && ! $1 =~ ^0+$ ]] || die "invalid SHA-256 pin"; }
locked_binary() {
	hex "$2"
	[[ $1 == /* && -x $1 && -f $1 && $(realpath "$1") == "$1" &&
		$1 != "$root/"* && $1 != "$RUNNER_TEMP/"* &&
		$3 =~ ^[a-f0-9]{40}$ && ! $3 =~ ^0+$ && $(digest "$1") == "$2" ]] ||
		die "untrusted runner binary or revision"
}

load_lock() {
	jq -es 'length == 1 and (.[0] | type == "object")' <<<"${ANDROID_REVIEW_LOCK:-}" >/dev/null ||
		die "missing protected runner lock"
	lk="$(field lk)"
	locked_binary "$lk" "$(field lk_sha256)" "$(field lk_revision)"
	volume="$(field root)"
	local pin
	pin="$(field volume_id)"
	[[ $volume == /* && $volume != / && $volume != "$root" && $volume != "$root/"* &&
		$volume != "$RUNNER_TEMP" && $volume != "$RUNNER_TEMP/"* &&
		-d $volume && $(realpath "$volume") == "$volume" && $pin =~ ^[a-f0-9]{32}$ ]] ||
		die "unsafe private volume"
	local device parent
	device="$(stat -c %d "$volume")"
	parent="$(stat -c %d "$volume/..")"
	[[ $device =~ ^[0-9]+$ && $parent =~ ^[0-9]+$ && $device != "$parent" ]] &&
		matches "$volume/.openbudget-android-volume" "$pin" || die "missing or mismatched private mount"
	upload="$(field play_upload_sha256)"
	hex "$upload"
	case "$store" in
	play)
		ext=aab
		distribution=google-play
		cert="$upload"
		consent=production-existing:managed-publishing-on:declarations-confirmed
		;;
	solana)
		ext=apk
		distribution=solana-dapp-store
		cert="$(field certificate_sha256)"
		app_signing="$(field play_app_signing_sha256)"
		hex "$cert"
		hex "$app_signing"
		[[ $cert != "$upload" && $cert != "$app_signing" ]] || die "Solana must use a separate certificate"
		mint="$(field app_mint)"
		publisher="$(field publisher)"
		notes="$(field whats_new)"
		publisher_bin="$(field publisher_bin)"
		publisher_sha="$(field publisher_sha256)"
		publisher_version="$(field publisher_version)"
		publisher_revision="$(field publisher_revision)"
		locked_binary "$publisher_bin" "$publisher_sha" "$publisher_revision"
		[[ $mint =~ ^[1-9A-HJ-NP-Za-km-z]{32,44}$ && $publisher =~ ^[1-9A-HJ-NP-Za-km-z]{32,44}$ &&
			$publisher_version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "invalid Solana publisher, version or mint"
		consent=first-listing:kyb:wallet-funded:spend-approved:app-nft:release-approved:public-on-approval
		;;
	*) die "unknown Android store" ;;
	esac
}

check_source() {
	[[ ${REVIEW_ENABLED:-} == true && ${LK_RELEASE_PLAN:-} == true &&
		${GITHUB_REPOSITORY:-} == openbudgetfun/openbudget && ${GITHUB_REF:-} == refs/heads/main &&
		${GITHUB_EVENT_NAME:-} == workflow_run ]] || die "requires opted-in automatic release and plan"
	jq -e --arg sha "$EXPECTED_SHA" --arg repo "$GITHUB_REPOSITORY" '
		.action == "completed" and .repository.full_name == $repo and
		(.workflow_run | .path == ".github/workflows/release.yml" and .event == "push"
			and .conclusion == "success" and .head_branch == "main" and .head_sha == $sha
			and .head_repository.full_name == $repo and .repository.full_name == $repo)
	' "$GITHUB_EVENT_PATH" >/dev/null || die "invalid release origin"
	verify_source "$EXPECTED_SHA" workflow_run
	build_number="$BUILD_NUMBER"
	[[ $app_version == "$EXPECTED_VERSION" && $configured_build_number == "$build_number" ]] ||
		die "unexpected version or build"
	tree="$(git rev-parse --verify 'HEAD^{tree}')"
	load_lock
	approval="$store:$tree:$PACKAGE_ID:$app_version:$build_number:$(printf '%s' "$ANDROID_REVIEW_LOCK" | digest)"
	binding="$approval:$EXPECTED_SHA"
	# A replacement tree must conflict with the original versionCode reservation.
	slot="$volume/$store-$PACKAGE_ID-$build_number"
	custody="$slot/custody"
	artifact="$custody/signed.$ext"
	attempt="$slot/attempted"
	state="$attempt/state"
	case "$phase" in
	check | capture)
		[[ ${ANDROID_REVIEW_CAPTURE:-} == "$approval" ]] || die "capture not approved for this tree and lock"
		;;
	preflight | submit)
		local expires="${ANDROID_REVIEW_DECLARATIONS:-}" now
		expires="${expires##*:}"
		now="$(date +%s)"
		[[ $expires =~ ^[1-9][0-9]{9}$ && $expires -gt $now && $expires -le $((now + 604800)) &&
			$ANDROID_REVIEW_DECLARATIONS == "$approval:$consent:$expires" ]] ||
			die "missing, expired or mismatched owner declarations"
		;;
	*) die "unknown review phase" ;;
	esac
}

check_plan() {
	local input="$secret_dir/plan.json"
	jq -n --arg distribution "$distribution" --arg commit "$EXPECTED_SHA" --arg version "$app_version" \
		--argjson build "$build_number" '
		{app_id:"com.openbudget.app", target:"android", platform:"android", distribution:$distribution,
		 intent:"bootstrap", candidate:{commit:$commit, version:$version, build:$build}, shipped:null}' >"$input"
	"$lk" release plan --input "$input" | jq -es --slurpfile request "$input" '
		length == 1 and (.[0] | .route == "store" and (.release_id | type == "string" and test("\\S"))
		and has("shipped") and ({app_id,target,platform,distribution,intent,shipped,
			candidate:(.candidate | {commit,version,build})} == $request[0]))
	' >/dev/null || die "planner rejected the exact Android store release"
}

verify_artifact() {
	if [[ $store == play ]]; then
		verify_aab "$artifact" "$cert" jarsigner keytool
	else
		command -v aapt >/dev/null && command -v apksigner >/dev/null || die "missing Android review tools"
		verify_apk "$artifact" "$cert"
	fi
}

read_custody() {
	private_dir "$custody" && [[ -s $artifact && -f $artifact && ! -L $artifact ]] ||
		die "missing private artifact"
	sha="$(digest "$artifact")"
	hex "$sha"
	identity="$binding:$sha"
	matches "$custody/identity" "$identity" || die "private artifact digest or provenance mismatch"
}

capture() {
	local name="openbudget-$app_version-build-$build_number-release.$ext" stage="$root/$STAGE_REL"
	local file="$stage/$name"
	absent "$attempt" && absent "$slot/submitted" && [[ -f $file && -s $file && ! -L $file &&
		$(realpath "$file") == "$file" ]] || die "unsafe artifact or prior submission"
	sha="$(digest "$file")"
	hex "$sha"
	matches "$stage/SHA256SUMS" "$sha  $name" || die "invalid signed artifact checksum"
	mkdir "$custody" || die "refusing to replace private bytes"
	cp "$file" "$artifact"
	chmod 400 "$artifact"
	[[ $(digest "$artifact") == "$sha" ]] || die "private copy changed"
	verify_artifact
	printf '%s\n' "$binding:$sha" >"$custody/identity"
	chmod 400 "$custody/identity"
}

check_source
secret_dir="$(mktemp -d "${RUNNER_TEMP:?}/android-review.XXXXXXXX")"
if [[ $phase == check || $phase == preflight ]]; then check_plan; fi
if [[ $phase == check ]] && absent "$slot"; then
	mkdir "$slot"
	printf '%s\n' "$binding" >"$slot/source"
	chmod 400 "$slot/source"
fi
private_dir "$slot" && matches "$slot/source" "$binding" || die "missing or conflicting private release binding"
if [[ $phase == check ]]; then
	if absent "$custody"; then
		absent "$attempt" && absent "$slot/submitted" || die "refusing to replace attempted artifact"
		echo sign=true >>"$GITHUB_OUTPUT"
	else
		read_custody
		echo sign=false >>"$GITHUB_OUTPUT"
	fi
	exit 0
elif [[ $phase == capture ]]; then
	capture
	exit 0
fi

read_custody
mode=submit
if ! absent "$attempt"; then
	private_dir "$attempt" && private_dir "$state" && matches "$attempt/identity" "$identity" ||
		die "incomplete or mismatched submission attempt"
	if matches "$slot/submitted" "$identity"; then
		echo "Already submitted. Skipping credentials and upload."
		exit 0
	fi
	mode=resume
fi
absent "$slot/submitted" || die "inconsistent submission record"
receipt="$(printf '%s' "${GITHUB_RUN_ID:?}:${GITHUB_RUN_ATTEMPT:?}:$mode:$identity:$ANDROID_REVIEW_DECLARATIONS" | digest)"

# The normal project never enables default publication. Only the artifact
# subcommand sees this disposable config, with an absolute path to the bytes.
cp "$root/leptoskit.toml" "$secret_dir/leptoskit.toml"
cp "$root/build.json" "$secret_dir/build.json"
if [[ $store == play ]]; then
	command -v bundletool >/dev/null && command -v jarsigner >/dev/null || die "missing Play verification tools"
	printf '\n[publish.play]\ntrack = "production"\n' >>"$secret_dir/leptoskit.toml"
	args=(publish play-artifact --artifact "$artifact" --sha256 "$sha" --bundle-id "$PACKAGE_ID"
		--marketing-version "$app_version" --build-number "$build_number")
	preflight=("${args[@]}" --preflight --track production)
	submit=("${args[@]}" --submit --track production --declarations-confirmed --managed-publishing-confirmed --state-dir "$state")
	include=(--include LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT)
else
	args=(--artifact "$artifact" --package "$PACKAGE_ID" --version-name "$app_version" --version-code "$build_number"
		--sha256 "$sha" --certificate-sha256 "$cert" --play-upload-sha256 "$upload"
		--play-app-signing-sha256 "$app_signing" --app-mint "$mint" --publisher "$publisher" --whats-new "$notes")
	preflight=(publish solana-artifact --preflight "${args[@]}")
	submit=(publish solana-artifact --submit)
	if [[ $mode == resume ]]; then submit+=(--resume); fi
	submit+=("${args[@]}" --state-dir "$state" --publisher-bin "$publisher_bin" --publisher-sha256 "$publisher_sha"
		--publisher-version "$publisher_version" --publisher-revision "$publisher_revision"
		--first-listing-confirmed --kyb-confirmed --wallet-funded --spend-approved --app-nft-confirmed
		--release-approved --public-on-approval-confirmed)
	include=(--include LEPTOSKIT_PUBLISH_SOLANA_API_KEY --include LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR)
fi
if [[ $phase == preflight ]]; then
	verify_artifact
	(cd "$secret_dir" && LEPTOSKIT_APP_TARGET=android "$lk" "${preflight[@]}") >/dev/null 2>&1 ||
		die "credential-free store preflight failed"
	echo "receipt=$receipt" >>"$GITHUB_OUTPUT"
	exit 0
fi
[[ -n $token && ${REVIEW_RECEIPT:-} == "$receipt" ]] || die "missing matching preflight or provider token"
if [[ $store == play && $mode == resume ]]; then submit+=(--resume); fi

# Claim only after credential resolution. No token, key or JSON goes in argv.
# The child validates JSON over stdin with the credential environment cleared.
# shellcheck disable=SC2016
OP_SERVICE_ACCOUNT_TOKEN="$token" monosecret --file "$script_dir/monosecret.toml" \
	--reason "OpenBudget $store review $mode $EXPECTED_SHA build $build_number" run --profile "${store}_review" \
	"${include[@]}" -- env -u OP_SERVICE_ACCOUNT_TOKEN bash -euo pipefail -c '
		store=$1 work=$2 attempt=$3 mode=$4 identity=$5
		shift 5
		cd "$work"
		(
			account=${LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT:-}
			key=${LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR:-}
			api=${LEPTOSKIT_PUBLISH_SOLANA_API_KEY:-}
			unset LEPTOSKIT_PUBLISH_PLAY_SERVICE_ACCOUNT LEPTOSKIT_PUBLISH_SOLANA_KEYPAIR LEPTOSKIT_PUBLISH_SOLANA_API_KEY
			if [[ $store == play ]]; then
				[[ -z $key && -z $api ]]
				printf "%s" "$account" | jq -es "length == 1 and (.[0] | .type == \"service_account\" and
					all(.client_email,.private_key; type == \"string\" and length > 0))" >/dev/null
			else
				[[ -z $account && -n $api ]]
				printf "%s" "$key" | jq -es "length == 1 and (.[0] | type == \"array\" and length == 64
					and all(.[]; type == \"number\" and . >= 0 and . <= 255 and floor == .))" >/dev/null
			fi
			umask 077
			if [[ $mode == submit ]]; then
				mkdir "$attempt"
				mkdir "$attempt/state"
				printf "%s\n" "$identity" >"$attempt/identity"
			else
				printf "%s\n" "$identity" | cmp -s - "$attempt/identity"
			fi
		)
		export LEPTOSKIT_APP_TARGET=android
		exec "$@"
	' android-review "$store" "$secret_dir" "$attempt" "$mode" "$identity" "$lk" "${submit[@]}" >/dev/null 2>&1 || {
		absent "$attempt" && die "credential resolution or preparation failed before submission"
		die "submission outcome uncertain, only resume is allowed"
	}
( set -C; printf '%s\n' "$identity" >"$slot/submitted" )
echo "Store review request completed."
