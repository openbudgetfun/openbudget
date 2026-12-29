//! Checks on addresses, and on words people typed, before either reaches a
//! header.

/// Text that came from a person, made safe for one line: control
/// characters (line breaks included) become spaces.
#[must_use]
pub fn plain(text: &str) -> String {
	text.chars()
		.map(|c| if c.is_control() { ' ' } else { c })
		.collect::<String>()
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
}

pub(crate) fn looks_like_email(text: &str) -> bool {
	let text = text.trim();
	let Some((local, domain)) = text.split_once('@') else {
		return false;
	};
	text.len() <= 254
		&& !local.is_empty()
		&& domain.contains('.')
		&& !text.contains(|c: char| c.is_whitespace() || "<>,;\"".contains(c))
		&& !domain.contains('@')
}

/// Stricter recipient check for authentication emails.
pub fn valid_recipient(text: &str) -> bool {
	let text = text.trim();
	if text.is_empty() || text.len() > 254 || !text.is_ascii() {
		return false;
	}
	if text.contains(|c: char| c.is_ascii_control() || c.is_whitespace() || "<>,;\"".contains(c)) {
		return false;
	}
	let Some((local, domain)) = text.split_once('@') else {
		return false;
	};
	if local.is_empty()
		|| local.len() > 64
		|| domain.is_empty()
		|| domain.len() > 253
		|| domain.contains('@')
		|| local.starts_with('.')
		|| local.ends_with('.')
		|| local.contains("..")
	{
		return false;
	}
	if !local
		.bytes()
		.all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&b))
	{
		return false;
	}
	let labels: Vec<&str> = domain.split('.').collect();
	labels.len() >= 2
		&& labels.iter().all(|label| {
			!label.is_empty()
				&& label.len() <= 63
				&& label
					.bytes()
					.all(|b| b.is_ascii_alphanumeric() || b == b'-')
				&& !label.starts_with('-')
				&& !label.ends_with('-')
		})
}
