//! Amounts inside the guide's free text, hidden while the display preference
//! hides amounts.
//!
//! Replies, questions, titles and suggestion summaries are prose the server
//! or the reader wrote, so their figures never pass through a money
//! formatter. The screen-wide pass in `services::display` would hide such a
//! text whole; masking each figure here keeps the words readable and leaves
//! no figure for that pass to find. Marks are the same currency codes and
//! symbols that pass looks for, so the two agree on what an amount is.

/// What stands in for a hidden amount.
pub(crate) const MASK: &str = "••••";

/// Whether amounts are hidden on this device now.
pub(crate) fn hidden() -> bool {
	crate::services::display::get().money.hidden
}

/// `text` as it may be shown, spoken or copied now.
pub(crate) fn amounts(text: &str) -> String {
	if hidden() {
		mask(text)
	} else {
		text.to_owned()
	}
}

/// Separators that may sit inside one figure, such as `3,000.50`, `3 000`
/// or `3'000`.
const INNER: [char; 6] = [',', '.', '\'', ' ', '\u{a0}', '\u{202f}'];

/// Space between a mark and its figure.
const GAP: [char; 3] = [' ', '\u{a0}', '\u{202f}'];

/// Signs before a figure or its mark.
const SIGNS: [char; 2] = ['-', '−'];

/// Every currency code and symbol, longest first, so `US$` wins over `$`.
fn marks() -> &'static [&'static str] {
	use std::sync::OnceLock;
	static MARKS: OnceLock<Vec<&'static str>> = OnceLock::new();
	MARKS.get_or_init(|| {
		let mut marks: Vec<&'static str> = openbudget_money::CURRENCIES
			.iter()
			.flat_map(|currency| [currency.code, currency.symbol.trim()])
			.filter(|mark| !mark.is_empty())
			.collect();
		marks.sort_by_key(|mark| std::cmp::Reverse(mark.len()));
		marks.dedup();
		marks
	})
}

/// The end of the figure that starts at `start`, a digit.
fn figure_end(text: &str, start: usize) -> usize {
	let mut end = start;
	let mut chars = text[start..].char_indices().peekable();
	while let Some((offset, c)) = chars.next() {
		if c.is_ascii_digit() {
			end = start + offset + c.len_utf8();
			continue;
		}
		let next_is_digit = chars.peek().is_some_and(|(_, next)| next.is_ascii_digit());
		if INNER.contains(&c) && next_is_digit {
			continue;
		}
		break;
	}
	end
}

/// Where a mark written before the figure at `start` begins, with any sign.
fn mark_before(text: &str, start: usize) -> Option<usize> {
	let before = text[..start].trim_end_matches(GAP).trim_end_matches(SIGNS).trim_end_matches(GAP);
	let mark = marks().iter().find(|mark| before.ends_with(**mark))?;
	let from = before.len() - mark.len();
	Some(text[..from].trim_end_matches(SIGNS).len())
}

/// Where a mark written after the figure ending at `end` ends.
fn mark_after(text: &str, end: usize) -> Option<usize> {
	let after = text[end..].trim_start_matches(GAP);
	let mark = marks().iter().find(|mark| after.starts_with(**mark))?;
	Some(text.len() - after.len() + mark.len())
}

/// `text` with every figure written beside a currency mark replaced, mark
/// and sign included. Counts, dates and percentages stay.
pub(crate) fn mask(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut copied = 0;
	let mut at = 0;
	while let Some(offset) = text[at..].find(|c: char| c.is_ascii_digit()) {
		let start = at + offset;
		let end = figure_end(text, start);
		let before = mark_before(text, start);
		let after = mark_after(text, end);
		if before.is_some() || after.is_some() {
			let from = before.unwrap_or(start).max(copied);
			out.push_str(&text[copied..from]);
			out.push_str(MASK);
			copied = after.unwrap_or(end);
		}
		at = end.max(copied);
	}
	out.push_str(&text[copied..]);
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn figures_beside_a_mark_are_masked_and_the_words_stay() {
		assert_eq!(
			mask("The allowance is £3,000 and the rate is 18%."),
			"The allowance is •••• and the rate is 18%."
		);
		assert_eq!(mask("Move 50.00 GBP to Holidays"), "Move •••• to Holidays");
		assert_eq!(mask("About -$412.50 over, in 3 days"), "About •••• over, in 3 days");
		assert_eq!(mask("USD 1 200 left"), "•••• left");
		assert_eq!(mask("€3.000,50 und 12 Monate"), "•••• und 12 Monate");
		assert_eq!(mask("No money here: 2026, 12 months"), "No money here: 2026, 12 months");
	}

	#[test]
	fn two_amounts_side_by_side_are_both_masked() {
		assert_eq!(mask("£120.00 → £70.00"), "•••• → ••••");
		assert_eq!(mask("from £5 to £10"), "from •••• to ••••");
	}
}
