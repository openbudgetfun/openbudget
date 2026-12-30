# Says why a signed iOS build failed, from a log that must stay private.
#
# The workflow log is public and the build log names the signing identity, team,
# profile and runner paths, so this is an allow-list twice over:
#
#   1. Only a line in a recognised diagnostic form is considered.
#   2. In that line only words from the fixed list below are printed. Every other
#      word, number, path, address and identifier becomes [masked].
#
# Nothing is printed because it looks harmless. Extend `words` or `quoted` with
# fixed text from a tool's own messages, never with a value or a loose pattern.
# Known values are masked as well, in case one is made of listed words.
#
# usage: LC_ALL=C DIAGNOSTIC_SECRETS=... DIAGNOSTIC_SIGNER=... \
#          awk -f build-diagnostics.awk public-names.txt build.log
#
# public-names.txt holds names from tracked files, one to a line. They print only
# where a tool quotes a name or gives a source file. DIAGNOSTIC_SECRETS is one
# value to a line, masked wherever it appears. No word of DIAGNOSTIC_SIGNER
# prints. Runs on macOS awk, so it uses no gawk extension or {n} interval.

function add(set, list,    parts, count, i) {
	count = split(list, parts, " ")
	for (i = 1; i <= count; i++) set[parts[i]] = 1
}

function phrases(list,    parts, count, i) {
	count = split(list, parts, "|")
	for (i = 1; i <= count; i++) quoted[parts[i]] = 1
}

BEGIN {
	HIDE = sprintf("%c", 1)
	MASK = "[masked]"
	LIMIT = 40
	WORD_LIMIT = 80

	# Xcode: provisioning, signing and export.
	add(words, "a an and any are as at be been because but by can cannot could couldn't")
	add(words, "did didn't do does doesn't for from has have if in into is isn't it its no not")
	add(words, "of on one only or that the there this to up use was were when which with without you your")
	add(words, "access accounts allowed app app's application archive archiving associated automatic")
	add(words, "automatically build bundle capabilities capability certificate certificates code")
	add(words, "codesign codesigning command conflicting contain contains copy correct data database")
	add(words, "deprecated destination developer development device devices different disabled")
	add(words, "distribution does doesn't dragging dropping editor embedded enable entitlement")
	add(words, "entitlements error errors exit expected expired export exportarchive")
	add(words, "exportoptionsplist failed feature file files find format found framework frameworks")
	add(words, "generate id identifier identity include includes install installed interaction")
	add(words, "invalid ios item key keychain left library manage managed manual manually match matches")
	add(words, "matching method missing multiple name named never nil nonzero number package packages")
	add(words, "pass permission permitted private product profile profiles project provisioning")
	add(words, "provisioned push notifications read required requires resource resources revoked select")
	add(words, "selected set setting settings sign signature signed signer signing space specified")
	add(words, "status store support supported switch tab target targets team type unable unexpected")
	add(words, "unknown unsupported user valid value values version xcode xcode's xcodebuild")
	add(words, "code_sign_identity dock onto")
	add(words, "-allowprovisioningupdates errsecinternalcomponent & -")

	# Swift, Clang, the linker, packages and Rust.
	add(words, "architecture architectures arm64 argument arguments cc clang compile compiler")
	add(words, "compiling concurrency crate declared declaration dependencies dependency directory")
	add(words, "disk duplicate emitted expression fetch graph implicit import input invocation")
	add(words, "invalidated lib linker linking macro main member module modules mutable previous process")
	add(words, "redeclaration repository resolve resolution scope sdk see sendable such swift symbol")
	add(words, "symbols system task tool type types undefined undeclared unresolved variable due empty")
	add(words, "mismatched aborting clone global constant actor-isolated main-actor nonisolated -v")

	# What a tool may put in quotes. Everything else in quotes is masked whole.
	phrases("App|Host|App.app|Host.xcodeproj|Automatic|Manual|Apple Distribution|Apple Development")
	phrases("iOS Distribution|iOS Development|iPhone Distribution|iPhone Developer")
	phrases("iOS App Store|iOS App Store Connect|iOS Team|com.openbudget.app|cc|main|arm64")
	phrases("aps-environment|method|provisioningProfiles|signingCertificate|signingStyle|teamID")
	phrases("leptoskit_bridge_ffi|purchases-ios-spm")

	# Swift targets this app builds, which Xcode names with and without quotes.
	add(targets, "LeptosKitBridge LeptosKitDocumentPicker LeptosKitLinking LeptosKitSecureStore")
	add(targets, "LeptosKitWebAuth LeptosKitWebBrowser OpenBudgetPurchases RevenueCat RevenueCat_RevenueCat")

	# Programs that begin a diagnostic with their own name.
	add(tools, "clang ld codesign xcodebuild swiftc rustc Host.xcodeproj")

	# Fixed text printed as it is, wherever a line contains it.
	fixed[1] = "** ARCHIVE FAILED **"
	fixed[2] = "** EXPORT FAILED **"
	fixed[3] = "** BUILD FAILED **"
	fixed[4] = "errSecInternalComponent"
	fixed[5] = "User interaction is not allowed"
	fixed[6] = "unable to build chain to self-signed root"
	fixed[7] = "Command CodeSign failed with a nonzero exit code"
	fixed[8] = "Command SwiftCompile failed with a nonzero exit code"
	fixed[9] = "Command PhaseScriptExecution failed with a nonzero exit code"
	fixed[10] = "No space left on device"
	fixed[11] = "Undefined symbols for architecture arm64"
	fixed_count = 11

	secret_count = split(ENVIRON["DIAGNOSTIC_SECRETS"], secrets, "\n")
	count = split(tolower(ENVIRON["DIAGNOSTIC_SIGNER"]), parts, /[^a-z0-9]+/)
	for (i = 1; i <= count; i++)
		if (parts[i] != "" && parts[i] !~ /^(apple|iphone|distribution)$/) signer[parts[i]] = 1
}

# Replaces each known value, whatever its case, with one unprintable mark.
function hide_known(text,    i, at, lower, value) {
	for (i = 1; i <= secret_count; i++) {
		value = tolower(secrets[i])
		if (length(value) < 3) continue
		lower = tolower(text)
		while ((at = index(lower, value)) > 0) {
			text = substr(text, 1, at - 1) HIDE substr(text, at + length(value))
			lower = tolower(text)
		}
	}
	return text
}

function names_signer(text,    parts, count, i) {
	count = split(tolower(text), parts, /[^a-z0-9]+/)
	for (i = 1; i <= count; i++) if (parts[i] in signer) return 1
	return 0
}

function strip_edges(text) {
	sub(/^[(]+/, "", text)
	sub(/[).,;:!?]+$/, "", text)
	return text
}

# Puts a word's own punctuation back round it, or round the mask.
function edged(original, core,    at, before, after) {
	at = match(original, /^[(]+/) ? RLENGTH : 0
	before = substr(original, 1, at)
	after = match(original, /[).,;:!?]+$/) ? substr(original, RSTART) : ""
	return before core after
}

function safe_word(word,    core) {
	core = strip_edges(word)
	if (core == "") return MASK
	if (!names_signer(core)) {
		if (tolower(core) in words || core in targets) return word
		if (core ~ /^Code=-?[0-9][0-9]?[0-9]?[0-9]?[0-9]?$/) return word
		if (previous ~ /^(status:|code)$/ && core ~ /^[0-9]+$/ && length(core) <= 3) return word
	}
	return edged(word, MASK)
}

function safe_quote(content) {
	return (content in quoted || content in targets || content in names) && !names_signer(content) ? content : MASK
}

function closing(text, mark,    at) {
	at = match(text, /[).,;:!?]*$/)
	return at > 1 && substr(text, at - 1, 1) == mark ? at - 1 : 0
}

function emit(piece) {
	# A run of masked words says no more than one does.
	if (piece == MASK && result ~ /\[masked\]$/) return
	result = result (result == "" ? "" : " ") piece
}

function safe_text(text,    parts, count, i, word, mark, content, lead, at) {
	result = ""
	previous = ""
	mark = ""
	text = hide_known(text)
	# A signing identity is followed by its holder. Nothing after it is needed.
	if (match(text, /(Apple|iPhone|iOS|Mac|Developer|Party)[ A-Za-z]* (Distribution|Development|Developer|Application|Installer): /))
		text = substr(text, 1, RSTART - 1) HIDE
	count = split(text, parts, /[ \t]+/)
	for (i = 1; i <= count && i <= WORD_LIMIT; i++) {
		word = parts[i]
		if (word == "") continue
		if (mark == "" && match(word, /^[(]*["'`]/)) {
			lead = substr(word, 1, RLENGTH - 1)
			mark = substr(word, RLENGTH, 1)
			word = substr(word, RLENGTH + 1)
			content = ""
		} else if (mark == "") {
			emit(safe_word(word))
			previous = word
			continue
		} else {
			content = content " "
		}
		at = closing(word, mark)
		if (at == 0) {
			content = content word
			continue
		}
		content = content substr(word, 1, at - 1)
		emit(lead mark safe_quote(content) mark substr(word, at + 1))
		mark = ""
	}
	# A quote that never closed could hold anything.
	if (mark != "") emit(MASK)
	return result
}

# `path/App.swift:12:3:` keeps the position, and the name when it is public.
function safe_place(place,    position, name) {
	sub(/: *$/, "", place)
	if (place == "") return ""
	position = ""
	if (match(place, /:[0-9][0-9]?[0-9]?[0-9]?[0-9]?(:[0-9][0-9]?[0-9]?[0-9]?[0-9]?)?$/)) {
		position = substr(place, RSTART)
		place = substr(place, 1, RSTART - 1)
	}
	name = place
	sub(/^.*\//, "", name)
	if (!((name in names || name in tools) && !names_signer(name) && hide_known(name) == name))
		name = MASK
	return name position ": "
}

function report(text) {
	if (text in seen) return
	seen[text] = 1
	if (++total <= LIMIT) print "  " text
}

FILENAME == ARGV[1] {
	if ($0 ~ /^[A-Za-z][A-Za-z0-9_.-]*$/) names[$0] = 1
	next
}

{
	gsub(/\033\[[0-9;]*m/, "")
	sub(/\r$/, "")
	gsub(/\342\200[\230\231]/, "'")
	gsub(/\342\200[\234\235]/, "\"")
	gsub(/[\001-\010\013-\037\177]/, HIDE)
	sub(/^[ \t]+/, "")

	# LeptosKit's own verdict, which tells the archive from the export.
	if (match($0, /xcodebuild (archive )?failed: exit status: [0-9]+$/)) {
		text = substr($0, RSTART)
		match(text, /[0-9]+$/)
		if (RLENGTH <= 3) {
			stage = text ~ /^xcodebuild archive/ ? "archive" : "export"
			verdict = "The " stage " step failed: " text
			next
		}
	}

	if (match($0, /error(\[E[0-9]+\])?: /) && RLENGTH <= 14 && (RSTART == 1 || substr($0, 1, RSTART - 1) ~ /: $/)) {
		label = substr($0, RSTART, RLENGTH)
		place = substr($0, 1, RSTART - 1)
		rest = substr($0, RSTART + RLENGTH)
		report(safe_place(place) label safe_text(rest))
		next
	}

	if (match($0, /Error Domain=(IDEFoundationErrorDomain|IDEDistributionErrorDomain|IDEProvisioningErrorDomain|DVTPortalServiceErrorDomain|DVTPortalProfileErrorDomain|NSCocoaErrorDomain|NSOSStatusErrorDomain) Code=/)) {
		label = substr($0, RSTART, RLENGTH - 6)
		rest = substr($0, RSTART + RLENGTH - 5)
		sub(/ ?UserInfo=.*/, "", rest)
		report(label " " safe_text(rest))
		next
	}

	for (i = 1; i <= fixed_count; i++) if (index($0, fixed[i])) report(fixed[i])
}

END {
	if (total > LIMIT) print "  and " (total - LIMIT) " more"
	if (verdict != "") print "  " verdict
	if (total == 0) print "  No line was in a form this script recognises."
}
