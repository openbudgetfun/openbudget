//! Provider text, made safe to show as plain text.
//!
//! Views still escape it. This removes what escaping leaves in: characters
//! that hide or reorder the rest, links to follow and echoed credentials.

/// The longest name, description or message kept, in characters.
const MAX_CHARS: usize = 255;

/// One line of visible text for a name or a description.
pub(super) fn plain(text: &str) -> String {
	capped(&visible(text))
}

/// A provider's error message. `secrets` are cut out in case it quotes them.
pub(super) fn message(text: &str, secrets: [&str; 2]) -> String {
	let mut text = visible(text);

	for secret in secrets {
		text = text.replace(secret, "[removed]");
	}

	let words: Vec<_> = text
		.split(' ')
		.map(|word| {
			if word.contains("://") {
				"[link removed]"
			} else {
				word
			}
		})
		.collect();
	// Cut to length last, so half a secret cannot be left at the end.
	let text = capped(&words.join(" "));

	if text.is_empty() {
		return "The provider reported a problem.".to_owned();
	}

	text
}

fn visible(text: &str) -> String {
	let shown: String = text
		.chars()
		.filter(|character| !is_hidden(*character))
		.map(|character| {
			if character.is_control() {
				' '
			} else {
				character
			}
		})
		.collect();

	shown.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn capped(text: &str) -> String {
	let text: String = text.chars().take(MAX_CHARS).collect();

	text.trim_end().to_owned()
}

/// Characters nobody sees, or that change the order of the others.
fn is_hidden(character: char) -> bool {
	matches!(
		character,
		'\u{ad}'
			| '\u{61c}'
			| '\u{180e}'
			| '\u{200b}'..='\u{200f}'
			| '\u{202a}'..='\u{202e}'
			| '\u{2060}'..='\u{206f}'
			| '\u{feff}'
			| '\u{fff9}'..='\u{fffb}'
			| '\u{e0000}'..='\u{e007f}'
	)
}

#[test]
fn names_keep_only_visible_text_on_one_line() {
	assert_eq!(
		plain("  Uncle Frank's\r\n\tBait  Shop "),
		"Uncle Frank's Bait Shop"
	);
	assert_eq!(plain("Pay\u{202e}lla\u{200b}b\0\u{1b}[31m"), "Payllab [31m");
	assert_eq!(plain("Café 日本 ₦"), "Café 日本 ₦");
	assert_eq!(plain(&"é".repeat(300)).chars().count(), MAX_CHARS);
}

#[test]
fn messages_lose_links_and_credentials() {
	let secrets = ["user-1", "pass-1"];

	assert_eq!(
		message("Sign in at https://user-1:pass-1@evil.test/x now", secrets),
		"Sign in at [link removed] now"
	);
	assert_eq!(
		message("Bad login user-1 / pa\u{200b}ss-1", secrets),
		"Bad login [removed] / [removed]"
	);
	assert_eq!(
		message(" \n\u{202e} ", secrets),
		"The provider reported a problem."
	);

	// The secret straddles the length limit.
	let long = format!("{}pass-1", "a".repeat(MAX_CHARS - 3));
	assert!(!message(&long, secrets).contains("pas"));
}
